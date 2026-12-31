//! The send watched while its program works: one look after another until the record is to be read.

use super::*;

// What one look read of the program before herdr was asked: its signals, its process and whether the record
// closed the send.
struct ProgramRead {
  signals: Signals,
  peer: Peer,
  closed: bool,
}

impl<W: Watch> Working<'_, '_, W> {
  pub(super) async fn begin_watching(&mut self, taken: Submit) {
    self.door.row.set("state", json!("running"));
    self.door.save().await;
    self.door.fed = Some(self.from);
    self.door.take_settled().await;
    self.door.liveness.phase(Phase::Working);
    self.door.liveness.write(&self.door.ground.db).await;

    self.worked = matches!(taken, Submit::Working);
    self.ask_at = self.clock.map(|clock| now_ms() + clock.as_millis() as i64);
    self.answer_from = self.from;
    self.queued = self.behind.then_some(self.from);
    self.own_from = self.from;
    self.failed_from = self.prompted_at;
  }

  pub(super) async fn watch_to_end(&mut self) -> ControlFlow<Turn> {
    loop {
      match self.look_once().await {
        ControlFlow::Continue(()) => between_looks(self.listening.as_ref(), self.every).await,
        ControlFlow::Break(Turn::Again) => {}
        ControlFlow::Break(Turn::Read) => return ControlFlow::Continue(()),
        ControlFlow::Break(over) => return ControlFlow::Break(over),
      }
    }
  }

  // One look at the working send. The order of its checks is the order they are answered in.
  async fn look_once(&mut self) -> ControlFlow<Turn> {
    self.rewrite_judged = self.rewrite_judged || tell_rewrite(self.door, self.opened_from).await;
    self.follow_queued();
    self.watch_calls().await?;
    self.cut_if_asked().await;
    self.stop_if_asked().await?;
    self.end_if_cut_not_taken().await?;
    self.ask_overtime().await?;

    let (read, now) = self.read_program().await?;

    if let Look::Silent(cause) = &now {
      return self.herdr_silent(cause, &read, &now).await;
    }

    self.herdr_back(&now).await;
    self.door.record_children().await;

    if now.is("working") && self.queued.is_none() {
      self.worked = true;
    }

    let confirms = self.confirming.due(std::time::Instant::now());

    self.end_if_lost(confirms, &read, &now).await?;
    self.end_on_error(&now).await?;
    self.decline_offer(&now).await?;
    self.door.questions.look(self.door.herdr, self.pane, &now, self.door.watch).await;
    self.end_if_still(&read, &now).await?;
    self.wait_in_queue(&now, confirms).await?;
    self.watch_command(&now, confirms).await?;
    self.hand_owed_words(&now).await?;
    self.end_at_rest(&now)?;
    self.put_in_word(&now).await
  }

  // A prompt standing behind the program's own work is this send's once the record shows it taken.
  fn follow_queued(&mut self) {
    if let Some(typed) = self.queued {
      if let Some(at) = taken_in(self.door.lines(), typed) {
        self.queued = None;
        self.door.pushing(false);
        (self.answer_from, self.own_from, self.worked, self.rested_at) = (at, at, true, None);
      } else {
        // The end of the work ahead of the prompt closes no run of the bot's, nor is its failure this send's.
        self.door.pushing(true);
        self.failed_from = now_ms();
      }
    }
  }

  // The program is read before herdr, so a program gone ends the send while herdr does not answer as
  // well; a record that closed the send meanwhile is read as it stands.
  async fn read_program(&mut self) -> ControlFlow<Turn, (ProgramRead, Look)> {
    let signals = self.door.signals();
    let peer = self.door.peer();
    let closed = self.queued.is_none() && self.record_closed();

    if matches!(peer, Peer::Gone(_)) {
      if closed {
        return ControlFlow::Break(Turn::Read);
      }

      *self.ending = End::Exited;

      return done(self.door.lost(self.pane, Lost::Program, "").await);
    }

    let now = self.door.look(self.pane, self.send.timings.gone, self.prompted_at).await;

    self.door.looked(&now).await;

    if now == Look::Gone {
      // Gone mid-send, as herdr has said look after look: somebody closing it.
      *self.ending = End::Cancelled;

      return done(Ending::Vanished {
        screen: "the pane went away while the send was running".to_owned(),
        unready: false,
      });
    }

    ControlFlow::Continue((
      ProgramRead {
        signals,
        peer,
        closed,
      },
      now,
    ))
  }

  fn record_closed(&mut self) -> bool {
    let (answer_from, command) = (self.answer_from, self.command);
    let records = self.door.lines();

    send_closed_since(records, answer_from)
      || ended_on_error(records, answer_from)
      || rests_on_error(records, answer_from)
      || (command && command_words(records, answer_from).is_some())
      || self.door.failure_since(self.failed_from).is_some()
  }

  // herdr said nothing either way: the record is read on and herdr asked again, however long the
  // silence lasts; by itself it ends nothing.
  async fn herdr_silent(
    &mut self,
    cause: &impl std::fmt::Display,
    read: &ProgramRead,
    now: &Look,
  ) -> ControlFlow<Turn> {
    if self.silent_since.is_none() {
      self
        .door
        .watch
        .note(&fill_marks(&DOOR_WORDS.notes.herdr_silent, &[("cause", &cause.to_string())]))
        .await;
      self.silent_since = Some(now_ms());
    }

    // A herdr that stays silent keeps no send that stands still for ever.
    if self.standstill.is_some() {
      read_progress(self.door, &mut self.tools, self.from);

      if let Some(why) = self.standing_still(None, now) {
        return self.end_stalled(why, read.closed).await;
      }
    }

    tokio::time::sleep(self.every).await;

    AGAIN
  }

  // The silence's end is written as its start was.
  async fn herdr_back(&mut self, now: &Look) {
    if let Some(since) = self.silent_since.take() {
      self
        .door
        .watch
        .note(&fill_marks(
          &DOOR_WORDS.notes.herdr_back,
          &[
            ("seconds", &((now_ms() - since) as f64 / 1000.0).round().to_string()),
            ("state", now.word()),
          ],
        ))
        .await;
    }
  }

  // No program to name while the pane shows none, and nothing it writes moved since the look before:
  // the other end is gone.
  async fn end_if_lost(&mut self, confirms: bool, read: &ProgramRead, now: &Look) -> ControlFlow<Turn> {
    if confirms && let Some(lost) = self.door.judge.look(&read.peer, read.closed, now, &read.signals) {
      *self.ending = End::Cancelled;

      return done(self.door.lost(self.pane, lost, now.word()).await);
    }

    ControlFlow::Continue(())
  }

  // Over where the program ended the send on its own error, whatever the pane shows: a full window leaves
  // the program standing at its own choice of what to do next, which nobody is coming to answer and one
  // of whose answers spends usage credits, so it is closed with the keys the provider cuts a send
  // with — on Claude Code its 「stop and wait」 — and the program stands at rest for the next send.
  // It is read before any question the pane holds is put to anybody, since this one is no question of
  // the send's, and before any word is pushed in: a failure the program reported is its own word that
  // the send is over, however herdr still reads the pane, and a word pushed after it would open a send of
  // the program's own that hides it.
  async fn end_on_error(&mut self, now: &Look) -> ControlFlow<Turn> {
    let answer_from = self.answer_from;

    if self.queued.is_none()
      && over_on_error(
        now.is("working"),
        ended_on_error(self.door.lines(), answer_from) || rests_on_error(self.door.lines(), answer_from),
        self.door.failure_since(self.failed_from).is_some(),
      )
    {
      self.close_error_menu(now).await;

      return READ;
    }

    ControlFlow::Continue(())
  }

  pub(super) async fn close_error_menu(&mut self, now: &Look) {
    if now.is("blocked") {
      self.door.watch.note(&DOOR_WORDS.notes.error_menu).await;
      self.door.interrupt(self.pane, &self.send.interrupt).await;
    }
  }

  // The plugin offer is no question of the send's: it is declined from the screen ahead of any question
  // put to a person, and the watching waits for its answer to clear it. One its answers did not clear
  // is left to the questions.
  async fn decline_offer(&mut self, now: &Look) -> ControlFlow<Turn> {
    if now.is("blocked") && self.offers.left() {
      let seen = self.door.screen(self.pane).await;

      if plugin_offer_keys(&seen).is_some() {
        self.door.answer_own(self.pane, &seen, &mut self.offers).await;
        tokio::time::sleep(self.every).await;

        return AGAIN;
      }
    }

    ControlFlow::Continue(())
  }

  async fn end_if_still(&mut self, read: &ProgramRead, now: &Look) -> ControlFlow<Turn> {
    if self.standstill.is_some() {
      // A program no process is named for is read off its record alone.
      if self.door.program.is_none() {
        read_progress(self.door, &mut self.tools, self.from);
      }

      if let Some(why) = self.standing_still(None, now) {
        return self.end_stalled(why, read.closed).await;
      }
    }

    ControlFlow::Continue(())
  }

  // A send whose turn closed keeps its answer, whatever herdr reads its pane as.
  async fn end_stalled<T>(&mut self, why: String, closed: bool) -> ControlFlow<Turn, T> {
    if closed || answer_closed(self.door.lines(), self.answer_from) {
      return ControlFlow::Break(Turn::Read);
    }

    done(stalled_over(self.door, self.pane, why, self.ending).await)
  }

  // A prompt still standing in the program's queue: the looks that follow wait for it to be taken.
  async fn wait_in_queue(&mut self, now: &Look, confirms: bool) -> ControlFlow<Turn> {
    let Some(typed) = self.queued else { return ControlFlow::Continue(()) };
    let records = self.door.lines();
    let waiting = sends_owed(records.get(typed..).unwrap_or_default(), Notices::Apart).queued > 0;
    let at_rest = now.at_rest() && !waiting;

    // A prompt gone from the queue of a resting program without being taken is never answered.
    if confirms && at_rest && self.rested_at == Some(records.len()) {
      self.own_from = records.len();
      self.answer_from = self.own_from;
      self.door.pushing(false);

      return READ;
    }

    if confirms || !at_rest {
      self.rested_at = at_rest.then_some(records.len());
    }

    if takes_word(now.is("working"), now.at_rest()) {
      self.take_word().await?;
      self.door.pushing(true);
    } else {
      self.answer_standing(now.is("blocked"));
    }

    between_looks(self.listening.as_ref(), self.every).await;

    AGAIN
  }

  // Words led by a slash the program took for a prompt answer as any prompt does, and are read as one.
  async fn watch_command(&mut self, now: &Look, confirms: bool) -> ControlFlow<Turn> {
    self.command = self.command && !answered_since(self.door.lines(), self.answer_from);

    if !self.command {
      return ControlFlow::Continue(());
    }

    let records = self.door.lines();

    if command_words(records, self.answer_from).is_some() {
      return READ;
    }

    if now.at_rest() && (self.worked || command_closing_since(records, self.answer_from)) {
      if confirms {
        if self.rested_at == Some(records.len()) {
          return READ;
        }

        self.rested_at = Some(records.len());
      }
    } else {
      self.rested_at = None;
    }

    tokio::time::sleep(self.every).await;

    AGAIN
  }

  // Words owed after a refusal the screen could not carry go in once the run is back at rest, and the
  // send goes on: what it does with them is still this send's work.
  async fn hand_owed_words(&mut self, now: &Look) -> ControlFlow<Turn> {
    let send = self.send;

    if now.at_rest()
      && let Some(owed) = self.door.questions.owed()
    {
      tried(self.door.check_launch().await)?;
      self.door.hand(true);

      let owed = if send.on_chat() {
        fill_marks(&DOOR_WORDS.chat.refused, &[("what", &owed)])
      } else {
        owed
      };
      let told = self
        .door
        .type_notice(self.pane, Put::Joined.lead(send.on_chat()), &send.wrapped(&owed))
        .await;

      self.door.questions.paid();

      if told.is_err() {
        self.door.hand(false);
      } else {
        self.answer_from = self.door.lines().len();
        self.failed_from = now_ms();
        self.worked = false;
        tokio::time::sleep(self.every).await;

        return AGAIN;
      }
    }

    ControlFlow::Continue(())
  }

  fn end_at_rest(&mut self, now: &Look) -> ControlFlow<Turn> {
    // Over when it has come back to rest having done something: seen at work, or with an answer in the
    // record written after this send began, which the idle before the prompt cannot have.
    if now.at_rest() && (self.worked || answered_since(self.door.lines(), self.answer_from)) {
      return READ;
    }

    // Back at rest never seen working and with no answer: over once the record closes a send after the
    // prompt.
    if now.at_rest() && !self.worked && send_closed_since(self.door.lines(), self.answer_from) {
      return READ;
    }

    ControlFlow::Continue(())
  }

  // Only while it is working: a word pushed at an agent that has not started is one the send's own
  // prompt has not reached yet. Where the program has come to rest its round's own wait takes the word.
  async fn put_in_word(&mut self, now: &Look) -> ControlFlow<Turn> {
    if now.is("working") {
      self.take_word().await?;
    } else if self.worked {
      // The send started and this look cannot put the word in: answer whoever said it now, not at the send's
      // end. Before the send started the offer stands, for the look that reads the program working.
      self.answer_standing(now.is("blocked"));
    }

    ControlFlow::Continue(())
  }
}
