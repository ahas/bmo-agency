//! A send of each kind: across rooms, in a room, of an agent, in a conversation, to a gate and of a role's run.

use super::*;
use crate::lines::place::{Place, stood_by};
use crate::supervisor_run::prompt_change::{self, Change};

impl HerdrSessions {
  // The handoff asked for where the session the agent had, `kept` or still stood in its program, gives way to
  // a fresh one, and what came of it said in the run log (docs/sessions.md, 「A restart hands the session
  // over」). One whose ask was not had leaves its session marked
  // so, for the receiver to open the fresh one on its transcript, unless the reset it carries out is clean. A
  // session gone with no program left to ask is told to the receiver all the same, so its room shows the line.
  pub(super) async fn handed_off(&self, log: &mut RunLog, lane: Lane<'_>, kept: bool, asking: Asking<'_>) {
    let ground = self.ground();
    let gone = asking.cause == Cause::Other;
    let key = lane.session();
    let agent = key.as_str();

    // A room's own session is not asked through the receiver. When its prompt or its road moved, a reset of it
    // was asked or its window filled, agency asks it for its own handoff note and tells the receiver once the
    // generation opens; a generation that opens because the session it had is gone has no session left to ask,
    // so it carries nothing and the receiver is told alone.
    if asking.room.is_some() {
      if gone {
        crate::handoff::tell(ground.vars(), agent, asking).await;
      }

      return;
    }

    let session = SessionId(key.clone());

    // A send the receiver's handoff sends on the session lent to it is that handoff's own: it asks for none,
    // since the receiver lines an ask up behind the one under way, which waits on this very send.
    if self.handing().contains(&session) {
      log.write(&ground.db, Line::note(SUPERVISOR_RUNNER.log.handoff_inside.clone())).await;
      return;
    }

    let standing = crate::lines::place::Place::of(&ground.roots.data, &lane.place())
      .program_alive()
      .is_some();

    if !kept && !standing {
      if gone {
        crate::handoff::tell(ground.vars(), agent, asking).await;
      }

      return;
    }

    // A session whose cache has cooled is not woken to write a note: its room is told and the next send opens
    // on what the receiver recorded (docs/sessions.md, 「A session gone cold is not asked」).
    let cold = match asking.cause {
      Cause::Cold => true,
      Cause::Documents | Cause::Road | Cause::Reset if !asking.clean => {
        crate::supervisor_run::replacement::unasked(&ground.db, lane)
          .await
          .unwrap_or_else(|why| {
            eprintln!("{agent}: whether its cache cooled was not read: {}", why.detail);
            false
          })
      }
      _ => false,
    };

    if cold {
      crate::handoff::tell(ground.vars(), agent, asking).await;

      if let Err(why) = crate::supervisor_run::replacement::skip(&ground.db, agent, now_ms()).await {
        eprintln!("{agent}: the handoff it skipped was not written down: {}", why.detail);
      }

      log.write(&ground.db, Line::note(SUPERVISOR_RUNNER.log.handoff_cold.clone())).await;
      return;
    }

    // Asks for the same session are paced, never skipped: one sooner than the pace after the last waits out the
    // rest of it and is then made, so a send that keeps failing does not leave the room in a handoff loop and the
    // pace lets no session go unasked (docs/sessions.md, 「A restart hands the session over」).
    let key = format!("{}{agent}:0", crate::supervisor_run::replacement::ASKED_PREFIX);
    let pace = i64::try_from(self.handoff_pace.load(Ordering::Relaxed)).unwrap_or(i64::MAX);
    let asked_at = crate::queue::settings::get(&ground.db, &key)
      .await
      .ok()
      .flatten()
      .and_then(|at| at.parse::<i64>().ok());

    if let Some(left) = asked_at.map(|at| at.saturating_add(pace) - now_ms()).filter(|left| *left > 0) {
      log
        .write(
          &ground.db,
          Line::note(fill_marks(
            &SUPERVISOR_RUNNER.log.handoff_paced,
            &[("seconds", &(left / 1000 + 1).to_string())],
          )),
        )
        .await;
      tokio::time::sleep(Duration::from_millis(left.unsigned_abs())).await;
    }

    let _ = crate::queue::settings::set(&ground.db, &key, &now_ms().to_string()).await;

    // The handoff a supervisor's one session across rooms is asked for is one more send of that same session,
    // so the session is lent to it while this send waits: the receiver finds the session by the state agency
    // answers for it, and that send would otherwise be refused as a second send of the session.
    self.handing().insert(session.clone());

    // A stop asked of the waiting send ends the wait; the send then ends stopped, as its run reads the stop.
    let handed = tokio::select! {
      handed = crate::handoff::asked(ground.vars(), agent, asking) => handed,
      () = stop_asked(ground, log.run()) => {
        crate::handoff::Handed::Failed(SUPERVISOR_RUNNER.log.handoff_stopped.clone())
      }
    };

    self.lent_back(&session);

    log.write(&ground.db, Line::note(handed.said())).await;

    if matches!(handed, crate::handoff::Handed::Failed(_))
      && !asking.clean
      && let Err(why) = crate::supervisor_run::replacement::lose(&ground.db, agent).await
    {
      eprintln!("{agent}: the handoff it lost was not written down: {}", why.detail);
    }
  }

  // One send of a supervisor in a room, carried by its resident program on its room's session; `room` says which
  // room and whether the send's session names it as one keeping a program of its own.
  pub(super) async fn room_send(
    &self,
    agent: &str,
    room: InRoom,
    run: &str,
    prompt: &str,
    context: &SendContext,
    shown: OutputWatch<'_>,
  ) -> Result<Came, Fault> {
    let InRoom {
      chat_id,
      own,
      spoken,
    } = room;
    let ground = self.ground();
    let db = ground.db.clone();
    let failed = |why: String| Ok(Came::Failed(why, None));
    let detail = |refusal: Refusal| refusal.detail;
    let scope = if own { Scope::OwnRoom(chat_id.to_string()) } else { Scope::Room(chat_id.to_string()) };
    let Some(pinned) = pinned(ground, agent, &program_place(agent, &scope)).await? else {
      return Err(fault(FaultKind::Unknown, format!("no agent is named {agent}")));
    };
    let (provider, model) = match choice_of(ground, &pinned).await {
      Ok(choice) => choice,
      Err(why) => return failed(why),
    };
    let began = context.began.unwrap_or_else(now_ms);

    // A handover the room's session owes, or one a reset or a road moved under it calls for, is made before
    // anything is opened, so the send opens on its note (docs/supervisors.md, 「A session in each room」).
    self.room_replaced_ahead(agent, chat_id, provider, &model).await;

    // The place the room's sends stand in: the supervisor's main place, or the room's own where it keeps a program
    // of its own; a room that moved between the two takes its session along (docs/supervisors.md, 「A room with
    // a program of its own」).
    let place = crate::supervisor_run::own_rooms::moved_to(ground, agent, chat_id, own).await;
    let session_id = id_of(agent, &scope).expect("a room's scope names a session").0;

    let hold = &self.places.kept.reset;
    let keeping = hold.keeping().await;

    if overtaken::overtaken(&db, agent, began).await {
      return Ok(Came::Stopped);
    }

    let settings = Settings::of(&db, agent)
      .await
      .map_err(|refused| fault(FaultKind::Refused, refused.error))?;
    let system = match system_of(ground, &pinned, &settings, provider, &model).await {
      Ok(system) => system,
      Err(why) => return failed(why),
    };
    let mut log = RunLog::new(Target {
      agent: agent.to_owned(),
      kind: AgentKind::Supervisor,
      run: run.to_owned(),
      chat_id: Some(spoken),
      job_id: None,
    });

    if sessions::reset_waiting(&db, agent, chat_id).await.map_err(store_fault)? {
      if sessions::session(&db, agent, chat_id).await.map_err(store_fault)?.is_some() {
        sessions::open_generation(&db, agent, chat_id).await.map_err(store_fault)?;
      }

      sessions::settle_reset(&db, agent, chat_id).await.map_err(store_fault)?;
      log.write(&db, Line::note(SUPERVISOR_RUNNER.log.cleared.clone())).await;
    }

    let mut session = self
      .room_session(agent, chat_id, provider, &model)
      .await
      .map_err(|why| fault(FaultKind::Refused, detail(why)))?;
    crate::supervisor_run::own_rooms::mark(&db, agent, chat_id, own)
      .await
      .map_err(store_fault)?;
    let limits = &SUPERVISOR_RUNNER.limits;
    let guarded = provider.declared().resident.as_ref().is_some_and(|resident| resident.send_limits);

    // A room session carried over its net by a send that never ended opens a fresh generation rather
    // than judging every new send over the net at once.
    if guarded && session.spent.calls >= limits.calls {
      session = sessions::open_generation(&db, agent, chat_id).await.map_err(store_fault)?;
      log.write(&db, Line::note(SUPERVISOR_RUNNER.log.cleared.clone())).await;
    }

    let hash = format!("{:x}", Sha256::digest(system.as_bytes()));
    let held = session.harness.as_ref().map(|harness| harness.id.clone());
    // Kept under one name whether the room keeps a program of its own or not, since its session moves with it.
    let prompt_key = sessions::room_session_id(agent, chat_id);
    let opened = match &held {
      Some(harness) => prompt_change::opened(&db, harness).await.map_err(store_fault)?,
      None => None,
    };
    let change = prompt_change::judge(
      held.is_some(),
      opened.as_deref(),
      session.system_hash.as_deref(),
      &system,
      &hash,
      began,
    );

    drop(keeping);

    note_change(&mut log, &db, &change).await;

    // A new generation on a prompt that moved, or a session about to be replaced for it, is one that changed.
    if change.owes()
      || (held.is_none() && session.system_hash.as_deref().is_some_and(|recorded| recorded != hash))
    {
      log.write(&db, Line::note(SUPERVISOR_RUNNER.log.system_changed.clone())).await;

      if let Some(session) = id_of(agent, &scope) {
        ground.events.publish(SystemPromptChanged {
          session: session.0,
          run: run.to_owned(),
        });
      }
    }

    // A session opened by a handoff begins with the note its last generation wrote, ahead of the send's
    // words.
    let prompt = match (&session.harness, &session.handoff) {
      (None, Some(note)) => format!("{note}\n\n{prompt}"),
      _ => prompt.to_owned(),
    };
    let generation = generation_of(&settings);

    let started = Instant::now();

    let mut asked = self
      .room_run(
        &mut log,
        &place,
        &session_id,
        &pinned.speaker,
        provider,
        &model,
        &session,
        spoken,
        &system,
        &change.ahead_of(&prompt),
        &generation,
        guarded,
        true,
        began,
        context,
        shown,
        None,
      )
      .await;

    // A session its harness no longer holds or cannot continue is let go, and the send is asked again once
    // on a fresh one.
    if let Err(NoAnswer::Failed(said)) = &asked
      && session.harness.is_some()
      && lost_session(said)
    {
      session = sessions::open_generation(&db, agent, chat_id).await.map_err(store_fault)?;
      self.hand_off_lost(&mut log, agent, chat_id).await;
      asked = self
        .room_run(
          &mut log,
          &place,
          &session_id,
          &pinned.speaker,
          provider,
          &model,
          &session,
          spoken,
          &system,
          &aside::carried(run, &prompt),
          &generation,
          guarded,
          true,
          began,
          context,
          shown,
          None,
        )
        .await;
    }

    let _keeping = hold.keeping().await;
    let (reply, placement) = match asked {
      Ok(asked) if !overtaken::overtaken(&db, agent, began).await => asked,
      Ok(_) | Err(NoAnswer::Overtaken | NoAnswer::Stopped(_)) => return Ok(Came::Stopped),
      Err(NoAnswer::Failed(_)) if self.stopped_by_name(run).await => return Ok(Came::Stopped),
      Err(no) => {
        let _ = sessions::mark_spent(&db, agent, chat_id, Spent::default()).await;

        let road = RoadWalked::unanswered(spoken, run, provider.name(), &model, started);

        return Ok(self.send_failed(&mut log, road, no).await);
      }
    };

    // Written only once the session has answered, so a send that failed tells its change again.
    let answered = reply.session_id.as_str();

    if held.as_deref() == Some(answered) {
      if change.owes() {
        let due = Due {
          provider,
          model: model.clone(),
          system: system.clone(),
          generation: generation.clone(),
          session: answered.to_owned(),
          placement: placement.clone(),
          ratio: 1.0,
          why: Why::Documents,
        };
        let owed = crate::supervisor_run::replacement::RoomOwed::of(&pinned.speaker, &due);

        if let Err(why) = crate::supervisor_run::replacement::owe_room(&db, agent, chat_id, &owed).await {
          eprintln!(
            "supervisor {agent} in chat {chat_id}: the handover owed was not written down: {}",
            why.detail
          );
        }
      }
    } else if !answered.is_empty() {
      prompt_change::keep_opened(&db, agent, &prompt_key, answered, &system)
        .await
        .map_err(store_fault)?;
    }

    if reply.compacted && prompt_change::opened(&db, answered).await.map_err(store_fault)?.is_some() {
      sessions::unmark_system(&db, agent, chat_id).await.map_err(store_fault)?;
    } else {
      sessions::mark_system(&db, agent, chat_id, &hash).await.map_err(store_fault)?;
    }

    ground.events.publish(RoadWalked::of(
      spoken,
      run,
      &reply.mode,
      &reply.model,
      true,
      started,
      &reply.spend,
      reply.context_ratio,
    ));
    self.record_usage(agent, &reply, run).await;
    sessions::record_answer(
      &db,
      &session,
      Some(&Harness {
        id: reply.session_id.clone(),
        road: harness_road(provider.name(), &model),
        placement: placement.clone(),
      }),
      None,
    )
    .await
    .map_err(store_fault)?;
    log
      .write(
        &db,
        Line {
          kind: "end",
          text: SUPERVISOR_RUNNER.log.answered.clone(),
          state: Some("succeeded"),
          ..Line::default()
        },
      )
      .await;

    // A send whose context reached its fold ratio hands its session over before the next one, where its
    // provider declares the handoff (docs/supervisors.md, 「Its limit」).
    let hands_off = provider
      .declared()
      .resident
      .as_ref()
      .is_some_and(|resident| resident.handover == policy::providers::Handover::Handoff);
    let mark = pinned.supervisor.fold_ratio;

    if let Some(ratio) = reply.context_ratio.filter(|ratio| hands_off && *ratio >= mark) {
      let due = Due {
        provider,
        model,
        system,
        generation,
        session: reply.session_id.clone(),
        placement,
        ratio,
        why: Why::Limit,
      };
      let (ground, hold, speaker) = (self.places.ground.clone(), hold.clone(), pinned.speaker);

      tokio::spawn(async move { hand_over(&ground, &hold, &speaker, chat_id, due).await });
    }

    Ok(Came::answered(&reply))
  }

  // A room's session its harness lost, handed over before the send is asked again on a fresh one.
  async fn hand_off_lost(&self, log: &mut RunLog, agent: &str, chat_id: i64) {
    let asking = Asking {
      reason: &HANDOFF.reasons.lost,
      room: Some(chat_id),
      cause: Cause::Other,
      clean: false,
      by: None,
    };

    self.handed_off(log, Lane::Main(agent), false, asking).await;
  }

  #[allow(clippy::too_many_arguments)]
  pub(super) async fn room_run(
    &self,
    log: &mut RunLog,
    place: &str,
    session_id: &str,
    speaker: &Speaker,
    provider: &'static dyn harness_providers::Provider,
    model: &str,
    session: &RoomSession,
    // The room the send is spoken in, which the program is told as its run's.
    spoken: i64,
    system: &str,
    prompt: &str,
    generation: &IndexMap<String, Value>,
    guarded: bool,
    // Whether what the run spends is tallied on the room's session.
    tallied: bool,
    began: i64,
    context: &SendContext,
    shown: OutputWatch<'_>,
    talk: Option<&crate::order::Entry>,
  ) -> Result<(Reply, Option<String>), NoAnswer> {
    let ground = self.ground();

    if let Some(reason) = spent_out(&SUPERVISOR_RUNNER.limits, session.spent).filter(|_| guarded) {
      return Err(NoAnswer::Cut(reason));
    }

    let resume = session
      .harness
      .as_ref()
      .map(|harness| (harness.id.as_str(), harness.placement.as_deref()));
    let run = log.run().to_owned();
    // A send that resumes no session opens one under an id chosen here, so its card is asked under the work
    // key the session's later sends ask under and they go back to the node that holds its prefix.
    let opens = uuid::Uuid::new_v4().to_string();
    // A registration whose engine the card master stands is asked a card first, held for the send and given
    // back at its end (docs/own-llm.md, 「An engine the card master stands」).
    let card = crate::cards::hold_for_model(
      ground,
      provider.name(),
      model,
      &speaker.name,
      Some(resume.map_or(opens.as_str(), |(id, _)| id)),
      log,
      Some(shown),
    )
    .await
    .map_err(|refused| NoAnswer::Failed(refused.detail))?;
    let watching = card.as_ref().map(|card| crate::cards::watch_run(ground, card, &run));
    let turned = async {
      let composed = compose(
        ground,
        &ground.machine(),
        &SupervisorSend {
          agent: &speaker.name,
          place,
          session: session_id,
          chat_id: spoken,
          provider: provider.name(),
          model,
          system,
          prompt,
          resume,
          opens: Some(&opens),
          card: card.as_ref(),
          run: &run,
          answers: &context.answers,
          generation,
          began,
          talk,
        },
      )
      .await
      .map_err(|refused| NoAnswer::Failed(refused.detail))?;

      log.launched(&ground.db, Some(&composed.system_path), prompt, &[]).await;

      let tally = Tally {
        agent: &speaker.name,
        chat_id: session.chat_id,
        carried: session.spent,
      };
      let reply = run_send(
        ground,
        place,
        crate::lines::chat::LINE,
        provider.name(),
        &composed,
        resume.map(|(id, _)| id),
        log,
        guarded,
        tallied.then_some(&tally),
        Some(send_bound(&SUPERVISOR_RUNNER.limits)),
        Some(shown),
      )
      .await?;

      Ok((reply, composed.placement))
    }
    .await;

    if let Some(watching) = watching {
      watching.finish(ground).await;
    }

    if let Some(card) = &card {
      crate::cards::give_back(ground, card).await;
    }

    turned
  }

  // A send that came to no answer: its road told walked without one and its run's log closed with why.
  pub(super) async fn send_failed(&self, log: &mut RunLog, road: RoadWalked, no: NoAnswer) -> Came {
    let ground = self.ground();
    let (reason, engine) = failure_of(no);

    ground.events.publish(road);
    log
      .write(
        &ground.db,
        Line {
          kind: "end",
          text: reason.clone(),
          state: Some("failed"),
          ..Line::default()
        },
      )
      .await;

    Came::Failed(reason, engine)
  }

  // One send of an agent across rooms, carried by its resident program on the chat line around the room
  // block, the road and the base persona, on the one session its row keeps; a session
  // its harness no longer holds is let go, and the send asked again once on a fresh one.
  pub(super) async fn agent_send(
    &self,
    lane: Lane<'_>,
    run: &str,
    prompt: &str,
    context: &SendContext,
    shown: OutputWatch<'_>,
    handoff: bool,
  ) -> Result<Came, Fault> {
    let ground = self.ground();
    let db = ground.db.clone();
    let agent = lane.agent();
    let place = lane.place();
    let Some(room) = &context.room else {
      return Err(fault(
        FaultKind::Refused,
        format!("{agent}: a send across rooms names the room it answers"),
      ));
    };
    let began = context.began.unwrap_or_else(now_ms);
    let mut log = RunLog::new(Target {
      agent: agent.to_owned(),
      kind: AgentKind::Supervisor,
      run: run.to_owned(),
      chat_id: Some(room.chat_id),
      job_id: None,
    });
    // A handoff about to be skipped stands on the session's state already, so the words of this send carry the
    // record and its answer is what lets the word go.
    let told =
      !handoff && crate::supervisor_run::replacement::skips_next(&db, lane).await.map_err(store_fault)?;

    // A replacement of the session being made outside any send is waited for, and the send opens on what it
    // leaves (docs/sessions.md, 「Session replacement」).
    if !handoff {
      self.wait_replaced(&lane.session()).await;

      // A replacement the lane owes that no other send holds — its road moved while this send was still to
      // come — is made before the send goes out, so the send stands its program on the road the row names now
      // and what the receiver queued behind it is consumed rather than sent back pending. The send's own
      // standing in the session holds nothing back: the handoff the replacement asks is lined up ahead of it
      // by the same `handing` and `parked` device that orders a receiver's handoff send against a waiting one.
      if crate::supervisor_run::replacement::owed(&db, &lane.session())
        .await
        .ok()
        .flatten()
        .is_some()
      {
        self.settle_owed_on(lane, Some(run)).await;
      }

      // The handoff's sends wrote the session's output meanwhile; it is this run's from here.
      if shown.outputs.read(shown.session).is_none_or(|output| output.run != run) {
        shown.outputs.begun(shown.session, run);
      }
    }

    let mut held = lane.held(&db).await.map_err(store_fault)?;
    let last_mode = lane.last_mode(&db).await.map_err(store_fault)?;
    // A session the last answer left on a road other than Claude Code is resumed on that road; one left on
    // Claude Code is Claude's, and a road other than Claude Code opens a session of its own.
    let road_resume = if last_mode.as_deref() == Some(CHAT_PROVIDER) { None } else { held.clone() };
    // Claude Code's own session resumes only a session Claude Code left: one another road left is held by no
    // Claude Code login, so a fresh session opens in its place.
    let claude_held = if last_mode.as_deref().is_none_or(|mode| mode == CHAT_PROVIDER) {
      held.clone()
    } else {
      None
    };
    // A send of the receiver's handoff goes out on the road the session last answered on where the row now names
    // another, so the program holding the session writes the note (docs/sessions.md, 「A restart hands the session
    // over」).
    let handoff_road = if handoff { answered_road(ground, lane).await } else { None };
    let handoff_model = handoff_road.as_ref().map(|road| road.model.as_str());

    // A reset the owner asked of the supervisor's one session closes it before this send opens a new one,
    // and the session is asked for its handoff while agency still names it, as before any fresh session
    // replaces one the agent had (docs/session-resets.md, 「Who holds a session」).
    let waiting = if handoff {
      None
    } else {
      sessions::waiting_reset(&db, agent, lane.reset_room()).await.map_err(store_fault)?
    };

    if let Some(reset) = waiting {
      // The room the send answers is the round under way the receiver tells the reset in, so the ask names none:
      // a room named here is a room's own session, which is not asked.
      let asking = Asking {
        reason: &HANDOFF.reasons.reset,
        room: None,
        cause: Cause::Reset,
        clean: reset.clean,
        by: reset.by,
      };

      // A clean reset is told even where the session went already, so the next one opens on nothing. A saved
      // setting's reset asks nothing of a session no send has opened.
      if held.is_some() || reset.clean || !reset.saved {
        self.handed_off(&mut log, lane, held.is_some() || reset.clean, asking).await;
      }
      lane.keep(&db, None).await.map_err(store_fault)?;
      match lane.reset_room() {
        None => sessions::settle_reset_agent(&db, agent).await,
        Some(chat_id) => sessions::settle_reset(&db, agent, chat_id).await,
      }
      .map_err(store_fault)?;
      held = None;
      log
        .write(&db, Line::note(policy::supervisor_runner::SUPERVISOR_RUNNER.log.cleared.clone()))
        .await;
    }

    // Dated before every send: this one carried the record, so its answer lets the mark go.
    if told
      && crate::supervisor_run::replacement::skipped(&db, &lane.session())
        .await
        .map_err(store_fault)?
    {
      crate::supervisor_run::replacement::skip(&db, &lane.session(), 0)
        .await
        .map_err(store_fault)?;
    }

    let started = Instant::now();
    // The send goes out on the supervisor's one road: on a provider other than Claude Code its program carries
    // the send, and Claude Code's session stays as it stands; on Claude Code its own session carries it. The run
    // is the chat line's (docs/cache-fallback.md, 「A supervisor's send on a road other than Claude Code」).
    let session = lane.session();
    let mut line_run = match crate::lines::chat::chat_run(
      ground,
      &ground.machine(),
      &launch_on(agent, &place, &session, room, context, road_resume, handoff_model, None, None),
      prompt,
      false,
    )
    .await
    {
      Ok(line_run) => line_run,
      Err(why) => return Ok(Came::Failed(why.detail, None)),
    };
    let hash = line_run.system_hash.clone();
    // The text as composed, read before a later send composes over the file.
    let system = std::fs::read_to_string(&line_run.system_path).map_err(|why| {
      fault(FaultKind::Refused, format!("{agent}: its composed system prompt was not read: {why}"))
    })?;
    // The receiver's handoff send is one more send of the session, which is told nothing: it writes a note.
    let change = if handoff {
      Change::Nothing
    } else {
      let opened = match &held {
        Some(harness) => prompt_change::opened(&db, harness).await.map_err(store_fault)?,
        None => None,
      };
      let told = lane.system_hash(&db).await.map_err(store_fault)?;

      prompt_change::judge(held.is_some(), opened.as_deref(), told.as_deref(), &system, &hash, began)
    };

    note_change(&mut log, &db, &change).await;

    let told_prompt = change.ahead_of(prompt);

    line_run.prompt.clone_from(&told_prompt);

    let asked = match crate::on_heap(|| {
      road_send(
        ground,
        &mut log,
        &line_run,
        agent,
        &context.answers,
        began,
        Some(shown),
        handoff_road.as_ref(),
        None,
      )
    })
    .await
    {
      Ok(Some(reply)) => Ok(reply),
      Err(no) => Err(no),
      Ok(None) => {
        let walked = match handoff_model {
          Some(_) => None,
          None => live::walked_past_first(ground, agent, &place).await?,
        };
        let claude_model = handoff_model.or(walked.as_deref());

        let mut asked = crate::on_heap(|| {
          self.agent_run(
            &mut log,
            lane,
            room,
            context,
            &told_prompt,
            claude_held.clone(),
            claude_model,
            began,
            shown,
          )
        })
        .await;

        if let Err(NoAnswer::Failed(said)) = &asked
          && claude_held.is_some()
          && lost_session(said)
        {
          // The session the send could not resume is asked for its handoff while agency still names it,
          // then let go.
          crate::on_heap(|| {
            self.handed_off(
              &mut log,
              lane,
              false,
              Asking {
                reason: &HANDOFF.reasons.lost,
                room: None,
                cause: Cause::Other,
                clean: false,
                by: None,
              },
            )
          })
          .await;
          lane.keep(&db, None).await.map_err(store_fault)?;

          let carried = aside::carried(run, prompt);

          asked = crate::on_heap(|| {
            self.agent_run(&mut log, lane, room, context, &carried, None, claude_model, began, shown)
          })
          .await;
        }

        asked
      }
    };

    let reply = match asked {
      Ok(reply) => reply,
      Err(NoAnswer::Overtaken | NoAnswer::Stopped(_)) => return Ok(Came::Stopped),
      Err(NoAnswer::Failed(_)) if self.stopped_by_name(run).await => return Ok(Came::Stopped),
      Err(no) => {
        let road = room_settings::supervisor_at(ground, agent, &place)
          .await
          .ok()
          .flatten()
          .and_then(|held| held.road());
        let (provider, model) = road
          .map_or_else(|| (CHAT_PROVIDER.to_owned(), String::new()), |road| (road.provider, road.model));

        let road = RoadWalked::unanswered(room.chat_id, run, &provider, &model, started);

        return Ok(self.send_failed(&mut log, road, no).await);
      }
    };

    ground.events.publish(RoadWalked::of(
      room.chat_id,
      run,
      &reply.mode,
      &reply.model,
      true,
      started,
      &reply.spend,
      reply.context_ratio,
    ));
    self.record_usage_on(lane, &reply, run).await;

    // Written only once the session has answered, so a send that failed tells its change again.
    let answered = reply.session_id.as_str();
    let resumed = held.as_deref() == Some(answered);

    if !answered.is_empty() {
      lane.keep(&db, Some((answered, room.chat_id))).await.map_err(store_fault)?;

      if !resumed {
        prompt_change::keep_opened(&db, agent, &lane.session(), answered, &system)
          .await
          .map_err(store_fault)?;
      }
    }

    if resumed && change.owes() {
      crate::supervisor_run::replacement::owe(&db, &lane.session(), &HANDOFF.reasons.moved)
        .await
        .map_err(store_fault)?;
    }

    let tells_again =
      reply.compacted && prompt_change::compacted(&db, lane, answered).await.map_err(store_fault)?;

    if !handoff && !tells_again {
      lane.mark_system(&db, &hash).await.map_err(store_fault)?;
    }

    log
      .write(
        &db,
        Line {
          kind: "end",
          text: SUPERVISOR_RUNNER.log.answered.clone(),
          state: Some("succeeded"),
          ..Line::default()
        },
      )
      .await;

    Ok(Came::answered(&reply))
  }

  // One send of a conversation the caller opened, on the provider and model its scope names: the chat
  // line on Claude Code, with the agent's own documents and thinking, or the stand-in road the provider
  // declares. The session the last answered send left is resumed where the road keeps one, and one the
  // program no longer holds is let go and the send asked again on a fresh one.
  pub(super) async fn conversation_send(
    &self,
    send: &Send,
    agent: &str,
    conversation: &Conversation,
    run: &str,
    shown: OutputWatch<'_>,
  ) -> Result<Came, Fault> {
    let ground = self.ground();
    let began = send.context.began.unwrap_or_else(now_ms);
    let room = send.context.room.clone().unwrap_or(RoomBlock {
      chat_id: 0,
      text: String::new(),
      mark: String::new(),
    });
    let held = self.held_harness(&send.session);
    let launch = launch_on(
      agent,
      agent,
      &send.session.0,
      &room,
      &send.context,
      held.clone(),
      Some(&conversation.model),
      Some(&conversation.cwd),
      None,
    );
    let mut log = RunLog::new(Target {
      agent: agent.to_owned(),
      kind: AgentKind::Supervisor,
      run: run.to_owned(),
      chat_id: Some(room.chat_id),
      job_id: None,
    });
    let started = Instant::now();
    let place = Place::of(&ground.roots.data, agent);
    let before = place.program();
    let mut asked = self
      .conversation_asked(&mut log, agent, &launch, conversation, send, began, shown)
      .await;

    if let Err(NoAnswer::Failed(said)) = &asked
      && held.is_some()
      && lost_session(said)
    {
      let fresh = launch_on(
        agent,
        agent,
        &send.session.0,
        &room,
        &send.context,
        None,
        Some(&conversation.model),
        Some(&conversation.cwd),
        None,
      );
      asked = self.conversation_asked(&mut log, agent, &fresh, conversation, send, began, shown).await;
    }

    if asked.is_err()
      && let Some(stood) = stood_by(before.as_ref(), place.program().as_ref(), &conversation.cwd)
      && let Some((_, held)) = self.conversations().get_mut(&send.session)
    {
      held.unanswered = Some(stood);
    }

    let reply = match asked {
      Ok(reply) => reply,
      Err(NoAnswer::Overtaken | NoAnswer::Stopped(_)) => return Ok(Came::Stopped),
      Err(no) => {
        let road =
          RoadWalked::unanswered(room.chat_id, run, &conversation.provider, &conversation.model, started);

        return Ok(self.send_failed(&mut log, road, no).await);
      }
    };

    ground.events.publish(RoadWalked::of(
      room.chat_id,
      run,
      &reply.mode,
      &reply.model,
      true,
      started,
      &reply.spend,
      reply.context_ratio,
    ));
    self.record_usage(agent, &reply, run).await;
    self.keep_conversation_harness(&send.session, &conversation.provider, &reply);
    log
      .write(
        &ground.db,
        Line {
          kind: "end",
          text: SUPERVISOR_RUNNER.log.answered.clone(),
          state: Some("succeeded"),
          ..Line::default()
        },
      )
      .await;

    Ok(Came::answered(&reply))
  }

  // One gate's send of a conversation: the gate's instructions as the program's whole system prompt, on the
  // model and effort its mapping names, with no tools, no MCP server and the thinking the gate asks for.
  #[allow(clippy::too_many_arguments)]
  pub(super) async fn gate_send(
    &self,
    send: &Send,
    agent: &str,
    provider: &str,
    cwd: &str,
    gate: &GateAsk,
    run: &str,
    shown: OutputWatch<'_>,
  ) -> Result<Came, Fault> {
    let ground = self.ground();
    let machine = ground.machine();
    let began = send.context.began.unwrap_or_else(now_ms);
    let chat_id = send.context.room.as_ref().map_or(0, |room| room.chat_id);
    let mut log = RunLog::new(Target {
      agent: agent.to_owned(),
      kind: AgentKind::Unnamed,
      run: run.to_owned(),
      chat_id: send.context.room.as_ref().map(|room| room.chat_id),
      job_id: None,
    });
    let mut prepared = gate_run(ground, agent, gate, &send.prompt, cwd)
      .map_err(|refused| fault(FaultKind::Refused, refused.detail))?;
    // On a road whose program carries its own sends the send stands in a place kept for its program
    // (docs/agent-control.md, 「A gate's places」), its run's records staying the agent's.
    let seat = if provider != CHAT_PROVIDER && crate::chat_stand_in::inbox_declared(provider) {
      let program = gate_places::Asked {
        agent,
        provider,
        model: &prepared.model,
        effort: &prepared.effort,
        thinking: prepared.thinking,
        system: gate.system.as_deref().unwrap_or_default(),
        cwd,
      }
      .key();
      let seat = self.places.kept.gate_places.take(ground, agent, &program).await;

      prepared.agent = seat.name.clone();
      Some(seat)
    } else {
      None
    };
    let started = Instant::now();
    let asked = if provider == CHAT_PROVIDER {
      let composed =
        compose_prepared(ground, &machine, &prepared, &send.prompt, run, &send.context.answers, began)
          .await;

      match composed {
        Ok(composed) => {
          log.launched(&ground.db, Some(&composed.system_path), &send.prompt, &[]).await;

          run_send(
            ground,
            agent,
            crate::lines::chat::LINE,
            CHAT_PROVIDER,
            &composed,
            None,
            &mut log,
            false,
            None,
            None,
            Some(shown),
          )
          .await
        }
        Err(refused) => Err(NoAnswer::Failed(refused.detail)),
      }
    } else {
      crate::chat_stand_in::gate_send_on(
        ground,
        &mut log,
        &prepared,
        provider,
        &send.context.answers,
        began,
        gate,
        Some(shown),
      )
      .await
    };

    let reply = match asked {
      Ok(reply) => reply,
      Err(NoAnswer::Overtaken | NoAnswer::Stopped(_)) => return Ok(Came::Stopped),
      Err(no) => {
        let road = RoadWalked::unanswered(chat_id, run, provider, &prepared.model, started);

        return Ok(self.send_failed(&mut log, road, no).await);
      }
    };

    ground.events.publish(RoadWalked::of(
      chat_id,
      run,
      &reply.mode,
      &reply.model,
      true,
      started,
      &reply.spend,
      reply.context_ratio,
    ));
    self.record_usage(agent, &reply, run).await;
    log
      .write(
        &ground.db,
        Line {
          kind: "end",
          text: SUPERVISOR_RUNNER.log.answered.clone(),
          state: Some("succeeded"),
          ..Line::default()
        },
      )
      .await;

    // A session past its bound starts afresh once the answer is on its way, its place held until it has.
    let held: i64 = reply
      .spend
      .iter()
      .map(|spent| {
        [spent.input_tokens, spent.cache_read_tokens, spent.output_tokens]
          .into_iter()
          .flatten()
          .sum::<i64>()
      })
      .sum();

    if let Some(seat) = seat
      && held >= GATE_PLACES.session_tokens
    {
      tokio::spawn(seat.start_afresh());
    }

    Ok(Came::answered(&reply))
  }

  // One send of a conversation on the road its launch names: Claude Code's chat line on the deployment's
  // own program, or the stand-in road the provider declares.
  #[allow(clippy::too_many_arguments)]
  async fn conversation_asked(
    &self,
    log: &mut RunLog,
    agent: &str,
    launch: &ChatLaunch<'_>,
    conversation: &Conversation,
    send: &Send,
    began: i64,
    shown: OutputWatch<'_>,
  ) -> Result<Reply, NoAnswer> {
    if conversation.provider == CHAT_PROVIDER {
      return self
        .agent_run_launched(log, agent, launch, &send.prompt, &send.context.answers, began, shown)
        .await;
    }

    crate::chat_stand_in::send_on(
      self.ground(),
      log,
      launch,
      &conversation.provider,
      &conversation.model,
      &send.prompt,
      &send.context.answers,
      began,
      Some(shown),
    )
    .await
  }

  // The session a conversation's next send on the provider named would resume, none where its road keeps
  // none.
  pub(super) fn held_harness(&self, session: &SessionId) -> Option<String> {
    self.conversations().get(session).and_then(|(_, held)| held.harness.clone())
  }

  // The session a conversation's answered send left, kept for its next send where its road keeps one.
  fn keep_conversation_harness(&self, session: &SessionId, provider: &str, reply: &Reply) {
    let keeps = harness_providers::provider(provider)
      .and_then(|declared| declared.declared().resident.as_ref())
      .is_some_and(|resident| resident.sends != policy::providers::Sends::Inbox);

    if !keeps {
      return;
    }

    if let Some((_, held)) = self.conversations().get_mut(session) {
      held.harness = Some(reply.session_id.clone());
    }
  }

  #[allow(clippy::too_many_arguments)]
  pub(super) async fn agent_run(
    &self,
    log: &mut RunLog,
    lane: Lane<'_>,
    room: &RoomBlock,
    context: &SendContext,
    prompt: &str,
    resume: Option<String>,
    model: Option<&str>,
    began: i64,
    shown: OutputWatch<'_>,
  ) -> Result<Reply, NoAnswer> {
    let place = lane.place();
    let session = lane.session();
    let launch = launch_on(lane.agent(), &place, &session, room, context, resume, model, None, None);
    self
      .agent_run_launched(log, &place, &launch, prompt, &context.answers, began, shown)
      .await
  }

  // One chat-line send on the launch as it stands, which names the road its run goes out on.
  #[allow(clippy::too_many_arguments)]
  async fn agent_run_launched(
    &self,
    log: &mut RunLog,
    agent: &str,
    launch: &ChatLaunch<'_>,
    prompt: &str,
    answers: &[i64],
    began: i64,
    shown: OutputWatch<'_>,
  ) -> Result<Reply, NoAnswer> {
    let ground = self.ground();
    let run = chat_run(ground, &ground.machine(), launch, prompt, false)
      .await
      .map_err(|refused| NoAnswer::Failed(refused.detail))?;

    self.run_composed(log, agent, &run, answers, began, shown).await
  }

  // One chat-line send of a run already composed.
  pub(super) async fn run_composed(
    &self,
    log: &mut RunLog,
    agent: &str,
    run: &ChatRun,
    answers: &[i64],
    began: i64,
    shown: OutputWatch<'_>,
  ) -> Result<Reply, NoAnswer> {
    let ground = self.ground();

    run.note_persona(ground, log).await;

    let composed = compose_prepared(ground, &ground.machine(), run, &run.prompt, log.run(), answers, began)
      .await
      .map_err(|refused| NoAnswer::Failed(refused.detail))?;

    log.launched(&ground.db, Some(&composed.system_path), &run.prompt, &[]).await;

    run_send(
      ground,
      agent,
      crate::lines::chat::LINE,
      CHAT_PROVIDER,
      &composed,
      run.resume.as_deref(),
      log,
      false,
      None,
      Some(send_bound(&SUPERVISOR_RUNNER.limits)),
      Some(shown),
    )
    .await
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

      if let Err(why) = crate::watches::links::write_node_spec(
        &ground.db,
        ground.peers.machines.as_ref(),
        &ground.roots,
        node,
      )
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
}

// The run's log told what its send does about a moved system prompt.
async fn note_change(log: &mut RunLog, db: &sea_orm::DatabaseConnection, change: &Change) {
  let lines = &SUPERVISOR_RUNNER.log;

  if matches!(change, Change::Tell { .. }) {
    log.write(db, Line::note(lines.system_moved_told.clone())).await;
  }

  if change.owes() {
    log.write(db, Line::note(lines.system_moved_owed.clone())).await;
  }
}
