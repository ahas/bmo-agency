//! What ends a working send from outside its program: an interrupt, a stop, a cut it would not take and the
//! caller's overtime policy.

use super::*;

impl<W: Watch> Working<'_, '_, W> {
  // An interrupt of a job still at work cuts the working send with the surface's interrupt, as a person's
  // escape does, and the door reads the send on from there: no stop's words, no session ended for it.
  pub(super) async fn cut_if_asked(&mut self) {
    if self.door.cut_asked().await {
      let said =
        format!("{}: an interrupt cut the working send; the job's session is kept", self.send.name);

      self.door.say(&said).await;
      self.door.cut(self.pane, &self.send.interrupt).await;
    }
  }

  // Stopped from outside while the send was running. A job's send and a chat round are cut short at once;
  // a role session's send is asked to end its work and waited on until it has. A pane of the send's own is
  // closed with the send, which ends its program.
  pub(super) async fn stop_if_asked(&mut self) -> ControlFlow<Turn> {
    if !(self.door.watch.stopping() || self.door.cancelled().await) {
      return ControlFlow::Continue(());
    }

    let now = now_ms();
    let seen = *self.stop_seen_at.get_or_insert(now);
    let asks_first = !self.send.on_chat() && !self.door.watch.cuts_on_stop();

    self.keep_finished_answer().await?;
    self.cut_blocked_calls(now).await;

    // Past the stop's bound the send is ended by the surface's interrupt, whatever the program is
    // doing: an item and the queue behind it are not held by a send that will not end.
    if self.stop_bound_ms.is_some_and(|bound| now - seen >= bound) {
      return self.end_past_stop_bound().await;
    }

    if self.door.standing.is_some() && !self.stop_asked {
      self.stop_asked = true;

      if asks_first {
        return self.ask_to_stop().await;
      }
    }

    if self.stop_asked {
      self.interrupt_stopped(asks_first).await?;
    }

    self.end_stopped().await
  }

  // A send that had finished its answer before a stop that cuts it keeps that answer: nothing is left to cut.
  async fn keep_finished_answer(&mut self) -> ControlFlow<Turn> {
    let notices = self.door.notices;

    if self.door.watch.cuts_on_stop()
      && !self.command
      && self.queued.is_none()
      && answer_finished(self.door.lines(), self.from, self.answer_from, self.behind, notices)
    {
      if self.door.notices == Notices::Apart {
        self.door.end_background().await;
      }

      *self.ending = End::Cancelled;
      self.stop_from = Some(self.own_from);

      return READ;
    }

    ControlFlow::Continue(())
  }

  // A call blocked on a read or a write cannot take the stop's words; its processes are cut so the
  // words are read at the next boundary. A call still burning processor time is left to the bound.
  async fn cut_blocked_calls(&mut self, now: i64) {
    if self.stop_cut {
      return;
    }

    let program = self.door.program.as_ref().map(|program| program.pid);

    if let (Some(watching), Some(program)) = (self.tools.as_mut(), program) {
      self.stop_cut = true;

      let records = self.door.lines();
      let said = watching.cut_for_stop(&self.send.name, records, self.from, program, now).await;

      for note in &said {
        let sentence = note.sentence();

        println!("{sentence}");
        self.door.watch.clock(&sentence, note).await;
      }
    }
  }

  async fn end_past_stop_bound(&mut self) -> ControlFlow<Turn> {
    let said = format!(
      "{}: the stop was not ended within its bound, so the send is interrupted",
      self.send.name
    );

    self.door.say(&said).await;
    self.door.interrupt(self.pane, &self.send.interrupt).await;
    *self.ending = End::Cancelled;

    let screen = self.stopped_screen().await;

    done(Ending::Stopped { screen })
  }

  // The stop's words put into the working send, which then ends by itself.
  async fn ask_to_stop(&mut self) -> ControlFlow<Turn> {
    let send = self.send;

    if let Some(why) =
      send_refusal(&self.door.ground.db, &self.door.ground.machine(), JOB_WORK_KEY, &send.env).await
    {
      return fail(why);
    }

    let _ = self
      .door
      .type_notice(
        self.pane,
        Put::Joined.lead(send.on_chat()),
        &send.spoken(&policy::run_stop::RUN_STOP.instruction, &DOOR_WORDS.chat.stop),
      )
      .await;
    tokio::time::sleep(self.every).await;

    AGAIN
  }

  // A send asked to stop and still working is interrupted; one told to end itself is waited on.
  async fn interrupt_stopped(&mut self, asks_first: bool) -> ControlFlow<Turn> {
    let standing = self.door.look(self.pane, GoneConfirm::default(), self.prompted_at).await;

    // A job told to stop ends its send itself; a herdr that does not answer has not said it has.
    if asks_first && (standing.is("working") || matches!(standing, Look::Silent(_))) {
      tokio::time::sleep(self.every).await;

      return AGAIN;
    }

    if standing.is("working") {
      self.door.interrupt(self.pane, &self.send.interrupt).await;

      // The row closes as a stop on the interrupted marker the program writes, looked for until it
      // is written or the program reads at rest or gone.
      while self.door.round_state(self.from) == RoundState::Working
        && self.door.look(self.pane, GoneConfirm::default(), self.prompted_at).await.is("working")
      {
        tokio::time::sleep(self.every).await;
      }

      if self.command {
        self.door.clear_command(self.pane).await;
      }
    }

    ControlFlow::Continue(())
  }

  async fn end_stopped(&mut self) -> ControlFlow<Turn> {
    *self.ending = End::Cancelled;

    let screen = self.stopped_screen().await;

    // What the program left running in its own background ends with the stop on a line that carries it
    // apart.
    if self.door.notices == Notices::Apart {
      self.door.end_background().await;
    }

    done(Ending::Stopped { screen })
  }

  // A call cut with no process of its own whose words the program did not take within its grace: the
  // send is ended there, so a program that cannot take the words does not hold its item to its bound.
  pub(super) async fn end_if_cut_not_taken(&mut self) -> ControlFlow<Turn> {
    if let Some(cut) = &self.in_process_cut
      && self.tools.as_ref().is_some_and(|watching| watching.in_process_cut_still())
      && now_ms() - cut.at >= self.in_process_grace_ms
    {
      let why = self.door.watch.held_by_processless_call(&cut.tool, cut.seconds).await;
      let said = match &why {
        Some(reason) => format!("{}: {reason}", self.send.name),
        None => format!(
          "{}: the call {} did not take its cut within {}s, so the send is stopped",
          self.send.name,
          cut.tool,
          self.in_process_grace_ms / 1_000
        ),
      };

      return done(stopped_over(self.door, self.pane, &said, why.is_some(), self.ending).await);
    }

    ControlFlow::Continue(())
  }

  // Past its clock the caller's policy is asked, and only its verdict cuts the send.
  pub(super) async fn ask_overtime(&mut self) -> ControlFlow<Turn> {
    let (Some(at), Some(clock)) = (self.ask_at, self.clock) else {
      return ControlFlow::Continue(());
    };

    if now_ms() < at {
      return ControlFlow::Continue(());
    }

    let activity = last_activity(self.door.lines(), self.from);
    let asked = Overrun {
      started_at: self.prompted_at,
      bound_ms: clock.as_millis() as i64,
      last_activity_at: activity.at,
      last_activity: activity.what,
    };

    match self.door.watch.overtime(&asked).await {
      Overtime::AskAgainAt(again) => self.ask_at = Some(again.max(now_ms() + 1)),
      Overtime::NotAsked => self.ask_at = None,
      Overtime::Failed(why) => {
        self
          .door
          .watch
          .note(&fill_marks(&DOOR_WORDS.notes.overrun_unasked, &[("why", &why.to_string())]))
          .await;
        self.ask_at = Some(now_ms() + clock.as_millis() as i64);
      }
      Overtime::Cut => {
        self.door.interrupt(self.pane, &self.send.interrupt).await;
        *self.ending = End::Cancelled;

        let shown = self.door.screen(self.pane).await;
        let screen = self.door.kept_screen(&DOOR_WORDS.screens.overran, shown).await;

        return done(Ending::Overran { screen });
      }
    }

    ControlFlow::Continue(())
  }
}
