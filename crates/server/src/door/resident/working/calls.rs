//! The send's tool calls read off its record at each look, and what the call clock says of them done.

use super::*;

impl<W: Watch> Working<'_, '_, W> {
  // A job's or a role session's tool calls, read off the record as it goes: each start with its pid and
  // summary, a still-running line past its threshold, each end with its duration and outcome, and a call
  // that has stopped burning processor time cut so it cannot hold the send for ever.
  pub(super) async fn watch_calls(&mut self) -> ControlFlow<Turn> {
    let Some(program) = self.door.program.as_ref().map(|program| program.pid) else {
      return ControlFlow::Continue(());
    };
    let Some(mut watching) = self.tools.take() else { return ControlFlow::Continue(()) };
    let hooked = self.door.hook_place().is_some();
    let boundaries = self.look_at_calls(&mut watching, program).await;

    if boundaries > self.compact_said {
      self.compact_said = boundaries;
      self.tell_compaction(hooked).await;
    }

    self.cut_processless_calls(&mut watching).await;
    self.ask_silent_calls(&mut watching).await;
    self.keep_runs(&mut watching).await;

    let repeated = self.tell_repeated(&mut watching).await;

    self.tools = Some(watching);
    repeated
  }

  // The calls looked at and the clock's lines told; how many compaction boundaries the record holds.
  async fn look_at_calls(&mut self, watching: &mut tool_clock::Watch, program: i32) -> usize {
    let send = self.send;

    watching.subagent_records(self.door.tail.path(), now_ms());

    let records = self.door.tail.look();
    let mut question = CallerQuestion(&mut *self.door.watch);
    let said = watching.look(&send.name, records, self.from, program, now_ms(), &mut question).await;

    // A send waiting on shell commands alone asks nothing of the model (docs/role-agents.md, 「When an agent is
    // busy」).
    crate::run_waits::read_calls(&send.name, records, self.from);

    for note in &said {
      let sentence = note.sentence();

      println!("{sentence}");
      self.door.watch.clock(&sentence, note).await;
    }

    compact_boundaries(records)
  }

  // A compaction mid-send leaves what the send may cite next outside the context it kept: the words
  // to read such results again rather than remember them are the start hook's to hand the program, and
  // go in beside the boundary, once a boundary, only where the send has no hook place
  // (docs/agent-control.md, 「Words put into a working send are kept in the record」).
  async fn tell_compaction(&mut self, hooked: bool) {
    let send = self.send;

    if hooked {
      let said =
        format!("{}: its session was compacted, its start hook hands the program the words", send.name);

      self.door.say(&said).await;
    } else if takes_words_mid_send(&send.provider) {
      let words = send.spoken(&DOOR_WORDS.notes.compacted, &DOOR_WORDS.chat.compacted);
      let done = format!("{}: its session was compacted, its words put into the send", send.name);

      self.door.tell(self.pane, &words, done, "the compaction words did not go in").await;
    } else {
      let said = format!("{}: its session was compacted; its send takes no words mid-send", send.name);

      self.door.say(&said).await;
    }
  }

  // A call with no process of its own is cut by words put into the working send: the program ends the
  // waiting call on them and hands the model a failed result, and the send goes on. The words stand in
  // the record as they went in.
  async fn cut_processless_calls(&mut self, watching: &mut tool_clock::Watch) {
    let send = self.send;

    while let Some(cut) = watching.take_in_process_cut() {
      if takes_words_mid_send(&send.provider) {
        let done = format!(
          "{}: the call {} was cut, its words put into the send: {}",
          send.name, cut.tool, cut.words
        );
        let failed = format!("the call {}'s cut words did not go in", cut.tool);

        self.door.tell(self.pane, &send.wrapped(&cut.words), done, &failed).await;
      } else {
        let said = format!(
          "{}: the call {} was cut, its words kept from a send that takes none",
          send.name, cut.tool
        );

        self.door.say(&said).await;
        self.door.interrupt(self.pane, &send.interrupt).await;
      }

      if self.in_process_cut.is_none() {
        self.in_process_cut = Some(cut);
      }
    }

    if !watching.in_process_cut_still() {
      self.in_process_cut = None;
    }
  }

  // A call gone silent and idle is asked about, never cut by the clock: the caller's policy opens the
  // ask and reads its verdict, and only a cut on it stops the call, with words put into the send.
  async fn ask_silent_calls(&mut self, watching: &mut tool_clock::Watch) {
    let send = self.send;

    while let Some(silent) = watching.take_silent() {
      let verdict = self.door.watch.silent_call(&silent).await;
      let answered = watching.answer(&send.name, &silent.id, verdict, now_ms()).await;

      for note in &answered.lines {
        let sentence = note.sentence();

        println!("{sentence}");
        self.door.watch.clock(&sentence, note).await;
      }

      if let Some(words) = answered.words
        && takes_words_mid_send(&send.provider)
      {
        let done = format!(
          "{}: the call {} was cut on its ask, its words put into the send: {words}",
          send.name, silent.tool
        );
        let failed = format!("the cut words of the call {} did not go in", silent.tool);

        self.door.tell(self.pane, &send.wrapped(&words), done, &failed).await;
      }
    }
  }

  // What the calls came to handed back to the caller's job.
  async fn keep_runs(&mut self, watching: &mut tool_clock::Watch) {
    let send = self.send;

    for ended in watching.take_closed_asks() {
      self.door.watch.call_ended(Some(&ended)).await;
    }

    while let Some(change) = watching.take_stall() {
      self.door.watch.stalled(&change).await;
    }

    // A check that came to its end is kept with the state of the job's checkouts; one that failed again over
    // checkouts nobody changed marks the job, and its send is told the same facts.
    while let Some(done) = watching.take_finished() {
      if let Some(looping) = self.door.watch.run_finished(&done).await {
        if takes_words_mid_send(&send.provider) {
          let done = format!("{}: {}, its words put into the send", send.name, looping.note);

          self
            .door
            .tell(self.pane, &looping.words, done, "the words on its looping check did not go in")
            .await;
        } else {
          self.door.say(&format!("{}: {}", send.name, looping.note)).await;
        }
      }
    }

    // The alike-call run goes back to its job whenever a pair moved it, so the count stands across the
    // job's sends and across a restart taken up.
    if let Some(run) = watching.take_call_run() {
      self.door.watch.leave_calls(&run).await;
    }
  }

  // A run of alike tool calls is told in the send itself, where its provider takes words mid-send, and a
  // loop the words did not break ends the job's send and stops the job (docs/agent-control.md, 「A call
  // made again and again is told in the send」).
  async fn tell_repeated(&mut self, watching: &mut tool_clock::Watch) -> ControlFlow<Turn> {
    let send = self.send;

    while let Some(count) = watching.take_repeated() {
      if count >= TOOL_CLOCK.stall.repeat_stop {
        let why = self.door.watch.looped(count).await;
        let said = match &why {
          Some(reason) => format!("{}: {reason}", send.name),
          None => {
            format!("{}: {count} alike tool calls in a row, so the send is stopped", send.name)
          }
        };

        return done(stopped_over(self.door, self.pane, &said, why.is_some(), self.ending).await);
      }

      if takes_words_mid_send(&send.provider) {
        let words = fill_marks(&TOOL_CLOCK.stall.repeat_words, &[("count", &count.to_string())]);
        let done = format!("{}: {count} alike tool calls in a row told in its send: {words}", send.name);

        self
          .door
          .tell(self.pane, &send.wrapped(&words), done, "the alike-call words did not go in")
          .await;
      }
    }

    ControlFlow::Continue(())
  }
}
