//! A session folded where it stands, by the kind of session it is.

use super::*;

impl HerdrSessions {
  // The session a run in a place of its own kept, folded where its send left it at or past its role's
  // compaction threshold (docs/sessions.md, 「Session compaction」): one more send on the run's own road into the
  // same session, the fold word, before the run gives its slot back. A fold that answered leaves the session
  // kept and valid with its context unread; one that did not leaves it as it stood.
  #[allow(clippy::too_many_arguments)]
  pub(super) async fn fold_in_place(
    &self,
    run: &crate::lines::chat::ChatRun,
    role: &str,
    taken: &crate::road::Road,
    supervisor: Option<&str>,
    session: &str,
    share: Option<f64>,
    log: &mut RunLog,
  ) {
    let ground = self.ground();
    let held = match crate::apart_sessions::take_for_fold(&ground.db, role, session, share).await {
      Ok(Some(held)) => held,
      Ok(None) => return,
      Err(why) => {
        eprintln!("{session}: whether it is due a fold could not be read: {why:?}");
        return;
      }
    };
    let fold = crate::lines::chat::ChatRun {
      prompt: crate::worker_session::fold::FOLD_WORD.to_owned(),
      fold: true,
      resume: Some(held.clone()),
      // The fold goes into the session it kept, never onto the words of a named resume whose record went.
      resume_else: None,
      opens: None,
      ..run.clone()
    };
    // The fold reached the session only where it answered on that same session.
    let folded =
      crate::chat_stand_in::job_send_on(ground, log, &fold, role, taken, supervisor, now_ms(), None)
        .await
        .is_ok_and(|reply| reply.session_id == held);

    ground.events.publish(crate::worker_session::told::SessionFolded {
      session: held.clone(),
    });

    let given = if folded {
      crate::apart_sessions::folded(&ground.db, &held, now_ms()).await
    } else {
      eprintln!("compact {role} {held}: the fold did not answer, the session stands as it was");
      crate::apart_sessions::give_back(&ground.db, &held).await
    };

    if let Err(why) = given {
      eprintln!("{session}: the session it folded was not given back: {why:?}");
    }
  }

  // A session folded by its scope: the trait's fold, built on the heap there as a send is.
  pub(super) async fn folded(&self, session: &SessionId) -> Result<(), Fault> {
    let (agent, scope) = self.scope_held(session)?;
    let row = self.admitted(&agent, &scope).await?;
    let ground = self.ground();

    if self.in_send(session) {
      return Err(fault(FaultKind::Busy, format!("{session} is in a run")));
    }

    match &scope {
      Scope::OwnRoom(room) if self.keeps_one(&agent).await => {
        let chat_id = room_number(room)?;

        self
          .fold_resident(
            Lane::Own {
              agent: &agent,
              chat_id,
            },
            session,
          )
          .await
      }
      Scope::LiveTalk(_) => Err(fault(
        FaultKind::Refused,
        format!("{session} is a live talk's session, which is not folded"),
      )),
      Scope::Room(room) | Scope::OwnRoom(room) => {
        let chat_id = room_number(room)?;
        let Some(pinned) = pinned(ground, &agent, &program_place(&agent, &scope)).await? else {
          return Err(fault(FaultKind::Unknown, format!("no agent is named {agent}")));
        };
        let (provider, model) = choice_of(ground, &pinned)
          .await
          .map_err(|came| fault(FaultKind::Refused, came.words()))?;
        let held = sessions::session(&ground.db, &agent, chat_id).await.map_err(store_fault)?;
        let Some(harness) = held.and_then(|held| held.harness) else {
          return Err(fault(FaultKind::Unknown, format!("{session} holds no harness session to fold")));
        };
        let settings = Settings::of(&ground.db, &agent)
          .await
          .map_err(|refused| fault(FaultKind::Refused, refused.error))?;
        let system = system_of(ground, &pinned, &settings, provider, &model)
          .await
          .map_err(|why| fault(FaultKind::Refused, why))?;
        let due = Due {
          provider,
          model,
          system,
          generation: generation_of(&settings),
          session: harness.id,
          placement: harness.placement,
          ratio: 1.0,
          why: Why::Limit,
        };

        hand_over(ground, &self.places.kept.reset, &pinned.speaker, chat_id, due).await;
        self.forget_left(session);
        Ok(())
      }
      Scope::Agent => self.fold_resident(Lane::Main(&agent), session).await,
      Scope::Worker => {
        let (Some(row), Some(held)) = (row, self.latest_worker(&agent).await?) else {
          return Err(fault(FaultKind::Unknown, format!("{session} has not been opened")));
        };

        match fold(ground, &row, &held.model, &held.account, &held.session_id).await {
          Folded::Compacted => {
            self.forget_left(session);
            Ok(())
          }
          Folded::TooShort => Ok(()),
          Folded::Busy => Err(fault(FaultKind::Busy, format!("a job holds {agent}'s checkout"))),
          Folded::Failed => Err(fault(FaultKind::Refused, format!("{session} could not be folded"))),
        }
      }
      Scope::Apart(_) => Err(fault(
        FaultKind::Refused,
        format!("{session} is an apart session, whose sends each go out as a run of their own"),
      )),
      Scope::Conversation(_) => Err(fault(
        FaultKind::Refused,
        format!("{session} is a conversation, whose road compacts it inside its own runs"),
      )),
    }
  }

  // An agent's session across rooms folded in the program standing on it (docs/sessions.md, 「Session
  // compaction」): the fold word put in on the command that program stands on, so that nothing of the send
  // restarts it or moves the session, under the lock every send of that program holds. An inbox program takes
  // no command and folds itself.
  async fn fold_resident(&self, lane: Lane<'_>, session: &SessionId) -> Result<(), Fault> {
    let ground = self.ground();
    let agent = lane.agent();
    let place = lane.place();
    let supervisor = room_settings::supervisor_at(ground, agent, &place)
      .await
      .map_err(|why| store_fault(why.into()))?;
    let (provider, model) = supervisor
      .as_ref()
      .and_then(road_of)
      .unwrap_or_else(|| (CHAT_PROVIDER.to_owned(), None));

    if let Some(refused) = folds_itself(session, crate::chat_stand_in::inbox_declared(&provider)) {
      return Err(refused);
    }

    let Some(held) = lane.held(&ground.db).await.map_err(store_fault)? else {
      return Err(fault(FaultKind::Unknown, format!("{session} has not been opened")));
    };
    let Some(standing) = crate::lines::place::Place::of(&ground.roots.data, &place).program() else {
      return Err(fault(FaultKind::Refused, format!("{session} has no program standing to fold it")));
    };

    if crate::door::endpoint::session_named(&standing.command.args) != Some(held.as_str()) {
      return Err(fault(
        FaultKind::Refused,
        format!("{session}: its program stands on another session than {held}"),
      ));
    }

    let began = now_ms();
    let mut command = standing.command;

    // The token its place handed it is the place's own to keep: the program is known by the command without it.
    command.env.remove(crate::lines::token::TOKEN_VARIABLE);

    let composed = ComposedSend {
      system_path: PathBuf::new(),
      command,
      session: held.clone(),
      prompt: crate::worker_session::fold::FOLD_WORD.to_owned(),
      model: model.unwrap_or_default(),
      effort: None,
      placement: None,
      window: None,
      account: None,
      began,
      run_env: None,
      given: None,
    };
    let mut log = RunLog::new(Target {
      agent: agent.to_owned(),
      kind: AgentKind::Unnamed,
      run: format!("bmo-fold-{agent}-{began}"),
      chat_id: None,
      job_id: None,
    });
    let came = crate::on_heap(|| {
      run_send(
        ground,
        &place,
        crate::lines::chat::LINE,
        &provider,
        &composed,
        None,
        &mut log,
        false,
        None,
        None,
        None,
      )
    })
    .await;
    let told = |ground: &Ground| {
      ground.events.publish(crate::worker_session::told::SessionFolded {
        session: held.clone(),
      });
    };

    match came {
      Ok(_) => {
        println!("compact {agent} {held}: compacted");
        tell_prompt_again(ground, lane, &held).await;
        told(ground);
        self.forget_left(session);

        Ok(())
      }
      Err(no) => {
        // Only a fold whose end could not be read may have reached the session.
        if matches!(no, NoAnswer::Failed(_) | NoAnswer::Cut(_) | NoAnswer::Stalled(_)) {
          tell_prompt_again(ground, lane, &held).await;
          told(ground);
        }

        let (reason, _) = failure_of(no);

        eprintln!("compact {agent} {held}: failed — {reason}");

        Err(fault(FaultKind::Refused, format!("{session} could not be folded: {reason}")))
      }
    }
  }
}

// What a send told of a moved prompt is folded away with the session's detail.
async fn tell_prompt_again(ground: &Ground, lane: Lane<'_>, harness: &str) {
  if let Err(why) = crate::supervisor_run::prompt_change::compacted(&ground.db, lane, harness).await {
    eprintln!("{}: its moved prompt is not told again: {}", lane.session(), why.detail);
  }
}
