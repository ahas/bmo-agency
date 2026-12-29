//! An owed replacement of an agent's one session across rooms (docs/sessions.md, 「Session replacement」):
//! settled ahead of the send that would meet it, and handed over.

use super::*;
use crate::run_pickup::InFlight;
use crate::watches::background_work::running_tasks;
use crate::worker_session::warmth;

impl HerdrSessions {
  // Held while a send of `agent` must wait: a replacement of its session being made outside any send.
  pub(super) async fn wait_replaced(&self, agent: &str) {
    loop {
      let notified = self.replaced.notified();

      if !self.replacing.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(agent) {
        return;
      }

      notified.await;
    }
  }

  /// The replacement an agent's one session owes made now, where it owes one, holds a session and carries no
  /// send: the session is asked for its handoff, let go, and the next send opens fresh. Answers whether it was
  /// made. One already being made is not made twice, and an agent in a send keeps its session until the
  /// send ends, when its end makes the replacement.
  pub async fn settle_owed(&self, agent: &str) -> bool {
    self.settle_owed_on(Lane::Main(agent), None).await
  }

  /// The replacement a lane's session owes made as `settle_owed` makes it: the one session across rooms, or the
  /// session of a room with a program of its own (docs/supervisors.md, 「A room with a program of its own」).
  /// `except_run` names the run of the send asking for the replacement: that send stands in the session it asks
  /// the replacement of, so its own standing holds nothing back, and the replacement is made before the send
  /// goes out — which is how a send that finds its lane on a road its owner moved on goes out on the road the
  /// row names now rather than the one it is still held on.
  pub async fn settle_owed_on(&self, lane: Lane<'_>, except_run: Option<&str>) -> bool {
    let ground = self.ground();
    let db = &ground.db;
    let agent = lane.agent();
    let key = lane.session();
    let Some(why) = crate::supervisor_run::replacement::owed(db, &key).await.ok().flatten() else {
      return false;
    };
    let session = SessionId(key.clone());

    // Looked at and marked under one lock, so a send is either seen here or finds the replacement it waits for.
    {
      let going = self.going();
      let carries = going
        .get(&session)
        .into_iter()
        .flatten()
        .any(|running| except_run != Some(running.run.as_str()));

      if carries
        || self.handing().contains(&session)
        || !self
          .replacing
          .lock()
          .unwrap_or_else(|poisoned| poisoned.into_inner())
          .insert(key.clone())
      {
        return false;
      }
    }

    let made = async {
      // A send that met the debt goes on in its session: the receiver composed it for one that resumes.
      if why == HANDOFF.reasons.cold && (except_run.is_some() || !self.lane_reopens(lane).await) {
        // Read again: another reason may have been written over the debt while its record was read.
        if crate::supervisor_run::replacement::owed(db, &key).await.map_err(store_fault)?.as_ref()
          == Some(&why)
        {
          crate::supervisor_run::replacement::settle(db, &key).await.map_err(store_fault)?;
        }

        return Ok(false);
      }

      let held = lane.held(db).await.map_err(store_fault)?;
      let kept_session = held.is_some();

      if let Some(held_session) = held {
        let mut log = RunLog::new(Target {
          agent: agent.to_owned(),
          kind: AgentKind::Unnamed,
          run: format!("replacement-{}", now_ms()),
          chat_id: None,
          job_id: None,
        });

        let asking = Asking {
          reason: &why,
          room: None,
          cause: cause_of(&why),
          clean: false,
          by: None,
        };

        self.handed_off(&mut log, lane, false, true, asking).await;
        lane.keep(db, None).await.map_err(store_fault)?;
        // The program stood on the session that just went, so it ends with it rather than waiting for the
        // next send to stand it again: the pane stops showing the road it went out on, the session token it
        // carried goes back to the tool host, and the next send stands the road the row names now
        // (docs/supervisors.md, 「The program on an ended session」).
        let_go(ground, agent, &[held_session]).await;
        // The line the run log carries names what made the session go; a cooled one's handoff wrote its own.
        if why != HANDOFF.reasons.cold {
          let note = if why == HANDOFF.reasons.moved {
            &SUPERVISOR_RUNNER.log.system_changed
          } else {
            &SUPERVISOR_RUNNER.log.road_changed
          };

          log.write(db, Line::note(note.clone())).await;

          ground.events.publish(SystemPromptChanged {
            session: key.clone(),
            run: log.run().to_owned(),
          });
        }
      } else {
        // The lane holds no session to end, but a program may still stand on the old one: a first send that
        // failed before its answer saved no session id, and its program is left standing there, resuming a
        // session the lane no longer names. It goes with the replacement all the same, under the place's lock,
        // so the next send stands the road the row names now on a session of its own.
        crate::supervisor_run::run::take_down_in(
          ground,
          &lane.place(),
          &crate::supervisor_run::run::Release::Asked,
          |_| true,
        )
        .await;
      }

      crate::supervisor_run::replacement::settle(db, &key).await.map_err(store_fault)?;
      println!("{key}: its session was replaced outside any send ({why})");

      Ok::<bool, Fault>(kept_session)
    }
    .await;

    self.replacing.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&key);
    self.replaced.notify_waiters();

    match made {
      Ok(made) => made,
      Err(why) => {
        eprintln!("{agent}: the owed replacement of its session was not made: {}", why.message);

        false
      }
    }
  }

  /// The sessions across rooms replaced because the owner moved the supervisor's road: every debt is written
  /// first, so a send arriving while one session is handed over finds its own owed, a session carrying a send
  /// is replaced at that send's end, and a quiet one at once.
  pub async fn replaced_road(&self, agent: &str) {
    let ground = self.ground();
    // Each room with a program of its own holds a session of that shape, which owes the same.
    let rooms = crate::supervisor_run::own_rooms::held_rooms(&ground.db, agent).await;
    let lanes: Vec<Lane<'_>> = std::iter::once(Lane::Main(agent))
      .chain(rooms.into_iter().map(|chat_id| Lane::Own { agent, chat_id }))
      .collect();

    for lane in &lanes {
      if let Err(why) =
        crate::supervisor_run::replacement::owe(&ground.db, &lane.session(), &HANDOFF.reasons.road).await
      {
        eprintln!("{}: the replacement its moved road owes was not written down: {why}", lane.session());
      }
    }

    for lane in lanes {
      self.settle_owed_on(lane, None).await;
    }
  }

  /// What a supervisor's sessions held replaced because its road moved — its provider, model, effort, thinking or
  /// answer ceiling, a registration pinned anew, or a registration that lost the address its program stood on —
  /// each through its handoff while the agent is quiet: the one session across rooms owes its replacement, and
  /// every room's own session owes its handover (docs/supervisors.md, 「Where a supervisor's send runs」).
  pub async fn road_moved(&self, agent: &str) {
    let scope = crate::supervisors::named(&self.ground().db, agent)
      .await
      .ok()
      .flatten()
      .map(|held| held.session_scope);

    match scope.as_deref() {
      Some(scope) if scope == crate::conversational::Scope::Agent.word() => self.replaced_road(agent).await,
      Some(_) => self.replace_rooms(agent, Why::Road).await,
      None => {}
    }
  }

  /// The session answering in one room replaced, or handed over, for `why`, because what the room keeps over its
  /// supervisor's settings changed: the debt is written before this answers, and made once the room carries no
  /// send (docs/supervisors.md, 「A room's own settings」). Nothing is owed where the room keeps no program of its
  /// own, since the settings are read in that place alone.
  pub async fn room_changed(&self, agent: &str, chat_id: i64, why: Why) {
    let db = &self.ground().db;
    let said = |what: String| {
      eprintln!(
        "supervisor {agent} in chat {chat_id}: what its changed settings owe was not written: {what}"
      );
    };
    let place = match crate::supervisor_run::own_rooms::room_place(db, agent, chat_id).await {
      Ok(place) => place,
      Err(why) => return said(why.detail),
    };

    if place != crate::supervisor_run::own_rooms::place_key(agent, &chat_id.to_string()) {
      return;
    }

    if !self.keeps_one(agent).await {
      match sessions::session(db, agent, chat_id).await {
        Ok(Some(session)) if session.harness.is_some() => {
          self.owe_room_handover(&session, why).await;
          self.settled_apart().await;
        }
        Ok(_) => {}
        Err(why) => said(why.detail),
      }

      return;
    }

    let lane = Lane::Own { agent, chat_id };

    if let Err(why) = crate::supervisor_run::replacement::owe(db, &lane.session(), why.reason()).await {
      return said(why.to_string());
    }

    match self.shared() {
      Some(backend) => {
        let agent = agent.to_owned();

        tokio::spawn(async move {
          backend
            .settle_owed_on(
              Lane::Own {
                agent: &agent,
                chat_id,
              },
              None,
            )
            .await;
        });
      }
      None => {
        self.settle_owed_on(lane, None).await;
      }
    }
  }

  /// Every room session of `agent` that holds a harness session owes its handover for `why`, each made at once
  /// in a room that carries no send and otherwise as that room's send ends (docs/supervisors.md, 「A session in
  /// each room」).
  pub async fn replace_rooms(&self, agent: &str, why: Why) {
    let held = match sessions::sessions_of(&self.ground().db, agent).await {
      Ok(held) => held,
      Err(why) => {
        return eprintln!("supervisor {agent}: the sessions its rooms hold were not read: {}", why.detail);
      }
    };

    for session in held.iter().filter(|session| session.harness.is_some()) {
      self.owe_room_handover(session, why).await;
    }

    self.settled_apart().await;
  }

  /// Every room session a waiting reset asks to clear, where it holds a harness session, owes its handover for
  /// the reset, each made as `replace_rooms` makes it (docs/session-resets.md, 「Who holds a session」).
  pub async fn replace_reset_rooms(&self) {
    let db = &self.ground().db;
    let waiting = match all(
      db,
      r#"SELECT DISTINCT "s"."agent", "s"."chat_id" FROM "session_resets" "r"
         JOIN "room_sessions" "s" ON "s"."agent" = "r"."agent" AND "s"."chat_id" = "r"."chat_id"
         WHERE "r"."done_at" IS NULL AND "s"."harness_session" IS NOT NULL"#,
      vec![],
    )
    .await
    {
      Ok(rows) => rows,
      Err(why) => {
        return eprintln!("agency: the room sessions a reset waits for were not read: {}", why.detail);
      }
    };

    for row in waiting {
      let (Ok(agent), Ok(chat_id)) =
        (row.try_get::<String>("", "agent"), row.try_get::<i64>("", "chat_id"))
      else {
        continue;
      };

      if let Ok(Some(session)) = sessions::session(db, &agent, chat_id).await {
        self.owe_room_handover(&session, reset_why(db, &agent, chat_id).await).await;
      }
    }

    self.settled_apart().await;
  }

  // The handovers the rooms owe made apart from the caller where the server shares this backend, since each is
  // a send of its own; inline otherwise.
  async fn settled_apart(&self) {
    match self.shared() {
      Some(backend) => {
        tokio::spawn(async move { backend.settle_rooms().await });
      }
      None => self.settle_rooms().await,
    }
  }

  // The handover a room's session owes for `why` written down, composed for the road the session was opened on,
  // so its handoff send goes out on that road and the prompt composed for it. One owed already on the same
  // session stands as it was written. Answers whether one is owed.
  async fn owe_room_handover(&self, session: &RoomSession, why: Why) -> bool {
    let ground = self.ground();
    let db = &ground.db;
    let (agent, chat_id) = (session.agent.as_str(), session.chat_id);
    let Some(harness) = &session.harness else { return false };
    let said = |what: String| {
      eprintln!("supervisor {agent} in chat {chat_id}: the handover owed was not written down: {what}");
      false
    };

    match crate::supervisor_run::replacement::room_owed(db, agent, chat_id).await {
      Ok(Some(owed)) if owed.session == harness.id && owed.why != Why::Cold => return true,
      Ok(_) => {}
      Err(why) => return said(why.detail),
    }

    let Some((name, model)) = harness.road.split_once("::") else {
      return said(format!("its session's road {} names no provider", harness.road));
    };
    let Some(provider) = harness_providers::provider(name) else {
      return said(format!("its session stands on {name}, which this build does not hold"));
    };
    let place = match crate::supervisor_run::own_rooms::room_place(db, agent, chat_id).await {
      Ok(place) => place,
      Err(why) => return said(why.detail),
    };
    let pinned = match pinned(ground, agent, &place).await {
      Ok(Some(pinned)) => pinned,
      Ok(None) => return said(format!("no agent is named {agent}")),
      Err(fault) => return said(fault.message),
    };
    let settings = match Settings::of(db, agent).await {
      Ok(settings) => settings,
      Err(refused) => return said(refused.error),
    };
    let system = match system_of(ground, &pinned, &settings, provider, model).await {
      Ok(system) => system,
      Err(why) => return said(why),
    };
    let due = Due {
      provider,
      model: model.to_owned(),
      system,
      generation: generation_of(&settings),
      session: harness.id.clone(),
      placement: harness.placement.clone(),
      ratio: 1.0,
      why,
    };
    let owed = crate::supervisor_run::replacement::RoomOwed::of(&pinned.speaker, &due);

    match crate::supervisor_run::replacement::owe_room(db, agent, chat_id, &owed).await {
      Ok(()) => true,
      Err(why) => said(why.detail),
    }
  }

  // Ahead of a room's send: a handover its session still owes, or one a waiting reset or a road moved under the
  // session calls for, made before the send opens anything, so the send opens on its note (docs/supervisors.md,
  // 「A session in each room」). One under way is waited for.
  pub(super) async fn room_replaced_ahead(
    &self,
    agent: &str,
    chat_id: i64,
    provider: &'static dyn harness_providers::Provider,
    model: &str,
  ) {
    let ground = self.ground();
    let db = &ground.db;

    self.wait_room_settled(agent, chat_id).await;

    let Ok(Some(held)) = sessions::session(db, agent, chat_id).await else { return };
    let Some(harness) = held.harness.clone() else { return };
    let owed = match crate::supervisor_run::replacement::room_owed(db, agent, chat_id).await {
      // A debt for the cooled cache alone is never made by a send: the send goes on in its session.
      Ok(Some(owed)) if owed.why == Why::Cold => {
        if let Err(why) = crate::supervisor_run::replacement::settle_room(db, agent, chat_id).await {
          eprintln!(
            "supervisor {agent} in chat {chat_id}: the handover owed was not let go: {}",
            why.detail
          );
        }

        false
      }
      owed => owed.ok().flatten().is_some_and(|owed| owed.session == harness.id),
    };

    if !owed {
      let why = if sessions::reset_waiting(db, agent, chat_id).await.unwrap_or(false) {
        reset_why(db, agent, chat_id).await
      } else if harness_moved(ground, &harness, provider, model).await {
        Why::Road
      } else {
        return;
      };

      if !self.owe_room_handover(&held, why).await {
        return;
      }
    }

    self.wait_room_settled(agent, chat_id).await;
    self.settle_room(agent, chat_id).await;
    // A pass that took the handover between the two is making it still.
    self.wait_room_settled(agent, chat_id).await;
  }

  // Held while a room's owed handover is being made by another pass.
  async fn wait_room_settled(&self, agent: &str, chat_id: i64) {
    let key = (agent.to_owned(), chat_id);

    loop {
      let notified = self.replaced.notified();

      if !self
        .settling_rooms
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .contains(&key)
      {
        return;
      }

      notified.await;
    }
  }

  /// Every room's own program that has carried no send for its idle span and runs no background work let go: taken down under its own lock,
  /// taken without waiting, so no send is cut, and its workspace closed; the session it stood on is kept for the
  /// room's next send (docs/supervisors.md, 「A room with a program of its own」). One this process has seen no send
  /// of is counted idle from the first pass that finds it standing.
  pub async fn release_idle_own(&self) {
    self
      .release_own_idle_for(Duration::from_secs(SUPERVISOR_RUNNER.own_room_idle_seconds))
      .await;
  }

  /// `release_idle_own` with the idle span the caller names.
  pub async fn release_own_idle_for(&self, idle: Duration) {
    let ground = self.ground();
    let names = std::fs::read_dir(crate::lines::place::places_dir(&ground.roots.data))
      .into_iter()
      .flatten()
      .flatten()
      .map(|entry| entry.file_name().to_string_lossy().into_owned())
      .filter(|name| crate::supervisor_run::own_rooms::place_named(name).is_some());

    for key in names {
      let place = crate::lines::place::Place::of(&ground.roots.data, &key);

      if place.program_alive().is_none() || !running_tasks(&place).is_empty() {
        continue;
      }

      let since = *self
        .own_used
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(key.clone())
        .or_insert_with(Instant::now);

      if since.elapsed() < idle {
        continue;
      }

      let release = crate::supervisor_run::run::Release::Asked;

      if crate::supervisor_run::run::take_down_in(ground, &key, &release, |_| true).await {
        self.own_used.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&key);

        if let Some(home) = ground.home_of(&key, &key)
          && let Err(why) = home.close().await
        {
          eprintln!("{key}: the workspace of its idle program was not closed: {}", why.message);
        }
      }
    }
  }

  /// A pass over every conversational agent: one whose session owes a replacement, or holds a prompt that has
  /// moved under it, is replaced while it is quiet, and every room whose own session owes a handover is handed
  /// over while it carries no send. Run at the server's start, when documents are reloaded, and on the
  /// keepalive clock, so a moved document is settled before anyone asks.
  pub async fn settle_pass(&self) {
    crate::on_heap(|| self.clear_cooled_live()).await;
    self.release_idle_own().await;
    self.settle_rooms().await;

    let ground = self.ground();
    let db = &ground.db;
    let agents = match crate::conversational::agents_where(db, |settings| {
      matches!(settings.scope, crate::conversational::Scope::Agent)
    })
    .await
    {
      Ok(agents) => agents,
      Err(why) => {
        return eprintln!(
          "agency: the agents whose sessions may owe a replacement were not read: {}",
          why.detail
        );
      }
    };

    for agent in agents {
      let owed = crate::supervisor_run::replacement::owed(db, &agent).await.ok().flatten().is_some();

      if !owed {
        let held = match agent_session(db, &agent).await {
          Ok(held) => held,
          Err(_) => continue,
        };

        if held.is_none() || self.session_run(&SessionId(agent.clone())).is_some() {
          continue;
        }

        let trees = Trees::of(ground);
        let composed =
          match crate::lines::chat::composed_system(ground, &trees, &agent, &agent, None, None).await {
            Ok(composed) => composed,
            Err(why) => {
              eprintln!(
                "{agent}: its system prompt was not composed to tell whether it moved: {}",
                why.detail
              );
              continue;
            }
          };
        let recorded = sessions::agent_system_hash(db, &agent).await.ok().flatten();

        if !sessions::prompt_moved(true, recorded.as_deref(), &composed.hash) {
          continue;
        }

        let _ = crate::supervisor_run::replacement::owe(db, &agent, &HANDOFF.reasons.moved).await;
      }

      self.settle_owed(&agent).await;
    }
  }

  /// Every room whose own session owes a handover made while the room carries no send, one picked up across
  /// agency's restart included: at the server's start and on the keepalive clock, so a handover a restart cut
  /// off between the send that found it and its making is made all the same.
  async fn settle_rooms(&self) {
    let db = self.ground().db.clone();
    let owing = match crate::supervisor_run::replacement::rooms_owing(&db).await {
      Ok(owing) => owing,
      Err(why) => {
        return eprintln!("agency: the rooms whose sessions owe a handover were not read: {}", why.detail);
      }
    };
    let kept = crate::run_pickup::in_flight(&db).await.unwrap_or_default();

    for (agent, chat_id) in owing {
      if !self.room_busy(&agent, chat_id, &kept) {
        self.settle_room(&agent, chat_id).await;
      }
    }
  }

  // Whether the room's session carries a send, one picked up across agency's restart included.
  fn room_busy(&self, agent: &str, chat_id: i64, kept: &[InFlight]) -> bool {
    let room = chat_id.to_string();
    let sessions: Vec<SessionId> = [Scope::Room(room.clone()), Scope::OwnRoom(room)]
      .iter()
      .filter_map(|scope| id_of(agent, scope))
      .collect();

    // A send of a linked room goes on this room's own session under the linked room's number.
    sessions.iter().any(|session| self.session_run(session).is_some())
      || kept.iter().any(|send| {
        sessions.iter().any(|session| session.0 == send.session)
          || (send.agent == agent && send.chat_id == Some(chat_id))
      })
  }

  /// Every supervisor's quiet session that costs less opened anew than resumed, its cache cooled and itself
  /// grown long, replaced without being asked (docs/sessions.md, 「Session replacement」): ahead of the word
  /// that would have read it whole again. A session in a send, one whose program still runs a background task,
  /// one a reset waits for and one that owes a replacement for another reason are left as they are.
  pub async fn reopen_cooled(&self) {
    let db = &self.ground().db;
    let kept = crate::run_pickup::in_flight(db).await.unwrap_or_default();

    for agent in self.supervisors_of(crate::conversational::Scope::Agent).await {
      let rooms = crate::supervisor_run::own_rooms::held_rooms(db, &agent).await;
      let lanes = std::iter::once(Lane::Main(&agent)).chain(rooms.into_iter().map(|chat_id| Lane::Own {
        agent: &agent,
        chat_id,
      }));

      for lane in lanes {
        self.reopen_lane(lane, &kept).await;
      }
    }

    for agent in self.supervisors_of(crate::conversational::Scope::Room).await {
      match sessions::sessions_of(db, &agent).await {
        Ok(held) => {
          for session in &held {
            self.reopen_room(session, &kept).await;
          }
        }
        Err(why) => {
          eprintln!("supervisor {agent}: the sessions its rooms hold were not read: {}", why.detail)
        }
      }
    }
  }

  async fn supervisors_of(&self, scope: crate::conversational::Scope) -> Vec<String> {
    crate::conversational::agents_where(&self.ground().db, |settings| settings.scope == scope)
      .await
      .unwrap_or_else(|why| {
        eprintln!("agency: the agents whose sessions may have cooled were not read: {}", why.detail);
        vec![]
      })
  }

  async fn reopen_lane(&self, lane: Lane<'_>, kept: &[InFlight]) {
    let db = &self.ground().db;
    let key = lane.session();
    let session = SessionId(key.clone());

    if self.session_run(&session).is_some()
      || self.handing().contains(&session)
      || kept.iter().any(|send| send.session == key)
    {
      return;
    }

    match crate::supervisor_run::replacement::owed(db, &key).await {
      // One cut off before it was made, by a restart or a send, is judged again.
      Ok(Some(why)) if why == HANDOFF.reasons.cold => {
        self.settle_owed_on(lane, None).await;
        return;
      }
      Ok(None) => {}
      _ => return,
    }

    let Ok(Some(held)) = lane.held(db).await else { return };
    let Some((mode, model)) = lane.last_answered(db).await else { return };
    let Ok(answered_at) = lane.answered_at(db).await else { return };

    if !self.worth_judging(&held, &mode, &model, answered_at) || self.rests_on_tasks(&lane.place()) {
      return;
    }

    if !self.lane_reopens(lane).await {
      self.remember_resumed(&held, answered_at);
      return;
    }

    if let Err(why) = crate::supervisor_run::replacement::owe(db, &key, &HANDOFF.reasons.cold).await {
      return eprintln!("{key}: the replacement its cooled cache calls for was not written down: {why}");
    }

    self.settle_owed_on(lane, None).await;
  }

  async fn reopen_room(&self, held: &RoomSession, kept: &[InFlight]) {
    let db = &self.ground().db;
    let (agent, chat_id) = (held.agent.as_str(), held.chat_id);
    let Some(harness) = &held.harness else { return };

    if self.room_busy(agent, chat_id, kept) {
      return;
    }

    match crate::supervisor_run::replacement::room_owed(db, agent, chat_id).await {
      Ok(Some(owed)) if owed.why == Why::Cold => return self.settle_room(agent, chat_id).await,
      Ok(None) => {}
      _ => return,
    }

    let Some((mode, model)) = harness.road.split_once("::") else { return };
    let Ok(place) = crate::supervisor_run::own_rooms::room_place(db, agent, chat_id).await else {
      return;
    };
    let Ok(answered_at) = sessions::answered_at(db, agent, chat_id).await else { return };

    if !self.worth_judging(&harness.id, mode, model, answered_at) || self.rests_on_tasks(&place) {
      return;
    }

    if !self.room_reopens(agent, chat_id, mode, model, &harness.id).await {
      self.remember_resumed(&harness.id, answered_at);
      return;
    }

    if self.owe_room_handover(held, Why::Cold).await {
      self.settle_room(agent, chat_id).await;
    }
  }

  // Whether the program standing in a place still runs a background task.
  fn rests_on_tasks(&self, place: &str) -> bool {
    !running_tasks(&crate::lines::place::Place::of(&self.ground().roots.data, place)).is_empty()
  }

  // Whether a session's record is to be read now: its cache has cooled, and it was not judged to be resumed
  // on this same answer within the lifetime past. A warm one is judged once it cools.
  fn worth_judging(&self, session: &str, mode: &str, model: &str, answered_at: Option<i64>) -> bool {
    let now = now_ms();
    let judged = self.judged_resumed().get(session).copied();

    crate::supervisor_run::replacement::cold(mode, model, answered_at, now)
      && !judged.is_some_and(|(answer, at)| {
        Some(answer) == answered_at && warmth::lifetime_ms(mode, model).is_some_and(|life| now - at < life)
      })
  }

  fn remember_resumed(&self, session: &str, answered_at: Option<i64>) {
    if let Some(answer) = answered_at {
      self.judged_resumed().insert(session.to_owned(), (answer, now_ms()));
    }
  }

  // Whether the session a lane holds is still cheaper opened anew, and no reset waits to say how it goes.
  async fn lane_reopens(&self, lane: Lane<'_>) -> bool {
    let db = &self.ground().db;
    let Ok(None) = sessions::waiting_reset(db, lane.agent(), lane.reset_room()).await else {
      return false;
    };
    let Ok(Some(held)) = lane.held(db).await else { return false };
    let Some((mode, model)) = lane.last_answered(db).await else { return false };

    self.reads_dearer(lane.agent(), &mode, &model, &held).await
  }

  async fn room_reopens(&self, agent: &str, chat_id: i64, mode: &str, model: &str, session: &str) -> bool {
    let waiting = sessions::waiting_reset(&self.ground().db, agent, Some(chat_id)).await;

    matches!(waiting, Ok(None)) && self.reads_dearer(agent, mode, model, session).await
  }

  // Whether resuming a supervisor's session costs more than opening a new one, by its own record.
  async fn reads_dearer(&self, agent: &str, mode: &str, model: &str, session: &str) -> bool {
    let ground = self.ground();
    let roots = harness_machine::supervisor_prompt::Roots {
      assets: ground.code_root(),
      data: ground.roots.data.clone(),
    };
    let cwd = harness_machine::supervisor_prompt::folder(&roots, agent);

    warmth::session_reopens(ground, mode, model, &cwd, session, now_ms())
      .await
      .unwrap_or_else(|why| {
        eprintln!("supervisor {agent}: what its session {session} carries was not read: {}", why.detail);
        false
      })
  }

  /// A room session's owed handover made, read from where it was written down: the session writes its note in
  /// one more send and the next generation opens on it; one that writes no note opens the next generation all the
  /// same, so it reads what moved, and is marked as having lost its handoff. The program stood on the session
  /// that went is taken down, and a reset waiting for the room is settled by it. One owed on a session the room
  /// no longer holds is let go, that session replaced already. The debt is let go once the handover is made, so a
  /// restart under it leaves it owed.
  pub(super) async fn settle_room(&self, agent: &str, chat_id: i64) {
    let ground = self.places.ground.clone();
    let db = ground.db.clone();
    let owed = match crate::supervisor_run::replacement::room_owed(&db, agent, chat_id).await {
      Ok(Some(owed)) => owed,
      Ok(None) => return,
      Err(why) => {
        return eprintln!(
          "supervisor {agent} in chat {chat_id}: the handover owed was not read: {}",
          why.detail
        );
      }
    };
    let key = (agent.to_owned(), chat_id);

    {
      let moving = self.moving_rooms();
      let mut settling = self.settling_rooms.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

      // A room being moved leaves its handover owed, and a later pass finds it under the room's new number.
      if moving.contains(&chat_id) || !settling.insert(key.clone()) {
        return;
      }
    }

    self.room_handed_over(agent, chat_id, owed).await;
    self.settling_rooms.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&key);
    self.replaced.notify_waiters();
  }

  // The handover a room's session owed made and let go.
  async fn room_handed_over(
    &self,
    agent: &str,
    chat_id: i64,
    owed: crate::supervisor_run::replacement::RoomOwed,
  ) {
    let ground = self.places.ground.clone();
    let hold = self.places.kept.reset.clone();
    let db = ground.db.clone();
    let before = sessions::session(&db, agent, chat_id)
      .await
      .ok()
      .flatten()
      .and_then(|session| session.harness.map(|harness| harness.id));
    let settled = async {
      if let Err(why) = crate::supervisor_run::replacement::settle_room(&db, agent, chat_id).await {
        eprintln!("supervisor {agent} in chat {chat_id}: the handover owed was not let go: {}", why.detail);
      }
    };

    if before.as_deref() != Some(owed.session.as_str()) {
      println!(
        "supervisor {agent} in chat {chat_id}: the handover owed is let go: its session was replaced already"
      );
      return settled.await;
    }

    let Some((speaker, due)) = owed.due() else {
      eprintln!(
        "supervisor {agent} in chat {chat_id}: the handover owed names the provider {}, which this build does not hold",
        owed.provider
      );
      return settled.await;
    };

    let why = due.why;

    // A debt for the cooled cache alone holds only as long as its grounds do.
    if why == Why::Cold {
      let kept = crate::run_pickup::in_flight(&db).await.unwrap_or_default();

      if self.room_busy(agent, chat_id, &kept)
        || !self.room_reopens(agent, chat_id, due.provider.name(), &due.model, &due.session).await
      {
        // Another reason may have been written over the debt meanwhile, which a later pass makes.
        let now_owed = crate::supervisor_run::replacement::room_owed(&db, agent, chat_id).await;

        if matches!(now_owed, Ok(Some(owed)) if owed.why == Why::Cold) {
          settled.await;
        }

        return;
      }
    }

    // A session whose cache has cooled is not woken: its next generation opens with no note, on purpose.
    let cold = why == Why::Cold
      || (matches!(why, Why::Documents | Why::Road | Why::Reset)
        && crate::supervisor_run::replacement::room_unasked(
          &db,
          agent,
          chat_id,
          due.provider.name(),
          &due.model,
        )
        .await
        .unwrap_or_else(|why| {
          eprintln!(
            "supervisor {agent} in chat {chat_id}: whether its cache cooled was not read: {}",
            why.detail
          );
          false
        }));

    if !cold {
      hand_over(&ground, &hold, &speaker, chat_id, due).await;
    }

    let after = sessions::session(&db, agent, chat_id).await.ok().flatten();
    let unwritten = after.is_some_and(|session| session.harness.map(|harness| harness.id) == before);

    if unwritten {
      if let Err(why) = sessions::open_generation(&db, agent, chat_id).await {
        eprintln!(
          "supervisor {agent} in chat {chat_id}: the next generation did not open after the handover: {}",
          why.detail
        );
      }

      // The generation opened without the note it was owed: the receiver opens its first send on what it
      // keeps of the room's answers (docs/sessions.md, 「A restart hands the session over」), unless the reset
      // it carries out is clean, whose generation opens on nothing.
      // The state is read by the id the room's sends go by, which a program of the room's own names apart.
      let own = crate::supervisor_run::own_rooms::place_key(agent, &chat_id.to_string());
      let id = match crate::supervisor_run::own_rooms::room_place(&db, agent, chat_id).await {
        Ok(place) if place == own => {
          crate::supervisor_run::own_rooms::session_id(agent, &chat_id.to_string())
        }
        _ => sessions::room_session_id(agent, chat_id),
      };
      let marked = match why {
        Why::CleanReset => Ok(()),
        _ if cold => crate::supervisor_run::replacement::skip(&db, &id, now_ms()).await,
        _ => crate::supervisor_run::replacement::lose(&db, &id).await,
      };

      if let Err(lost) = marked {
        eprintln!(
          "supervisor {agent} in chat {chat_id}: the handoff it lost was not written down: {}",
          lost.detail
        );
      }

      crate::supervisor_run::handoff::told(&ground, agent, chat_id, why).await;
    }

    if why == Why::Cold {
      let mut log = RunLog::new(Target {
        agent: agent.to_owned(),
        kind: AgentKind::Unnamed,
        run: format!("replacement-{}", now_ms()),
        chat_id: Some(chat_id),
        job_id: None,
      });

      log.write(&db, Line::note(SUPERVISOR_RUNNER.log.handoff_cold.clone())).await;
      println!(
        "supervisor {agent} in chat {chat_id}: its session was replaced outside any send ({})",
        why.reason()
      );
    }

    // The program stood on the session that went, so it ends with it (docs/supervisors.md, 「The program on an
    // ended session」), and a reset the room waited for is what the handover carried out.
    let_go(&ground, agent, std::slice::from_ref(&owed.session)).await;

    if sessions::reset_waiting(&db, agent, chat_id).await.unwrap_or(false)
      && let Err(why) = sessions::settle_reset(&db, agent, chat_id).await
    {
      eprintln!(
        "supervisor {agent} in chat {chat_id}: the reset its handover carried out was not settled: {}",
        why.detail
      );
    }

    settled.await;
  }
}
