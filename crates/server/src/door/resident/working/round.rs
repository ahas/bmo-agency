//! The wait for the rest of a send's round: what its program holds queued, and the background work it left.

use super::*;

// The wait's own state, kept across its looks.
struct Rested {
  rest: RoundRest,
  wake_after: Option<u32>,
  kill_after: u32,
  // The same call clock the send's working calls were held to, kept over the commands this round rests on.
  resting: Option<RestClock>,
}

// What one look read of the round off its record.
struct RoundRead {
  working: bool,
  count: usize,
  at_end: bool,
  coming: bool,
  owed: Owed,
  ended: usize,
  going: bool,
  // The commands of the round's own that still go.
  shells: Vec<RestCall>,
}

impl<W: Watch> Working<'_, '_, W> {
  // The program holds on to what it was handed and takes it as a send of its own once the send it was
  // in has ended, so the round is over only once nothing it was handed is still queued and every send
  // it owes has written its end. The count can expect a send none is coming for, so a program reading at
  // rest on two looks in a row, its record unchanged between them and ending on a send's end the round is
  // done with, has nothing still to come, and the wait ends there and says what the count still expected —
  // unless a send is still coming on the record's own terms: a background task's notice standing queued or
  // taken off it for a send that has written no end line, or a subagent or workflow the round launched that
  // still goes. A program of the send's own is handed nothing past its prompt, so it waits only on its
  // background work and the notices it opens.
  pub(super) async fn await_round(&mut self) -> ControlFlow<Turn> {
    let waited = round_waited(
      self.door.standing.is_some(),
      self.door.notices,
      self.door.lines().get(self.from..).unwrap_or_default(),
    ) && answered_since(self.door.lines(), self.own_from);

    if !waited {
      return ControlFlow::Continue(());
    }

    let apart = self.every.max(self.send.timings.settle);
    let mut rested = Rested {
      rest: RoundRest::default(),
      wake_after: Some(wake_looks(apart)),
      kill_after: kill_looks(apart),
      resting: self.rest_clock.take().map(|clock| RestClock::taken_up(clock, self.stall_clock.clone())),
    };

    loop {
      match self.round_look(&mut rested).await {
        ControlFlow::Continue(()) => between_looks(self.listening.as_ref(), self.every).await,
        ControlFlow::Break(Turn::Again) => {}
        ControlFlow::Break(Turn::Read) => break,
        ControlFlow::Break(over) => return ControlFlow::Break(over),
      }
    }

    // The round is over: whatever it still rested on has come to its end, and is handed over.
    if let Some(resting) = rested.resting.as_mut() {
      resting.retire(&[], now_ms());
      rest_finished(self.door, self.pane, &self.send.name, self.from, resting).await;
    }

    ControlFlow::Continue(())
  }

  async fn round_look(&mut self, rested: &mut Rested) -> ControlFlow<Turn> {
    let program = self.door.program.as_ref().map(|program| program.pid);
    let read = self.read_the_round(rested.resting.as_mut());
    // The round is over once its last send wrote its end — or once it stands on the program's own error,
    // which the program ends without writing a closing line at all, as on a full window. The menu a full
    // window leaves standing is closed here as for the send itself, before any word could go into it.
    let errored = rests_on_error(self.door.lines(), self.answer_from);

    if !read.working && !errored {
      return READ;
    }

    if errored {
      self.end_on_resting_error().await?;
    }

    // An interrupt that came while a job still at work rests on its round has no send to cut: it is told to
    // the run log and the program is left resting on its notices, its session kept.
    if self.door.cut_asked().await {
      let said = format!(
        "{}: an interrupt came while the job rests on its round; its session is kept",
        self.send.name
      );

      self.door.say(&said).await;
    }

    if self.door.watch.stopping() || self.door.cancelled().await {
      return self.stop_resting().await;
    }

    let now = self.door.look(self.pane, GoneConfirm::default(), self.prompted_at).await;

    // A program gone owes nothing more.
    if now == Look::Gone || !self.door.program_stands(self.pane).await {
      return READ;
    }

    // A program resting while the round waits only for its own background work is no work of its agent's: the
    // job stands resting, and its agent may take another (docs/role-agents.md, 「When an agent is
    // busy」).
    crate::run_waits::park(&self.send.name, read.going && now.at_rest());

    self.word_to_resting(errored, &now).await?;
    self.watch_rested_work(&read, program, &now, &mut rested.resting).await;
    self.end_if_round_still(&read, &now, rested.resting.as_ref()).await?;
    self.step_rest(rested, &read, &now).await
  }

  // The round read off its record, its commands' last output read into the resting clock.
  fn read_the_round(&mut self, resting: Option<&mut RestClock>) -> RoundRead {
    let notices = self.door.notices;
    let records = self.door.lines();
    let round = records.get(self.from..).unwrap_or_default();
    let going = notices == Notices::Joined && background_going(round);

    // A program a notice woke runs commands of its own while the round still rests on its work.
    crate::run_waits::read_calls(&self.send.name, records, self.from);

    // The commands of the round's own that still go, read off its record, and its last output read into
    // the resting clock so the stall spans count from the send's last line.
    if let (true, Some(resting)) = (going, resting) {
      resting.note_records(records, self.from, now_ms());
    }

    RoundRead {
      working: read_round(round, notices).state == RoundState::Working,
      count: records.len(),
      at_end: at_round_end(round, notices),
      coming: send_coming(round, notices),
      owed: sends_owed(round, notices),
      ended: duration_ends(round),
      going,
      shells: if going { rest_shells(round) } else { vec![] },
    }
  }

  async fn end_on_resting_error(&mut self) -> ControlFlow<Turn> {
    let now = self.door.look(self.pane, GoneConfirm::default(), self.prompted_at).await;

    // A look herdr did not answer says nothing of a menu, so the next one is waited for.
    if !matches!(now, Look::Silent(_))
      && over_on_error(now.is("working"), true, self.door.failure_since(self.failed_from).is_some())
    {
      self.close_error_menu(&now).await;

      return READ;
    }

    ControlFlow::Continue(())
  }

  // A stop that came while the program rests on background work of its round is no end of the round: for
  // a caller that asks its send, the stop's words go into the program for one send of its own, whose
  // answer is what the job's handoff is written from (docs/sessions.md, 「The handoff a job's session
  // leaves」). A caller that cuts its send on a stop ends it stopped here at once, with no send woken. The
  // working loop's stop path stands behind this wait, so a stop seen here would otherwise end the send
  // with no send having read it.
  async fn stop_resting(&mut self) -> ControlFlow<Turn> {
    // A word standing for this run is answered as kept rather than put in beside the stop's: the stop's
    // send ends this round, and the word belongs to the send after it.
    self.answer_standing(false);
    *self.ending = End::Cancelled;

    if self.door.watch.cuts_on_stop() {
      let screen = self.stopped_screen().await;

      if self.door.notices == Notices::Apart {
        self.door.end_background().await;
      }

      return done(Ending::Stopped { screen });
    }

    let woke = stop_while_resting(
      self.door,
      self.pane,
      self.from,
      self.send,
      self.stop_bound_ms,
      self.prompted_at,
      self.every,
    )
    .await;

    let Some(at) = woke else {
      let screen = self.stopped_screen().await;

      return done(Ending::Stopped { screen });
    };

    self.stop_from = Some(at);

    READ
  }

  // A word goes into a resting program at once, as into a working one: this send still holds the round, and a
  // word that asks a job to stop the run it waits on comes too late after that run has ended. The round goes
  // on counting its background work as before.
  async fn word_to_resting(&mut self, errored: bool, now: &Look) -> ControlFlow<Turn> {
    if !errored && takes_word(now.is("working"), now.at_rest()) {
      // What this look read of the record is from before the word, so the rest is judged on a fresh one.
      if self.take_word().await? {
        return AGAIN;
      }
    } else {
      self.answer_standing(now.is("blocked"));
    }

    ControlFlow::Continue(())
  }

  // What the round rests on is watched by the same rules as a call the send works: a command that writes
  // nothing and stands idle across the silent window opens the same ask on its orderer, and a round that
  // makes no progress for the stall span is told as stalled. Nothing is cut here but what a verdict cuts,
  // whose words go into the resting program (docs/agent-control.md, 「A command the round rests on is held
  // to the same clock」). A program standing at a question of its own is told as stalled by the same span, and
  // nothing is typed into it: no ask, cut or telling that puts words into the program is read there.
  async fn watch_rested_work(
    &mut self,
    read: &RoundRead,
    program: Option<i32>,
    now: &Look,
    resting: &mut Option<RestClock>,
  ) {
    let name = &self.send.name;

    if now.is("blocked")
      && let (Some(resting), Some(program)) = (resting.as_mut(), program)
    {
      resting.note_records(self.door.lines(), self.from, now_ms());
      rest_look(self.door, name, program, &read.shells, true, resting).await;

      while let Some(change) = resting.take_stall() {
        self.door.watch.stalled(&change).await;
      }
    } else if read.going
      && now.at_rest()
      && let (Some(resting), Some(program)) = (resting.as_mut(), program)
    {
      rest_watch(self.door, self.pane, name, self.from, program, &read.shells, resting).await;
    } else if let Some(resting) = resting.as_mut() {
      // A command that ended while the program woke, or with nothing of the round going, is over: it is
      // handed over now, since no later rest may come to look.
      resting.retire(&read.shells, now_ms());
      rest_finished(self.door, self.pane, name, self.from, resting).await;
    }
  }

  async fn end_if_round_still(
    &mut self,
    read: &RoundRead,
    now: &Look,
    resting: Option<&RestClock>,
  ) -> ControlFlow<Turn> {
    if self.standstill.is_some() {
      read_progress(self.door, &mut self.tools, self.from);

      if let Some(why) = self.standing_still(resting, now) {
        // A round with nothing of it still going has its answer; one still owing work has only an interim.
        if (read.at_end && !read.going && !read.coming)
          || answer_in_hand(self.door.lines(), self.answer_from)
        {
          return READ;
        }

        return done(stalled_over(self.door, self.pane, why, self.ending).await);
      }
    }

    ControlFlow::Continue(())
  }

  // A subagent or workflow the round launched writes into a record of its own while it goes, and a shell it
  // left running in the background writes nothing at all, so the program's resting over an unchanged record
  // says nothing of either: its notice is still to come and wakes the program in this round. A notice that
  // never goes into a send at all is not waited out for ever: the program is woken with agency's own words
  // and told of, and a session that stays silent after them is ended.
  async fn step_rest(&mut self, rested: &mut Rested, read: &RoundRead, now: &Look) -> ControlFlow<Turn> {
    let look = RoundLook {
      lines: read.count,
      at_rest: now.at_rest(),
      at_end: read.at_end,
      failure_reported: self.door.failure_since(self.failed_from).is_some(),
      work_going: read.going,
      send_coming: read.coming,
      wake_after: rested.wake_after,
      kill_after: rested.kill_after,
      unwritten_after: None,
    };
    let step = match self.confirming.due(std::time::Instant::now()) {
      true => rested.rest.step(look),
      false => RestStep::Waiting,
    };

    match step {
      RestStep::Waiting => {}
      RestStep::Over => {
        self.door.watch.note(&rest_end_line(&read.owed, read.ended)).await;

        return READ;
      }
      RestStep::Wake => self.wake_on_notice(read).await,
      RestStep::Kill => return self.kill_unanswering(read).await,
    }

    ControlFlow::Continue(())
  }

  async fn wake_on_notice(&mut self, read: &RoundRead) {
    let woke = wake_line(&read.owed, read.ended);
    let wake = self.door.send.wrapped(&TOOL_CLOCK.round.wake_words);
    let went_in = match self.door.push_word(self.pane, self.from, Put::Joined, &wake, None, None).await {
      Ok(_) => {
        let said = format!("{}: {woke}", self.send.name);

        self.door.say(&said).await;
        true
      }
      Err(fault) => {
        let said = format!(
          "{}: the notice's wake words did not go in: {}: {}",
          self.send.name, fault.code, fault.message
        );

        self.door.say(&said).await;
        false
      }
    };

    if went_in {
      self
        .door
        .watch
        .notice_woken(&RoundStanding {
          waited: TOOL_CLOCK.round.wake_after_seconds,
          sends_owed: read.owed.owed,
          queued: read.owed.queued,
        })
        .await;
    }
  }

  // The session itself is ended: its program would not take the notice up, and its send is handed
  // back as one that did not end rather than held for ever.
  async fn kill_unanswering(&mut self, read: &RoundRead) -> ControlFlow<Turn> {
    let said = format!("{}: {}", self.send.name, kill_line(&read.owed, read.ended));

    self.door.say(&said).await;
    self
      .door
      .watch
      .notice_killed(&RoundStanding {
        waited: TOOL_CLOCK.round.kill_after_seconds,
        sends_owed: read.owed.owed,
        queued: read.owed.queued,
      })
      .await;

    self.door.keep_shells().await;

    if let Some((place, _)) = self.door.standing.as_ref() {
      end_program(place).await;
    }

    *self.ending = End::Cancelled;

    let shown = self.door.screen(self.pane).await;
    let screen = self.door.kept_screen(&said, shown).await;

    done(Ending::Stopped { screen })
  }
}
