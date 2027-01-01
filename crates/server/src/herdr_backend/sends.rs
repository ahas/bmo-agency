//! A send of each kind: across rooms, in a room, of an agent, in a conversation, to a gate and of a role's run.

use super::*;
use crate::lines::place::{Place, stood_by};
use crate::supervisor_run::prompt_change::{self, Change};

// A room's send as it was asked and seated.
struct RoomTurn<'a> {
  agent: &'a str,
  chat_id: i64,
  own: bool,
  spoken: i64,
  run: &'a str,
  prompt: &'a str,
  began: i64,
  place: String,
  session_id: String,
  pinned: &'a Pinned,
  provider: &'static dyn harness_providers::Provider,
  model: String,
  context: &'a SendContext,
  shown: OutputWatch<'a>,
}

// What a room's send opens on.
struct RoomOpening {
  log: RunLog,
  generation: IndexMap<String, Value>,
  system: String,
  session: RoomSession,
  guarded: bool,
  hash: String,
  held: Option<String>,
  change: Change,
}

impl RoomOpening {
  // The handover this send's session is due for.
  fn due(
    &self,
    turn: &RoomTurn<'_>,
    session: String,
    placement: Option<String>,
    ratio: f64,
    why: Why,
  ) -> Due {
    Due {
      provider: turn.provider,
      model: turn.model.clone(),
      system: self.system.clone(),
      generation: self.generation.clone(),
      session,
      placement,
      ratio,
      why,
    }
  }
}

// A send of an agent across rooms as it was asked.
struct AcrossTurn<'a> {
  lane: Lane<'a>,
  run: &'a str,
  prompt: &'a str,
  context: &'a SendContext,
  room: &'a RoomBlock,
  began: i64,
  shown: OutputWatch<'a>,
  handoff: bool,
}

// The session a lane stands on before a send goes out.
struct Standing {
  held: Option<String>,
  road_resume: Option<String>,
  claude_held: Option<String>,
  handoff_road: Option<crate::road::Road>,
}

// A send across rooms as the chat line composed it.
struct AcrossComposed {
  line_run: ChatRun,
  hash: String,
  system: String,
  change: Change,
  told_prompt: String,
}

pub(super) async fn answered_line(log: &mut RunLog, db: &sea_orm::DatabaseConnection) {
  let line = Line {
    kind: "end",
    text: SUPERVISOR_RUNNER.log.answered.clone(),
    state: Some("succeeded"),
    ..Line::default()
  };

  log.write(db, line).await;
}

// What a role's run is folded with once it answered.
struct ApartFold<'a> {
  chat_run: &'a ChatRun,
  role: &'a str,
  taken: &'a crate::road::Road,
  supervisor: Option<&'a str>,
}

// Where a role's run stands: its place marked as its session's, and, placed on its account's node, mirrored
// there from its first file on.
async fn place_on_node(
  ground: &Ground,
  session: &SessionId,
  place: &str,
  placed: &crate::person_nodes::RunPlaced,
  cwd: &str,
) -> Result<(), Fault> {
  let refused = |why: String| fault(FaultKind::Refused, why);

  crate::apart_places::mark(ground, place, session, placed.account.as_deref()).map_err(refused)?;

  if let Some(node) = &placed.node {
    crate::watches::links::mark_place_on(&ground.roots.place(place), Some(node), cwd).map_err(refused)?;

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

  Ok(())
}

// The environment a role's run is handed: the server's, the send's variables, its record's and its agent's.
fn apart_env(
  ground: &Ground,
  apart: &Apart,
  work: &WorkParts,
  agent: &str,
  job: Option<agent_session::JobMark>,
) -> BTreeMap<String, String> {
  let mut env = ground.env().clone();

  env.extend(work.variables.iter().map(|(name, value)| (name.clone(), value.clone())));
  env.extend(crate::lines::token::record_variables(apart));
  env.insert(RUN_AGENT.to_owned(), agent.to_owned());

  if job.is_some() {
    env.insert(TASK_LOCKED.to_owned(), "1".to_owned());
  }

  env
}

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
    let scope = if own { Scope::OwnRoom(chat_id.to_string()) } else { Scope::Room(chat_id.to_string()) };
    let Some(pinned) = pinned(ground, agent, &program_place(agent, &scope)).await? else {
      return Err(fault(FaultKind::Unknown, format!("no agent is named {agent}")));
    };
    let (provider, model) = match choice_of(ground, &pinned).await {
      Ok(choice) => choice,
      Err(came) => return Ok(*came),
    };
    let began = context.began.unwrap_or_else(now_ms);

    // A handover the room's session owes, or one a reset or a road moved under it calls for, is made before
    // anything is opened, so the send opens on its note (docs/supervisors.md, 「A session in each room」).
    self.room_replaced_ahead(agent, chat_id, provider, &model).await;

    // The place the room's sends stand in: the supervisor's main place, or the room's own where it keeps a program
    // of its own; a room that moved between the two takes its session along (docs/supervisors.md, 「A room with
    // a program of its own」).
    let place = crate::supervisor_run::own_rooms::moved_to(ground, agent, chat_id, own).await;
    let turn = RoomTurn {
      agent,
      chat_id,
      own,
      spoken,
      run,
      prompt,
      began,
      place,
      session_id: id_of(agent, &scope).expect("a room's scope names a session").0,
      pinned: &pinned,
      provider,
      model,
      context,
      shown,
    };

    let mut opening = match self.room_opening(&turn).await? {
      Ok(opening) => opening,
      Err(came) => return Ok(*came),
    };

    self.room_tells_change(&turn, &mut opening, &scope).await;

    let started = Instant::now();
    let asked = self.room_asked(&turn, &mut opening).await?;

    let hold = &self.places.kept.reset;
    let _keeping = hold.keeping().await;
    let (reply, placement) = match asked {
      Ok(asked) if !overtaken::overtaken(&db, agent, began).await => asked,
      Ok(_) | Err(NoAnswer::Overtaken | NoAnswer::Stopped(_)) => return Ok(Came::Stopped),
      Err(NoAnswer::Failed(_)) if self.stopped_by_name(run).await => return Ok(Came::Stopped),
      Err(no) => {
        let _ = sessions::mark_spent(&db, agent, chat_id, Spent::default()).await;

        let road = RoadWalked::unanswered(spoken, run, provider.name(), &turn.model, started);

        return Ok(self.send_failed(&mut opening.log, road, no).await);
      }
    };

    self.room_keeps_prompt(&turn, &opening, &reply, &placement).await?;
    self.walked_answered(spoken, run, &reply, started);
    self.record_usage(agent, &reply, run).await;
    self.room_records(&turn, &mut opening, &reply, &placement).await?;
    self.room_hands_over_when_full(&turn, opening, &reply, placement);

    Ok(Came::answered(&reply))
  }

  // What the room's send opens on, read and settled while no reset can come between: the session it goes on,
  // the system prompt composed for it and what moved in it since that session opened. A send overtaken or whose
  // prompt cannot be composed ends here.
  async fn room_opening(&self, turn: &RoomTurn<'_>) -> Result<Result<RoomOpening, Box<Came>>, Fault> {
    let RoomTurn {
      agent,
      chat_id,
      own,
      began,
      provider,
      ..
    } = *turn;
    let ground = self.ground();
    let db = &ground.db;
    let _keeping = self.places.kept.reset.keeping().await;

    if overtaken::overtaken(db, agent, began).await {
      return Ok(Err(Box::new(Came::Stopped)));
    }

    let settings = Settings::of(db, agent)
      .await
      .map_err(|refused| fault(FaultKind::Refused, refused.error))?;
    let system = match system_of(ground, turn.pinned, &settings, provider, &turn.model).await {
      Ok(system) => system,
      Err(why) => return Ok(Err(Box::new(Came::Failed(why, None)))),
    };
    let mut log = RunLog::new(Target {
      agent: agent.to_owned(),
      kind: AgentKind::Supervisor,
      run: turn.run.to_owned(),
      chat_id: Some(turn.spoken),
      job_id: None,
    });

    if sessions::reset_waiting(db, agent, chat_id).await.map_err(store_fault)? {
      if sessions::session(db, agent, chat_id).await.map_err(store_fault)?.is_some() {
        sessions::open_generation(db, agent, chat_id).await.map_err(store_fault)?;
      }

      sessions::settle_reset(db, agent, chat_id).await.map_err(store_fault)?;
      log.write(db, Line::note(SUPERVISOR_RUNNER.log.cleared.clone())).await;
    }

    let mut session = self
      .room_session(agent, chat_id, provider, &turn.model)
      .await
      .map_err(|why| fault(FaultKind::Refused, why.detail))?;
    crate::supervisor_run::own_rooms::mark(db, agent, chat_id, own)
      .await
      .map_err(store_fault)?;
    let guarded = provider.declared().resident.as_ref().is_some_and(|resident| resident.send_limits);

    // A room session carried over its net by a send that never ended opens a fresh generation rather
    // than judging every new send over the net at once.
    if guarded && session.spent.calls >= SUPERVISOR_RUNNER.limits.calls {
      session = sessions::open_generation(db, agent, chat_id).await.map_err(store_fault)?;
      log.write(db, Line::note(SUPERVISOR_RUNNER.log.cleared.clone())).await;
    }

    let hash = format!("{:x}", Sha256::digest(system.as_bytes()));
    let held = session.harness.as_ref().map(|harness| harness.id.clone());
    let opened = match &held {
      Some(harness) => prompt_change::opened(db, harness).await.map_err(store_fault)?,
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

    Ok(Ok(RoomOpening {
      log,
      generation: generation_of(&settings),
      system,
      session,
      guarded,
      hash,
      held,
      change,
    }))
  }

  // The move of the prompt said in the run log and published: a new generation on a prompt that moved, or a
  // session about to be replaced for it, is one that changed.
  async fn room_tells_change(&self, turn: &RoomTurn<'_>, opening: &mut RoomOpening, scope: &Scope) {
    let ground = self.ground();

    note_change(&mut opening.log, &ground.db, &opening.change).await;

    let moved = opening.held.is_none()
      && opening.session.system_hash.as_deref().is_some_and(|recorded| recorded != opening.hash);

    if !opening.change.owes() && !moved {
      return;
    }

    opening
      .log
      .write(&ground.db, Line::note(SUPERVISOR_RUNNER.log.system_changed.clone()))
      .await;

    if let Some(session) = id_of(turn.agent, scope) {
      ground.events.publish(SystemPromptChanged {
        session: session.0,
        run: turn.run.to_owned(),
      });
    }
  }

  // The send asked of the room's session. A session its harness no longer holds or cannot continue is let go,
  // and the send is asked again once on a fresh one.
  async fn room_asked(
    &self,
    turn: &RoomTurn<'_>,
    opening: &mut RoomOpening,
  ) -> Result<Result<(Reply, Option<String>), NoAnswer>, Fault> {
    // A session opened by a handoff begins with the note its last generation wrote, ahead of the send's
    // words.
    let prompt = match (&opening.session.harness, &opening.session.handoff) {
      (None, Some(note)) => format!("{note}\n\n{}", turn.prompt),
      _ => turn.prompt.to_owned(),
    };
    let first = opening.change.ahead_of(&prompt);
    let asked = self.room_ask(turn, opening, &first).await;

    match &asked {
      Err(NoAnswer::Failed(said)) if opening.session.harness.is_some() && lost_session(said) => {}
      _ => return Ok(asked),
    }

    let (agent, chat_id) = (turn.agent, turn.chat_id);

    opening.session = sessions::open_generation(&self.ground().db, agent, chat_id)
      .await
      .map_err(store_fault)?;
    self.hand_off_lost(&mut opening.log, agent, chat_id).await;

    Ok(self.room_ask(turn, opening, &aside::carried(turn.run, &prompt)).await)
  }

  async fn room_ask(
    &self,
    turn: &RoomTurn<'_>,
    opening: &mut RoomOpening,
    prompt: &str,
  ) -> Result<(Reply, Option<String>), NoAnswer> {
    self
      .room_run(
        &mut opening.log,
        &turn.place,
        &turn.session_id,
        &turn.pinned.speaker,
        turn.provider,
        &turn.model,
        &opening.session,
        turn.spoken,
        &opening.system,
        prompt,
        &opening.generation,
        opening.guarded,
        true,
        turn.began,
        turn.context,
        turn.shown,
        None,
      )
      .await
  }

  // Written only once the session has answered, so a send that failed tells its change again.
  async fn room_keeps_prompt(
    &self,
    turn: &RoomTurn<'_>,
    opening: &RoomOpening,
    reply: &Reply,
    placement: &Option<String>,
  ) -> Result<(), Fault> {
    let db = &self.ground().db;
    let (agent, chat_id) = (turn.agent, turn.chat_id);
    let answered = reply.session_id.as_str();

    if opening.held.as_deref() == Some(answered) {
      if opening.change.owes() {
        let due = opening.due(turn, answered.to_owned(), placement.clone(), 1.0, Why::Documents);
        let owed = crate::supervisor_run::replacement::RoomOwed::of(&turn.pinned.speaker, &due);

        if let Err(why) = crate::supervisor_run::replacement::owe_room(db, agent, chat_id, &owed).await {
          eprintln!(
            "supervisor {agent} in chat {chat_id}: the handover owed was not written down: {}",
            why.detail
          );
        }
      }
    } else if !answered.is_empty() {
      // Kept under one name whether the room keeps a program of its own or not, since its session moves with it.
      let prompt_key = sessions::room_session_id(agent, chat_id);

      prompt_change::keep_opened(db, agent, &prompt_key, answered, &opening.system)
        .await
        .map_err(store_fault)?;
    }

    if reply.compacted && prompt_change::opened(db, answered).await.map_err(store_fault)?.is_some() {
      sessions::unmark_system(db, agent, chat_id).await.map_err(store_fault)?;
    } else {
      sessions::mark_system(db, agent, chat_id, &opening.hash).await.map_err(store_fault)?;
    }

    Ok(())
  }

  async fn room_records(
    &self,
    turn: &RoomTurn<'_>,
    opening: &mut RoomOpening,
    reply: &Reply,
    placement: &Option<String>,
  ) -> Result<(), Fault> {
    let db = &self.ground().db;

    sessions::record_answer(
      db,
      &opening.session,
      Some(&Harness {
        id: reply.session_id.clone(),
        road: harness_road(turn.provider.name(), &turn.model),
        placement: placement.clone(),
      }),
      None,
    )
    .await
    .map_err(store_fault)?;
    answered_line(&mut opening.log, db).await;

    Ok(())
  }

  // A send whose context reached its fold ratio hands its session over before the next one, where its
  // provider declares the handoff (docs/supervisors.md, 「Its limit」).
  fn room_hands_over_when_full(
    &self,
    turn: &RoomTurn<'_>,
    opening: RoomOpening,
    reply: &Reply,
    placement: Option<String>,
  ) {
    let hands_off = turn
      .provider
      .declared()
      .resident
      .as_ref()
      .is_some_and(|resident| resident.handover == policy::providers::Handover::Handoff);
    let mark = turn.pinned.supervisor.fold_ratio;

    if let Some(ratio) = reply.context_ratio.filter(|ratio| hands_off && *ratio >= mark) {
      let due = opening.due(turn, reply.session_id.clone(), placement, ratio, Why::Limit);
      let (ground, hold) = (self.places.ground.clone(), self.places.kept.reset.clone());
      let (speaker, chat_id) = (turn.pinned.speaker.clone(), turn.chat_id);

      tokio::spawn(async move { hand_over(&ground, &hold, &speaker, chat_id, due).await });
    }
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

  // The road an answered send walked, told.
  pub(super) fn walked_answered(&self, chat_id: i64, run: &str, reply: &Reply, started: Instant) {
    self.ground().events.publish(RoadWalked::of(
      chat_id,
      run,
      &reply.mode,
      &reply.model,
      true,
      started,
      &reply.spend,
      reply.context_ratio,
    ));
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
    let db = self.ground().db.clone();
    let agent = lane.agent();
    let Some(room) = &context.room else {
      return Err(fault(
        FaultKind::Refused,
        format!("{agent}: a send across rooms names the room it answers"),
      ));
    };
    let turn = AcrossTurn {
      lane,
      run,
      prompt,
      context,
      room,
      began: context.began.unwrap_or_else(now_ms),
      shown,
      handoff,
    };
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

    self.across_settles_replacement(&turn).await;

    let mut standing = self.across_standing(&turn).await?;

    self.across_resets(&turn, &mut log, &mut standing).await?;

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
    let composed = match self.across_composed(&turn, &mut log, &standing).await? {
      Ok(composed) => composed,
      Err(came) => return Ok(*came),
    };
    let reply = match self.across_asked(&turn, &mut log, &composed, &standing).await? {
      Ok(reply) => reply,
      Err(NoAnswer::Overtaken | NoAnswer::Stopped(_)) => return Ok(Came::Stopped),
      Err(NoAnswer::Failed(_)) if self.stopped_by_name(run).await => return Ok(Came::Stopped),
      Err(no) => return self.across_unanswered(&turn, &mut log, started, no).await,
    };

    self.walked_answered(room.chat_id, run, &reply, started);
    self.record_usage_on(lane, &reply, run).await;
    self.across_keeps(&turn, &standing, &composed, &reply).await?;
    answered_line(&mut log, &db).await;

    Ok(Came::answered(&reply))
  }

  // A replacement of the session being made outside any send is waited for, and the send opens on what it
  // leaves (docs/sessions.md, 「Session replacement」).
  async fn across_settles_replacement(&self, turn: &AcrossTurn<'_>) {
    if turn.handoff {
      return;
    }

    let lane = turn.lane;
    let shown = turn.shown;

    self.wait_replaced(&lane.session()).await;

    // A replacement the lane owes that no other send holds — its road moved while this send was still to
    // come — is made before the send goes out, so the send stands its program on the road the row names now
    // and what the receiver queued behind it is consumed rather than sent back pending. The send's own
    // standing in the session holds nothing back: the handoff the replacement asks is lined up ahead of it
    // by the same `handing` and `parked` device that orders a receiver's handoff send against a waiting one.
    if crate::supervisor_run::replacement::owed(&self.ground().db, &lane.session())
      .await
      .ok()
      .flatten()
      .is_some()
    {
      self.settle_owed_on(lane, Some(turn.run)).await;
    }

    // The handoff's sends wrote the session's output meanwhile; it is this run's from here.
    if shown.outputs.read(shown.session).is_none_or(|output| output.run != turn.run) {
      shown.outputs.begun(shown.session, turn.run);
    }
  }

  // The session the lane stands on before this send, and which of its roads resume it.
  async fn across_standing(&self, turn: &AcrossTurn<'_>) -> Result<Standing, Fault> {
    let ground = self.ground();
    let lane = turn.lane;
    let held = lane.held(&ground.db).await.map_err(store_fault)?;
    let last_mode = lane.last_mode(&ground.db).await.map_err(store_fault)?;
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
    let handoff_road = if turn.handoff { answered_road(ground, lane).await } else { None };

    Ok(Standing {
      held,
      road_resume,
      claude_held,
      handoff_road,
    })
  }

  // A reset the owner asked of the supervisor's one session closes it before this send opens a new one,
  // and the session is asked for its handoff while agency still names it, as before any fresh session
  // replaces one the agent had (docs/session-resets.md, 「Who holds a session」).
  async fn across_resets(
    &self,
    turn: &AcrossTurn<'_>,
    log: &mut RunLog,
    standing: &mut Standing,
  ) -> Result<(), Fault> {
    let db = &self.ground().db;
    let lane = turn.lane;
    let agent = lane.agent();

    if turn.handoff {
      return Ok(());
    }

    let Some(reset) = sessions::waiting_reset(db, agent, lane.reset_room()).await.map_err(store_fault)?
    else {
      return Ok(());
    };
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
    if standing.held.is_some() || reset.clean || !reset.saved {
      self.handed_off(log, lane, standing.held.is_some() || reset.clean, asking).await;
    }
    lane.keep(db, None).await.map_err(store_fault)?;
    match lane.reset_room() {
      None => sessions::settle_reset_agent(db, agent).await,
      Some(chat_id) => sessions::settle_reset(db, agent, chat_id).await,
    }
    .map_err(store_fault)?;
    standing.held = None;
    log.write(db, Line::note(SUPERVISOR_RUNNER.log.cleared.clone())).await;

    Ok(())
  }

  // The send as the chat line composes it, its words led by what moved in the prompt since the session opened.
  async fn across_composed(
    &self,
    turn: &AcrossTurn<'_>,
    log: &mut RunLog,
    standing: &Standing,
  ) -> Result<Result<AcrossComposed, Box<Came>>, Fault> {
    let ground = self.ground();
    let db = &ground.db;
    let lane = turn.lane;
    let agent = lane.agent();
    let place = lane.place();
    let session = lane.session();
    let handoff_model = standing.handoff_road.as_ref().map(|road| road.model.as_str());
    let launch = launch_on(
      agent,
      &place,
      &session,
      turn.room,
      turn.context,
      standing.road_resume.clone(),
      handoff_model,
      None,
      None,
    );
    // The send goes out on the supervisor's one road: on a provider other than Claude Code its program carries
    // the send, and Claude Code's session stays as it stands; on Claude Code its own session carries it. The run
    // is the chat line's (docs/cache-fallback.md, 「A supervisor's send on a road other than Claude Code」).
    let mut line_run =
      match crate::lines::chat::chat_run(ground, &ground.machine(), &launch, turn.prompt, false).await {
        Ok(line_run) => line_run,
        Err(why) => return Ok(Err(Box::new(Came::Failed(why.detail, None)))),
      };
    let hash = line_run.system_hash.clone();
    // The text as composed, read before a later send composes over the file.
    let system = std::fs::read_to_string(&line_run.system_path).map_err(|why| {
      fault(FaultKind::Refused, format!("{agent}: its composed system prompt was not read: {why}"))
    })?;
    // The receiver's handoff send is one more send of the session, which is told nothing: it writes a note.
    let change = if turn.handoff {
      Change::Nothing
    } else {
      let opened = match &standing.held {
        Some(harness) => prompt_change::opened(db, harness).await.map_err(store_fault)?,
        None => None,
      };
      let told = lane.system_hash(db).await.map_err(store_fault)?;

      prompt_change::judge(
        standing.held.is_some(),
        opened.as_deref(),
        told.as_deref(),
        &system,
        &hash,
        turn.began,
      )
    };

    note_change(log, db, &change).await;

    let told_prompt = change.ahead_of(turn.prompt);

    line_run.prompt.clone_from(&told_prompt);

    Ok(Ok(AcrossComposed {
      line_run,
      hash,
      system,
      change,
      told_prompt,
    }))
  }

  // The send asked on the road its row names: a stand-in's where it is no Claude Code, else Claude Code's own
  // session.
  async fn across_asked(
    &self,
    turn: &AcrossTurn<'_>,
    log: &mut RunLog,
    composed: &AcrossComposed,
    standing: &Standing,
  ) -> Result<Result<Reply, NoAnswer>, Fault> {
    let ground = self.ground();
    let agent = turn.lane.agent();
    let answered = crate::on_heap(|| {
      road_send(
        ground,
        log,
        &composed.line_run,
        agent,
        &turn.context.answers,
        turn.began,
        Some(turn.shown),
        standing.handoff_road.as_ref(),
        None,
      )
    })
    .await;

    match answered {
      Ok(Some(reply)) => Ok(Ok(reply)),
      Err(no) => Ok(Err(no)),
      Ok(None) => self.across_on_claude(turn, log, composed, standing).await,
    }
  }

  // The send carried by Claude Code's own session. One it could not resume is asked for its handoff while agency
  // still names it, then let go, and the send asked again once on a fresh one.
  async fn across_on_claude(
    &self,
    turn: &AcrossTurn<'_>,
    log: &mut RunLog,
    composed: &AcrossComposed,
    standing: &Standing,
  ) -> Result<Result<Reply, NoAnswer>, Fault> {
    let ground = self.ground();
    let lane = turn.lane;
    let walked = match &standing.handoff_road {
      Some(_) => None,
      None => live::walked_past_first(ground, lane.agent(), &lane.place()).await?,
    };
    let claude_model = standing.handoff_road.as_ref().map(|road| road.model.as_str()).or(walked.as_deref());
    let asked = crate::on_heap(|| {
      self.agent_run(
        log,
        lane,
        turn.room,
        turn.context,
        &composed.told_prompt,
        standing.claude_held.clone(),
        claude_model,
        turn.began,
        turn.shown,
      )
    })
    .await;

    match &asked {
      Err(NoAnswer::Failed(said)) if standing.claude_held.is_some() && lost_session(said) => {}
      _ => return Ok(asked),
    }

    let asking = Asking {
      reason: &HANDOFF.reasons.lost,
      room: None,
      cause: Cause::Other,
      clean: false,
      by: None,
    };

    crate::on_heap(|| self.handed_off(log, lane, false, asking)).await;
    lane.keep(&ground.db, None).await.map_err(store_fault)?;

    let carried = aside::carried(turn.run, turn.prompt);

    Ok(
      crate::on_heap(|| {
        self.agent_run(
          log,
          lane,
          turn.room,
          turn.context,
          &carried,
          None,
          claude_model,
          turn.began,
          turn.shown,
        )
      })
      .await,
    )
  }

  async fn across_unanswered(
    &self,
    turn: &AcrossTurn<'_>,
    log: &mut RunLog,
    started: Instant,
    no: NoAnswer,
  ) -> Result<Came, Fault> {
    let lane = turn.lane;
    let road = room_settings::supervisor_at(self.ground(), lane.agent(), &lane.place())
      .await
      .ok()
      .flatten()
      .and_then(|held| held.road());
    let (provider, model) =
      road.map_or_else(|| (CHAT_PROVIDER.to_owned(), String::new()), |road| (road.provider, road.model));
    let road = RoadWalked::unanswered(turn.room.chat_id, turn.run, &provider, &model, started);

    Ok(self.send_failed(log, road, no).await)
  }

  // What an answered send leaves on the lane. Written only once the session has answered, so a send that failed
  // tells its change again.
  async fn across_keeps(
    &self,
    turn: &AcrossTurn<'_>,
    standing: &Standing,
    composed: &AcrossComposed,
    reply: &Reply,
  ) -> Result<(), Fault> {
    let db = &self.ground().db;
    let lane = turn.lane;
    let answered = reply.session_id.as_str();
    let resumed = standing.held.as_deref() == Some(answered);

    if !answered.is_empty() {
      lane.keep(db, Some((answered, turn.room.chat_id))).await.map_err(store_fault)?;

      if !resumed {
        prompt_change::keep_opened(db, lane.agent(), &lane.session(), answered, &composed.system)
          .await
          .map_err(store_fault)?;
      }
    }

    if resumed && composed.change.owes() {
      crate::supervisor_run::replacement::owe(db, &lane.session(), &HANDOFF.reasons.moved)
        .await
        .map_err(store_fault)?;
    }

    let tells_again =
      reply.compacted && prompt_change::compacted(db, lane, answered).await.map_err(store_fault)?;

    if !turn.handoff && !tells_again {
      lane.mark_system(db, &composed.hash).await.map_err(store_fault)?;
    }

    Ok(())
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

    self.walked_answered(room.chat_id, run, &reply, started);
    self.record_usage(agent, &reply, run).await;
    self.keep_conversation_harness(&send.session, &conversation.provider, &reply);
    answered_line(&mut log, &ground.db).await;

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

    self.walked_answered(chat_id, run, &reply, started);
    self.record_usage(agent, &reply, run).await;
    answered_line(&mut log, &ground.db).await;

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

  // The session a role's run ran on kept for its role's next one, or given back where it came to no answer, and
  // folded where its context calls for it.
  async fn keep_apart(
    &self,
    (session, key): (&SessionId, &crate::apart_sessions::SessionKey),
    resumed: Option<&str>,
    came: &Result<Reply, NoAnswer>,
    opened_at: i64,
    fold: ApartFold<'_>,
    log: &mut RunLog,
  ) {
    let ground = self.ground();
    let kept = match came {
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
      Err(_) => match resumed {
        Some(held) => crate::apart_sessions::give_back(&ground.db, held).await,
        None => Ok(()),
      },
    };

    if let Err(why) = kept {
      eprintln!("{session}: the session it ran on was not kept: {why:?}");
    }

    if let Ok(reply) = came
      && !reply.session_id.is_empty()
    {
      self
        .fold_in_place(
          fold.chat_run,
          fold.role,
          fold.taken,
          fold.supervisor,
          &reply.session_id,
          reply.context_ratio,
          log,
        )
        .await;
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
    place_on_node(ground, session, &place, &placed, &composed.cwd).await?;
    let env = apart_env(ground, apart, work, agent, job);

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
      let fold = ApartFold {
        chat_run: &chat_run,
        role,
        taken: &taken,
        supervisor,
      };

      self
        .keep_apart((session, key), opens.resume.as_deref(), &came, opened_at, fold, &mut log)
        .await;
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
