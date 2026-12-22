//! A session folded where it stands, by the kind of session it is.

use super::*;

impl HerdrSessions {
  // The session a run in a place of its own kept, folded where its send left it at or past its role's
  // compaction threshold (docs/sessions.md, 「Session compaction」): one more send on the run's own road into the
  // same session, the fold word, before the run gives its slot back. A fold that answered leaves the session
  // kept and valid with its context unread; one that did not leaves it as it stood.
  #[allow(clippy::too_many_arguments)]
  async fn fold_in_place(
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

  // One send of a role's session in the place of its own, on a provider other than Claude Code's own or, for a
  // run of an account with a node, on any provider
  // (docs/api.md, 「sessions」): the runner line it names with the instructions its caller handed in, or else
  // the worker line opening on the platform's harness and the role's prompt, with the repository's own where
  // its folder is a repository's checkout; on the session the role keeps at that folder on that provider and
  // model where it keeps sessions and one is valid, a new one otherwise; the role's bundles and the record its
  // caller named on its token.
  #[allow(clippy::too_many_arguments)]
  pub(super) async fn apart_in_place(
    &self,
    session: &SessionId,
    agent: &str,
    apart: &Apart,
    work: &WorkParts,
    prompt: &str,
    began: i64,
    job: Option<agent_session::JobMark>,
    placed: crate::person_nodes::RunPlaced,
    shown: OutputWatch<'_>,
  ) -> Result<Came, Fault> {
    let ground = self.ground();
    let trees = Trees::of(ground);
    let place = crate::apart_places::place_name(session);
    let role = apart.role.as_deref().unwrap_or_else(|| crate::agent_roles::job_role());
    let refused = |why: String| fault(FaultKind::Refused, why);
    let composed = crate::lines::role::compose(ground, &trees, apart, role, &work.mapping)
      .await
      .map_err(|why| refused(why.detail))?;
    let mut env = ground.env().clone();

    crate::apart_places::mark(ground, &place, session, placed.account.as_deref()).map_err(refused)?;

    // Placed on its account's node, the place is mirrored there from its first file on.
    if let Some(node) = &placed.node {
      crate::watches::links::mark_place_on(&ground.roots.place(&place), Some(node), &composed.cwd)
        .map_err(refused)?;

      if let Err(why) =
        crate::watches::links::write_node_spec(&ground.db, ground.peers.node.as_ref(), &ground.roots, node)
          .await
      {
        eprintln!("{place}: {node}'s link spec was not written again: {why}");
      }
    }
    env.extend(work.variables.iter().map(|(name, value)| (name.clone(), value.clone())));
    env.extend(crate::lines::token::record_variables(apart));
    env.insert(RUN_AGENT.to_owned(), agent.to_owned());

    if job.is_some() {
      env.insert(TASK_LOCKED.to_owned(), "1".to_owned());
    }

    // The key of the command the send goes out under: a session its caller names, opened under another, is put
    // back to the caller before anything goes in, its prefix having moved (docs/sessions.md, 「The handoff a job's
    // session leaves」).
    let prefix = crate::apart_sessions::key_of(
      composed.line,
      &composed.cwd,
      &composed.system_path,
      &composed.mcp_config,
      &composed.tools_allowed,
    );

    // The handoff guard holds while the send goes on the session its start named: a send naming a session of
    // its own or asking a fresh one goes nowhere near that one, so no prefix moved under it puts the send back.
    if matches!(work.resume, agent_session::Resume::Auto)
      && apart.resume.is_some()
      && apart.resume_prefix.as_ref().is_some_and(|held| *held != prefix)
    {
      return Ok(Came::Back);
    }

    self
      .prefixes
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .insert(session.clone(), prefix);

    // Where the send goes: its own word about its session, else the start's naming and the role's keeps.
    let opens = apart_opens(ground, session, role, apart, work, &composed).await;
    let chat_run = composed.run(crate::lines::role::Sent {
      place: place.clone(),
      model: apart.model.clone(),
      prompt: prompt.to_owned(),
      resume: opens.resume.clone(),
      // The words stand for the session its start named, never for one this run took from its role's keeps.
      resume_else: opens.instead,
      env,
      cards: crate::cards::Ask {
        own: apart.demand,
        within: apart.within,
        terms: crate::cards::terms(apart.card_rank, apart.card_pool.clone()),
      },
    });
    let mut log = RunLog::new(Target {
      agent: agent.to_owned(),
      kind: AgentKind::of_job_or(job.map(|job| job.job), AgentKind::Unnamed),
      run: work.name.clone(),
      chat_id: (work.chat != 0).then_some(work.chat),
      job_id: job.map(|job| job.job),
    });
    let taken = crate::road::Road {
      provider: apart.provider.clone(),
      model: apart.model.clone(),
      account: None,
    };
    let opened_at = now_ms();
    let supervisor = apart.asked_by.as_deref();
    let came = crate::chat_stand_in::job_send_on(
      ground,
      &mut log,
      &chat_run,
      role,
      &taken,
      supervisor,
      began,
      Some(shown),
    )
    .await;

    if let Some(key) = &opens.key {
      let kept = match &came {
        Ok(reply) if !reply.session_id.is_empty() => {
          let held = crate::apart_sessions::Answered {
            at: now_ms(),
            opened_at,
            context_tokens: reply.context_tokens,
            context_share: reply.context_ratio,
          };

          crate::apart_sessions::keep(&ground.db, key, &reply.session_id, held).await
        }
        Ok(_) => Ok(()),
        Err(_) => match &opens.resume {
          Some(held) => crate::apart_sessions::give_back(&ground.db, held).await,
          None => Ok(()),
        },
      };

      if let Err(why) = kept {
        eprintln!("{session}: the session it ran on was not kept: {why:?}");
      }

      if let Ok(reply) = &came
        && !reply.session_id.is_empty()
      {
        self
          .fold_in_place(
            &chat_run,
            role,
            &taken,
            supervisor,
            &reply.session_id,
            reply.context_ratio,
            &mut log,
          )
          .await;
      }
    }

    match came {
      Ok(reply) => Ok(Came::Ended(Box::new(apart_ended(&work.name, &taken, apart, &reply)))),
      Err(NoAnswer::Overtaken | NoAnswer::Stopped(_)) => Ok(Came::Stopped),
      Err(no) => {
        let (reason, engine) = failure_of(no);

        Ok(Came::Failed(reason, engine))
      }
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
      Scope::Room(room) | Scope::OwnRoom(room) => {
        let chat_id = room_number(room)?;
        let Some(pinned) = pinned(ground, &agent).await? else {
          return Err(fault(FaultKind::Unknown, format!("no agent is named {agent}")));
        };
        let (provider, model) =
          choice_of(ground, &pinned).await.map_err(|why| fault(FaultKind::Refused, why))?;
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
    let supervisor = crate::supervisors::named(&ground.db, agent)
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
        told(ground);
        self.forget_left(session);

        Ok(())
      }
      Err(no) => {
        // Only a fold whose end could not be read may have reached the session.
        if matches!(no, NoAnswer::Failed(_) | NoAnswer::Cut(_)) {
          told(ground);
        }

        let (reason, _) = failure_of(no);

        eprintln!("compact {agent} {held}: failed — {reason}");

        Err(fault(FaultKind::Refused, format!("{session} could not be folded: {reason}")))
      }
    }
  }
}
