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

mod folds;
mod replacement;
mod sends;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use agent_session::EngineError;
use agent_session::{
  Answer, Apart, Aside, Context, Conversation, Fault, FaultKind, GateAsk, Outcome, Output, RoomBlock,
  Scope, Send, SendContext, SendEnd, Session, SessionId, Sessions, SpannedAnswer, Start, State, WentOut,
  WorkParts,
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
use crate::lines::chat::{ChatLaunch, RoomContext, compose_prepared, compose_send, gate_run};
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

/// An open role session that stands on a seat of its role and holds no slot (docs/role-agents.md, 「When an agent
/// is busy」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatedRun {
  pub session: SessionId,
  pub role: String,
  pub seat: String,
  pub provider: String,
  pub model: String,
  pub line: Option<String>,
  pub path: String,
  /// The run going in it, none between runs.
  pub run: Option<String>,
}

/// A session changed: a send began, the run's wait began, changed or cleared, or the run ended
/// (docs/api.md, 「sessions」): the session, the run, when it happened, the wait where one stands, and the
/// end where the run ended.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionChanged {
  pub session: String,
  pub run: String,
  pub at: i64,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub waiting: Option<agent_session::Waiting>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub end: Option<SendEnd>,
}

impl Event for SessionChanged {
  const NAME: &'static str = "session.changed";
}

/// A session's system prompt changed, as the send that sent the changed prompt records it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemPromptChanged {
  pub session: String,
  pub run: String,
}

impl Event for SystemPromptChanged {
  const NAME: &'static str = "system-prompt-changed";
}

/// The road a conversational send walked (docs/run-records.md, 「The roads a send walked」): its stage, the
/// room and the run, the provider and model it went out on, how it ended, how long it held the run, its
/// tokens summed over the models that answered — none where it reported none — and how full the session's
/// window stood after it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoadWalked {
  pub stage: String,
  pub chat_id: i64,
  pub run: String,
  pub provider: String,
  pub model: String,
  pub outcome: &'static str,
  pub ms: i64,
  pub input_tokens: Option<i64>,
  pub output_tokens: Option<i64>,
  pub cache_read_tokens: Option<i64>,
  pub cache_write_tokens: Option<i64>,
  pub context_ratio: Option<f64>,
}

impl Event for RoadWalked {
  const NAME: &'static str = "road-walked";
}

impl RoadWalked {
  /// The road a send that came to no answer walked from `started`.
  pub fn unanswered(chat_id: i64, run: &str, provider: &str, model: &str, started: Instant) -> Self {
    Self::of(chat_id, run, provider, model, false, started, &[], None)
  }

  /// The road a send walked from `started`, its tokens added over what each model reported.
  #[allow(clippy::too_many_arguments)]
  pub fn of(
    chat_id: i64,
    run: &str,
    provider: &str,
    model: &str,
    answered: bool,
    started: Instant,
    spend: &[ModelSpend],
    context_ratio: Option<f64>,
  ) -> Self {
    let sum = |pick: fn(&ModelSpend) -> Option<i64>| spend.iter().map(pick).fold(None, run_ledger::added);

    Self {
      stage: "chat".to_owned(),
      chat_id,
      run: run.to_owned(),
      provider: provider.to_owned(),
      model: model.to_owned(),
      outcome: if answered { "answered" } else { "error" },
      ms: i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX),
      input_tokens: sum(|one| one.input_tokens),
      output_tokens: sum(|one| one.output_tokens),
      cache_read_tokens: sum(|one| one.cache_read_tokens),
      cache_write_tokens: sum(|one| one.cache_write_tokens),
      context_ratio,
    }
  }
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
  // The sessions whose send going now hears no words pushed into it.
  deaf: Mutex<HashSet<SessionId>>,
  // What each session's sends wrote of their answers, shared with the pickup of the sends a process before
  // this one left in flight.
  outputs: Arc<Outputs>,
  // When each room's own program last carried a send, by its place's key, so one that stood idle is let go.
  own_used: Mutex<HashMap<String, Instant>>,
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

/// A conversation the caller opened: what its sends go out on, and the session its last answered send on
/// a road that keeps one left for the next send to resume.
#[derive(Clone, Debug)]
struct HeldConversation {
  conversation: Conversation,
  harness: Option<String>,
}

fn fault(kind: FaultKind, message: impl Into<String>) -> Fault {
  Fault::new(kind, message)
}

fn store_fault(refusal: Refusal) -> Fault {
  fault(FaultKind::Unreachable, refusal.detail)
}

/// The millisecond a chat send's run name carries, never handed out twice in this process: everything a run
/// keeps is keyed by that name.
pub fn run_stamp() -> i64 {
  static LAST: AtomicI64 = AtomicI64::new(0);

  let now = now_ms();
  let next = |last: i64| now.max(last + 1);

  next(
    LAST
      .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |last| Some(next(last)))
      .unwrap_or_else(|last| last),
  )
}

/// A session's id: its agent and its scope. A thrown-away session has none to name here, since its id
/// carries the number the backend gives it as it starts (`apart_id`).
pub fn id_of(agent: &str, scope: &Scope) -> Option<SessionId> {
  let id = match scope {
    Scope::Agent => agent.to_owned(),
    Scope::Room(room) => format!("{agent}@{room}"),
    Scope::OwnRoom(room) => crate::supervisor_run::own_rooms::session_id(agent, room),
    Scope::Worker => format!("{agent}@{WORKER}"),
    Scope::Apart(_) | Scope::Conversation(_) => return None,
  };

  Some(SessionId(id))
}

// A session the list names, where its scope gives it an id.
fn listed(agent: String, scope: Scope) -> Option<Session> {
  id_of(&agent, &scope).map(|id| Session { id, agent, scope })
}

/// The key of the place a supervisor's send of `scope` goes on in: a room's own place for a room with a program
/// of its own, the supervisor's main place for every other.
pub fn program_place(agent: &str, scope: &Scope) -> String {
  match scope {
    Scope::OwnRoom(room) => crate::supervisor_run::own_rooms::place_key(agent, room),
    _ => agent.to_owned(),
  }
}

/// The agent and scope a session's id names. The scope marker stands after the last `@`, since a node
/// checkout's agent name holds one of its own and a room's id never does.
pub fn scope_of(id: &SessionId) -> (String, Scope) {
  match id.0.rsplit_once('@') {
    None => (id.0.clone(), Scope::Agent),
    Some((agent, WORKER)) => (agent.to_owned(), Scope::Worker),
    Some((agent, marker)) => match crate::supervisor_run::own_rooms::room_marked(marker) {
      Some(room) => (agent.to_owned(), Scope::OwnRoom(room.to_owned())),
      None => (agent.to_owned(), Scope::Room(marker.to_owned())),
    },
  }
}

/// The context a worker's session record kept of its last answered send: the tokens it carried, against
/// the window they filled at the share they filled it; none where its record keeps neither, or its share
/// reads as nothing.
pub fn carried_of(tokens: Option<i64>, ratio: Option<f64>) -> Option<Context> {
  let (tokens, ratio) = (tokens?, ratio?);
  let carried = u64::try_from(tokens).ok()?;

  (ratio > 0.0).then(|| Context {
    carried,
    window: (carried as f64 / ratio).round() as u64,
  })
}

// What a session's job send shows of itself to a reading of the session while it goes.
struct Showing<'s> {
  sessions: &'s HerdrSessions,
  session: &'s SessionId,
}

impl Shows for Showing<'_> {
  fn went_out(&self, went_out: &WentOut) {
    self.sessions.showing().insert(self.session.clone(), went_out.clone());
    self.sessions.outputs.attempted(self.session);
  }

  fn wrote(&self, texts: &[String]) {
    self.sessions.outputs.wrote(self.session, texts);
  }
}

/// Whether words pushed into a session reach the send it carries: a job's send says so in its work parts,
/// and every other send hears them.
pub fn hears_words(work: Option<&WorkParts>) -> bool {
  work.is_none_or(|work| work.hears_words)
}

/// The id a thrown-away session is started under: its agent and the number the backend gave it.
pub fn apart_id(agent: &str, number: u64) -> SessionId {
  SessionId(format!("{agent}@{APART}:{number}"))
}

/// Whether a session's id names a thrown-away session.
pub fn is_apart(id: &SessionId) -> bool {
  numbered_scope(id, APART)
}

/// The id a conversation the caller opened is started under: its agent and the number the backend gave
/// it.
pub fn conversation_id(agent: &str, number: u64) -> SessionId {
  SessionId(format!("{agent}@{CONVERSATION}:{number}"))
}

/// Whether a session's id names a conversation the caller opened.
pub fn is_conversation(id: &SessionId) -> bool {
  numbered_scope(id, CONVERSATION)
}

// The number a thrown-away session's or a conversation's id was given: read after the id's last `@`, where
// the marker stands even when the agent is a node checkout's `base@node`.
fn session_number(id: &str) -> Option<i64> {
  let (_, scope) = id.rsplit_once('@')?;
  let number = scope
    .strip_prefix(APART)
    .or_else(|| scope.strip_prefix(CONVERSATION))?
    .strip_prefix(':')?;

  number.parse().ok()
}

// Whether a session's id names a numbered session of the scope word given, its marker read after the last `@`.
fn numbered_scope(id: &SessionId, word: &str) -> bool {
  id.0
    .rsplit_once('@')
    .and_then(|(_, scope)| scope.strip_prefix(word))
    .is_some_and(|rest| rest.strip_prefix(':').is_some_and(|number| number.parse::<u64>().is_ok()))
}

// Whether a role's session's sends go into a place of its own: every road but Claude Code's own, whose runs
// each stand in a pane of their own (docs/api.md, 「sessions」).
fn in_places(apart: &Apart) -> bool {
  apart.provider != worker_session::PROVIDER
}

// A thrown-away session asked of what is no thrown-away session's to answer.
fn apart_refused(agent: &str) -> Fault {
  fault(FaultKind::Refused, format!("{agent}: a thrown-away session keeps no agent's row"))
}

/// Where a role's run in a place of its own goes, as `apart_opens` settles it for one send.
pub struct ApartOpens {
  /// The session the send goes on, where a caller named one or the key's kept one stands; none goes on a
  /// session of its own.
  pub resume: Option<String>,
  /// The words the send goes out with where the session `resume` names stands on no record its road can
  /// read. They answer for the session the start named, never for one a send named in its place.
  pub instead: Option<String>,
  /// The key the run's answer is kept under, where its role keeps sessions and its send's word lets a
  /// session be kept.
  pub key: Option<crate::apart_sessions::SessionKey>,
}

/// Settle one send of a role's run in a place of its own: the session it goes on and the key its answer is
/// kept under (docs/sessions.md, 「A role's session」). The send's own word about its session wins over the
/// start's naming: a send asked `fresh` takes no kept session and is given no key, so it leaves no session a
/// later run of that key resumes; a send naming a session goes on that one alone, taking none of the keeps;
/// `auto`, or none, goes on the session the start named, else the valid one kept for the role at its folder
/// on this provider and model, unless the start opened fresh — a job's first send, which the job's later
/// sends continue.
pub async fn apart_opens(
  ground: &Ground,
  session: &SessionId,
  role: &str,
  apart: &Apart,
  work: &WorkParts,
  composed: &crate::lines::role::RoleLine,
) -> ApartOpens {
  let goes =
    crate::apart_sessions::goes(&work.resume, apart.resume.clone(), apart.resume_else.clone(), apart.fresh);
  let key = if (goes.takes_kept || goes.keeps_after)
    && crate::apart_sessions::setting(&ground.db, role, &composed.cwd).await.keeps()
  {
    Some(crate::apart_sessions::SessionKey {
      agent: crate::apart_sessions::agent_at(&ground.db, role, &composed.cwd).await,
      role: role.to_owned(),
      path: composed.cwd.clone(),
      provider: apart.provider.clone(),
      model: apart.model.clone(),
      effort: composed.effort.clone(),
      account: None,
      command: crate::apart_sessions::key_of(
        composed.line,
        &composed.cwd,
        &composed.system_path,
        &composed.mcp_config,
        &composed.tools_allowed,
      ),
    })
  } else {
    None
  };
  let resume = match (&goes.named, &key) {
    (Some(named), _) => Some(named.clone()),
    (None, Some(key)) if goes.takes_kept => {
      crate::apart_sessions::take(&ground.db, key, now_ms()).await.unwrap_or_else(|why| {
        eprintln!("{session}: its kept session could not be read, so it opens a new one: {why:?}");
        None
      })
    }
    (None, _) => None,
  };

  ApartOpens {
    resume,
    instead: goes.instead,
    key,
  }
}

// A room's id as the store keeps it.
fn room_number(room: &str) -> Result<i64, Fault> {
  room
    .parse()
    .map_err(|_| fault(FaultKind::Refused, format!("{room} is not a room's id")))
}

// What a supervisor's row holds that its send reads: who it is, its order, its prompts and its threshold.
struct Pinned {
  speaker: Speaker,
  supervisor: crate::supervisors::Supervisor,
  prompts: Option<String>,
}

async fn pinned(ground: &Ground, agent: &str) -> Result<Option<Pinned>, Fault> {
  let held = crate::supervisors::named(&ground.db, agent)
    .await
    .map_err(|why| store_fault(why.into()))?;
  let Some(supervisor) = held else { return Ok(None) };

  Ok(Some(Pinned {
    speaker: Speaker {
      name: agent.to_owned(),
      label: supervisor.label.clone(),
      pinned_model: None,
    },
    prompts: supervisor.prompts.clone(),
    supervisor,
  }))
}

// A supervisor's send carried on the supply its road takes (docs/supply.md): a person's supervisor asks its
// source first and fails with the one sentence where none is left; a reserved source is metered while the send
// goes, the send cancelled once it ran out, and settled as it ends. The deployment's own supervisors go out as
// they always went, their source kept on the ledger's run.
async fn supplied_send<F>(
  ground: &Ground,
  agent: &str,
  room: Option<i64>,
  run: &str,
  ledger: Option<i64>,
  send: F,
) -> Result<Came, Fault>
where
  F: std::future::Future<Output = Result<Came, Fault>> + Unpin,
{
  use crate::supply::meter::Reading;

  let supervisor = crate::supervisors::named(&ground.db, agent).await.ok().flatten();
  let Some((supervisor, road)) =
    supervisor.and_then(|supervisor| supervisor.road().map(|road| (supervisor, road)))
  else {
    return send.await;
  };
  let asked = crate::supply::Asked {
    kind: crate::supply::Kind::Send,
    id: ledger.unwrap_or_else(now_ms),
    agent,
    account: crate::supply::payer_of_supervisor(&supervisor),
    provider: &road.provider,
    model: &road.model,
    credential: road.account.as_deref(),
    job: None,
    supervisor: Some(agent),
    room,
  };
  let supplying = Supplying {
    kept_as: agent,
    owner: supervisor.owner_account,
    told: crate::supply::told::Told {
      supervisor: Some(agent.to_owned()),
      room,
    },
    run,
    ledger,
  };
  let chosen = match supplying.choose(ground, &asked).await {
    Ok(chosen) => chosen,
    Err(sentence) => return Ok(Came::Failed(sentence, None)),
  };
  let claude = road.provider == "claude-code";

  supplying
    .carry(
      ground,
      chosen,
      &asked,
      |since| match claude {
        true => Reading::StatusLine {
          place: ground.roots.place(agent),
          since,
        },
        false => Reading::Gateway {
          run: agent.to_owned(),
          since,
        },
      },
      send,
    )
    .await
}

// A role session's send that stands on a person's seat, carried on the supply its road takes as a supervisor's
// send is (docs/supply.md, 「Choosing a source as a run starts」): the choice is kept under the seat's name, so two
// people's runs of one role never read each other's. A send no person's seat stands behind, and a job's send,
// which chose its own as it began, go as they went.
#[allow(clippy::too_many_arguments)]
async fn seat_send<F>(
  ground: &Ground,
  seat: &crate::role_agents::RoleAgent,
  apart: &Apart,
  agent: &str,
  session: &SessionId,
  run: &str,
  ledger: Option<i64>,
  send: F,
) -> Result<Came, Fault>
where
  F: std::future::Future<Output = Result<Came, Fault>> + Unpin,
{
  use crate::supply::meter::Reading;

  let Some(owner) = seat.owner_account.filter(|_| seat.owner_unit.is_none()) else {
    return send.await;
  };
  let asked = crate::supply::Asked {
    kind: crate::supply::Kind::Send,
    id: ledger.unwrap_or_else(now_ms),
    agent: &seat.name,
    account: Some(owner),
    provider: &apart.provider,
    model: &apart.model,
    credential: None,
    job: None,
    supervisor: None,
    room: None,
  };
  let supplying = Supplying {
    kept_as: &seat.name,
    owner: Some(owner),
    told: crate::supply::told::Told {
      supervisor: None,
      room: None,
    },
    run,
    ledger,
  };
  let chosen = match supplying.choose(ground, &asked).await {
    Ok(chosen) => chosen,
    Err(sentence) => return Ok(Came::Failed(sentence, None)),
  };
  let claude = apart.provider == "claude-code";

  supplying
    .carry(
      ground,
      chosen,
      &asked,
      |since| match claude {
        true => Reading::StatusLine {
          place: ground.roots.place(&crate::apart_places::place_name(session)),
          since,
        },
        false => Reading::Gateway {
          run: agent.to_owned(),
          since,
        },
      },
      send,
    )
    .await
}

// Whom a send's supply is chosen for and what it is kept and told under.
struct Supplying<'a> {
  // The name the choice is kept under, which the send's own program reads it by.
  kept_as: &'a str,
  owner: Option<i64>,
  told: crate::supply::told::Told,
  run: &'a str,
  ledger: Option<i64>,
}

impl Supplying<'_> {
  // The source the send goes out on, or the one sentence that says why none is left, told once.
  async fn choose(
    &self,
    ground: &Ground,
    asked: &crate::supply::Asked<'_>,
  ) -> Result<crate::supply::Chosen, String> {
    match crate::supply::choose(ground, asked).await {
      Ok(crate::supply::Choice::Go(chosen)) => Ok(chosen),
      Ok(crate::supply::Choice::Closed(closed)) => {
        crate::supply::told::closed(
          ground,
          self.run,
          self.owner,
          None,
          asked.provider,
          asked.model,
          &self.told,
          &closed,
        )
        .await;
        Err(closed.sentence)
      }
      Err(refused) => Err(refused.detail),
    }
  }

  // The send carried on the source chosen for it: the choice kept, a reserved source metered while the send goes
  // and the send cancelled once it ran out, settled as it ends.
  async fn carry<F>(
    &self,
    ground: &Ground,
    chosen: crate::supply::Chosen,
    asked: &crate::supply::Asked<'_>,
    reading: impl FnOnce(i64) -> crate::supply::meter::Reading,
    send: F,
  ) -> Result<Came, Fault>
  where
    F: std::future::Future<Output = Result<Came, Fault>> + Unpin,
  {
    use crate::supply::meter;

    let (run, room) = (self.run, self.told.room);

    crate::supply::settle_choice(ground, self.kept_as, &chosen, None, &self.told).await;

    if let Some(ledger) = self.ledger
      && let Err(why) = run_ledger::mark_supply(&ground.db, ledger, chosen.source.word()).await
    {
      eprintln!("{run}: its supply source was not kept: {why}");
    }

    let Some(shared) = meter::metered(&chosen, reading(now_ms()), self.kept_as, None, room) else {
      return send.await;
    };
    let watch = meter::watch(ground, shared.clone());

    let mut send = send;
    let watch = Box::pin(watch);

    tokio::pin!(watch);

    let came = tokio::select! {
      came = &mut send => came,
      closed = &mut watch => {
        let _ = crate::queue::stops::Stops::of(ground, None).cancel(run).await;
        let came = send.await;

        crate::supply::told::closed(
          ground,
          run,
          self.owner,
          None,
          asked.provider,
          asked.model,
          &self.told,
          &closed,
        )
        .await;
        came.map(|_| Came::Failed(closed.sentence, None))
      }
    };

    if let Err(why) = meter::finish(ground, &shared).await {
      eprintln!("{run}: its supply reservation was not settled: {why}");
    }

    came
  }
}

// The seat a role's send goes out as: that of the slot its session was started on, or the one its start named
// outright.
pub(crate) async fn send_seat<C: sea_orm::ConnectionTrait>(
  db: &C,
  session: &SessionId,
  apart: &Apart,
) -> Result<Option<String>, store::Fault> {
  match crate::role_agents::session_seat(db, &session.0).await {
    Ok(None) => Ok(apart.seat.clone()),
    read => read,
  }
}

/// A role session's send that its provider would not answer leaves its road blocked for the span the
/// failure's kind holds, so the next run asked of that road is carried elsewhere while the provider cannot
/// answer (`docs/provider-order.md`, 「A road that fails」). Where the send went out on a person's own source,
/// a refused credential or a limit met is that source's to wait for: the run takes its next source, and the
/// road stands open for every other run (`docs/supply.md`, 「Running out mid-send」). A send that failed for
/// anything else, its own request refused for its shape or the work having nothing to say, blocks nothing.
pub async fn left_blocked(
  ground: &Ground,
  agent: &str,
  session: &SessionId,
  apart: &Apart,
  run: &str,
  end: &SendEnd,
) {
  use crate::road::{BlockKind, Road};

  let Some(stopped) = crate::road::stopped_answering(end, run) else {
    return;
  };
  let road = Road {
    provider: apart.provider.clone(),
    model: apart.model.clone(),
    account: None,
  };
  let seat = send_seat(&ground.db, session, apart).await.ok().flatten();
  let holder = seat.unwrap_or_else(|| {
    crate::apart_places::session_agent(&ground.roots.data, agent).unwrap_or_else(|| agent.to_owned())
  });
  let on_own_source = crate::supply::chosen_for(&ground.roots.data, &holder)
    .is_some_and(|chosen| chosen.source.is_persons_own());

  if on_own_source && BlockKind::of_words(&stopped).is_some_and(|kind| kind.is_credential()) {
    eprintln!("{run}: {} refused its own source, so its road stands open", road.words());
    return;
  }

  if let Some(kind) = crate::road::leave(ground, &road, &stopped).await {
    eprintln!("{run}: its road {} left blocked for its {}", road.words(), kind.word());
  }
}

// The provider and model a supervisor's send goes out on: its one road, where the road's provider has quota
// left and can answer now (docs/supervisors.md, 「Where a supervisor's send runs」). A road that cannot
// take the send fails it with the sentence that says why: nothing stands in and nothing waits.
async fn choice_of(
  ground: &Ground,
  pinned: &Pinned,
) -> Result<(&'static dyn harness_providers::Provider, String), String> {
  let supervisor = &pinned.supervisor;

  if supervisor.road().is_none() {
    return Err(format!("{} names no road to go out on", supervisor.name));
  }

  let order = supervisor.order();
  let mut ask = crate::road::Ask::of(crate::road::Row::Supervisor(&supervisor.name), "chat", &order);

  // A supervisor walks the logins its supply took, its owner's otherwise.
  ask.user = crate::supply::carrying(
    crate::supply::chosen_for(&ground.roots.data, &supervisor.name).as_ref(),
    crate::role_agents::carrying_of(&ground.db, &supervisor.name).await,
  );
  let resolution = crate::road::resolve(ground, &ask).await?;
  let Some(road) = resolution.road() else {
    return Err(resolution.sentence());
  };
  let provider = harness_providers::provider(&road.provider)
    .ok_or_else(|| format!("{} is no provider of this build", road.provider))?;

  Ok((provider, road.model.clone()))
}

// Whether a room's harness session stands on another road than the one its supervisor answers on now: another
// provider or model, or a place its registration no longer holds.
async fn harness_moved(
  ground: &Ground,
  harness: &Harness,
  provider: &dyn harness_providers::Provider,
  model: &str,
) -> bool {
  harness.road != harness_road(provider.name(), model)
    || match (&harness.placement, provider.not_registered()) {
      (Some(node), Some(_)) => registration_named(ground, model)
        .await
        .map(|held| !held.holds_node(node))
        .unwrap_or(false),
      _ => false,
    }
}

// The system prompt a supervisor's settings compose, out of the documents of the tree the process runs, for
// the provider and model it answers on, with the layers its account's standing and the delegation chain give it
// (docs/prompt-layers.md).
async fn system_of(
  ground: &Ground,
  pinned: &Pinned,
  settings: &Settings,
  provider: &dyn harness_providers::Provider,
  model: &str,
) -> Result<String, String> {
  let chosen = one(
    &ground.db,
    "SELECT p.text FROM agent_base_prompts c JOIN base_prompts p ON p.name = c.prompt WHERE c.agent = $1",
    vec![pinned.speaker.name.clone().into()],
  )
  .await
  .map_err(|why| why.detail)?
  .and_then(|row| row.try_get::<String>("", "text").ok());
  let base = chosen.map(|text| harness_machine::supervisor_prompt::Base {
    text,
    model: model.to_owned(),
  });
  let roots = harness_machine::supervisor_prompt::Roots {
    assets: ground.code_root(),
    data: ground.roots.data.clone(),
  };
  let call_names = pinned.supervisor.call_names();
  let supervisor = harness_machine::supervisor_prompt::Supervisor {
    name: &pinned.speaker.name,
    label: pinned.supervisor.label.as_deref(),
    call_names: &call_names,
    prompts: pinned.prompts.as_deref(),
  };

  let layers = crate::prompt_layers::of(
    &ground.db,
    &crate::apps::service(ground),
    pinned.supervisor.owner_account,
    pinned.supervisor.serves_platform,
  )
  .await?;

  let owner = crate::outbox::Receiver::owner_for_prompt(ground.env()).await;

  harness_machine::supervisor_prompt::system(
    &roots,
    supervisor,
    &settings.composition(owner),
    base.as_ref(),
    crate::lines::pieces::takes_harness(provider.name()),
    &layers,
  )
  .map_err(|why| why.to_string())
  .map(|system| (system, pinned.supervisor.owner_account))
  .map(|(system, account)| match account {
    Some(account) => format!("{}\n{system}", crate::supervisors::account_mark(account)),
    None => system,
  })
}

// The generation settings a supervisor's row holds, in the order they were saved.
fn generation_of(settings: &Settings) -> IndexMap<String, Value> {
  settings
    .generation()
    .iter()
    .filter(|(_, value)| value.is_number() || value.is_boolean())
    .map(|(name, value)| (name.clone(), value.clone()))
    .collect()
}

// What a send on a session came to, before it is published: a failure carries why, and the engine's error
// where its engine ended the send with one.
enum Came {
  /// The answer, with what the send spent where its road reported it, the context it left where it read,
  /// each send's answer it was built from where its road read them, and whether the program compacted the
  /// session while it went.
  Answered(String, Option<run_ledger::Spent>, Option<Context>, Vec<SpannedAnswer>, bool),
  Stopped,
  Failed(String, Option<EngineError>),
  /// A job's send, whose end is read whole where it is carried.
  Ended(Box<SendEnd>),
  /// A send put back to its caller before anything went in: the session it names was opened under another
  /// command than the send's.
  Back,
}

impl Came {
  // A run's answer as a send on a session came to it.
  fn answered(reply: &Reply) -> Self {
    Self::Answered(
      reply.text.clone(),
      spent_of(&reply.spend),
      left(reply),
      reply.answers.clone(),
      reply.compacted,
    )
  }

  // The send's end under the run it went out as. A send whose program compacted its session says so, so its
  // caller lets go of what it recorded the session as holding (docs/sessions.md, 「Session compaction」).
  fn end(self, run: &str) -> SendEnd {
    match self {
      Self::Answered(text, _, _, answers, compacted) => SendEnd {
        compacted,
        ..SendEnd::answered_of(run, text, answers)
      },
      Self::Stopped => SendEnd::of(run, Outcome::Stopped),
      Self::Failed(why, engine) => SendEnd::failed(run, why, engine),
      Self::Ended(end) => *end,
      Self::Back => SendEnd::of(run, Outcome::Reprepared),
    }
  }

  // What the send spent, read off the answer where it carried it and off a job's end where that did.
  fn spent(&self) -> Option<run_ledger::Spent> {
    match self {
      Self::Answered(_, spent, _, _, _) => *spent,
      Self::Ended(end) => send_spent(end),
      _ => None,
    }
  }

  // The context the send left, where its answer read it.
  fn context(&self) -> Option<Context> {
    match self {
      Self::Answered(_, _, context, _, _) => *context,
      Self::Ended(end) => end
        .reply
        .as_ref()
        .and_then(|reply| carried_of(reply.context_tokens, reply.context_ratio)),
      _ => None,
    }
  }
}

// The context a supervisor run's answer left.
fn left(reply: &Reply) -> Option<Context> {
  carried_of(reply.context_tokens, reply.context_ratio)
}

/// What a send's models spent, each figure summed over them and none where none of them reported that kind;
/// none at all where they reported nothing.
pub fn spent_of(spend: &[ModelSpend]) -> Option<run_ledger::Spent> {
  (!spend.is_empty()).then(|| {
    spend.iter().fold(run_ledger::Spent::default(), |sum, one| run_ledger::Spent {
      input_tokens: run_ledger::added(sum.input_tokens, one.input_tokens),
      output_tokens: run_ledger::added(sum.output_tokens, one.output_tokens),
      cache_read_tokens: run_ledger::added(sum.cache_read_tokens, one.cache_read_tokens),
      cache_write_tokens: run_ledger::added(sum.cache_write_tokens, one.cache_write_tokens),
      cost_micros: sum.cost_micros + crate::supply::reservations::micros(one.cost),
    })
  })
}

/// The word a send's end goes by: an answer and a send put back go by their outcome; any other by the
/// ending the door's last send under its send came to, where one went through it and did not answer, else
/// by its outcome.
pub fn ending_of(end: &SendEnd) -> &'static str {
  let outcome = match end.outcome {
    Outcome::Answered => "answered",
    Outcome::Blocked => "blocked",
    Outcome::Stopped => "stopped",
    Outcome::Failed => "failed",
    Outcome::Reprepared => "reprepared",
  };

  match end.outcome {
    Outcome::Answered | Outcome::Reprepared => outcome,
    _ => match crate::door::liveness::door_ending() {
      Some("answered") | None => outcome,
      Some(word) => word,
    },
  }
}

/// Why a run came to no answer, and the engine's error where its engine ended it with one.
pub fn failure_of(no: NoAnswer) -> (String, Option<EngineError>) {
  match no {
    NoAnswer::Errored { error, kind } => (error, Some(EngineError { kind })),
    NoAnswer::Cut(why) | NoAnswer::Stopped(why) | NoAnswer::Failed(why) | NoAnswer::Unsubmitted(why) => {
      (why, None)
    }
    NoAnswer::Overtaken => ("the supervisor's reset overtook the send".to_owned(), None),
  }
}

// Whether an agent's name is a gate work key: a gate's conversation carries the caller's whole system prompt.
fn gate_work_key(agent: &str) -> bool {
  policy::work_keys::WORK_KEYS
    .profile(agent)
    .is_some_and(|profile| profile.kind == "gate")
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
      deaf: Mutex::default(),
      outputs,
      own_used: Mutex::default(),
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
        if going.values().chain(parked.values()).flatten().any(|send| send.room == Some(room)) {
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
      if kept.iter().any(|send| send.chat_id == Some(room)) {
        return busy(room, "carries a send");
      }
    }

    Ok(held)
  }

  /// What the sessions of a room moved away were left with, no longer held under ids that name no session.
  pub fn room_moved(&self, from: i64) {
    let room = Scope::Room(from.to_string());
    let own = Scope::OwnRoom(from.to_string());

    self
      .left
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .retain(|session, _| ![&room, &own].contains(&&scope_of(session).1));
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

  // A room's and a supervisor's words with the room files they name laid on the node the supervisor stands on,
  // a room with a program of its own standing there too (docs/account-isolation.md, 「A room's files on the
  // node」); any other session's words go as they are.
  async fn files_laid(&self, agent: &str, scope: &Scope, words: &str, files: &[String]) -> String {
    if files.is_empty() || !matches!(scope, Scope::Room(_) | Scope::OwnRoom(_) | Scope::Agent) {
      return words.to_owned();
    }

    let ground = self.ground();
    let node = match crate::supervisor_run::run::placed(ground, agent).await {
      Ok(placed) => placed.and_then(|(_, node)| node),
      Err(why) => {
        eprintln!("{agent}: a send's files were not laid, since its node does not read: {why:?}");
        None
      }
    };

    crate::word_files::laid(&ground.roots.data, node.as_deref(), words, files).await
  }

  // A send's end published as `session.changed`, before its send is answered with it.
  // One send put into a session and carried to its end.
  async fn sent(&self, mut send: Send) -> Result<SendEnd, Fault> {
    let (agent, scope) = self.scope_held(&send.session)?;

    // There is no worker scope: a run in a repository is a role's session on its slot (docs/api.md,
    // 「sessions」).
    if matches!(scope, Scope::Worker) {
      return Err(no_worker_scope(&send.session));
    }

    let row = self.admitted(&agent, &scope).await?;

    send.prompt = self.files_laid(&agent, &scope, &send.prompt, &send.context.files).await;

    let at = now_ms();
    let room = match &scope {
      Scope::Room(room) | Scope::OwnRoom(room) => Some(room.clone()),
      Scope::Agent => send.context.room.as_ref().map(|room| room.chat_id.to_string()),
      Scope::Worker | Scope::Apart(_) | Scope::Conversation(_) => None,
    };

    // A job's send goes out under the run name its runner gives it, on Claude Code alone; a thrown-away
    // session carries nothing else.
    let work = match scope {
      Scope::Worker | Scope::Apart(_) => send.context.work.as_ref(),
      _ => None,
    };

    // A gate's send carries the gate's ask instead of work, and goes out on the gate road.
    if matches!(scope, Scope::Apart(_)) && work.is_none() && send.context.gate.is_none() {
      return Err(fault(
        FaultKind::Refused,
        format!("{}: a thrown-away session's send names its work parts", send.session),
      ));
    }

    if matches!(scope, Scope::Conversation(_)) && send.context.work.is_some() {
      return Err(fault(
        FaultKind::Refused,
        format!("{}: a conversation's send carries no work parts", send.session),
      ));
    }

    let run = match (&room, work) {
      (_, Some(work)) => work.name.clone(),
      (Some(room), None) => {
        format!("chat:{room}:{}", run_stamp())
      }
      (None, None) => format!("send:{agent}:{}", run_stamp()),
    };

    let room_id: Option<i64> = room.as_deref().and_then(|room| room.parse().ok());
    // A session lent to the receiver's handoff takes each send marked as the handoff's, one at a time, for as
    // long as the ask stands; any other stands aside and waits for what the replacement leaves.
    let (lent, waits) = {
      let mut going = self.going();
      let mut parked = self.parked();

      if let Some(room) = room_id.filter(|room| self.moving_rooms().contains(room)) {
        return Err(fault(FaultKind::Busy, format!("the room {room} is being moved to another number")));
      }

      let handing = self.handing().contains(&send.session);
      let lent = handing && send.context.handoff;
      let waits = handing && !lent;
      let runs = going.entry(send.session.clone()).or_default();
      // Busy: a second send of a session not lent; of a lent one, a handoff send while another goes, or any
      // other send while one stands already.
      let busy = if lent {
        runs.iter().any(|going| going.handoff)
      } else if handing {
        runs
          .iter()
          .chain(parked.get(&send.session).into_iter().flatten())
          .any(|going| !going.handoff)
      } else {
        !runs.is_empty()
      };

      if busy {
        return Err(fault(FaultKind::Busy, format!("{} is in a run", send.session)));
      }

      let running = Running {
        run: run.clone(),
        room: room_id,
        handoff: lent,
      };

      if waits {
        parked.entry(send.session.clone()).or_default().push(running);
      } else {
        if lent {
          parked.entry(send.session.clone()).or_default().extend(std::mem::take(runs));
        }

        runs.push(running);
      }

      (lent, waits)
    };

    // A send standing aside leaves the output to the handoff's sends until its turn comes.
    if !waits {
      self.outputs.begun(&send.session, &run);
    }

    // A send agency carries stands in the ledger from its start, wherever it is no job's and no gate's: a chat
    // send into a room, and a role session's send under its title, in the room it names, under the name its log
    // lines are written under (docs/run-records.md, 「The run ledger」).
    let carried = match (&room, work, &send.context.gate, &send.context.job) {
      (Some(room), None, None, _) => Some(CarriedRun {
        kind: AgentKind::Supervisor,
        unit: run.clone(),
        room: room.parse().ok(),
        title: None,
      }),
      (None, Some(work), None, None) => Some(CarriedRun {
        kind: AgentKind::Unnamed,
        unit: work.unit.clone().unwrap_or_else(|| work.name.clone()),
        room: (work.chat != 0).then_some(work.chat),
        title: Some(work.title.clone()),
      }),
      _ => None,
    };
    let ledger = match carried {
      Some(carried) => carried.open(self.ground(), &agent, &send.context, at).await,
      None => None,
    };

    if !hears_words(work) {
      self.deaf().insert(send.session.clone());
    }

    // The send is kept while it goes, so a server started after this one goes down hands its end back to
    // the caller (docs/sessions.md, 「A restart hands the session over」).
    crate::run_pickup::keep(
      &self.ground().db,
      &crate::run_pickup::InFlight {
        session: send.session.0.clone(),
        run: run.clone(),
        agent: agent.clone(),
        key: send.context.key.clone(),
        chat_id: room_id,
        ledger,
        job: send.context.job.as_ref().map(|job| job.job),
        seat: match &scope {
          Scope::Apart(apart) => apart.seat.clone(),
          _ => None,
        },
        started_at: at,
      },
    )
    .await;

    // Carried by this process until its end, which closes it; the queue's pass leaves it to that end.
    let _carrying = crate::run_pickup::Carrying::of(&run);

    self.ground().events.publish(SessionChanged {
      session: send.session.0.clone(),
      run: run.clone(),
      at,
      waiting: None,
      end: None,
    });

    let shown = OutputWatch {
      outputs: &self.outputs,
      session: &send.session,
    };
    let came = match (&scope, &row) {
      (Scope::Apart(apart), _) => match (&send.context.gate, work) {
        (Some(gate), _) => {
          crate::on_heap(|| self.gate_send(&send, &agent, &apart.provider, &apart.cwd, gate, &run, shown))
            .await
        }
        (None, Some(work)) => {
          let db = &self.ground().db;

          if send.context.job.is_some() {
            keep_worker_job(db, &agent, send.context.job).await;
          }

          // The seat's home node stands over every other claim to where the run goes: the administrator placed
          // this agent on it (docs/role-agents.md, 「What an agent is」). A run of an account with a node and no
          // home of its own goes the place-based road whatever its provider, so the link carries its place to
          // the node (docs/person-nodes.md, 「Which node is a person's」); a JOB without a home stands where its
          // worker does, whose checkout it works (docs/worker-slots.md, 「Names and places」). A node that
          // cannot be read ends the send refused, as any other send refused once it began.
          // The seat the run goes out as: that of the slot its session was started on, or the one its start
          // named outright, a run that holds no slot (docs/role-agents.md, 「What a run reads off its agent」).
          let seat = send_seat(db, &send.session, apart).await;
          let seated = match seat.as_ref().ok().cloned().flatten() {
            Some(name) => crate::role_agents::named(db, &name).await.ok().flatten(),
            None => None,
          };
          let home = seated.as_ref().and_then(|agent| agent.home_node.clone());
          // This machine is the platform's: an agent of a unit, or of an account the relations do not answer
          // `admin` on the platform, that nothing places on a node of its own runs nowhere; a check unanswered
          // keeps it off (docs/role-agents.md, 「What an agent is」).
          let foreign = match &seated {
            Some(agent) if agent.home_node.is_none() => {
              let platform_owner = match (agent.owner_account, agent.owner_unit) {
                (Some(user), None) => {
                  crate::relations::is_admin(self.ground(), user).await.unwrap_or_else(|why| {
                    eprintln!(
                      "{}: whether account {user} stands on the platform went unanswered: {why}",
                      agent.name
                    );
                    false
                  })
                }
                _ => false,
              };

              agent.foreign_here(platform_owner)
            }
            Some(_) | None => None,
          };
          let going = crate::on_heap(|| async {
            let mut placed =
              match crate::person_nodes::run_placed(db, apart.role.as_deref(), &apart.cwd).await {
                Err(why) => return Err(fault(FaultKind::Refused, why.detail)),
                Ok(placed) => placed,
              };

            if let Some(home) = home.clone() {
              placed.node = Some(home);
            } else if send.context.job.is_some() {
              placed = match crate::queue::workers::worker_row(db, &agent).await {
                Ok(worker) => crate::person_nodes::RunPlaced {
                  account: None,
                  node: worker.and_then(|worker| worker.node).filter(|node| !node.trim().is_empty()),
                },
                Err(why) => {
                  eprintln!("{run}: where its worker stands could not be read: {}", why.detail);
                  placed
                }
              };
            }

            if placed.node.is_none()
              && let Some(why) = foreign.clone()
            {
              return Err(fault(FaultKind::Refused, why));
            }

            match placed.node.is_none() && apart.provider == worker_session::PROVIDER {
              true => crate::on_heap(|| self.carried(&send, &agent, apart, work)).await,
              false => {
                let began = send.context.began.unwrap_or(at);

                crate::on_heap(|| {
                  self.apart_in_place(
                    &send.session,
                    &agent,
                    apart,
                    work,
                    &send.prompt,
                    began,
                    send.context.job,
                    placed,
                    shown,
                  )
                })
                .await
              }
            }
          });
          // The send runs as the seat of the slot its session was started on, whatever folder it works in
          // (docs/role-agents.md, 「What a run reads off its agent」), so a slot asked with no path still goes out
          // on its seat's account and node.
          let came = match (seat, &seated) {
            (Ok(Some(seat)), Some(seated)) if send.context.job.is_none() => {
              let supplied =
                seat_send(self.ground(), seated, apart, &agent, &send.session, &run, ledger, going);

              crate::role_agents::composed_as(seat, supplied).await
            }
            (Ok(Some(seat)), _) => crate::role_agents::composed_as(seat, going).await,
            (Ok(None), _) => going.await,
            (Err(why), _) => Err(fault(FaultKind::Refused, why.to_string())),
          };

          if send.context.job.is_some() {
            keep_worker_job(db, &agent, None).await;
          }

          came
        }
        (None, None) => Err(apart_refused(&agent)),
      },
      (Scope::Conversation(conversation), _) => match &send.context.gate {
        Some(gate) => {
          crate::on_heap(|| {
            self.gate_send(&send, &agent, &conversation.provider, &conversation.cwd, gate, &run, shown)
          })
          .await
        }
        None => crate::on_heap(|| self.conversation_send(&send, &agent, conversation, &run, shown)).await,
      },
      (Scope::Worker, _) => Err(no_worker_scope(&send.session)),
      (Scope::OwnRoom(room), _) if self.keeps_one(&agent).await => match room_number(room) {
        Ok(chat_id) => {
          let send_of = crate::on_heap(|| {
            // A room with a program of its own: the shape of the one session across rooms, on a session of that
            // room alone (docs/supervisors.md, 「A room with a program of its own」).
            self.agent_send(
              Lane::Own {
                agent: &agent,
                chat_id,
              },
              &run,
              &send.prompt,
              &send.context,
              shown,
              lent,
            )
          });

          crate::on_heap(|| supplied_send(self.ground(), &agent, Some(chat_id), &run, ledger, send_of))
            .await
        }
        Err(refused) => Err(refused),
      },
      (Scope::Room(room) | Scope::OwnRoom(room), _) => match room_number(room) {
        Ok(chat_id) => {
          let room = InRoom {
            chat_id,
            own: matches!(scope, Scope::OwnRoom(_)),
          };
          let send_of =
            crate::on_heap(|| self.room_send(&agent, room, &run, &send.prompt, &send.context, shown));

          crate::on_heap(|| supplied_send(self.ground(), &agent, Some(chat_id), &run, ledger, send_of))
            .await
        }
        Err(refused) => Err(refused),
      },
      (Scope::Agent, _) => {
        let send_of = crate::on_heap(|| {
          self.agent_send(Lane::Main(&agent), &run, &send.prompt, &send.context, shown, lent)
        });

        crate::on_heap(|| supplied_send(self.ground(), &agent, None, &run, ledger, send_of)).await
      }
    };

    self.ended(&send.session, &run);

    if let Scope::OwnRoom(room) = &scope {
      self
        .own_used
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(crate::supervisor_run::own_rooms::place_key(&agent, room), Instant::now());
    }

    // A session opened without its handoff is told so until a send begun after it has answered.
    if matches!(came, Ok(Came::Answered(..)))
      && matches!(scope, Scope::Agent | Scope::Room(_) | Scope::OwnRoom(_))
      && let Err(why) =
        crate::supervisor_run::replacement::answered_since(&self.ground().db, &send.session.0, at).await
    {
      eprintln!("{}: the handoff it lost was not let go: {}", send.session.0, why.detail);
    }

    // A replacement this send found owed is made now that the send has ended, apart from the answer going
    // back (docs/sessions.md, 「Session replacement」).
    match (&scope, self.shared()) {
      (Scope::Agent, Some(backend)) => {
        let agent = agent.clone();

        tokio::spawn(async move {
          backend.settle_owed(&agent).await;
        });
      }
      (Scope::Agent, None) => {
        self.settle_owed(&agent).await;
      }
      (Scope::OwnRoom(room), backend) if self.keeps_one(&agent).await => {
        if let Ok(chat_id) = room_number(room) {
          match backend {
            Some(backend) => {
              let agent = agent.clone();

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
              self
                .settle_owed_on(
                  Lane::Own {
                    agent: &agent,
                    chat_id,
                  },
                  None,
                )
                .await;
            }
          }
        }
      }
      (Scope::Room(room) | Scope::OwnRoom(room), backend) => {
        if let Ok(chat_id) = room_number(room) {
          match backend {
            Some(backend) => {
              let agent = agent.clone();

              tokio::spawn(async move {
                backend.settle_room(&agent, chat_id).await;
              });
            }
            None => self.settle_room(&agent, chat_id).await,
          }
        }
      }
      _ => {}
    }

    // A send cut because its session's slot was given back says so.
    let cut = self.cut.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&run);

    // A send refused once its start was published still ends, failed with the refusal.
    match came {
      Ok(came) => {
        let spent = came.spent();
        let context = came.context();

        if let (Some(context), Scope::Room(_) | Scope::OwnRoom(_) | Scope::Agent) = (context, &scope) {
          self
            .left
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(send.session.clone(), context);
        }

        let mut end = came.end(&run);

        let prefix = self
          .prefixes
          .lock()
          .unwrap_or_else(|poisoned| poisoned.into_inner())
          .remove(&send.session);

        end.prefix = end.prefix.take().or(prefix);

        // Ended by that stop, whatever its program made of it: a stop is never a failure.
        if let Some(reason) = cut
          && end.outcome != Outcome::Answered
        {
          end.outcome = Outcome::Stopped;
          end.ending = Some("stopped".to_owned());
          end.reason = Some(reason);
          end.failure = None;
          end.engine_error = None;
        }

        // A role's session send that its provider would not answer leaves its road blocked, as a job's send
        // leaves the road it left. A job's send is its own walk's, which knows the source it went out on and
        // moves the job to the next road, and a supervisor's road never moves
        // (`docs/provider-order.md`, 「A road that fails」).
        if let (Scope::Apart(apart), None) = (&scope, send.context.job) {
          left_blocked(self.ground(), &agent, &send.session, apart, &run, &end).await;
        }

        close_session_run(self.ground(), ledger, &end, spent, context).await;

        let end = self.published(&send.session, end);

        self.handed_back(&send, &run, &end, None).await;
        Ok(end)
      }
      Err(refused) => {
        let end = SendEnd::failed(&run, refused.message.clone(), None);

        close_session_run(self.ground(), ledger, &end, None, None).await;

        let end = self.published(&send.session, end);

        self.handed_back(&send, &run, &end, Some(refused.kind)).await;
        Err(refused)
      }
    }
  }

  // A send's end handed back: kept under its caller's key, where it named one, for a repeat of its send, and
  // only then no longer kept in flight, so a process that ends between the two leaves the send for the next
  // one's pickup rather than losing its end (docs/sessions.md, 「A restart hands the session over」).
  async fn handed_back(&self, send: &Send, run: &str, end: &SendEnd, refused: Option<FaultKind>) {
    let ground = self.ground();

    if let Some(key) = &send.context.key {
      let mut kept = KeptEnd::of(&send.session.0, key, end);

      if let Some(kind) = refused {
        kept = kept.refused(kind);
      }

      ground.send_keys.keep(&ground.db, kept).await;
    }

    crate::run_pickup::forget(&ground.db, run, "its end reached its caller").await;

    // A stop this backend put to the send is taken back now the send is gone, so it refuses no later send
    // that goes out under the same name.
    let stopped = self.interrupted.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(run);

    if stopped && let Err(refusal) = crate::queue::cancels::take_back(&ground.db, run).await {
      eprintln!("{run}: the stop put to it was not taken back: {}", refusal.detail);
    }

    // A cut no door read before the send ended is dropped with it, so no later send under the name is cut.
    crate::queue::stops::take_run_cut(&ground.db, &[run]).await;
  }

  // A send's end published, its `ending` the word the door's last send under the send ended on where the
  // send did not answer, else its outcome's own.
  fn published(&self, session: &SessionId, mut end: SendEnd) -> SendEnd {
    // A send stopped because its card was taken says so, whatever its program made of the stop.
    if let Some(by) = crate::cards::taken_from(&end.run) {
      end.ending = Some(crate::cards::CARD_TAKEN.to_owned());
      end.reason = Some(format!("the card was taken by {by}"));
    }

    if end.ending.is_none() {
      end.ending = Some(ending_of(&end).to_owned());
    }

    self.ground().events.publish(SessionChanged {
      session: session.0.clone(),
      run: end.run.clone(),
      at: now_ms(),
      waiting: None,
      end: Some(end.clone()),
    });

    // The output read answers ended only once the end is published, so a reader that sees it ended finds the
    // end among the events.
    self.outputs.ended(session, &end.run);

    end
  }

  // A state given the send its session carries now and what that send went out on.
  fn going_shown(&self, session: &SessionId, state: &mut State) {
    state.run = match self.going().get(session).map(Vec::as_slice) {
      Some([run]) => Some(run.run.clone()),
      _ => None,
    };
    state.went_out = self.showing().get(session).cloned();
    state.question = self.questions.shown(session);
  }

  // A job's send carried on the thrown-away session given, what it went out on and what it writes shown to
  // a reading of its session while it goes.
  async fn carried(
    &self,
    send: &Send,
    agent: &str,
    apart: &Apart,
    work: &WorkParts,
  ) -> Result<Came, Fault> {
    let asked = WorkAsked {
      ground: self.ground(),
      agent,
      apart,
      work,
      job: send.context.job,
      prompt: &send.prompt,
      session: &send.session,
      questions: &self.questions,
    };
    let shown = Showing {
      sessions: self,
      session: &send.session,
    };

    carry(&asked, &shown).await.map(|end| Came::Ended(Box::new(end)))
  }

  // A worker's latest session record, the one a fold or a reading of its state goes by.
  async fn latest_worker(&self, worker: &str) -> Result<Option<records::WorkerSession>, Fault> {
    Ok(records::sessions(&self.ground().db, worker).await.map_err(store_fault)?.pop())
  }
}

impl Sessions for HerdrSessions {
  async fn start(&self, request: Start) -> Result<Session, Fault> {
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

    Ok(Session {
      id,
      agent: request.agent,
      scope,
    })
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
      Scope::Agent | Scope::Room(_) | Scope::OwnRoom(_) => Err(fault(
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
    let running = self.current_run(session).await?;
    let (agent, scope) = self.scope_held(session)?;

    self.admitted(&agent, &scope).await?;

    // A job's run that hears no words takes none.
    if self.deaf().contains(session) {
      return Ok(Aside::Refused);
    }
    let words = self.files_laid(&agent, &scope, words, files).await;
    let Some(mut offer) = aside::offer(&running.run, &words, answers.to_vec(), now) else {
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

  // The door's ending of every run the send puts through a program's pane is kept for its end
  // (docs/api.md, 「sessions」, a send's `ending`).
  async fn send(&self, send: Send) -> Result<SendEnd, Fault> {
    crate::on_heap(|| crate::door::liveness::keeping_endings(self.sent(send))).await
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

    match &scope {
      // A room's session is readable from its start, before its first send opens a generation: it stands
      // then on the provider and model its agent's row names, at generation 0.
      Scope::Room(room) | Scope::OwnRoom(room) => {
        let held = sessions::session(&ground.db, &agent, room_number(room)?).await.map_err(store_fault)?;
        let road = held.as_ref().and_then(|held| held.harness.as_ref()).map(|harness| &harness.road);
        let (provider, model) = match road.and_then(|road| road.split_once("::")) {
          Some((provider, model)) => (provider.to_owned(), model.to_owned()),
          None => match pinned(ground, &agent).await? {
            Some(pinned) => {
              pinned.supervisor.road().map(|road| (road.provider, road.model)).unwrap_or_default()
            }
            None => Default::default(),
          },
        };

        let context = self.resident_context(&agent, &provider).or_else(|| self.left_of(session));

        Ok(State::standing(
          session.clone(),
          provider,
          model,
          place,
          u64::try_from(held.as_ref().map_or(0, |held| held.generation)).unwrap_or_default(),
          context,
        ))
      }
      Scope::Agent => {
        // A supervisor whose sends go through its resident's inbox holds no session id of its own: its session
        // stands from its start on its one road, at its resident's context.
        let held = crate::supervisors::named(&ground.db, &agent)
          .await
          .map_err(|why| store_fault(why.into()))?;
        let road = held.as_ref().and_then(road_of);

        if let Some((provider, model)) =
          road.clone().filter(|(provider, _)| crate::chat_stand_in::inbox_declared(provider))
        {
          let model = model.unwrap_or_default();
          let context = self.resident_context(&agent, &provider).or_else(|| self.left_of(session));

          return Ok(State::standing(session.clone(), provider, model, place, 1, context));
        }

        if agent_session(&ground.db, &agent).await.map_err(store_fault)?.is_none() {
          return Err(fault(FaultKind::Unknown, format!("{session} has not been opened")));
        }

        // Its session names its one road, never what another model once answered on.
        let (provider, model) = road
          .map(|(provider, model)| (provider, model.unwrap_or_default()))
          .unwrap_or_else(|| (CHAT_PROVIDER.to_owned(), String::new()));

        Ok(State::standing(session.clone(), provider, model, place, 1, self.left_of(session)))
      }
      Scope::Worker => {
        let Some(held) = self.latest_worker(&agent).await? else {
          return Err(fault(FaultKind::Unknown, format!("{session} has not been opened")));
        };
        let generation = records::generation(&ground.db, &agent, &held.model).await.map_err(store_fault)?;
        // The road the worker stands on: the provider it is pinned to, else the one its held session last
        // answered on, else Claude Code's own.
        let provider = match crate::queue::routes::worker_pin(&ground.db, &agent).await {
          Ok(Some((provider, _))) => provider,
          Ok(None) => {
            crate::worker_session::held::held(ground, &crate::worker_session::held::scope_of(&agent))
              .await
              .ok()
              .flatten()
              .map(|held| held.mode)
              .filter(|mode| !mode.is_empty())
              .unwrap_or_else(|| worker_session::PROVIDER.to_owned())
          }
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
          Some(model) => continues(ground, &agent, model).await.map_err(store_fault)?,
          None => None,
        };

        Ok(state)
      }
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
      Scope::Apart(apart) => {
        self.apart().remove(session);

        // A session in a place of its own ends it.
        if in_places(apart) {
          crate::apart_places::end(ground, &crate::apart_places::place_name(session)).await;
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
        let harness = self.conversations().remove(session).and_then(|(_, held)| held.harness);

        if let Some(harness) = harness {
          let_go(ground, &agent, &[harness]).await;
        }
      }
    }

    // A hold the session took for a send that never started its job ends with the session (docs/api.md,
    // 「assignments and jobs」): a hold is never for a clock, so only an observed end lets it go. A room
    // session's harness may have named the agent itself rather than the session's id.
    let mut holders = vec![session.0.as_str()];

    if matches!(scope, Scope::Room(_) | Scope::OwnRoom(_)) && agent.as_str() != session.0.as_str() {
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
      r#"SELECT "agent", "chat_id" FROM "own_room_sessions" WHERE "session_id" IS NOT NULL ORDER BY "session""#,
      vec![],
    )
    .await
    .map_err(|why| store_fault(why.into()))?;

    for row in own {
      let agent: String = row.try_get("", "agent").map_err(|why| store_fault(why.into()))?;
      let chat_id: i64 = row.try_get("", "chat_id").map_err(|why| store_fault(why.into()))?;

      sessions.extend(listed(agent, Scope::OwnRoom(chat_id.to_string())));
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
fn road_of(supervisor: &crate::supervisors::Supervisor) -> Option<(String, Option<String>)> {
  supervisor.road().map(|road| (road.provider, Some(road.model)))
}

// A send across rooms as the chat line launches it: the room's block, the road and the base persona its
// caller handed in for where the agent's brain gives none, on the session named.
// The road the supervisor's session last answered on, where its row now names another: its provider and model as
// the row keeps its last answer. None where they are one, or the row keeps no last answer.
async fn answered_road(db: &sea_orm::DatabaseConnection, lane: Lane<'_>) -> Option<crate::road::Road> {
  let held = crate::supervisors::named(db, lane.agent()).await.ok().flatten()?;
  let (provider, model) = lane.last_answered(db).await?;
  let road = held.road();
  let names = road.as_ref().map(|road| (road.provider.as_str(), road.model.as_str()));

  (names != Some((provider.as_str(), model.as_str()))).then_some(crate::road::Road {
    provider,
    model,
    account: None,
  })
}

// Resolves once a stop stands over the run, looked for at the run-stop policy's pace; never where none comes.
async fn stop_asked(ground: &Ground, run: &str) {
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
fn launch_on<'a>(
  agent: &'a str,
  place: &'a str,
  session: &'a str,
  room: &RoomBlock,
  context: &'a SendContext,
  resume: Option<String>,
  model: Option<&'a str>,
  cwd: Option<&'a str>,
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

// The run of a send agency carries, as the ledger opens it: the name its log lines are written under, and the
// room it runs for and its title, each where the send names one.
struct CarriedRun {
  kind: AgentKind,
  unit: String,
  room: Option<i64>,
  title: Option<String>,
}

impl CarriedRun {
  // Opened in the ledger (docs/run-records.md, 「The run ledger」) with the round its context names and the
  // latest message it answers. A run the ledger would not take is said and never fails the send.
  async fn open(self, ground: &Ground, agent: &str, context: &SendContext, at: i64) -> Option<i64> {
    let opening = run_ledger::Opening {
      agent: agent.to_owned(),
      kind: self.kind,
      chat_id: self.room,
      work_unit: self.unit.clone(),
      depth: 0,
      cap_ms: None,
      started_at: at,
      started_by: None,
      search_id: None,
      round: context.round.clone(),
      message_id: context.answers.iter().max().copied(),
      title: self.title,
      stage: None,
      carried: true,
    };

    match run_ledger::start(ground, &opening).await {
      Ok(id) => Some(id),
      Err(why) => {
        eprintln!("{}: the send's run could not be written to the ledger: {}", self.unit, why.detail);
        None
      }
    }
  }
}

/// The end of a role session's send that answered in a place of its own: its answer whole, the record its
/// road read with it — the harness session it answered on beside its text — and the road and the effort its
/// command was composed at, so the caller that keeps a session of its own can name that session on its next
/// send and judge it moved by the same words it asks it at (docs/sessions.md, 「A role's session」). The key
/// of the command it went out under stands on the end as it is published.
pub fn apart_ended(
  run: &str,
  taken: &crate::road::Road,
  apart: &agent_session::Apart,
  reply: &Reply,
) -> SendEnd {
  SendEnd {
    reply: Some(Box::new(crate::supervisor_run::run::contract_of(reply))),
    went_out: Some(WentOut {
      provider: taken.provider.clone(),
      model: taken.model.clone(),
      effort: apart.effort.clone().filter(|effort| !effort.is_empty()),
      tier: None,
    }),
    ..SendEnd::answered_of(run, reply.text.clone(), reply.answers.clone())
  }
}

// What a job's send spent, each figure summed over the models that answered it and none where none of them
// reported that kind; none at all where it reported none.
pub fn send_spent(end: &SendEnd) -> Option<run_ledger::Spent> {
  let spend = &end.reply.as_ref()?.spend;

  (!spend.is_empty()).then(|| {
    spend.iter().fold(run_ledger::Spent::default(), |sum, one| run_ledger::Spent {
      input_tokens: run_ledger::added(sum.input_tokens, one.input_tokens),
      output_tokens: run_ledger::added(sum.output_tokens, one.output_tokens),
      cache_read_tokens: run_ledger::added(sum.cache_read_tokens, one.cache_read_tokens),
      cache_write_tokens: run_ledger::added(sum.cache_write_tokens, one.cache_write_tokens),
      cost_micros: sum.cost_micros + crate::supply::reservations::micros(one.cost.unwrap_or_default()),
    })
  })
}

/// The run of a send agency carries closed as its send ended: how it ended, the tokens its context carried —
/// its answer's, else the context the send left — and what it spent.
pub async fn close_session_run(
  ground: &Ground,
  ledger: Option<i64>,
  end: &SendEnd,
  spent: Option<run_ledger::Spent>,
  left: Option<Context>,
) {
  let Some(id) = ledger else {
    return;
  };
  let closing = run_ledger::Closing {
    finished_at: now_ms(),
    outcome: serde_json::to_value(end.outcome)
      .ok()
      .and_then(|outcome| outcome.as_str().map(str::to_owned))
      .unwrap_or_else(|| "failed".to_owned()),
    context_tokens: end
      .reply
      .as_ref()
      .and_then(|reply| reply.context_tokens)
      .or_else(|| left.and_then(|left| i64::try_from(left.carried).ok())),
    spent,
  };

  if let Err(run_ledger::NotClosed::Store(why)) = run_ledger::end(ground, id, &closing).await {
    eprintln!("{}: the send's run could not be closed in the ledger: {}", end.run, why.detail);
  }
}

// The cause the receiver's room line names for an owed replacement of the one session across rooms, by the reason
// it was owed for (docs/sessions.md, 「A restart hands the session over」, what the ask carries).
fn cause_of(why: &str) -> Cause {
  if why == HANDOFF.reasons.moved {
    Cause::Documents
  } else if why == HANDOFF.reasons.road {
    Cause::Road
  } else if why == HANDOFF.reasons.reset {
    Cause::Reset
  } else if why == HANDOFF.reasons.lost {
    Cause::Other
  } else {
    Cause::Road
  }
}

// Why a room's session hands over for the reset waiting for it: clean where the reset asks it so
// (docs/session-resets.md, 「What a reset is」).
async fn reset_why(db: &sea_orm::DatabaseConnection, agent: &str, chat_id: i64) -> Why {
  match sessions::waiting_reset(db, agent, Some(chat_id)).await {
    Ok(Some(reset)) if reset.clean => Why::CleanReset,
    _ => Why::Reset,
  }
}
