//! The session contract as herdr answers it.

use super::*;

// A session whose state is asked, with the place its program stands in.
struct Standing<'a> {
  session: &'a SessionId,
  agent: &'a str,
  key: &'a str,
  place: String,
}

impl HerdrSessions {
  async fn live_state(&self, at: Standing<'_>, room: &str) -> Result<State, Fault> {
    let Standing {
      session,
      agent,
      key,
      place,
    } = at;
    let ground = self.ground();
    let lane = Lane::Live {
      agent,
      chat_id: room_number(room)?,
    };
    let (provider, model) = match lane.last_answered(&ground.db).await {
      Some(answered) => answered,
      None => match pinned(ground, agent, key).await? {
        Some(pinned) => {
          pinned.supervisor.road().map(|road| (road.provider, road.model)).unwrap_or_default()
        }
        None => Default::default(),
      },
    };
    let context = self.resident_context(key, &provider).or_else(|| self.left_of(session));

    Ok(State::standing(session.clone(), provider, model, place, 1, context))
  }

  async fn room_state(&self, at: Standing<'_>, room: &str) -> Result<State, Fault> {
    let Standing {
      session,
      agent,
      key,
      place,
    } = at;
    let ground = self.ground();
    let held = sessions::session(&ground.db, agent, room_number(room)?).await.map_err(store_fault)?;
    let road = held.as_ref().and_then(|held| held.harness.as_ref()).map(|harness| &harness.road);
    let (provider, model) = match road.and_then(|road| road.split_once("::")) {
      Some((provider, model)) => (provider.to_owned(), model.to_owned()),
      None => match pinned(ground, agent, key).await? {
        Some(pinned) => {
          pinned.supervisor.road().map(|road| (road.provider, road.model)).unwrap_or_default()
        }
        None => Default::default(),
      },
    };

    let context = self.resident_context(agent, &provider).or_else(|| self.left_of(session));

    Ok(State::standing(
      session.clone(),
      provider,
      model,
      place,
      u64::try_from(held.as_ref().map_or(0, |held| held.generation)).unwrap_or_default(),
      context,
    ))
  }

  async fn agent_state(&self, at: Standing<'_>) -> Result<State, Fault> {
    let Standing {
      session,
      agent,
      place,
      ..
    } = at;
    let ground = self.ground();
    // A supervisor whose sends go through its resident's inbox holds no session id of its own: its session
    // stands from its start on its one road, at its resident's context.
    let held = crate::supervisors::named(&ground.db, agent)
      .await
      .map_err(|why| store_fault(why.into()))?;
    let road = held.as_ref().and_then(road_of);

    if let Some((provider, model)) =
      road.clone().filter(|(provider, _)| crate::chat_stand_in::inbox_declared(provider))
    {
      let model = model.unwrap_or_default();
      let context = self.resident_context(agent, &provider).or_else(|| self.left_of(session));

      return Ok(State::standing(session.clone(), provider, model, place, 1, context));
    }

    if agent_session(&ground.db, agent).await.map_err(store_fault)?.is_none() {
      return Err(fault(FaultKind::Unknown, format!("{session} has not been opened")));
    }

    // Its session names its one road, never what another model once answered on.
    let (provider, model) = road
      .map(|(provider, model)| (provider, model.unwrap_or_default()))
      .unwrap_or_else(|| (CHAT_PROVIDER.to_owned(), String::new()));

    Ok(State::standing(session.clone(), provider, model, place, 1, self.left_of(session)))
  }

  async fn worker_state(&self, at: Standing<'_>, model: Option<&str>) -> Result<State, Fault> {
    let Standing {
      session,
      agent,
      place,
      ..
    } = at;
    let ground = self.ground();
    let Some(held) = self.latest_worker(agent).await? else {
      return Err(fault(FaultKind::Unknown, format!("{session} has not been opened")));
    };
    let generation = records::generation(&ground.db, agent, &held.model).await.map_err(store_fault)?;
    // The road the worker stands on: the provider it is pinned to, else the one its held session last
    // answered on, else Claude Code's own.
    let provider = match crate::queue::routes::worker_pin(&ground.db, agent).await {
      Ok(Some((provider, _))) => provider,
      Ok(None) => crate::worker_session::held::held(ground, &crate::worker_session::held::scope_of(agent))
        .await
        .ok()
        .flatten()
        .map(|held| held.mode)
        .filter(|mode| !mode.is_empty())
        .unwrap_or_else(|| worker_session::PROVIDER.to_owned()),
      Err(why) => return Err(fault(FaultKind::Refused, why.0)),
    };
    let mut state = State::standing(
      session.clone(),
      provider,
      held.answered_model.clone().unwrap_or_else(|| held.model.clone()),
      place,
      generation,
      carried_of(held.context_tokens, held.context_ratio),
    );

    self.going_shown(session, &mut state);
    state.continues = match model {
      Some(model) => continues(ground, agent, model).await.map_err(store_fault)?,
      None => None,
    };

    Ok(state)
  }
}

impl HerdrSessions {
  /// A session started as the contract starts it, with whether a live talk's went on in the session it kept; none
  /// for a session of any other scope. `settings_room` is the room whose settings a live talk reads in place of
  /// its own.
  pub async fn start_told(
    &self,
    request: Start,
    settings_room: Option<i64>,
  ) -> Result<(Session, Option<bool>), Fault> {
    // A send runs under a name. A role's run may name a node checkout `base@node`, whose thrown-away session
    // `base@node@run:<n>` reads its scope after the id's last `@`, so an `@` stands in that name.
    if matches!(&request.scope, Scope::Apart(_) | Scope::Conversation(_)) && request.agent.trim().is_empty()
    {
      return Err(fault(FaultKind::Refused, format!("{} is no name a send runs under", request.agent)));
    }
    // A conversation's owner is a conversational agent — a supervisor, never a checkout — so its name holds no
    // `@`; only a thrown-away session's checkout name may.
    if matches!(&request.scope, Scope::Conversation(_)) && request.agent.contains('@') {
      return Err(fault(
        FaultKind::Refused,
        format!("{} is no conversational agent's name", request.agent),
      ));
    }

    self.admitted(&request.agent, &request.scope).await?;

    let resumed = match &request.scope {
      Scope::LiveTalk(room) => {
        let chat_id = room_number(room)?;

        Some(crate::on_heap(|| self.live_start(&request.agent, chat_id, settings_room)).await?)
      }
      _ => None,
    };

    let (id, scope) = match &request.scope {
      Scope::Apart(apart) => {
        let mut apart = apart.clone();

        // A session naming no folder goes out in its line's own, the worker line's where it names no runner
        // line: a folder by its absolute path, which is how the program keeps its trust and its records.
        if apart.cwd.trim().is_empty() {
          let line = apart.line.as_deref().unwrap_or(crate::lines::worker::LINE);
          let folder = Trees::of(self.ground()).agents.join(line);

          std::fs::create_dir_all(&folder)
            .map_err(|why| fault(FaultKind::Refused, format!("{}: {why}", folder.display())))?;
          apart.cwd = folder.to_string_lossy().into_owned();
        }

        // A number whose place still stands, kept for a send the process before left in flight, is passed
        // over, so no new session goes into it.
        let data = &self.ground().roots.data;
        let id = loop {
          let id = apart_id(&request.agent, self.numbered.fetch_add(1, Ordering::Relaxed));

          if !crate::apart_places::is_apart_place(data, &crate::apart_places::place_name(&id)) {
            break id;
          }
        };

        self.apart().insert(id.clone(), (request.agent.clone(), apart.clone()));
        (id, Scope::Apart(apart))
      }
      Scope::Conversation(conversation) => {
        let mut conversation = conversation.clone();

        if conversation.cwd.trim().is_empty() {
          conversation.cwd = self.ground().source.to_string_lossy().into_owned();
        }

        let id = conversation_id(&request.agent, self.numbered.fetch_add(1, Ordering::Relaxed));

        self.conversations().insert(
          id.clone(),
          (
            request.agent.clone(),
            HeldConversation {
              conversation: conversation.clone(),
              harness: None,
              unanswered: None,
            },
          ),
        );
        (id, Scope::Conversation(conversation))
      }
      scope => (
        id_of(&request.agent, scope).ok_or_else(|| {
          fault(FaultKind::Refused, format!("{}: its scope names no session", request.agent))
        })?,
        scope.clone(),
      ),
    };

    let session = Session {
      id,
      agent: request.agent,
      scope,
    };

    Ok((session, resumed))
  }
}

impl Sessions for HerdrSessions {
  async fn start(&self, request: Start) -> Result<Session, Fault> {
    Ok(self.start_told(request, None).await?.0)
  }

  async fn switch(
    &self,
    session: &SessionId,
    provider: Option<&str>,
    model: Option<&str>,
  ) -> Result<Session, Fault> {
    let (agent, scope) = self.scope_held(session)?;

    if self.in_send(session) {
      return Err(fault(FaultKind::Busy, format!("{session} is in a run")));
    }

    match scope {
      Scope::Conversation(conversation) => {
        let provider = provider.map(str::trim).filter(|provider| !provider.is_empty());
        let model = model.map(str::trim).filter(|model| !model.is_empty());
        let next = Conversation {
          provider: provider.unwrap_or(&conversation.provider).to_owned(),
          model: model.unwrap_or(&conversation.model).to_owned(),
          cwd: conversation.cwd.clone(),
        };

        self.provider_ready(&next.provider).await?;

        let moved = next.provider != conversation.provider || next.model != conversation.model;

        if let Some((_, held)) = self.conversations().get_mut(session) {
          held.conversation = next.clone();

          if moved {
            held.harness = None;
          }
        }

        Ok(Session {
          id: session.clone(),
          agent,
          scope: Scope::Conversation(next),
        })
      }
      Scope::Apart(apart) => {
        let provider = provider.map(str::trim).filter(|provider| !provider.is_empty());
        let model = model.map(str::trim).filter(|model| !model.is_empty());
        let next = Apart {
          provider: provider.unwrap_or(&apart.provider).to_owned(),
          model: model.unwrap_or(&apart.model).to_owned(),
          ..apart.clone()
        };

        self.provider_ready(&next.provider).await?;

        if let Some((_, held)) = self.apart().get_mut(session) {
          *held = next.clone();
        }

        Ok(Session {
          id: session.clone(),
          agent,
          scope: Scope::Apart(next),
        })
      }
      Scope::Worker => Err(fault(
        FaultKind::Refused,
        format!("{session} is handed over on its change route, not switched"),
      )),
      Scope::Agent | Scope::Room(_) | Scope::OwnRoom(_) | Scope::LiveTalk(_) => Err(fault(
        FaultKind::Refused,
        format!("{session} goes out on the provider and model its agent's row names"),
      )),
    }
  }

  async fn push(
    &self,
    session: &SessionId,
    words: &str,
    files: &[String],
    answers: &[i64],
    now: bool,
  ) -> Result<Aside, Fault> {
    let run = self.run_hearing(session).await?;
    let (agent, scope) = self.scope_held(session)?;

    self.admitted(&agent, &scope).await?;

    // A job's run that hears no words takes none.
    if self.deaf().contains(session) {
      return Ok(Aside::Refused);
    }
    let words = self.files_laid(&agent, &scope, words, files).await;
    let Some(mut offer) = aside::offer(&run, &words, answers.to_vec(), now) else {
      return Ok(Aside::Refused);
    };
    let said = |outcome: AsideOutcome| match outcome {
      AsideOutcome::Delivered => Aside::Delivered,
      AsideOutcome::Waiting => Aside::Waiting,
      AsideOutcome::Refused => Aside::Refused,
    };
    // The offer stands until a look takes it or the run ends, which answers every offer it did not take.
    Ok((&mut offer.answer).await.map_or(Aside::Refused, said))
  }

  async fn unread(&self, session: &SessionId) -> Result<Unread, Fault> {
    let run = self.run_hearing(session).await?;
    let (agent, scope) = self.scope_held(session)?;

    self.admitted(&agent, &scope).await?;

    let messages = aside::unread(&run);

    Ok(Unread { run, messages })
  }

  async fn place_file(
    &self,
    session: &SessionId,
    path: &str,
    usage: FileUse,
  ) -> Result<Result<String, String>, Fault> {
    Ok(match self.node_of_session(session).await? {
      Ok(Some(node)) => crate::word_files::placed_on(&self.ground().roots.data, &node, path, usage).await,
      Ok(None) => Ok(path.to_owned()),
      Err(why) => Err(why),
    })
  }

  async fn fetch_file(&self, session: &SessionId, path: &str) -> Result<Result<String, String>, Fault> {
    Ok(match self.node_of_session(session).await? {
      Ok(Some(node)) => crate::word_files::fetched_from(&self.ground().roots.data, &node, path).await,
      Ok(None) => Err(format!("{session} stands on this machine, so nothing is read back for it")),
      Err(why) => Err(why),
    })
  }

  // The door's ending of every run the send puts through a program's pane is kept for its end
  // (docs/api.md, 「sessions」, a send's `ending`).
  async fn send(&self, send: Send) -> Result<SendEnd, Fault> {
    // Erased here, so a caller's `Send` check does not walk the send's nested futures past its recursion limit.
    let sent: std::pin::Pin<Box<dyn Future<Output = Result<SendEnd, Fault>> + std::marker::Send + '_>> =
      crate::on_heap(|| crate::door::liveness::keeping_endings(crate::on_heap(|| self.sent(send))));

    sent.await
  }

  async fn read_state(&self, session: &SessionId, model: Option<&str>) -> Result<State, Fault> {
    // A thrown-away session does not outlive the process that started it, but one carrying a picked-up send
    // stands until that send ends: its state answers by id meanwhile (docs/sessions.md, 「A restart hands the
    // session over」).
    let (agent, scope) = match self.scope_held(session) {
      Ok(held) => held,
      Err(fault) => match carried_scope_of(self.ground(), session) {
        Some((agent, scope)) => (agent, Scope::Apart(scope)),
        None => return Err(fault),
      },
    };

    self.admitted(&agent, &scope).await?;

    let ground = self.ground();
    let key = program_place(&agent, &scope);
    let place = crate::lines::place::place_of(&ground.roots.data, &key).to_string_lossy().into_owned();

    let at = Standing {
      session,
      agent: &agent,
      key: &key,
      place,
    };

    match &scope {
      // A live talk's session is readable from its start too, on what it last answered on, or the road its
      // supervisor names; it keeps no generation.
      Scope::LiveTalk(room) => self.live_state(at, room).await,
      // A room's session is readable from its start, before its first send opens a generation: it stands
      // then on the provider and model its agent's row names, at generation 0.
      Scope::Room(room) | Scope::OwnRoom(room) => self.room_state(at, room).await,
      Scope::Agent => self.agent_state(at).await,
      Scope::Worker => self.worker_state(at, model).await,
      Scope::Apart(apart) => {
        let mut state = State::standing(
          session.clone(),
          apart.provider.clone(),
          apart.model.clone(),
          apart.cwd.clone(),
          1,
          None,
        );

        self.going_shown(session, &mut state);
        Ok(state)
      }
      Scope::Conversation(conversation) => {
        let mut state = State::standing(
          session.clone(),
          conversation.provider.clone(),
          conversation.model.clone(),
          conversation.cwd.clone(),
          1,
          None,
        );

        self.going_shown(session, &mut state);
        state.continues = self.held_harness(session);
        Ok(state)
      }
    }
  }

  // A worker's and a thrown-away session's sends put their questions to their caller; every other scope's
  // leaves them standing for a person, and takes no answer.
  async fn answer(&self, session: &SessionId, question: &str, answer: Answer) -> Result<(), Fault> {
    let (agent, scope) = self.scope_held(session)?;

    self.admitted(&agent, &scope).await?;

    match scope {
      Scope::Worker | Scope::Apart(_) => self.questions.answer(session, question, answer),
      _ => Err(fault(
        FaultKind::Unknown,
        format!("{session} puts no question to its caller, so it stands on no question {question}"),
      )),
    }
  }

  // Every scope's sends keep what they write while they go, and a send that has ended keeps its words
  // until the session's next send begins.
  async fn output(&self, session: &SessionId) -> Result<Output, Fault> {
    // A thrown-away session carrying a run picked up at the start stands until that run ends, and its output
    // is read meanwhile (docs/sessions.md, 「A restart hands the session over」).
    // Once that run's end is handed back its session is gone, and what it wrote still answers its id.
    let (agent, scope) = match self.scope_held(session) {
      Ok(held) => held,
      Err(fault) => match carried_scope_of(self.ground(), session) {
        Some((agent, scope)) => (agent, Scope::Apart(scope)),
        None => return self.outputs.read(session).ok_or(fault),
      },
    };

    self.admitted(&agent, &scope).await?;

    self
      .outputs
      .read(session)
      .ok_or_else(|| fault(FaultKind::Unknown, format!("{session} has carried no run to read")))
  }

  async fn interrupt(&self, session: &SessionId) -> Result<(), Fault> {
    let running = self.current_run(session).await?;
    let db = &self.ground().db;

    // A job still at work, no stop marked on it, keeps its session: its working run is cut and a program
    // resting on its round is only told (docs/agent-control.md, 「An interrupt ends no job's session」).
    if crate::queue::stops::interrupt_reach(db, &running.run).await.map_err(store_fault)?
      == crate::queue::stops::InterruptReach::Cut
    {
      return crate::queue::stops::ask_run_cut(db, &running.run).await.map_err(store_fault);
    }

    self.stop_send(&running).await
  }

  async fn fold(&self, session: &SessionId) -> Result<(), Fault> {
    crate::on_heap(|| self.folded(session)).await
  }

  async fn end(&self, session: &SessionId) -> Result<(), Fault> {
    let (agent, scope) = self.scope_held(session)?;

    self.admitted(&agent, &scope).await?;

    if self.in_send(session) {
      return Err(fault(FaultKind::Busy, format!("{session} is in a run")));
    }

    self.forget_left(session);

    let ground = self.ground();

    match &scope {
      Scope::OwnRoom(room) if self.keeps_one(&agent).await => {
        let lane = Lane::Own {
          agent: &agent,
          chat_id: room_number(room)?,
        };

        if let Some(held) = lane.held(&ground.db).await.map_err(store_fault)? {
          let_go(ground, &agent, &[held]).await;
          lane.keep(&ground.db, None).await.map_err(store_fault)?;
        }
      }
      Scope::LiveTalk(room) => {
        if self.live_busy(session).await? {
          return Err(fault(FaultKind::Busy, format!("{session} is in a run")));
        }

        let chat_id = room_number(room)?;

        crate::on_heap(|| self.live_end(&agent, chat_id)).await?;
      }
      Scope::Room(room) | Scope::OwnRoom(room) => {
        let chat_id = room_number(room)?;
        let held = sessions::session(&ground.db, &agent, chat_id).await.map_err(store_fault)?;

        if let Some(harness) = held.and_then(|held| held.harness) {
          let_go(ground, &agent, &[harness.id]).await;
          sessions::open_generation(&ground.db, &agent, chat_id).await.map_err(store_fault)?;
        }
      }
      Scope::Agent => {
        if let Some(held) = agent_session(&ground.db, &agent).await.map_err(store_fault)? {
          let_go(ground, &agent, &[held]).await;
          keep_agent_session(&ground.db, &agent, None).await.map_err(store_fault)?;
        }
      }
      Scope::Worker => {
        let place = crate::lines::place::Place::of(&ground.roots.data, &agent);

        place.release().await;

        for held in records::sessions(&ground.db, &agent).await.map_err(store_fault)? {
          records::forget(&ground.db, &agent, &held.model, Some(&held.account))
            .await
            .map_err(store_fault)?;
        }
      }
      Scope::Apart(_) => {
        self.apart().remove(session);

        let place = crate::apart_places::place_name(session);

        if crate::apart_places::is_apart_place(&ground.roots.data, &place) {
          crate::apart_places::end(ground, &place).await;
        }

        // A lease bound to the session ends with it (docs/role-slots.md, 「The line」).
        if let Err(why) = crate::order_run::dispatch::release_sessions(
          &ground.db,
          &ground.events,
          std::slice::from_ref(&session.0),
          "its role session ended",
        )
        .await
        {
          eprintln!("{session}: the slot lease bound to it was not given back: {why}");
        }
      }
      Scope::Conversation(_) => {
        let held = self.conversations().remove(session);
        let stood: Vec<String> = held
          .into_iter()
          .flat_map(|(_, held)| [held.harness, held.unanswered])
          .flatten()
          .collect();

        if !stood.is_empty() {
          let_go(ground, &agent, &stood).await;
        }
      }
    }

    // A hold the session took for a send that never started its job ends with the session (docs/api.md,
    // 「assignments and jobs」): a hold is never for a clock, so only an observed end lets it go. A room
    // session's harness may have named the agent itself rather than the session's id.
    let mut holders = vec![session.0.as_str()];

    if matches!(scope, Scope::Room(_) | Scope::OwnRoom(_) | Scope::LiveTalk(_))
      && agent.as_str() != session.0.as_str()
    {
      holders.push(agent.as_str());
    }

    for holder in holders {
      if let Err(why) = crate::queue::holds::release_held(&ground.db, holder).await {
        eprintln!("{session}: the holds it took were not released: {}", why.error);
      }
    }

    self.outputs.forget(session);

    Ok(())
  }

  async fn list(&self) -> Result<Vec<Session>, Fault> {
    let db = &self.ground().db;
    let mut sessions = vec![];
    let rooms = all(
      db,
      "SELECT agent, chat_id, own_program FROM room_sessions ORDER BY agent, chat_id",
      vec![],
    )
    .await
    .map_err(|why| store_fault(why.into()))?;

    for row in rooms {
      let agent: String = row.try_get("", "agent").map_err(|why| store_fault(why.into()))?;
      let chat_id: i64 = row.try_get("", "chat_id").map_err(|why| store_fault(why.into()))?;
      let own: bool = row.try_get("", "own_program").map_err(|why| store_fault(why.into()))?;
      let room = chat_id.to_string();

      sessions.extend(listed(agent, if own { Scope::OwnRoom(room) } else { Scope::Room(room) }));
    }

    let own = all(
      db,
      r#"SELECT "session", "agent", "chat_id" FROM "own_room_sessions" WHERE "session_id" IS NOT NULL
           ORDER BY "session""#,
      vec![],
    )
    .await
    .map_err(|why| store_fault(why.into()))?;

    for row in own {
      let agent: String = row.try_get("", "agent").map_err(|why| store_fault(why.into()))?;
      let chat_id: i64 = row.try_get("", "chat_id").map_err(|why| store_fault(why.into()))?;

      let kept: String = row.try_get("", "session").map_err(|why| store_fault(why.into()))?;
      let room = chat_id.to_string();
      let live = matches!(scope_of(&SessionId(kept)).1, Scope::LiveTalk(_));

      sessions.extend(listed(agent, if live { Scope::LiveTalk(room) } else { Scope::OwnRoom(room) }));
    }

    let across = all(
      db,
      r#"SELECT "name" FROM "supervisors" WHERE "session_scope" = 'agent' AND "session_id" IS NOT NULL ORDER BY "name""#,
      vec![],
    )
    .await
    .map_err(|why| store_fault(why.into()))?;

    for row in across {
      let agent: String = row.try_get("", "name").map_err(|why| store_fault(why.into()))?;

      sessions.extend(listed(agent, Scope::Agent));
    }

    for (id, (agent, apart)) in self.apart().iter() {
      sessions.push(Session {
        id: id.clone(),
        agent: agent.clone(),
        scope: Scope::Apart(apart.clone()),
      });
    }

    for (id, (agent, held)) in self.conversations().iter() {
      sessions.push(Session {
        id: id.clone(),
        agent: agent.clone(),
        scope: Scope::Conversation(held.conversation.clone()),
      });
    }

    Ok(sessions)
  }
}

/// The refusal of a fold of a session across rooms whose program takes no command and folds itself, none where
/// the word reaches the program.
pub fn folds_itself(session: &SessionId, inbox: bool) -> Option<Fault> {
  inbox.then(|| {
    fault(
      FaultKind::Refused,
      format!("{session} is carried past its window by its program inside its own runs"),
    )
  })
}

// The road a supervisor's session across rooms stands on: the one it runs on now, with the model it names.
pub(super) fn road_of(supervisor: &crate::supervisors::Supervisor) -> Option<(String, Option<String>)> {
  supervisor.road().map(|road| (road.provider, Some(road.model)))
}

// A send across rooms as the chat line launches it: the room's block, the road and the base persona its
// caller handed in for where the agent's brain gives none, on the session named.
// The road the supervisor's session last answered on, where the lane now names another: its provider and model
// as the lane keeps its last answer. None where they are one, or it keeps no last answer.
pub(super) async fn answered_road(ground: &Ground, lane: Lane<'_>) -> Option<crate::road::Road> {
  let held = room_settings::supervisor_at(ground, lane.agent(), &lane.place()).await.ok().flatten()?;
  let (provider, model) = lane.last_answered(&ground.db).await?;
  let road = held.road();
  let names = road.as_ref().map(|road| (road.provider.as_str(), road.model.as_str()));

  (names != Some((provider.as_str(), model.as_str()))).then_some(crate::road::Road {
    provider,
    model,
    account: None,
  })
}

// Resolves once a stop stands over the run, looked for at the run-stop policy's pace; never where none comes.
pub(super) async fn stop_asked(ground: &Ground, run: &str) {
  let look = Duration::from_millis(policy::run_stop::RUN_STOP.interrupt_look_ms.max(500));

  loop {
    if crate::door::execution::cancelled(&ground.db, &[run]).await.unwrap_or(false) {
      return;
    }

    tokio::time::sleep(look).await;
  }
}

// A send as a launch that names the model and folder where the caller chose them rather than the agent's
// own.
#[allow(clippy::too_many_arguments)]
pub(super) fn launch_on<'a>(
  agent: &'a str,
  place: &'a str,
  session: &'a str,
  room: &RoomBlock,
  context: &'a SendContext,
  resume: Option<String>,
  model: Option<&'a str>,
  cwd: Option<&'a str>,
  talk: Option<&'a crate::order::Entry>,
) -> ChatLaunch<'a> {
  ChatLaunch {
    agent,
    place,
    session,
    chat_id: room.chat_id,
    room: RoomContext {
      chat_id: room.chat_id,
      text: room.text.clone(),
      mark: room.mark.clone(),
    },
    via: context.via.as_deref(),
    resume,
    ping: false,
    base_persona: context.base_persona.as_deref(),
    model,
    cwd,
    talk,
  }
}
