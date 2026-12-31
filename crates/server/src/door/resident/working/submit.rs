//! The prompt put into the program once it is ready, and waited on until the program has taken it.

use super::*;

impl<W: Watch> Working<'_, '_, W> {
  pub(super) async fn submit(&mut self) -> ControlFlow<Turn, Submit> {
    loop {
      match self.try_submit().await {
        ControlFlow::Continue(()) => break,
        ControlFlow::Break(Turn::Again) => {}
        ControlFlow::Break(over) => return ControlFlow::Break(over),
      }
    }

    self.await_taken().await
  }

  // One attempt to put the prompt in: done with once the words are handed over.
  async fn try_submit(&mut self) -> ControlFlow<Turn> {
    let (ready, screen) = match tried(self.door.settled(self.pane).await)? {
      Rest::Ready(ready, screen) => (ready, screen),
      Rest::Overdue(why) => return done(self.cut_overdue(why).await),
    };

    if ready == Look::Gone {
      return done(self.gone_unready(screen).await);
    }

    self.behind = ready.is("working");

    if !self.behind && !ready.at_rest() {
      return self.not_ready(ready, screen).await;
    }

    self.mark_run().await?;

    // Nothing is typed where the program's input addresses one of its background agents.
    if !self.door.input_on_main(self.pane).await {
      *self.ending = End::Cancelled;

      let shown = self.door.screen(self.pane).await;
      let screen = self.door.kept_screen(&DOOR_WORDS.agent_view.stuck, shown).await;

      return done(Ending::Blocked { screen });
    }

    match self.type_prompt().await {
      Ok(_) => ControlFlow::Continue(()),
      Err(fault) => self.not_taken(fault).await,
    }
  }

  async fn cut_overdue(&mut self, why: String) -> Ending {
    *self.ending = End::Cancelled;

    self.door.take_cut(self.pane, why).await
  }

  async fn gone_unready(&mut self, screen: String) -> Ending {
    *self.ending = End::Cancelled;

    super::gone_unready(self.door, screen).await
  }

  // The program ended and stood again for the reason said; done with where nothing was stood.
  async fn stand_again(&mut self, why: &str, screen: &str) -> ControlFlow<Turn> {
    match self.door.stand_again(self.pane, why).await {
      Restood::Stood => AGAIN,
      Restood::Left => ControlFlow::Continue(()),
      Restood::Overdue(why) => done(self.cut_overdue(why).await),
      Restood::Gone => done(self.gone_unready(screen.to_owned()).await),
    }
  }

  // A program neither at rest nor working: stood again once, else the send ends on what it stands on.
  async fn not_ready(&mut self, ready: Look, screen: String) -> ControlFlow<Turn> {
    let send = self.send;

    // A question nobody is coming to answer, or no state at all: a wedge, given its one reset. The
    // folder-trust question in a run that trusts its folder is nobody's to answer: the trust is
    // written again and the program stood up again, and where even that leaves it standing the send
    // names it. A plugin offer or a question about the key the run is handed its answers did not clear, or how its session is resumed, is
    // nobody's either: a wedge like any other.
    let untrusted = send.trusts_folder && ready.is("blocked") && folder_trust_keys(&screen).is_some();
    let offered = ready.is("blocked")
      && (plugin_offer_keys(&screen).is_some()
        || resume_keys(&screen).is_some()
        || (handed_key(&send.env).is_some() && api_key_keys(&screen).is_some()));
    // A question is left standing for whoever is to answer it, and only a send that can put one to
    // somebody has such a question; for any other send a blocked program is a wedge like any other.
    let asks_somebody = ready.is("blocked") && self.door.watch.puts_questions() && !untrusted && !offered;
    let shown = if screen.is_empty() { self.door.screen(self.pane).await } else { screen };
    let screen = self.door.kept_screen(&DOOR_WORDS.screens.not_ready, shown).await;

    if !self.reset && !asks_somebody {
      self.reset = true;

      if untrusted {
        self.door.trust_here().await;
      }

      let why = if untrusted { &DOOR_WORDS.notes.untrusted } else { &DOOR_WORDS.notes.not_ready };

      self.stand_again(why, &screen).await?;
    }

    *self.ending = End::Cancelled;

    done(if untrusted {
      Ending::Untrusted {
        screen,
        folder: send.cwd.clone(),
        config: self.door.trust_config.display().to_string(),
      }
    } else {
      Ending::Blocked { screen }
    })
  }

  // The run this send is goes into the place before the prompt, and the prompt's first line names it
  // where the screen shows it. A command of the program's own is the whole of what it is told, since
  // the program reads it as a command only when nothing stands before it.
  async fn mark_run(&mut self) -> ControlFlow<Turn> {
    let send = self.send;

    if self.door.cancelled().await {
      return fail("execution cancelled".to_owned());
    }

    tried(self.door.check_launch().await)?;
    *self.attempted = true;
    // The run this send is goes into the place before the prompt, and the prompt's first line names it
    // where the screen shows it. A command of the program's own is the whole of what it is told, since
    // the program reads it as a command only when nothing stands before it.
    self.prompted_at = now_ms();

    if let Some((place, _)) = &self.door.standing
      && let Err(why) =
        begin_run(&place.path, &send.name, &send.title, self.prompted_at, run_variables(&send.env))
    {
      eprintln!("{}: the place's run: {why}", send.name);
    }

    self.door.keep_standing_run(self.prompted_at);

    self.from = self.from.max(self.door.lines().len());
    self.door.sent_from = Some(self.from);

    if let Some(resident) = self.door.row.body.get_mut("resident") {
      resident["from"] = json!(self.from);
    }

    // The program the words go into is the one standing now, a reset before them included.
    self.door.name_standing();
    self.door.liveness.phase(Phase::Prompting);
    self.door.liveness.write(&self.door.ground.db).await;

    ControlFlow::Continue(())
  }

  // The words gathered and typed into the program.
  async fn type_prompt(&mut self) -> Result<(), Fault> {
    let send = self.send;

    self.door.gather(self.listening.as_ref(), &mut self.typed);

    let sent = if send.prompt.starts_with('/') {
      prompt(self.door.herdr, self.pane, &self.typed).await
    } else if self.door.standing.is_some() {
      // A resident program's send is typed behind the line naming the run. A chat round's lead is nothing and
      // so is its head: the lines it pastes are all it is handed.
      let lead = typed_lead(send, self.prompted_at);

      if self.behind {
        self.door.type_behind(self.pane, self.from, &lead, &self.typed).await
      } else {
        self.door.put_words(self.pane, self.from, self.from, &lead, &self.typed).await
      }
    } else {
      // A pane of the send's own runs nothing else, so its first line needs no name of the run.
      prompt_with_lead(self.door.herdr, self.pane, &send.lead, &self.typed).await
    };

    sent.map(drop)
  }

  // A prompt herdr refused: looked at again, stood again once, or ended as never sent.
  async fn not_taken(&mut self, fault: Fault) -> ControlFlow<Turn> {
    // A question come up since the look is the next look's to settle: the program's work is not reset over it.
    if self.behind && is_blocked(&fault) {
      tokio::time::sleep(self.every).await;

      return AGAIN;
    }

    let shown = self.door.screen(self.pane).await;
    let screen = self
      .door
      .kept_screen(
        &fill_marks(
          &DOOR_WORDS.screens.not_taken,
          &[("code", &fault.code.to_string()), ("message", &fault.message)],
        ),
        shown,
      )
      .await;

    // A refusal that is a question somebody is to be asked is left standing like the one above.
    if is_blocked(&fault) && self.door.watch.puts_questions() {
      *self.ending = End::Cancelled;

      return done(Ending::Blocked { screen });
    }

    // Words too long for herdr are refused the same way however often the program is stood up again.
    if !self.reset && fault.code != TOO_LARGE {
      self.reset = true;
      self.stand_again(&DOOR_WORDS.notes.not_taken, &screen).await?;
    }

    // Refused for good, the words never became a send. The lead typed before the refusal is still in
    // the box, so the program is started again with it empty.
    self.door.interrupt(self.pane, &Interrupt::EndProgram).await;
    *self.ending = End::Cancelled;

    done(Ending::Unsubmitted {
      screen,
      why: fault.to_string(),
    })
  }

  // Accepted is not submitted: pasted words can stand in the input box unsent, and a program at rest
  // with words in its box reads exactly like one that has finished.
  // `enter` is pressed again at each submit pace until the words are seen taken; an unsent box ends
  // nothing.
  async fn await_taken(&mut self) -> ControlFlow<Turn, Submit> {
    let mut taken = self.door.taken(self.pane, self.from, self.behind).await;

    while matches!(taken, Submit::Unsent) {
      if self.door.cancelled().await {
        return fail("execution cancelled".to_owned());
      }

      // A program gone takes no `enter`: the words went into nothing that can answer them.
      if matches!(self.door.peer(), Peer::Gone(_)) && !send_closed_since(self.door.lines(), self.from) {
        *self.ending = End::Exited;

        return done(self.door.lost(self.pane, Lost::Program, "unsubmitted").await);
      }

      if let Some(why) = self.door.take_overdue().await {
        *self.ending = End::Cancelled;

        return done(self.door.take_cut(self.pane, why).await);
      }

      if self.door.unread_refusal(self.pane).await.is_none() {
        self.door.watch.note(&DOOR_WORDS.notes.enter_pressed).await;
        let _ = send_keys(self.door.herdr, self.pane, &["enter"]).await;
      }

      taken = self.door.taken(self.pane, self.from, self.behind).await;
    }

    ControlFlow::Continue(taken)
  }
}
