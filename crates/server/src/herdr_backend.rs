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

/// The model a repository's pin names now, or none where the repository pins none. A job there stands on
/// this model (docs/repositories.md, 「A pinned model」).
pub async fn pinned_worker_model(
  db: &sea_orm::DatabaseConnection,
  repository: &str,
) -> Result<Option<String>, store::Fault> {
  Ok(
    crate::repositories::named(db, repository)
      .await?
      .and_then(|repository| repository.pin)
      .map(|pin| pin.model),
  )
}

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

  // --- An owed replacement of an agent's one session across rooms (docs/sessions.md, 「Session replacement」)

  // Held while a send of `agent` must wait: a replacement of its session being made outside any send.
  async fn wait_replaced(&self, agent: &str) {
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
        // The line the run log carries names what made the session go.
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
      Ok(Some(owed)) if owed.session == harness.id => return true,
      Ok(_) => {}
      Err(why) => return said(why.detail),
    }

    let Some((name, model)) = harness.road.split_once("::") else {
      return said(format!("its session's road {} names no provider", harness.road));
    };
    let Some(provider) = harness_providers::provider(name) else {
      return said(format!("its session stands on {name}, which this build does not hold"));
    };
    let pinned = match pinned(ground, agent).await {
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
  async fn room_replaced_ahead(
    &self,
    agent: &str,
    chat_id: i64,
    provider: &'static dyn harness_providers::Provider,
    model: &str,
  ) {
    let ground = self.ground();
    let db = &ground.db;
    let Ok(Some(held)) = sessions::session(db, agent, chat_id).await else { return };
    let Some(harness) = held.harness.clone() else { return };
    let owed = crate::supervisor_run::replacement::room_owed(db, agent, chat_id)
      .await
      .ok()
      .flatten()
      .is_some_and(|owed| owed.session == harness.id);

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

  /// Every room's own program that has carried no send for its idle span let go: taken down under its own lock,
  /// taken without waiting, so no send is cut, and its workspace closed; the session it stood on is kept for the
  /// room's next send (docs/supervisors.md, 「A room with a program of its own」). One this process has seen no send
  /// of is counted idle from the first pass that finds it standing.
  pub async fn release_idle_own(&self) {
    let ground = self.ground();
    let idle = Duration::from_secs(SUPERVISOR_RUNNER.own_room_idle_seconds);
    let names = std::fs::read_dir(crate::lines::place::places_dir(&ground.roots.data))
      .into_iter()
      .flatten()
      .flatten()
      .map(|entry| entry.file_name().to_string_lossy().into_owned())
      .filter(|name| crate::supervisor_run::own_rooms::place_named(name).is_some());

    for key in names {
      if crate::lines::place::Place::of(&ground.roots.data, &key).program_alive().is_none() {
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
        let composed = match crate::lines::chat::composed_system(ground, &trees, &agent, None, None).await {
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
      let room = chat_id.to_string();
      let busy = [Scope::Room(room.clone()), Scope::OwnRoom(room)]
        .iter()
        .filter_map(|scope| id_of(&agent, scope))
        .any(|session| self.session_run(&session).is_some())
        || kept.iter().any(|send| send.agent == agent && send.chat_id == Some(chat_id));

      if !busy {
        self.settle_room(&agent, chat_id).await;
      }
    }
  }

  /// A room session's owed handover made, read from where it was written down: the session writes its note in
  /// one more send and the next generation opens on it; one that writes no note opens the next generation all the
  /// same, so it reads what moved, and is marked as having lost its handoff. The program stood on the session
  /// that went is taken down, and a reset waiting for the room is settled by it. One owed on a session the room
  /// no longer holds is let go, that session replaced already. The debt is let go once the handover is made, so a
  /// restart under it leaves it owed.
  async fn settle_room(&self, agent: &str, chat_id: i64) {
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
    // A session whose cache has cooled is not woken: its next generation opens with no note, on purpose.
    let cold = matches!(why, Why::Documents | Why::Road | Why::Reset)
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
      });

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
      let id = sessions::room_session_id(agent, chat_id);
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

  // The handoff asked for where a chat-line send is about to open a fresh session in place of one the agent
  // had, and what came of it said in the send's run log (docs/sessions.md, 「A restart hands the session
  // over」); a send that resumes its session asks nothing. One whose ask was not had leaves its session marked
  // so, for the receiver to open the fresh one on its transcript, unless the reset it carries out is clean. A
  // session gone with no program left to ask is told to the receiver all the same, so its room shows the line.
  async fn handed_off(
    &self,
    log: &mut RunLog,
    lane: Lane<'_>,
    resuming: bool,
    kept: bool,
    asking: Asking<'_>,
  ) {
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

    if !crate::handoff::replaces(kept, resuming, standing) {
      if gone && !resuming {
        crate::handoff::tell(ground.vars(), agent, asking).await;
      }

      return;
    }

    // A session whose cache has cooled is not woken to write a note: its room is told and the next send opens
    // on what the receiver recorded (docs/sessions.md, 「A session gone cold is not asked」).
    if matches!(asking.cause, Cause::Documents | Cause::Road | Cause::Reset) && !asking.clean {
      let unasked = crate::supervisor_run::replacement::unasked(&ground.db, lane).await;

      if unasked.unwrap_or_else(|why| {
        eprintln!("{agent}: whether its cache cooled was not read: {}", why.detail);
        false
      }) {
        crate::handoff::tell(ground.vars(), agent, asking).await;

        if let Err(why) = crate::supervisor_run::replacement::skip(&ground.db, agent, now_ms()).await {
          eprintln!("{agent}: the handoff it skipped was not written down: {}", why.detail);
        }

        log.write(&ground.db, Line::note(SUPERVISOR_RUNNER.log.handoff_cold.clone())).await;
        return;
      }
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
  async fn room_send(
    &self,
    agent: &str,
    room: InRoom,
    run: &str,
    prompt: &str,
    context: &SendContext,
    shown: OutputWatch<'_>,
  ) -> Result<Came, Fault> {
    let InRoom { chat_id, own } = room;
    let ground = self.ground();
    let db = ground.db.clone();
    let failed = |why: String| Ok(Came::Failed(why, None));
    let detail = |refusal: Refusal| refusal.detail;
    let Some(pinned) = pinned(ground, agent).await? else {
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
    let scope = if own { Scope::OwnRoom(chat_id.to_string()) } else { Scope::Room(chat_id.to_string()) };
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
      chat_id: Some(chat_id),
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
    let moved = sessions::prompt_moved(session.harness.is_some(), session.system_hash.as_deref(), &hash);

    drop(keeping);

    if moved {
      // The documents the session's prompt is composed from moved: this send goes on in the session as it
      // stands, sent the prompt as it now is, and the handover is owed, made once the send has ended
      // (docs/supervisors.md, 「A session in each room」; docs/sessions.md, 「Session replacement」).
      let due = Due {
        provider,
        model: model.clone(),
        system: system.clone(),
        generation: generation_of(&settings),
        session: session.harness.as_ref().map(|harness| harness.id.clone()).unwrap_or_default(),
        placement: session.harness.as_ref().and_then(|harness| harness.placement.clone()),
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

      log.write(&db, Line::note(SUPERVISOR_RUNNER.log.system_moved_owed.clone())).await;
    }

    let changed =
      moved || (session.system_hash.is_some() && session.system_hash.as_deref() != Some(hash.as_str()));

    if session.system_hash.as_deref() != Some(hash.as_str()) {
      session = sessions::mark_system(&db, agent, chat_id, &hash).await.map_err(store_fault)?;
    }

    if changed {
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

    // A fresh generation in place of one the supervisor's program still stands on asks for its handoff first;
    // a prompt that moved already wrote one above.
    if !moved {
      self
        .handed_off(
          &mut log,
          Lane::Main(agent),
          session.harness.is_some(),
          false,
          Asking {
            reason: &HANDOFF.reasons.replaced,
            room: Some(chat_id),
            cause: Cause::Road,
            clean: false,
            by: None,
          },
        )
        .await;
    }

    let mut asked = self
      .room_run(
        &mut log,
        &place,
        &session_id,
        &pinned.speaker,
        provider,
        &model,
        &session,
        &system,
        &prompt,
        &generation,
        guarded,
        began,
        context,
        shown,
      )
      .await;

    // A session its harness no longer holds or cannot continue is let go, and the send is asked again once
    // on a fresh one.
    if let Err(NoAnswer::Failed(said)) = &asked
      && session.harness.is_some()
      && lost_session(said)
    {
      session = sessions::open_generation(&db, agent, chat_id).await.map_err(store_fault)?;
      self
        .handed_off(
          &mut log,
          Lane::Main(agent),
          false,
          false,
          Asking {
            reason: &HANDOFF.reasons.lost,
            room: Some(chat_id),
            cause: Cause::Other,
            clean: false,
            by: None,
          },
        )
        .await;
      asked = self
        .room_run(
          &mut log,
          &place,
          &session_id,
          &pinned.speaker,
          provider,
          &model,
          &session,
          &system,
          &aside::carried(run, &prompt),
          &generation,
          guarded,
          began,
          context,
          shown,
        )
        .await;
    }

    let _keeping = hold.keeping().await;
    let (reply, placement) = match asked {
      Ok(asked) if !overtaken::overtaken(&db, agent, began).await => asked,
      Ok(_) | Err(NoAnswer::Overtaken | NoAnswer::Stopped(_)) => return Ok(Came::Stopped),
      Err(NoAnswer::Failed(_)) if self.stopped_by_name(run).await => return Ok(Came::Stopped),
      Err(no) => {
        let (reason, engine) = failure_of(no);
        let _ = sessions::mark_spent(&db, agent, chat_id, Spent::default()).await;

        ground.events.publish(RoadWalked::of(
          chat_id,
          run,
          provider.name(),
          &model,
          false,
          started,
          &[],
          None,
        ));
        log
          .write(
            &db,
            Line {
              kind: "end",
              text: reason.clone(),
              state: Some("failed"),
              ..Line::default()
            },
          )
          .await;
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

  #[allow(clippy::too_many_arguments)]
  async fn room_run(
    &self,
    log: &mut RunLog,
    place: &str,
    session_id: &str,
    speaker: &Speaker,
    provider: &'static dyn harness_providers::Provider,
    model: &str,
    session: &RoomSession,
    system: &str,
    prompt: &str,
    generation: &IndexMap<String, Value>,
    guarded: bool,
    began: i64,
    context: &SendContext,
    shown: OutputWatch<'_>,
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
    // A registration whose engine the arbiter stands is asked a card first, held for the send and given
    // back at its end (docs/own-llm.md, 「An engine the arbiter stands」).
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
          chat_id: session.chat_id,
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
        Some(&tally),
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

  // One send of an agent across rooms, carried by its resident program on the chat line around the room
  // block, the road and the base persona, on the one session its row keeps; a session
  // its harness no longer holds is let go, and the send asked again once on a fresh one.
  async fn agent_send(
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
    let handoff_road = if handoff { answered_road(&db, lane).await } else { None };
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

      // A clean reset is told even where the session went already, so the next one opens on nothing.
      self.handed_off(&mut log, lane, false, held.is_some() || reset.clean, asking).await;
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
    let line_run = match crate::lines::chat::chat_run(
      ground,
      &ground.machine(),
      &launch_on(agent, &place, &session, room, context, road_resume, handoff_model, None),
      prompt,
      false,
    )
    .await
    {
      Ok(line_run) => line_run,
      Err(why) => return Ok(Came::Failed(why.detail, None)),
    };
    let hash = line_run.system_hash.clone();
    let recorded = lane.system_hash(&db).await.map_err(store_fault)?;
    // The receiver's handoff send is one more send of the session whose prompt moved: it reads the prompt the
    // session holds, so it is no second move.
    let moved = !handoff && sessions::prompt_moved(held.is_some(), recorded.as_deref(), &hash);

    if moved {
      // The documents the prompt is composed from moved under a session the agent already had: this send goes
      // on in that session, sent the prompt as it now is, and the replacement is owed, made once the send has
      // ended and the agent is quiet (docs/sessions.md, 「Session replacement」).
      crate::supervisor_run::replacement::owe(&db, &lane.session(), &HANDOFF.reasons.moved)
        .await
        .map_err(store_fault)?;
      log.write(&db, Line::note(SUPERVISOR_RUNNER.log.system_moved_owed.clone())).await;
    }

    lane.mark_system(&db, &hash).await.map_err(store_fault)?;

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
      )
    })
    .await
    {
      Ok(Some(reply)) => Ok(reply),
      Err(no) => Err(no),
      Ok(None) => {
        // A fresh session in place of one the agent's program still stands on asks for its handoff first.
        if !moved {
          crate::on_heap(|| {
            self.handed_off(
              &mut log,
              lane,
              held.is_some(),
              false,
              Asking {
                reason: &HANDOFF.reasons.replaced,
                room: None,
                cause: Cause::Road,
                clean: false,
                by: None,
              },
            )
          })
          .await;
        }

        let mut asked = crate::on_heap(|| {
          self.agent_run(
            &mut log,
            lane,
            room,
            context,
            prompt,
            claude_held.clone(),
            handoff_model,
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
            self.agent_run(&mut log, lane, room, context, &carried, None, handoff_model, began, shown)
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
        let (reason, engine) = failure_of(no);
        let road = crate::supervisors::named(&db, agent).await.ok().flatten().and_then(|held| held.road());
        let (provider, model) = road
          .map_or_else(|| (CHAT_PROVIDER.to_owned(), String::new()), |road| (road.provider, road.model));

        ground.events.publish(RoadWalked::of(
          room.chat_id,
          run,
          &provider,
          &model,
          false,
          started,
          &[],
          None,
        ));
        log
          .write(
            &db,
            Line {
              kind: "end",
              text: reason.clone(),
              state: Some("failed"),
              ..Line::default()
            },
          )
          .await;

        return Ok(Came::Failed(reason, engine));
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

    if !reply.session_id.is_empty() {
      lane.keep(&db, Some((&reply.session_id, room.chat_id))).await.map_err(store_fault)?;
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
  async fn conversation_send(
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
    );
    let mut log = RunLog::new(Target {
      agent: agent.to_owned(),
      kind: AgentKind::Supervisor,
      run: run.to_owned(),
      chat_id: Some(room.chat_id),
      job_id: None,
    });
    let started = Instant::now();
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
      );
      asked = self.conversation_asked(&mut log, agent, &fresh, conversation, send, began, shown).await;
    }

    let reply = match asked {
      Ok(reply) => reply,
      Err(NoAnswer::Overtaken | NoAnswer::Stopped(_)) => return Ok(Came::Stopped),
      Err(no) => {
        let (reason, engine) = failure_of(no);

        ground.events.publish(RoadWalked::of(
          room.chat_id,
          run,
          &conversation.provider,
          &conversation.model,
          false,
          started,
          &[],
          None,
        ));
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

        return Ok(Came::Failed(reason, engine));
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
  async fn gate_send(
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
        let (reason, engine) = failure_of(no);

        ground.events.publish(RoadWalked::of(
          chat_id,
          run,
          provider,
          &prepared.model,
          false,
          started,
          &[],
          None,
        ));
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
  fn held_harness(&self, session: &SessionId) -> Option<String> {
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
  async fn agent_run(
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
    let launch = launch_on(lane.agent(), &place, &session, room, context, resume, model, None);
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
    let composed = compose_send(ground, &ground.machine(), launch, prompt, log, answers, began)
      .await
      .map_err(|refused| NoAnswer::Failed(refused.detail))?;

    log.launched(&ground.db, Some(&composed.system_path), prompt, &[]).await;

    run_send(
      ground,
      agent,
      crate::lines::chat::LINE,
      CHAT_PROVIDER,
      &composed,
      launch.resume.as_deref(),
      log,
      false,
      None,
      Some(send_bound(&SUPERVISOR_RUNNER.limits)),
      Some(shown),
    )
    .await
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
  async fn apart_in_place(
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
  async fn folded(&self, session: &SessionId) -> Result<(), Fault> {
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
  ) -> Result<Aside, Fault> {
    let running = self.current_run(session).await?;
    let (agent, scope) = self.scope_held(session)?;

    self.admitted(&agent, &scope).await?;

    // A job's run that hears no words takes none.
    if self.deaf().contains(session) {
      return Ok(Aside::Refused);
    }
    let words = self.files_laid(&agent, &scope, words, files).await;
    let Some(mut offer) = aside::offer(&running.run, &words, answers.to_vec()) else {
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
