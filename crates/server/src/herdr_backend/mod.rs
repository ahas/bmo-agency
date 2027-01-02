//! The herdr backend of the session contract (docs/api.md, 「Sessions」): the ten operations answered over
//! the door, the places and the lines. A worker's session is its own, one per worker, carried by the
//! worker's session send on the line a job runs on; a supervisor's session is one per room, carried by its
//! resident program on the chat line with the system prompt its settings compose; a session across rooms is
//! the one its agent's row keeps, carried by its resident program on the chat line around the room block,
//! the road and the base persona, its brain's or else the one the send's caller hands in, or by a stand-in
//! where the agent's key walks onto one; a thrown-away session, held in memory from its start to its end,
//! carries a co-work branch's sends or a runner line's, each on a fresh harness session; and a conversation
//! the caller opened, held there too, carries ordinary sends on the provider and model it names, resuming the
//! session its road keeps. A session is known by its agent and its scope — `<agent>@worker`,
//! `<agent>@<room>`, `<agent>`, `<agent>@run:<n>`, `<agent>@conversation:<n>` — and stands across the
//! generations its harness opens. A node checkout's name holds an `@` of its own (`<repository>@<node>`), so
//! the scope marker is read after the id's LAST `@`: the agent runs up to it, and only the agent may hold one,
//! since a room is a number and a marker names none.
//!
//! A send is carried whole before it answers with its end: whether the program took the words,
//! or refused them while it waits on a person, and how it ended. Its end is published as `session.changed`
//! with its start
//! and waits; a conversational send's road as `road-walked`. Words pushed into a session are offered to
//! the run its send carries, which its door takes at its next look at the working program.

mod carrying;
mod contract;
mod dispatching;
mod endings;
mod events;
mod scopes;
mod seating;

pub use contract::*;
pub use endings::*;
pub use events::*;
pub use scopes::*;
pub use seating::*;

mod first_words;
mod folds;
mod live;
mod live_ready;
mod replacement;
mod rests;
mod sends;

pub use first_words::{Missed, Said};

use carrying::SendTurn;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use agent_session::EngineError;
use agent_session::{
  Answer, Apart, Aside, Context, Conversation, Fault, FaultKind, FileUse, GateAsk, Outcome, Output,
  RoomBlock, Scope, Send, SendContext, SendEnd, Session, SessionId, Sessions, SpannedAnswer, Start, State,
  Unread, WentOut, WorkParts,
};
use indexmap::IndexMap;
use policy::fill_marks;
use policy::gate_places::GATE_PLACES;
use policy::handoff::HANDOFF;
use policy::supervisor_runner::SUPERVISOR_RUNNER;
use sea_orm::TransactionTrait;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use store::{all, one, run as written};

use crate::chat_stand_in::road_send;
use crate::control::supervisor_settings::Settings;
use crate::door::aside;
use crate::door::record::{ModelSpend, UsageSpent};
use crate::door::resident::AsideOutcome;
use crate::events::Event;
use crate::handoff::{Asking, Cause};
use crate::job_run::claude::send::{RUN_AGENT, Shows, TASK_LOCKED, WorkAsked, carry, continues};
use crate::lines::Trees;
use crate::lines::chat::{ChatLaunch, ChatRun, RoomContext, chat_run, compose_prepared, gate_run};
use crate::lines::pieces::{ComposedSend, SupervisorSend, compose, lost_session, registration_named};
use crate::places::gate_places;
use crate::places::{AgentRow, Ground, Places};
use crate::run_ledger;
use crate::run_log::lines::Line;
use crate::run_log::{AgentKind, RunLog, Target};
use crate::send_keys::KeptEnd;
use crate::session_output::{OutputWatch, Outputs};
use crate::session_questions::Questions;
use crate::supervisor_run::guard::{Spent, send_bound, spent_out};
use crate::supervisor_run::handoff::{Due, Speaker, Why, hand_over};
use crate::supervisor_run::overtaken;
use crate::supervisor_run::own_rooms::Lane;
use crate::supervisor_run::room_settings;
use crate::supervisor_run::run::{NoAnswer, Reply, Tally, let_go, run_send};
use crate::supervisor_run::sessions::{self, Harness, RoomSession, harness_road};
use crate::watches::machine::keep_worker_job;
use crate::worker_session;
use crate::worker_session::fold::{Folded, fold};
use crate::worker_session::records::{self, slot_account};
use crate::{Refusal, now_ms};

// What a worker's session is told apart by in its id, after its agent.
const WORKER: &str = "worker";

// What a thrown-away session is told apart by in its id, after its agent.
const APART: &str = "run";

// What a conversation the caller opened is told apart by in its id, after its agent.
const CONVERSATION: &str = "conversation";

/// Remembers a thrown-away session a picked-up send still runs on, with the scope its execution row names, so
/// its state answers by id until that send's end is handed back.
pub fn remember_carried(ground: &Ground, session: SessionId, agent: String, scope: Apart) {
  ground
    .carried
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .insert(session, (agent, scope));
}

/// Lets go of a carried thrown-away session as its send ends.
pub fn forget_carried(ground: &Ground, session: &SessionId) {
  ground.carried.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(session);
}

// The scope a carried thrown-away session stands on, where the pickup adopted its send.
fn carried_scope_of(ground: &Ground, id: &SessionId) -> Option<(String, Apart)> {
  ground
    .carried
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .get(id)
    .cloned()
}

/// Remembers the run of a picked-up send that hears words, until its end is handed back.
pub fn remember_picked_up(ground: &Ground, session: SessionId, run: String) {
  ground
    .picked_up
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .insert(session, run);
}

/// Lets go of a picked-up send as its run ends; another run the session stands on is left.
pub fn forget_picked_up(ground: &Ground, session: &SessionId, run: &str) {
  let mut picked_up = ground.picked_up.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

  if picked_up.get(session).is_some_and(|held| held == run) {
    picked_up.remove(session);
  }
}

fn picked_up_run_of(ground: &Ground, session: &SessionId) -> Option<String> {
  ground
    .picked_up
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .get(session)
    .cloned()
}

// The provider a send across rooms goes out on: the chat line is mapped on Claude Code alone.
const CHAT_PROVIDER: &str = "claude-code";

/// The harness session a supervisor's row keeps across rooms, where it keeps one.
pub async fn agent_session(
  db: &sea_orm::DatabaseConnection,
  agent: &str,
) -> Result<Option<String>, Refusal> {
  Ok(
    one(db, r#"SELECT "session_id" FROM "supervisors" WHERE "name" = $1"#, vec![agent.into()])
      .await?
      .and_then(|row| row.try_get::<Option<String>>("", "session_id").ok().flatten())
      .filter(|session| !session.is_empty()),
  )
}

/// The provider a supervisor's last answer went out on, where it answered: the road of the session its row
/// keeps, so a stand-in's session is resumed on the same road and never handed to another.
pub async fn agent_last_mode(
  db: &sea_orm::DatabaseConnection,
  agent: &str,
) -> Result<Option<String>, Refusal> {
  Ok(
    one(db, r#"SELECT "last_mode" FROM "supervisors" WHERE "name" = $1"#, vec![agent.into()])
      .await?
      .and_then(|row| row.try_get::<Option<String>>("", "last_mode").ok().flatten())
      .filter(|mode| !mode.is_empty()),
  )
}

/// The harness session a supervisor keeps across rooms written on its row, with the room its last send
/// answered; none lets it go.
pub async fn keep_agent_session(
  db: &sea_orm::DatabaseConnection,
  agent: &str,
  kept: Option<(&str, i64)>,
) -> Result<(), Refusal> {
  let let_go = kept.is_none();
  let (session, chat_id) =
    kept.map_or((None, None), |(session, chat_id)| (Some(session.to_owned()), Some(chat_id)));
  let transaction = db.begin().await?;

  written(
    &transaction,
    r#"UPDATE "supervisors" SET "session_id" = $2, "chat_id" = COALESCE($3, "chat_id"), "answered_at" = $4
       WHERE "name" = $1"#,
    vec![agent.into(), session.into(), chat_id.into(), (!let_go).then(now_ms).into()],
  )
  .await
  .map(drop)
  .map_err(Refusal::from)?;

  // A session let go takes nothing it had loaded into the one that replaces it.
  if let_go {
    sessions::forget_loads(&transaction, agent).await?;
  }

  transaction.commit().await?;

  Ok(())
}

/// The session contract over herdr, on the places the server stands.
/// The room a supervisor's room send is for, and whether its session names it as keeping a program of its own.
#[derive(Clone, Copy)]
struct InRoom {
  chat_id: i64,
  own: bool,
  // The room the send is spoken in: `chat_id` itself, or a room linked to an own room.
  spoken: i64,
}

pub struct HerdrSessions {
  places: Places,
  // The runs each session carries while they go, which the interrupt stops: one a session, a second send
  // refused while one goes.
  going: Mutex<HashMap<SessionId, Vec<Running>>>,
  // The sessions lent to the receiver's handoff while agency waits on it: the sends it marks as the handoff's
  // are let in, which would otherwise be refused as a second send of the session (docs/sessions.md, 「A restart
  // hands the session over」). Locked after `going` and `parked` where held with them.
  handing: Mutex<HashSet<SessionId>>,
  // The sends standing aside while the session is lent: those a handoff send displaced, and one that arrived
  // meanwhile and waits for the replacement.
  parked: Mutex<HashMap<SessionId, Vec<Running>>>,
  // What each session's send going now shows of itself to a reading of its state: what it went out on,
  // once its line is settled.
  showing: Mutex<HashMap<SessionId, WentOut>>,
  // The thrown-away sessions started and not ended, each with its agent and its scope, and the number the
  // next one is given.
  apart: Mutex<BTreeMap<SessionId, (String, Apart)>>,
  // The conversations the callers opened and have not ended, each with its agent and what it stands on,
  // and the number the next one is given.
  conversations: Mutex<BTreeMap<SessionId, (String, HeldConversation)>>,
  numbered: AtomicU64,
  // The questions the sessions' runs stand on, put to their callers.
  questions: Questions,
  // What the program saying each talk's first words stands on, by its place's key.
  first: Mutex<HashMap<String, first_words::Slot>>,
  // What each live talk's session holds composed for its next send.
  live_ready: Mutex<HashMap<SessionId, live_ready::Slot>>,
  // The sessions whose send going now hears no words pushed into it.
  deaf: Mutex<HashSet<SessionId>>,
  // What each session's sends wrote of their answers, shared with the pickup of the sends a process before
  // this one left in flight.
  outputs: Arc<Outputs>,
  // When each room's own program last carried a send, by its place's key, so one that stood idle is let go.
  own_used: Mutex<HashMap<String, Instant>>,
  // The places a live talk's start is making ready, which the clearing pass leaves to it.
  starting: Mutex<HashSet<String>>,
  // The cooled sessions judged cheaper resumed, each by the answer it was judged on and when.
  judged_resumed: Mutex<HashMap<String, (i64, i64)>>,
  // The context each room's and agent's session was left with by its last send that read one.
  left: Mutex<HashMap<SessionId, Context>>,
  // The runs cut because the slot their session was bound to was given back, each with the reason its end
  // carries.
  cut: Mutex<HashMap<String, String>>,
  // The runs this backend put a stop to, whose cancellation it takes back once their end is handed back
  // (docs/agent-control.md, 「What a cancellation reaches, and how long it stands」).
  interrupted: Mutex<HashSet<String>>,
  // The agents whose one session across rooms is being replaced now, outside any send, and the word that
  // wakes a send waiting for one of them (docs/sessions.md, 「Session replacement」).
  replacing: Mutex<HashSet<String>>,
  replaced: tokio::sync::Notify,
  // The room sessions whose owed handover is being made now, by the agent and the room, so two passes never
  // make one twice. What is owed is written down (docs/sessions.md, 「Session replacement」).
  settling_rooms: Mutex<HashSet<(String, i64)>>,
  // The rooms being moved to another number now: no send begins in one and no session of one is handed over.
  // Locked after `going` and before `settling_rooms`, wherever it is held with either.
  moving_rooms: Mutex<HashSet<i64>>,
  // The least time between two asks for the same session's handoff, in milliseconds: the policy's, unless a
  // caller paces the asks otherwise (docs/sessions.md, 「A restart hands the session over」).
  handoff_pace: AtomicU64,
  // The key of the command each role session's send going now went out under, read into its end.
  prefixes: Mutex<HashMap<SessionId, String>>,
  // This backend as the server shares it, for the work a send's end leaves to run apart from the answer.
  me: std::sync::OnceLock<std::sync::Weak<HerdrSessions>>,
}

/// One run a session carries while it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Running {
  run: String,
  // The room the run is of, where it is of one.
  room: Option<i64>,
  // Whether it is a send of the handoff the session is lent to.
  handoff: bool,
}

/// Two rooms no send begins in while this is held, as what names one is moved to the other.
pub struct RoomsHeld<'s> {
  sessions: &'s HerdrSessions,
  rooms: [i64; 2],
}

impl Drop for RoomsHeld<'_> {
  fn drop(&mut self) {
    let mut moving = self.sessions.moving_rooms();

    for room in self.rooms {
      moving.remove(&room);
    }
  }
}

/// A conversation the caller opened: what its sends go out on, the session its last answered send on a road
/// that keeps one left for the next send to resume, and the session a send that did not answer stood a
/// program on, which no send resumes and the conversation's end takes down.
#[derive(Clone, Debug)]
struct HeldConversation {
  conversation: Conversation,
  harness: Option<String>,
  unanswered: Option<String>,
}

fn fault(kind: FaultKind, message: impl Into<String>) -> Fault {
  Fault::new(kind, message)
}

fn store_fault(refusal: Refusal) -> Fault {
  fault(FaultKind::Unreachable, refusal.detail)
}

impl HerdrSessions {
  pub fn new(places: Places) -> Self {
    let outputs = places.ground.outputs.clone();

    Self {
      places,
      going: Mutex::default(),
      handing: Mutex::default(),
      parked: Mutex::default(),
      showing: Mutex::default(),
      apart: Mutex::default(),
      conversations: Mutex::default(),
      numbered: AtomicU64::new(1),
      questions: Questions::default(),
      first: Mutex::default(),
      live_ready: Mutex::default(),
      deaf: Mutex::default(),
      outputs,
      own_used: Mutex::default(),
      starting: Mutex::default(),
      judged_resumed: Mutex::default(),
      left: Mutex::default(),
      cut: Mutex::default(),
      interrupted: Mutex::default(),
      replacing: Mutex::default(),
      replaced: tokio::sync::Notify::new(),
      settling_rooms: Mutex::default(),
      moving_rooms: Mutex::default(),
      handoff_pace: AtomicU64::new(HANDOFF.again_seconds * 1000),
      prefixes: Mutex::default(),
      me: std::sync::OnceLock::new(),
    }
  }

  /// The backend behind the shared handle the server holds it by, for what its sends leave to run apart.
  pub fn shared_as(self: Arc<Self>) -> Arc<Self> {
    let _ = self.me.set(Arc::downgrade(&self));
    self.places.ground.sessions.stand(&self);
    self
  }

  /// The ground the backend's places stand on, shared.
  pub fn shared_ground(&self) -> Arc<Ground> {
    self.places.ground.clone()
  }

  /// The least time between two asks for the same session's handoff set to `every` in place of the policy's.
  pub fn pace_handoffs(&self, every: Duration) {
    self
      .handoff_pace
      .store(u64::try_from(every.as_millis()).unwrap_or(u64::MAX), Ordering::Relaxed);
  }

  // The shared handle, where the server holds one; a backend held by nothing else runs such work inline.
  fn shared(&self) -> Option<Arc<Self>> {
    self.me.get().and_then(std::sync::Weak::upgrade)
  }

  // The context an agent's resident program stands at where it carries its own sends, as its record says of its
  // last answer (docs/sessions.md, 「Session compaction」); none on any other provider.
  fn resident_context(&self, agent: &str, provider: &str) -> Option<Context> {
    if !crate::chat_stand_in::inbox_declared(provider) {
      return None;
    }

    let place = crate::lines::place::Place::of(&self.ground().roots.data, agent);
    let (carried, window) = crate::door::inbox::latest_context(&place.path)?;

    Some(Context { carried, window })
  }

  // The context a session's last send left it with, where one read it.
  fn left_of(&self, session: &SessionId) -> Option<Context> {
    self.left.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(session).copied()
  }

  // What a session's last send left, no longer what it carries once it has folded or ended.
  fn forget_left(&self, session: &SessionId) {
    self.left.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(session);
  }

  fn moving_rooms(&self) -> std::sync::MutexGuard<'_, HashSet<i64>> {
    self.moving_rooms.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  /// Two rooms held quiet for a move of one to the other (docs/api.md, 「repositories, prefix-checks and
  /// room-holdings」); refused as busy while either carries a send, one picked up across agency's restart
  /// included, has a session being handed over, or is being moved already.
  pub async fn hold_rooms(&self, from: i64, to: i64) -> Result<RoomsHeld<'_>, Fault> {
    let rooms = [from, to];
    let busy = |room: i64, why: &str| Err(fault(FaultKind::Busy, format!("the room {room} {why}")));
    let held = {
      let going = self.going();
      let parked = self.parked();
      let mut moving = self.moving_rooms();
      let settling = self.settling_rooms.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

      for room in rooms {
        if going.iter().chain(parked.iter()).any(|(session, runs)| {
          runs.iter().any(|send| send.room == Some(room))
            || (!runs.is_empty() && own_room_of(session) == Some(room))
        }) {
          return busy(room, "carries a send");
        }

        if settling.iter().any(|(_, chat_id)| *chat_id == room) {
          return busy(room, "has a session being handed over");
        }

        if moving.contains(&room) {
          return busy(room, "is being moved already");
        }
      }

      moving.extend(rooms);

      RoomsHeld {
        sessions: self,
        rooms,
      }
    };

    // A send ended in this process stands in flight until its end is written, and one a process before this one
    // sent stands nowhere else.
    let kept = crate::run_pickup::in_flight(&self.ground().db).await.map_err(store_fault)?;

    for room in rooms {
      if kept.iter().any(|send| {
        send.chat_id == Some(room) || own_room_of(&SessionId(send.session.clone())) == Some(room)
      }) {
        return busy(room, "carries a send");
      }
    }

    Ok(held)
  }

  /// What the sessions of a room moved away were left with, no longer held under ids that name no session.
  pub fn room_moved(&self, from: i64) {
    let room = Scope::Room(from.to_string());
    let own = Scope::OwnRoom(from.to_string());
    let live = Scope::LiveTalk(from.to_string());

    self
      .left
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .retain(|session, _| ![&room, &own, &live].contains(&&scope_of(session).1));
  }

  fn deaf(&self) -> std::sync::MutexGuard<'_, HashSet<SessionId>> {
    self.deaf.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  fn showing(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, WentOut>> {
    self.showing.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  /// The numbers this process gives its thrown-away sessions and conversations continued past every number a
  /// process before it gave that the store still names, so one session id never names two sessions across
  /// agency's restarts and words said to a job's session reach that job (docs/sessions.md, 「A restart hands the
  /// session over」). Run as the server starts, before any session is started.
  pub async fn number_past_kept(&self) {
    let db = &self.ground().db;
    let named = one(
      db,
      &format!(
        r#"SELECT MAX((regexp_match("id", '@(?:{APART}|{CONVERSATION}):([0-9]+)$'))[1]::bigint) AS "past"
           FROM (SELECT "session_id" AS "id" FROM "jobs" UNION ALL SELECT "session_id" FROM "job_sessions"
                 UNION ALL SELECT "session" FROM "role_slot_requests") AS "ids""#
      ),
      vec![],
    )
    .await;
    let mut past = match named {
      Ok(row) => row.and_then(|row| row.try_get::<Option<i64>>("", "past").ok().flatten()).unwrap_or(0),
      Err(why) => {
        eprintln!("agency: the session numbers given before were not read: {}", why.detail);
        0
      }
    };

    for send in crate::run_pickup::in_flight(db).await.unwrap_or_default() {
      if let Some(number) = session_number(&send.session) {
        past = past.max(number);
      }
    }

    let next = u64::try_from(past).unwrap_or(0).saturating_add(1);

    self.numbered.fetch_max(next, Ordering::Relaxed);
  }

  fn apart(&self) -> std::sync::MutexGuard<'_, BTreeMap<SessionId, (String, Apart)>> {
    self.apart.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  // The agent and scope a session's id names: a numbered session's as it was started, which one that
  // has ended or was never started names none of.
  fn scope_held(&self, id: &SessionId) -> Result<(String, Scope), Fault> {
    if is_apart(id) {
      return match self.apart().get(id) {
        Some((agent, apart)) => Ok((agent.clone(), Scope::Apart(apart.clone()))),
        None => Err(fault(FaultKind::Unknown, format!("{id} is no thrown-away session standing now"))),
      };
    }

    if is_conversation(id) {
      return match self.conversations().get(id) {
        Some((agent, held)) => Ok((agent.clone(), Scope::Conversation(held.conversation.clone()))),
        None => Err(fault(FaultKind::Unknown, format!("{id} is no conversation standing now"))),
      };
    }

    Ok(scope_of(id))
  }

  fn conversations(&self) -> std::sync::MutexGuard<'_, BTreeMap<SessionId, (String, HeldConversation)>> {
    self.conversations.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  // The agent and scope the backend holds a session under, for a route that reads or moves a session
  // whose id a numbered scope names.
  pub async fn held_scope(&self, session: &SessionId) -> Result<(String, Scope), Fault> {
    self.scope_held(session)
  }

  /// The scope a thrown-away session the pickup carries stands on, where this process adopted its send: its
  /// state is read by id until that send's end is handed back (docs/sessions.md, 「A restart hands the session
  /// over」).
  pub fn carried_scope(&self, session: &SessionId) -> Option<(String, Apart)> {
    carried_scope_of(self.ground(), session)
  }

  /// Every seated run standing: of the sessions started here and of those the pickup carries, each once.
  pub fn seated_runs(&self) -> Vec<SeatedRun> {
    let mut scopes: BTreeMap<SessionId, Apart> = self
      .ground()
      .carried
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .iter()
      .map(|(session, (_, apart))| (session.clone(), apart.clone()))
      .collect();

    scopes.extend(self.apart().iter().map(|(session, (_, apart))| (session.clone(), apart.clone())));

    scopes
      .into_iter()
      .filter_map(|(session, apart)| {
        Some(SeatedRun {
          run: self.session_run(&session),
          session,
          role: apart.role?,
          seat: apart.seat?,
          provider: apart.provider,
          model: apart.model,
          line: apart.line,
          path: apart.cwd,
        })
      })
      .collect()
  }

  fn ground(&self) -> &Ground {
    &self.places.ground
  }

  fn going(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, Vec<Running>>> {
    self.going.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  // The sessions lent to the receiver's handoff send while this process waits on it.
  fn handing(&self) -> std::sync::MutexGuard<'_, HashSet<SessionId>> {
    self.handing.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  // A session lent to the receiver's handoff no longer: the sends standing aside take it back.
  fn lent_back(&self, session: &SessionId) {
    // Held before the loan ends, so no send is admitted on a loan that is over.
    let mut going = self.going();

    self.handing().remove(session);

    if let Some(parked) = self.parked().remove(session) {
      going.entry(session.clone()).or_default().extend(parked);
    }

    if going.get(session).is_some_and(|runs| runs.is_empty()) {
      going.remove(session);
    }
  }

  // The sends standing aside, put back once the session is lent no longer.
  fn parked(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, Vec<Running>>> {
    self.parked.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  fn judged_resumed(&self) -> std::sync::MutexGuard<'_, HashMap<String, (i64, i64)>> {
    self.judged_resumed.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  // Whether a session carries a run now.
  fn in_send(&self, session: &SessionId) -> bool {
    self.going().get(session).is_some_and(|runs| !runs.is_empty())
  }

  /// The run a session carries now, none while it carries none.
  pub fn session_run(&self, session: &SessionId) -> Option<String> {
    self
      .going()
      .get(session)
      .and_then(|runs| runs.first())
      .map(|running| running.run.clone())
  }

  /// The run a session carries now, none while it carries no run.
  pub fn run_going(&self, session: &SessionId) -> Option<String> {
    self
      .going()
      .get(session)
      .and_then(|runs| runs.first())
      .map(|running| running.run.clone())
  }

  // The run of this name going in the session; a run that lent its session to the receiver's handoff stands
  // parked while it waits, and is found there too.
  fn running_run(&self, session: &SessionId, run: &str) -> Result<Running, Fault> {
    let mut runs = self.going().get(session).cloned().unwrap_or_default();

    runs.extend(self.parked().get(session).cloned().unwrap_or_default());

    runs
      .into_iter()
      .find(|running| running.run == run)
      .ok_or_else(|| fault(FaultKind::NoRun, format!("no run {run} is going in {session}")))
  }

  // Whether a stop stands over the run's own name that no other cause explains: not one this backend put to it, nor
  // one a card taken put there. A run that ended with no answer on such a stop was stopped, and is not a failure its
  // caller would send again (docs/agent-control.md, 「Stopping one from a shell」).
  async fn stopped_by_name(&self, run: &str) -> bool {
    let interrupted =
      self.interrupted.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(run);

    !interrupted
      && !crate::cards::was_taken(run)
      && crate::door::execution::cancelled(&self.ground().db, &[run]).await.unwrap_or(false)
  }

  // A stop stood over a run, which it reads wherever it stands.
  async fn stop_send(&self, running: &Running) -> Result<(), Fault> {
    let stops = crate::queue::stops::Stops::of(self.ground(), None);

    // Named before the stop is written, so a run that ends while it is written still takes it back.
    self
      .interrupted
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .insert(running.run.clone());
    stops.cancel(&running.run).await.map_err(store_fault)?;
    Ok(())
  }

  // The run words pushed into a session go to: a send picked up at the start is no run of this process's
  // sends, and takes words all the same.
  async fn run_hearing(&self, session: &SessionId) -> Result<String, Fault> {
    match self.current_run(session).await {
      Ok(running) => Ok(running.run),
      Err(fault) if fault.kind == FaultKind::NoRun => picked_up_run_of(self.ground(), session).ok_or(fault),
      Err(fault) => Err(fault),
    }
  }

  // The current run, or why nothing can act on the session: unknown session, ended run, or no run going.
  // A run that lent its session to the receiver's handoff stands parked while it waits, and is found there too.
  async fn current_run(&self, session: &SessionId) -> Result<Running, Fault> {
    if let Some(running) = self.going().get(session).and_then(|runs| runs.first()).cloned() {
      return Ok(running);
    }

    if let Some(running) = self.parked().get(session).and_then(|runs| runs.first()).cloned() {
      return Ok(running);
    }

    if self.outputs.read(session).is_some_and(|output| !output.running) {
      return Err(fault(FaultKind::RunEnded, format!("{session} has ended its run")));
    }

    let (agent, scope) = self.scope_held(session)?;

    let _ = self.admitted(&agent, &scope).await?;

    Err(fault(FaultKind::NoRun, format!("no run is going in {session}")))
  }

  /// A role session ended under whatever run it carries, as giving back the slot it is bound to ends it
  /// (docs/role-slots.md, 「The line」): each run in it cut, ending `stopped` with the reason given,
  /// waited for until it has ended — on its end, never on a span — and the session then ended.
  pub async fn end_under_runs(&self, session: &SessionId, reason: &str) -> Result<(), Fault> {
    let mut ended = self.ground().events.subscribe::<SessionChanged>();

    loop {
      let runs = self.going().get(session).cloned().unwrap_or_default();

      if runs.is_empty() {
        break;
      }

      for running in &runs {
        self
          .cut
          .lock()
          .unwrap_or_else(|poisoned| poisoned.into_inner())
          .insert(running.run.clone(), reason.to_owned());

        // The slot given back is the session's end, so its runs are stopped, never only cut; no job's
        // session is bound to a slot this way (job_end.rs).
        match self.running_run(session, &running.run) {
          Ok(running) => self.stop_send(&running).await?,
          // A run that ended between the read and the cut is no longer there to cut.
          Err(fault) if fault.kind == FaultKind::NoRun => {}
          Err(fault) => return Err(fault),
        }
      }

      while self.in_send(session) {
        match ended.next().await {
          Some(change) if change.session == session.0 && change.end.is_some() => {}
          Some(_) => continue,
          None => {
            return Err(fault(FaultKind::Busy, format!("{session} is in a run whose end cannot be heard")));
          }
        }
      }
    }

    self.end(session).await
  }

  // A run let go of its session's runs as it ends, and the words pushed into it with it.
  fn ended(&self, session: &SessionId, run: &str) {
    aside::forget(run);
    self.showing().remove(session);
    self.questions.clear(session);
    self.deaf().remove(session);

    let lending = self.handing().contains(session);
    let mut going = self.going();

    if let Some(runs) = going.get_mut(session)
      && let Some(at) = runs.iter().position(|going| going.run == run)
    {
      runs.remove(at);
    }

    // A run that lent its session ended while a run of the receiver's handoff still goes: it leaves the parked
    // runs too, so the handoff run's end hands back nothing of it to hold the session busy.
    if let Some(parked) = self.parked().get_mut(session)
      && let Some(at) = parked.iter().position(|going| going.run == run)
    {
      parked.remove(at);
    }

    // A run of the receiver's handoff ended while the session is still lent: the run that lent it waits on,
    // since the receiver may send another. Lent no longer, the waiting run takes the session back.
    if !lending && let Some(parked) = self.parked().remove(session) {
      going.entry(session.clone()).or_default().extend(parked);
    }

    if going.get(session).is_some_and(|runs| runs.is_empty()) {
      going.remove(session);
    }
  }

  // The row of the kind a session's scope stands on: a worker's a checkout's, every other a supervisor's, so two
  // rows of one name are two places. A name only the other kind holds is refused, and one no row holds unknown.
  async fn of_kind(&self, agent: &str, checkout: bool) -> Result<AgentRow, Fault> {
    let db = &self.ground().db;
    let (wanted, other) = if checkout {
      (AgentRow::checkout_named(db, agent).await, AgentRow::supervisor_named(db, agent).await)
    } else {
      (AgentRow::supervisor_named(db, agent).await, AgentRow::checkout_named(db, agent).await)
    };

    match (wanted.map_err(store_fault)?, other.map_err(store_fault)?) {
      (Some(row), _) => Ok(row),
      (None, Some(_)) if checkout => Err(fault(FaultKind::Refused, format!("{agent} is not a worker"))),
      (None, Some(_)) => Err(fault(FaultKind::Refused, format!("{agent} is not a conversational agent"))),
      (None, None) => Err(fault(FaultKind::Unknown, format!("no agent is named {agent}"))),
    }
  }

  // The agent a session is asked for, where it can hold a session at that scope.
  async fn checked(&self, agent: &str, scope: &Scope) -> Result<AgentRow, Fault> {
    let ground = self.ground();
    let row = self.of_kind(agent, matches!(scope, Scope::Worker)).await?;
    let conversational = crate::conversational::settings(&ground.db, agent).await.map_err(store_fault)?;

    match scope {
      Scope::Worker => Ok(row),
      Scope::Room(room) if conversational.is_some() => room_number(room).map(|_| row),
      Scope::Room(_) => Err(fault(FaultKind::Refused, format!("{agent} is not a conversational agent"))),
      Scope::OwnRoom(room) if conversational.is_some() => room_number(room).map(|_| row),
      Scope::OwnRoom(_) => Err(fault(FaultKind::Refused, format!("{agent} is not a conversational agent"))),
      Scope::LiveTalk(room) if conversational.is_some() => room_number(room).map(|_| row),
      Scope::LiveTalk(_) => {
        Err(fault(FaultKind::Refused, format!("{agent} is not a conversational agent")))
      }
      Scope::Agent
        if conversational
          .as_ref()
          .is_some_and(|settings| settings.scope == crate::conversational::Scope::Agent) =>
      {
        Ok(row)
      }
      Scope::Agent => Err(fault(FaultKind::Refused, format!("{agent} keeps no session across rooms"))),
      Scope::Conversation(_) if conversational.as_ref().is_some() => Ok(row),
      Scope::Conversation(_) if gate_work_key(agent) => Ok(row),
      Scope::Conversation(_) => {
        Err(fault(FaultKind::Refused, format!("{agent} is not a conversational agent")))
      }
      Scope::Apart(_) => Err(apart_refused(agent)),
    }
  }

  // The agent a session's scope stands on, where it stands on one; a thrown-away session stands on the
  // name its sends run under, which is no agent's row.
  async fn admitted(&self, agent: &str, scope: &Scope) -> Result<Option<AgentRow>, Fault> {
    match scope {
      // A role's run goes out on whichever provider its slot or its caller names, each a provider this build
      // carries and the owner has on (docs/provider-order.md, 「Whether a road can answer」).
      Scope::Apart(apart) => {
        self.provider_ready(&apart.provider).await?;

        Ok(None)
      }
      Scope::Conversation(conversation) => {
        self.provider_ready(&conversation.provider).await?;

        let row = self.of_kind(agent, false).await?;

        if crate::conversational::settings(&self.ground().db, agent)
          .await
          .map_err(store_fault)?
          .is_none()
        {
          return Err(fault(FaultKind::Refused, format!("{agent} is not a conversational agent")));
        }

        Ok(Some(row))
      }
      _ => self.checked(agent, scope).await.map(Some),
    }
  }

  // Whether the agent keeps one session across its rooms, so a room's own program goes on in a session of that
  // shape for the room alone (docs/supervisors.md, 「A room with a program of its own」).
  async fn keeps_one(&self, agent: &str) -> bool {
    crate::conversational::settings(&self.ground().db, agent)
      .await
      .ok()
      .flatten()
      .is_some_and(|settings| settings.scope == crate::conversational::Scope::Agent)
  }

  // Whether a provider is one this build carries and the owner has switched on.
  async fn provider_ready(&self, provider: &str) -> Result<(), Fault> {
    if harness_providers::provider(provider).is_none() {
      return Err(fault(FaultKind::Refused, format!("no provider named {provider} in this build")));
    }

    if !crate::control::harness::provider_enabled(&self.ground().db, provider)
      .await
      .map_err(|why| fault(FaultKind::Refused, why.error))?
    {
      return Err(fault(FaultKind::Refused, format!("{provider} is switched off")));
    }

    Ok(())
  }

  // The supervisor's session in the room its send goes on in: the one it holds, or a new generation where it
  // holds none, where the harness session it holds was opened on another provider or model or stands on a
  // place its registration no longer has.
  async fn room_session(
    &self,
    agent: &str,
    chat_id: i64,
    provider: &'static dyn harness_providers::Provider,
    model: &str,
  ) -> Result<RoomSession, Refusal> {
    let ground = self.ground();
    let db = &ground.db;
    let Some(held) = sessions::session(db, agent, chat_id).await? else {
      return sessions::open_generation(db, agent, chat_id).await;
    };
    let moved = match &held.harness {
      None => false,
      Some(harness) => harness_moved(ground, harness, provider, model).await,
    };
    if moved { sessions::open_generation(db, agent, chat_id).await } else { Ok(held) }
  }

  // What a supervisor's run spent is its own: its last answer written and its usage published.
  async fn record_usage(&self, agent: &str, reply: &Reply, run: &str) {
    self.record_usage_on(Lane::Main(agent), reply, run).await;
  }

  // What a run on a lane spent: its last answer written on that lane, and its usage published as the
  // supervisor's.
  async fn record_usage_on(&self, lane: Lane<'_>, reply: &Reply, run: &str) {
    let ground = self.ground();
    let agent = lane.agent();

    if let Err(why) = lane
      .note_answer(&ground.db, &reply.mode, Some(&reply.model), reply.effort.as_deref())
      .await
    {
      eprintln!("supervisor {agent}: its last answer was not written: {}", why.detail);
    }

    let account = slot_account(&reply.mode, reply.account.as_deref());

    if let Some(spent) =
      UsageSpent::of(agent, Some(run), now_ms() / 1000, &reply.spend, |_| account.clone())
    {
      ground.events.publish(spent);
    }
  }
}

/// The backend shared by the routes that answer the contract.
pub type Shared = Arc<HerdrSessions>;

/// The shared backend a ground's places carry sessions through, once one stands: work a send's end leaves to go
/// on after the caller that sent it is gone reaches it here. Every clone is the one stand; the latest backend
/// shared on the ground stands in it.
#[derive(Clone, Default)]
pub struct SessionsStand(Arc<std::sync::RwLock<std::sync::Weak<HerdrSessions>>>);

impl SessionsStand {
  /// The backend standing from now on.
  pub fn stand(&self, sessions: &Arc<HerdrSessions>) {
    *self.0.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::downgrade(sessions);
  }

  /// The backend standing, where one does.
  pub fn shared(&self) -> Option<Shared> {
    self.0.read().unwrap_or_else(std::sync::PoisonError::into_inner).upgrade()
  }

  /// The seated runs of the backend standing, none where none does.
  pub fn seated_runs(&self) -> Vec<SeatedRun> {
    self.shared().map(|sessions| sessions.seated_runs()).unwrap_or_default()
  }
}

// What a send to a `<repository>@worker` address is answered: no session stands there.
fn no_worker_scope(session: &SessionId) -> Fault {
  fault(
    FaultKind::Unknown,
    format!("{session} is no session: {}", crate::control::session_ops::WORKER_RETIRED),
  )
}
