//! The wait for a send's closing line once its program has come to rest.

use super::*;

impl<W: Watch> Working<'_, '_, W> {
  // At rest is not over: the program's screen can come to rest before the answer of a send of a second or
  // two has reached its record, and the record's closing line comes after the last of the answer's words.
  // So a send seen at work, or one that answered, is over once that line is written, waited for until it
  // is; one a person interrupted writes the interrupted marker instead, one a failed request ended is over on
  // its program's failure hook, which no such line follows, and a send stopped meanwhile, one
  // whose pane herdr says is gone, or one whose program is gone, is read as it stands. No program to name,
  // a pane showing none and nothing it writes moving between two looks is the other end gone. Where
  // nothing of an answer was written, a program gone or a silent peer is the send's ending.
  pub(super) async fn await_record_end(&mut self) -> ControlFlow<Turn> {
    let lost_after_rest =
      if !self.command && (self.worked || answered_since(self.door.lines(), self.answer_from)) {
        self.wait_for_end_line().await?
      } else {
        None
      };

    if let Some((lost, herdr)) = lost_after_rest {
      self.end_if_nothing_written(lost, &herdr).await?;
    }

    // The lines written since the last look read the record are progress too: a stall told is withdrawn on them.
    read_progress(self.door, &mut self.tools, self.from);

    while let Some(change) = self.tools.as_mut().and_then(tool_clock::Watch::take_stall) {
      self.door.watch.stalled(&change).await;
    }

    ControlFlow::Continue(())
  }

  // How the program was lost while its closing line was waited for, none where the wait ended otherwise.
  async fn wait_for_end_line(&mut self) -> ControlFlow<Turn, Option<(Lost, String)>> {
    loop {
      if end_written(
        send_closed_since(self.door.lines(), self.answer_from),
        self.door.round_state(self.answer_from) == RoundState::Interrupted,
        self.door.failure_since(self.failed_from).is_some(),
      ) || self.door.cancelled().await
      {
        break;
      }

      let signals = self.door.signals();
      let peer = self.door.peer();

      if matches!(peer, Peer::Gone(_)) {
        return ControlFlow::Continue(Some((Lost::Program, String::new())));
      }

      let now = self.door.look(self.pane, GoneConfirm::default(), self.prompted_at).await;

      self.door.looked(&now).await;

      if now == Look::Gone {
        break;
      }

      // A program at rest on its own error writes no closing line after it.
      if !now.is("working") && rests_on_error(self.door.lines(), self.answer_from) {
        break;
      }

      if self.confirming.due(std::time::Instant::now())
        && let Some(lost) = self.door.judge.look(&peer, false, &now, &signals)
      {
        return ControlFlow::Continue(Some((lost, now.word().to_owned())));
      }

      if self.standstill.is_some() {
        read_progress(self.door, &mut self.tools, self.from);

        if let Some(why) = self.standing_still(None, &now) {
          // An answer already written is never thrown away with its missing closing line.
          if answer_in_hand(self.door.lines(), self.answer_from) {
            break;
          }

          return done(stalled_over(self.door, self.pane, why, self.ending).await);
        }
      }

      // A program a word cut into can read at rest for a look before it works on.
      if now.is("working") {
        self.take_word().await?;
      }

      between_looks(self.listening.as_ref(), self.every).await;
    }

    ControlFlow::Continue(None)
  }

  async fn end_if_nothing_written(&mut self, lost: Lost, herdr: &str) -> ControlFlow<Turn> {
    let answer_from = self.answer_from;

    if !answered_since(self.door.lines(), answer_from)
      && !send_closed_since(self.door.lines(), answer_from)
      && !ended_on_error(self.door.lines(), answer_from)
      && !rests_on_error(self.door.lines(), answer_from)
      && self.door.failure_since(self.failed_from).is_none()
    {
      *self.ending = if lost == Lost::Program { End::Exited } else { End::Cancelled };

      return done(self.door.lost(self.pane, lost, herdr).await);
    }

    ControlFlow::Continue(())
  }
}
