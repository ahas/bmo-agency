//! The session that answers a room's live talk apart from the supervisor's own (docs/supervisors.md, 「The live
//! talk's own session」): what its start decides, how its sends go out and how it is cleared. A start keeps the
//! session while its cache is warm and nothing it was opened on has changed, and a send stays on the road the
//! session opened on; only the send that opens it may go out on the supervisor's road in place of the one chosen.

use super::rests::{self, place_keys};
use super::*;

use crate::door::resident::takes_words_mid_send;
use crate::order::Entry;
use crate::road::{Ask, Road, Row, resolve};
use crate::supervisor_run::live_road;
use crate::supervisor_run::own_rooms;
use crate::supervisor_run::run::Release;
use crate::watches::background_work::running_tasks;
use crate::watches::links;

// What the row keeps of a live talk's session beside what every lane keeps.
#[derive(Debug, Default)]
struct Kept {
  held: Option<String>,
  answered_at: Option<i64>,
  opened: Option<Opened>,
  launch_key: Option<String>,
  context_share: Option<f64>,
}

// The road the session opened on, the node an engine of its own holds it on, and the entry its program goes out
// on, none on a row kept before a talk had one.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Opened {
  road: Road,
  placement: Option<String>,
  #[serde(default)]
  entry: Option<Entry>,
}

impl HerdrSessions {
  /// The live talk's session of a room made ready: the one it kept where its cache is warm and its road, its
  /// launch and its fill allow, a new one otherwise, with what was left cleared. Answers whether it went on.
  pub(super) async fn live_start(
    &self,
    agent: &str,
    chat_id: i64,
    settings_room: Option<i64>,
  ) -> Result<bool, Fault> {
    let ground = self.ground();
    let lane = Lane::Live { agent, chat_id };
    let session = SessionId(lane.session());
    let kept = read(&ground.db, lane).await.map_err(store_fault)?.unwrap_or_default();

    // A talk standing in the room again keeps the program a rest was asked of.
    rests::withdraw(&ground.roots.place(&lane.place()));

    if self.live_busy(&session).await? {
      return Ok(kept.held.is_some());
    }

    // Held until the session's row is written, so the clearing pass does not end a place just marked.
    let _starting = self.starting(lane.place());

    // Before anything is composed for the place: its hooks and its program's scope go by the node it is marked on.
    self.stand_on_node(agent, &lane.place(), &session).await?;

    // Written before anything reads the room's settings, the pinned supervisor among them.
    room_settings::point_live(&ground.db, agent, chat_id, settings_room)
      .await
      .map_err(|why| store_fault(why.into()))?;

    let Some(pinned) = pinned(ground, agent, &lane.place()).await? else {
      return Err(fault(FaultKind::Unknown, format!("no agent is named {agent}")));
    };
    let refused = |why: String| fault(FaultKind::Refused, why);
    let settings = Settings::of(&ground.db, agent).await.map_err(|why| refused(why.error))?;
    let road = match named_road(ground, &pinned, &settings).await {
      Some(road) => road,
      None => own_road(ground, &pinned).await.map_err(refused)?,
    };
    let entry = live_road::entry_on(ground, &pinned.supervisor, &settings, &road).await;
    let key = self.launch_key(&pinned, &settings, lane, &entry).await.map_err(refused)?;
    let warm = kept.answered_at.is_some_and(|at| {
      let lifetime = worker_session::warmth::set_aside_lifetime_ms(&road.provider, &road.model);

      worker_session::warmth::warm(at, now_ms(), lifetime)
    });
    let resumed = kept.held.is_some()
      && warm
      && kept
        .opened
        .as_ref()
        .is_some_and(|opened| opened.road == road && opened.entry.as_ref() == Some(&entry))
      && kept.launch_key.as_deref() == Some(key.as_str())
      && kept.context_share.is_none_or(|share| share < pinned.supervisor.fold_ratio);
    if !resumed {
      self.live_clear(agent, chat_id).await?;
      let opened = Opened {
        road,
        placement: None,
        entry: Some(entry.clone()),
      };

      opened_on(&ground.db, lane, &opened, &key).await.map_err(store_fault)?;
    }

    if self.keeps_one(agent).await {
      let (number, _) = self.take_prepared(&session);

      self.prepare_live(agent, chat_id, entry, None, number).await;
    }

    Ok(resumed)
  }

  // A room's own and a talk's place stands where its supervisor does before anything is composed for it: why it
  // could not.
  pub(super) async fn unplaced(&self, agent: &str, scope: &Scope, session: &SessionId) -> Option<Fault> {
    match scope {
      Scope::OwnRoom(_) | Scope::LiveTalk(_) => {
        self.stand_on_node(agent, &program_place(agent, scope), session).await.err()
      }
      _ => None,
    }
  }

  /// A room's own or a talk's place brought to the node its supervisor stands on, with what was composed for the
  /// session before it moved dropped.
  pub(super) async fn stand_on_node(
    &self,
    agent: &str,
    place: &str,
    session: &SessionId,
  ) -> Result<(), Fault> {
    let moved = own_rooms::mark_on_node(self.ground(), agent, place)
      .await
      .map_err(|why| fault(FaultKind::Refused, why.detail))?;

    if moved {
      self.drop_prepared(session);
    }

    Ok(())
  }

  /// Whether a send of the session is under way, one a process before this one left in flight among them.
  pub(super) async fn live_busy(&self, session: &SessionId) -> Result<bool, Fault> {
    if self.in_send(session) {
      return Ok(true);
    }

    let kept = crate::run_pickup::in_flight(&self.ground().db).await.map_err(store_fault)?;

    Ok(kept.iter().any(|send| send.session == session.0))
  }

  // The entry the settings as they stand give a talk's session on a road.
  async fn talk_entry(&self, pinned: &Pinned, road: &Road) -> Result<Entry, Fault> {
    let ground = self.ground();
    let settings = Settings::of(&ground.db, &pinned.supervisor.name)
      .await
      .map_err(|refused| fault(FaultKind::Refused, refused.error))?;

    Ok(live_road::entry_on(ground, &pinned.supervisor, &settings, road).await)
  }

  // What a session's cached prefix is composed of, as one digest: a start that reads another opens anew.
  async fn launch_key(
    &self,
    pinned: &Pinned,
    settings: &Settings,
    lane: Lane<'_>,
    talk: &Entry,
  ) -> Result<String, String> {
    let ground = self.ground();
    let parts = if self.keeps_one(lane.agent()).await {
      let room = RoomBlock {
        chat_id: lane.reset_room().unwrap_or_default(),
        text: String::new(),
        mark: String::new(),
      };
      let context = SendContext::default();
      let (place, session) = (lane.place(), lane.session());
      let launch = launch_on(lane.agent(), &place, &session, &room, &context, None, None, None, Some(talk));
      let run = crate::lines::chat::chat_run(ground, &ground.machine(), &launch, "", false)
        .await
        .map_err(|why| why.detail)?;
      let servers = std::fs::read_to_string(&run.mcp_config).map_err(|why| why.to_string())?;

      format!(
        "{}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{servers}",
        run.system_hash, run.tools_shown, run.tools_denied, run.tools_kept, run.plugin_dir, run.mcp_tools
      )
    } else {
      let provider = harness_providers::provider(&talk.provider)
        .ok_or_else(|| format!("{} is no provider of this build", talk.provider))?;
      let system = system_of(ground, pinned, settings, provider, &talk.model).await?;

      let tools = crate::lines::chat::server_digest(ground).await;

      format!(
        "{system}\n{}\n{}\n{:?}\n{tools:?}",
        settings.brain_on, settings.reference_on, settings.tools_allowed
      )
    };

    // What the room sets counts too, where it sets anything: not all of it shows in what is composed above.
    let own = room_settings::at(&ground.db, lane.agent(), &lane.place())
      .await
      .map_err(|why| why.detail)?
      .filter(|own| *own != Default::default())
      .map_or_else(String::new, |own| format!("\n{own:?}"));

    Ok(format!("{:x}", Sha256::digest(format!("{parts}{own}").as_bytes())))
  }

  /// A send of a live talk's session: on the road the session is kept on, and, where the send opens it, on the
  /// supervisor's own where that one does not answer. Each road asks its own supply; a send of a session no
  /// start made ready is refused.
  #[allow(clippy::too_many_arguments)]
  pub(super) async fn live_sent(
    &self,
    agent: &str,
    chat_id: i64,
    run: &str,
    ledger: Option<i64>,
    prompt: &str,
    context: &SendContext,
    shown: OutputWatch<'_>,
  ) -> Result<Came, Fault> {
    let ground = self.ground();
    let lane = Lane::Live { agent, chat_id };
    let kept = read(&ground.db, lane).await.map_err(store_fault)?.unwrap_or_default();
    let Some(opened) = kept.opened.clone() else {
      return Err(fault(FaultKind::Refused, format!("{} was not started", lane.session())));
    };
    let Some(pinned) = pinned(ground, agent, &lane.place()).await? else {
      return Err(fault(FaultKind::Unknown, format!("no agent is named {agent}")));
    };
    let talk = match opened.entry.clone() {
      Some(talk) => talk,
      None => self.talk_entry(&pinned, &opened.road).await?,
    };
    let mut roads = vec![(opened.road.clone(), talk)];

    if kept.held.is_none()
      && let Ok(own) = own_road(ground, &pinned).await
      && own != opened.road
    {
      let talk = self.talk_entry(&pinned, &own).await?;

      roads.push((own, talk));
    }

    let place = lane.place();
    let mut at = 0;
    // Words pushed while the send is prepared wait for its door, unless a road it may take reads none.
    let _holding = roads
      .iter()
      .all(|(road, _)| takes_words_mid_send(&road.provider))
      .then(|| aside::hold(run));

    loop {
      let (road, talk) = roads[at].clone();
      let last = at + 1 == roads.len();

      // Written before the send goes out, so one picked up across a restart keeps its session under it.
      if kept.held.is_none() {
        let opening = Opened {
          road: road.clone(),
          placement: None,
          entry: Some(talk.clone()),
        };

        answered_on(&ground.db, lane, &opening, None).await.map_err(store_fault)?;
      }

      // A road tried before may have taken words the send's consumer was told are in it.
      let prompt = aside::carried(run, prompt);
      let send_of = crate::on_heap(|| {
        let on = (&road, &talk, &opened.placement);

        self.live_send(&pinned, lane, &kept, on, last, run, &prompt, context, shown)
      });
      let came = crate::on_heap(|| {
        supplied_send(ground, agent, Some(chat_id), &place, Some(road.clone()), run, ledger, send_of)
      })
      .await?;
      let (Came::Failed(why, _) | Came::Closed { reason: why, .. }) = &came else {
        return Ok(came);
      };

      if last || self.stopped_by_name(run).await {
        return Ok(came);
      }

      let note = format!(
        "{} did not open the talk's session ({why}); it opens on the supervisor's road",
        road.words()
      );

      RunLog::new(target(agent, chat_id, run)).write(&ground.db, Line::note(note)).await;
      at += 1;
    }
  }

  // One attempt of a live talk's send on one road, in the shape its supervisor's own sends take: a session
  // across rooms on the chat line, a room's session on the line its settings compose. Only the last road's
  // failure ends the run's log.
  #[allow(clippy::too_many_arguments)]
  async fn live_send(
    &self,
    pinned: &Pinned,
    lane: Lane<'_>,
    kept: &Kept,
    (road, talk, placement): (&Road, &Entry, &Option<String>),
    last: bool,
    run: &str,
    prompt: &str,
    context: &SendContext,
    shown: OutputWatch<'_>,
  ) -> Result<Came, Fault> {
    let ground = self.ground();
    let db = ground.db.clone();
    let agent = lane.agent();
    let chat_id = lane.reset_room().unwrap_or_default();
    let settings = Settings::of(&db, agent)
      .await
      .map_err(|refused| fault(FaultKind::Refused, refused.error))?;
    let began = context.began.unwrap_or_else(now_ms);
    let started = Instant::now();
    let mut log = RunLog::new(target(agent, chat_id, run));
    let asked = if self.keeps_one(agent).await {
      crate::on_heap(|| {
        let held = kept.held.clone();

        self.live_across(&mut log, lane, (road, talk), held, prompt, context, began, shown)
      })
      .await
    } else {
      crate::on_heap(|| {
        let on = (road, talk, placement);

        self.live_in_room(&mut log, pinned, &settings, lane, on, &kept.held, prompt, context, began, shown)
      })
      .await
    };

    let _keeping = self.places.kept.reset.keeping().await;
    let (reply, placement) = match asked {
      Ok(asked) if !overtaken::overtaken(&db, agent, began).await => asked,
      Ok(_) | Err(NoAnswer::Overtaken | NoAnswer::Stopped(_)) => return Ok(Came::Stopped),
      Err(NoAnswer::Failed(_)) if self.stopped_by_name(run).await => return Ok(Came::Stopped),
      Err(no) => {
        // A session its harness lost takes no further send: the next start opens another.
        if matches!(&no, NoAnswer::Failed(said) if kept.held.is_some() && lost_session(said)) {
          lane.keep(&db, None).await.map_err(store_fault)?;
        }

        let walked = RoadWalked::unanswered(chat_id, run, &road.provider, &road.model, started);

        if last {
          return Ok(self.send_failed(&mut log, walked, no).await);
        }

        ground.events.publish(walked);
        let (reason, engine) = failure_of(no);

        return Ok(Came::Failed(reason, engine));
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
    self.record_usage_on(lane, &reply, run).await;

    if !reply.session_id.is_empty() {
      lane.keep(&db, Some((&reply.session_id, chat_id))).await.map_err(store_fault)?;
    }

    let opened = Opened {
      road: road.clone(),
      placement,
      entry: Some(talk.clone()),
    };

    answered_on(&db, lane, &opened, reply.context_ratio).await.map_err(store_fault)?;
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

  // A send of the talk's session of a supervisor that keeps one session across its rooms.
  #[allow(clippy::too_many_arguments)]
  async fn live_across(
    &self,
    log: &mut RunLog,
    lane: Lane<'_>,
    (road, talk): (&Road, &Entry),
    held: Option<String>,
    prompt: &str,
    context: &SendContext,
    began: i64,
    shown: OutputWatch<'_>,
  ) -> Result<(Reply, Option<String>), NoAnswer> {
    let ground = self.ground();
    let failed = |refusal: Refusal| NoAnswer::Failed(refusal.detail);
    let agent = lane.agent();
    let Some(room) = &context.room else {
      return Err(NoAnswer::Failed(format!("{agent}: a send across rooms names the room it answers")));
    };
    let (place, session) = (lane.place(), lane.session());
    let launch = launch_on(agent, &place, &session, room, context, held, None, None, Some(talk));
    let (number, made) = self.take_prepared(&SessionId(session.clone()));
    let fits = made.filter(|made| made.talk == *talk && made.base_persona == context.base_persona);
    let line_run = match fits {
      Some(made) => made.for_send(&launch, prompt),
      None => crate::lines::chat::chat_run(ground, &ground.machine(), &launch, prompt, false)
        .await
        .map_err(failed)?,
    };

    lane.mark_system(&ground.db, &line_run.system_hash).await.map_err(failed)?;

    let (answers, on) = (&context.answers, Some(road));
    let carried =
      road_send(ground, log, &line_run, agent, answers, began, Some(shown), on, Some(talk)).await?;
    let reply = match carried {
      Some(reply) => reply,
      None => self.run_composed(log, &place, &line_run, &context.answers, began, shown).await?,
    };

    let base_persona = context.base_persona.clone();

    self
      .prepare_live(agent, lane.reset_room().unwrap_or_default(), talk.clone(), base_persona, number)
      .await;

    Ok((reply, None))
  }

  // A send of the talk's session of a supervisor that keeps a session in each room: the room's own line, on no
  // room's row and no room's tally.
  #[allow(clippy::too_many_arguments)]
  async fn live_in_room(
    &self,
    log: &mut RunLog,
    pinned: &Pinned,
    settings: &Settings,
    lane: Lane<'_>,
    (road, talk, placement): (&Road, &Entry, &Option<String>),
    held: &Option<String>,
    prompt: &str,
    context: &SendContext,
    began: i64,
    shown: OutputWatch<'_>,
  ) -> Result<(Reply, Option<String>), NoAnswer> {
    let ground = self.ground();
    let provider = harness_providers::provider(&road.provider)
      .ok_or_else(|| NoAnswer::Failed(format!("{} is no provider of this build", road.provider)))?;
    let system = system_of(ground, pinned, settings, provider, &road.model)
      .await
      .map_err(NoAnswer::Failed)?;
    let hash = format!("{:x}", Sha256::digest(system.as_bytes()));

    lane.mark_system(&ground.db, &hash).await.map_err(|why| NoAnswer::Failed(why.detail))?;

    let session = RoomSession {
      agent: lane.agent().to_owned(),
      chat_id: lane.reset_room().unwrap_or_default(),
      generation: 1,
      harness: held.as_ref().map(|id| Harness {
        id: id.clone(),
        road: harness_road(&road.provider, &road.model),
        placement: placement.clone(),
      }),
      last_message_id: None,
      system_hash: None,
      handoff: None,
      spent: Spent::default(),
    };
    let guarded = provider.declared().resident.as_ref().is_some_and(|resident| resident.send_limits);

    self
      .room_run(
        log,
        &lane.place(),
        &lane.session(),
        &pinned.speaker,
        provider,
        &road.model,
        &session,
        session.chat_id,
        &system,
        prompt,
        &generation_of(settings),
        guarded,
        false,
        began,
        context,
        shown,
        Some(talk),
      )
      .await
  }

  /// The talk's session of a room cleared away for another to open in its place: its program, its workspace and
  /// its row, the place left marked where it stands. Answers whether the workspace closed.
  async fn live_clear(&self, agent: &str, chat_id: i64) -> Result<bool, Fault> {
    let ground = self.ground();
    let lane = Lane::Live { agent, chat_id };
    let place = lane.place();

    self.drop_prepared(&SessionId(lane.session()));

    // Killed and waited on: a program only asked to end is still alive when it is looked for below.
    let taken = crate::supervisor_run::run::take_down_in(ground, &place, &Release::Killed, |_| true).await;

    let standing = crate::lines::place::Place::of(&ground.roots.data, &place);

    // A program let go earlier may still read as alive on a node whose link is quiet; only one the place still
    // holds is in the way.
    if !taken && standing.program().is_some() && standing.program_alive().is_some() {
      return Err(fault(FaultKind::Busy, format!("{} holds its program", lane.session())));
    }

    let closed = self.close_screen(&place).await;

    if closed {
      rests::withdraw(&ground.roots.place(&place));
    }

    self.forget_left(&SessionId(lane.session()));
    written(
      &ground.db,
      r#"DELETE FROM "own_room_sessions" WHERE "session" = $1"#,
      vec![lane.session().into()],
    )
    .await
    .map_err(|why| store_fault(why.into()))?;

    Ok(closed)
  }

  /// The talk's session of a room ended: cleared away, and its place taken off the node it stood on, so the
  /// node's link lets go of it. A workspace that would not close leaves the place marked, for the clearing pass
  /// to end again.
  pub(super) async fn live_end(&self, agent: &str, chat_id: i64) -> Result<(), Fault> {
    if !self.live_clear(agent, chat_id).await? {
      return Ok(());
    }

    let ground = self.ground();
    let place = ground.roots.place(&Lane::Live { agent, chat_id }.place());
    let Some(node) = links::place_node(&place) else { return Ok(()) };

    links::mark_place_on(&place, None, "").map_err(|why| fault(FaultKind::Refused, why))?;

    if let Err(why) =
      links::write_node_spec(&ground.db, ground.peers.machines.as_ref(), &ground.roots, &node).await
    {
      eprintln!("{}: {node}'s link spec was not written again: {why}", place.display());
    }

    Ok(())
  }

  /// Every talk's session whose cache has cooled since it last answered ended: none goes on in it. One whose
  /// program still runs background work stands until that ends. A talk's place still marked on a node with no
  /// session of its own is one an end could not close, and is ended again.
  pub async fn clear_cooled_live(&self) {
    let db = &self.ground().db;
    let rows = match all(
      db,
      r#"SELECT "agent", "chat_id", "road", "answered_at" FROM "own_room_sessions"
           WHERE "session" LIKE '%@live-%' AND "answered_at" IS NOT NULL AND "road" IS NOT NULL"#,
      vec![],
    )
    .await
    {
      Ok(rows) => rows,
      Err(why) => {
        eprintln!("agency: the live talks' sessions were not read: {}", why.detail);
        return;
      }
    };

    for row in rows {
      let (Ok(agent), Ok(chat_id), Ok(road), Ok(at)) = (
        row.try_get::<String>("", "agent"),
        row.try_get::<i64>("", "chat_id"),
        row.try_get::<String>("", "road"),
        row.try_get::<i64>("", "answered_at"),
      ) else {
        continue;
      };
      let Ok(Opened { road, .. }) = serde_json::from_str::<Opened>(&road) else { continue };
      let lifetime = worker_session::warmth::set_aside_lifetime_ms(&road.provider, &road.model);
      let lane = Lane::Live {
        agent: &agent,
        chat_id,
      };
      let session = SessionId(lane.session());

      if worker_session::warmth::warm(at, now_ms(), lifetime)
        || !running_tasks(&crate::lines::place::Place::of(&self.ground().roots.data, &lane.place()))
          .is_empty()
        || self.live_busy(&session).await.unwrap_or(true)
      {
        continue;
      }

      if let Err(why) = self.live_end(&agent, chat_id).await {
        eprintln!("{session}: the cooled session was not cleared: {}", why.message);
      }
    }

    self.end_left_live().await;
  }

  async fn end_left_live(&self) {
    let ground = self.ground();

    for key in place_keys(ground) {
      if own_rooms::live_place_room(&key).is_none()
        || links::place_node(&ground.roots.place(&key)).is_none()
      {
        continue;
      }

      let Some((agent, room)) = own_rooms::place_named(&key) else { continue };
      let Ok(chat_id) = room.parse() else { continue };
      let session = SessionId(Lane::Live { agent, chat_id }.session());
      let row = one(
        &ground.db,
        r#"SELECT 1 FROM "own_room_sessions" WHERE "session" = $1"#,
        vec![session.0.clone().into()],
      )
      .await;

      if !matches!(row, Ok(None))
        || self.is_starting(&key)
        || self.live_busy(&session).await.unwrap_or(true)
      {
        continue;
      }

      if let Err(why) = self.live_end(agent, chat_id).await {
        eprintln!("{session}: the ended session was not cleared: {}", why.message);
      }
    }
  }
}

fn target(agent: &str, chat_id: i64, run: &str) -> Target {
  Target {
    agent: agent.to_owned(),
    kind: AgentKind::Supervisor,
    run: run.to_owned(),
    chat_id: Some(chat_id),
    job_id: None,
  }
}

// The road chosen for the talk's session, where one is chosen and can answer now.
async fn named_road(ground: &Ground, pinned: &Pinned, settings: &Settings) -> Option<Road> {
  let named = settings.live_road.as_ref()?;
  let entry: crate::order::Entry =
    serde_json::from_value(serde_json::json!({ "provider": named.provider, "model": named.model })).ok()?;

  road_of(ground, pinned, Some(&entry)).await.ok()
}

// The model of the road that carries a send in a room with settings of its own, where that is not its first: the
// room's model may be one that cannot answer now, and Claude Code is then launched on the road walked to.
pub(super) async fn walked_past_first(
  ground: &Ground,
  agent: &str,
  place: &str,
) -> Result<Option<String>, Fault> {
  let kept = room_settings::at(&ground.db, agent, place)
    .await
    .map_err(|why| store_fault(why.into()))?;

  if kept.is_none() {
    return Ok(None);
  }

  let Some(pinned) = pinned(ground, agent, place).await? else { return Ok(None) };
  let taken = own_road(ground, &pinned).await.map_err(|why| fault(FaultKind::Refused, why))?;

  Ok(
    pinned
      .supervisor
      .road()
      .is_none_or(|first| first.model != taken.model)
      .then_some(taken.model),
  )
}

// The road the supervisor's own sends go out on now.
async fn own_road(ground: &Ground, pinned: &Pinned) -> Result<Road, String> {
  road_of(ground, pinned, None).await
}

async fn road_of(
  ground: &Ground,
  pinned: &Pinned,
  fixed: Option<&crate::order::Entry>,
) -> Result<Road, String> {
  let supervisor = &pinned.supervisor;

  if supervisor.road().is_none() {
    return Err(format!("{} names no road to go out on", supervisor.name));
  }

  let order = supervisor.order();
  let mut ask = Ask::of(Row::Supervisor(&supervisor.name), "chat", &order);
  let kept_as = room_settings::supply_name(&ground.db, &supervisor.name, &pinned.place)
    .await
    .map_err(|why| why.detail)?;

  ask.user = crate::supply::carrying(
    crate::supply::chosen_for(&ground.roots.data, &kept_as).as_ref(),
    crate::role_agents::carrying_of(&ground.db, &supervisor.name).await,
  );
  ask.fixed = fixed;

  let resolution = resolve(ground, &ask).await?;

  resolution.road().cloned().ok_or_else(|| resolution.sentence())
}

async fn read(db: &sea_orm::DatabaseConnection, lane: Lane<'_>) -> Result<Option<Kept>, Refusal> {
  let row = one(
    db,
    r#"SELECT "session_id", "answered_at", "road", "launch_key", "context_share"
         FROM "own_room_sessions" WHERE "session" = $1"#,
    vec![lane.session().into()],
  )
  .await?;
  let Some(row) = row else { return Ok(None) };
  let text = |column: &str| row.try_get::<Option<String>>("", column).ok().flatten();

  Ok(Some(Kept {
    held: text("session_id").filter(|session| !session.is_empty()),
    answered_at: row.try_get("", "answered_at").ok().flatten(),
    opened: text("road").and_then(|road| serde_json::from_str(&road).ok()),
    launch_key: text("launch_key"),
    context_share: row.try_get("", "context_share").ok().flatten(),
  }))
}

// The row of a session made ready and not yet answered on.
async fn opened_on(
  db: &sea_orm::DatabaseConnection,
  lane: Lane<'_>,
  opened: &Opened,
  launch_key: &str,
) -> Result<(), Refusal> {
  let road = serde_json::to_string(opened).expect("a road is written as JSON");

  written(
    db,
    r#"INSERT INTO "own_room_sessions" ("session", "agent", "chat_id", "road", "launch_key", "last_mode",
         "last_model") VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
    vec![
      lane.session().into(),
      lane.agent().into(),
      lane.reset_room().into(),
      road.into(),
      launch_key.into(),
      opened.road.provider.clone().into(),
      opened.road.model.clone().into(),
    ],
  )
  .await
  .map(drop)
  .map_err(Refusal::from)
}

async fn answered_on(
  db: &sea_orm::DatabaseConnection,
  lane: Lane<'_>,
  opened: &Opened,
  context_share: Option<f64>,
) -> Result<(), Refusal> {
  let road = serde_json::to_string(opened).expect("a road is written as JSON");

  written(
    db,
    r#"UPDATE "own_room_sessions" SET "road" = $2, "context_share" = COALESCE($3, "context_share")
         WHERE "session" = $1"#,
    vec![lane.session().into(), road.into(), context_share.into()],
  )
  .await
  .map(drop)
  .map_err(Refusal::from)
}
