//! A send in flight across agency's own restart, picked up again (docs/sessions.md, 「A restart hands the
//! session over」): every send is kept in the settings under its run while it goes, with what its end
//! needs to reach its caller — the session, the agent, the room, its run in the ledger and
//! its job. A server that starts reads each one left by the process before it in the place of the pane
//! program that carries it, the agent's or that of the thrown-away session it went on, as that program
//! writes its sends down: a dsh pane's in its record and inbox, a Claude Code pane's in the place's run,
//! the hooks' calls and the session's transcript. A send whose end the program wrote is handed back through
//! the path a live send's end takes, a send the program is still working on, or has not taken yet, is
//! attached to and waited on with the program held, its thrown-away session's place kept until its end is
//! handed back and ended then, one no job holds cut at the bound of an adopted send, and a send nothing names,
//! or its program never took, is ended as lost.

use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use agent_session::{Apart, EngineError, Failure, Outcome, SendEnd, SessionId};
use policy::door_words::DOOR_WORDS;
use policy::fill_marks;
use policy::resident_run::RESIDENT_RUN;
use policy::supervisor_runner::SUPERVISOR_RUNNER;
use policy::tool_clock::TOOL_CLOCK;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use store::{all, one};

use crate::control::claude_accounts;
use crate::door::aside;
use crate::door::background_keep::{Leaving, keep_shells};
use crate::door::execution::{Row, cancelled, publish_envelope};
use crate::door::inbox::{
  State, provider_named, read_run_on, record_of, span_named, span_named_after, waiting_in_inbox,
};
use crate::door::liveness::Program;
use crate::door::looks::{GoneConfirm, prompt_with_lead, send_keys, status_of};
use crate::door::place_run::{
  HookRecord, PlaceRun, end_run, failure_among, hooks_file, note_pushed, push_run, read_hooks, read_run,
  read_status, transcript_since,
};
use crate::door::record::{
  CLAUDE_CODE, Notices, Owed, Reply, RoundState, ShellLeft, Tail, UsageSpent, answer_since, answer_written,
  answered_since, at_round_end, background_going, duration_ends, prompted_since, read_round, read_send,
  rests_on_error, send_closed_since, send_coming, send_error, sends_owed, shells_left, stamped_since,
  word_written_down,
};
use crate::door::resident::{
  AsideOutcome, Put, RestStep, RoundLook, RoundRest, account_of_login, between_looks, kill_line,
  kill_looks, rest_end_line, send_now_keys, takes_words_mid_send,
};
use crate::door::stall::CallRun;
use crate::door::stand::end_program;
use crate::door::tool_clock::{
  CallVerdict, ClockNote, InProcessCut, RestCall, RestClock, ToolClock, Watch as ToolWatch,
};
use crate::door::word_timing::{self, WordTiming};
use crate::herdr_backend::{RoadWalked, SessionChanged, close_session_run, spent_of};
use crate::job_listener::{self, Marked, Moment};
use crate::job_run::claude;
use crate::job_run::claude::walk::{Walking, rest_limit};
use crate::lines::place::Place;
use crate::places::Ground;
use crate::places::locks::{agent_lock_path, hold};
use crate::queue::orderer::JobService;
use crate::queue::settings;
use crate::queue::stops::Stops;
use crate::run_clock::{CallAsks, PickedUpQuestion};
use crate::run_log::lines::Line;
use crate::run_log::{AgentKind, RunLog, Target};
use crate::worker_session::records::{note_answer, slot_account};
use crate::{Refusal, now_ms};

/// The settings family a send in flight is kept under, by its run.
pub const PREFIX: &str = "run_in_flight:";

/// What a send's end needs to reach its caller after the process that sent it is gone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InFlight {
  pub session: String,
  pub run: String,
  /// The key its caller sent it under, which a repeat of the send attaches by (docs/api.md, 「sessions」).
  #[serde(default)]
  pub key: Option<String>,
  pub agent: String,
  #[serde(default)]
  pub chat_id: Option<i64>,
  /// The send's run in the ledger, a chat send's or a role session's; a job's run is the job's own.
  #[serde(default)]
  pub ledger: Option<i64>,
  #[serde(default)]
  pub job: Option<i64>,
  /// The seat a role session started with no slot stands on, which nothing else keeps.
  #[serde(default)]
  pub seat: Option<String>,
  pub started_at: i64,
}

impl InFlight {
  /// Whether the send is a room's chat send, whose words the door puts in as lines of the chat page's grammar
  /// (docs/agent-control.md, 「A chat's words are lines」): a send carried for a room and for no job.
  pub fn on_chat(&self) -> bool {
    self.chat_id.is_some() && self.job.is_none()
  }

  /// The words put into this send, in the chat's own one line where it is a chat's.
  pub fn wrapped(&self, words: &str) -> String {
    if self.on_chat() {
      crate::door::resident::chat_line(words, now_ms())
    } else {
      words.to_owned()
    }
  }

  /// The words put into this send: the job's own where it is no chat's, else the chat's one line built from the
  /// words of the chat's keys.
  pub fn spoken(&self, job: &str, chat: &str) -> String {
    if self.on_chat() {
      crate::door::resident::chat_line(chat, now_ms())
    } else {
      job.to_owned()
    }
  }

  /// The call clock the send is held to: the chat's, whose cuts are worded as lines, or the call clock's.
  pub fn clock(&self) -> ToolClock {
    if self.on_chat() { ToolClock::chat() } else { ToolClock::from(&TOOL_CLOCK.call) }
  }
}

/// A send kept while it goes; a store that would not take it is said and never fails the send.
pub async fn keep(db: &sea_orm::DatabaseConnection, flight: &InFlight) {
  let text = serde_json::to_string(flight).unwrap_or_default();

  if let Err(why) = settings::set(db, &format!("{PREFIX}{}", flight.run), &text).await {
    eprintln!("{}: the send in flight was not kept: {}", flight.run, why.detail);
  }
}

/// The settings family the node a kept send waits on is kept under while it waits, by its run.
pub const NODE_WAIT_PREFIX: &str = "run_node_wait:";

/// The node a kept send waits on marked beside its record while it waits, or the mark taken away once it waits
/// no more (docs/person-nodes.md, 「Which node is a person's」); a store that would not take it is said.
pub async fn mark_node_wait(db: &sea_orm::DatabaseConnection, run: &str, node: Option<&str>) {
  let key = format!("{NODE_WAIT_PREFIX}{run}");
  let marked = match node {
    Some(node) => settings::set(db, &key, node).await,
    None => settings::forget(db, &key).await,
  };

  if let Err(why) = marked {
    eprintln!("{run}: the node it waits on was not marked beside it: {}", why.detail);
  }
}

/// The node a kept send was waiting on, where it was marked so; a store that cannot be read names none.
pub async fn node_waited(db: &sea_orm::DatabaseConnection, run: &str) -> Option<String> {
  settings::get(db, &format!("{NODE_WAIT_PREFIX}{run}")).await.ok().flatten()
}

// Why a kept send nothing names is ended: the node it waited on, where it waited for one.
fn lost_why(waited: Option<&str>) -> String {
  waited.map_or_else(
    || LOST.to_owned(),
    |node| format!("agency restarted while the send waited for {node}'s link, so no program took it"),
  )
}

/// A send no longer kept, the run and why written to the log: its end reached its caller, was handed back,
/// or nothing names it any more (docs/sessions.md, 「A restart hands the session over」). The node it waited on is
/// let go with it.
pub async fn forget(db: &sea_orm::DatabaseConnection, run: &str, why: &str) {
  mark_node_wait(db, run, None).await;

  match settings::forget(db, &format!("{PREFIX}{run}")).await {
    Ok(()) => println!("{run}: the send is no longer kept in flight: {why}"),
    Err(refusal) => eprintln!("{run}: the send kept in flight was not let go ({why}): {}", refusal.detail),
  }
}

// The runs of the sends this process carries now.
static CARRIED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
  std::sync::LazyLock::new(Default::default);

fn carried() -> std::sync::MutexGuard<'static, std::collections::HashSet<String>> {
  CARRIED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A send this process carries, marked from its start until the mark goes with its end: its own end closes
/// it, so the queue's pass leaves it alone, though its place's run ends between the roads its walk goes out
/// on (docs/sessions.md, 「A send whose program dies」).
pub struct Carrying(String);

impl Carrying {
  pub fn of(run: &str) -> Self {
    carried().insert(run.to_owned());

    Self(run.to_owned())
  }
}

impl Drop for Carrying {
  fn drop(&mut self) {
    carried().remove(&self.0);
  }
}

/// Whether this process carries a send under a run now.
pub fn carried_here(run: &str) -> bool {
  carried().contains(run)
}

/// Whether a run's send is kept in flight, which the pass ending a job left running leaves to this one.
pub async fn kept(db: &sea_orm::DatabaseConnection, run: &str) -> bool {
  settings::get(db, &format!("{PREFIX}{run}")).await.ok().flatten().is_some()
}

/// The sends kept in flight, as the store holds them.
pub async fn in_flight(db: &sea_orm::DatabaseConnection) -> Result<Vec<InFlight>, Refusal> {
  let mut sends = vec![];

  for run in settings::named(db, PREFIX).await? {
    if let Some(text) = settings::get(db, &format!("{PREFIX}{run}")).await? {
      match serde_json::from_str::<InFlight>(&text) {
        Ok(flight) => sends.push(flight),
        Err(_) => forget(db, &run, "its kept row does not read").await,
      }
    }
  }

  Ok(sends)
}

/// How a picked-up send came out: what the record holds of its end, or why it has none.
#[derive(Clone, Debug, PartialEq)]
pub enum Came {
  Answered(Box<Reply>),
  Failed(String),
  /// A send its program's own failed request ended, with the error's words and the kind the program named.
  Errored {
    error: String,
    kind: Option<String>,
  },
  /// A job's send stopped from outside, handed back at once without waiting on its program's record.
  Stopped,
}

/// Where a kept send stands in its agent's pane program's record.
#[derive(Clone, Debug, PartialEq)]
pub enum Standing {
  /// Its end is in the record.
  Ended(Came),
  /// The program is working on it, or has it waiting in its inbox.
  Going,
  /// No record names it.
  Lost,
  /// Its round is still open while the program that carried it no longer runs.
  Gone,
}

/// The name of the place whose program carries a kept send: the thrown-away session's own place where the
/// send went on one, a job's send among them (docs/api.md, 「sessions」), the agent's otherwise. A run whose hooks
/// write into a place of its own, named after the program's own session, as a job's send after its first stage
/// does, is found by the run its place's record names (docs/sessions.md, 「A restart hands the session over」).
pub fn place_name_of(data: &std::path::Path, flight: &InFlight) -> String {
  let session = SessionId(flight.session.clone());

  // A room's own program stands in the room's place, which its session's id names.
  if let (agent, agent_session::Scope::OwnRoom(room)) = crate::herdr_backend::scope_of(&session) {
    return crate::supervisor_run::own_rooms::place_key(&agent, &room);
  }

  if !crate::herdr_backend::is_apart(&session) {
    return flight.agent.clone();
  }

  let named = crate::apart_places::place_name(&session);
  let runs = |name: &str| {
    crate::door::place_run::read_run(&Place::of(data, name).path)
      .filter(|run| run.name.as_deref() == Some(flight.run.as_str()))
  };

  if runs(&named).is_some() {
    return named;
  }

  let agent: String = flight
    .agent
    .chars()
    .map(|one| if one.is_ascii_alphanumeric() || one == '-' { one } else { '-' })
    .collect();
  let prefix = format!("apart-{agent}-");
  let places = crate::lines::place::places_dir(data);
  let held = std::fs::read_dir(&places).into_iter().flatten().flatten().filter_map(|entry| {
    let name = entry.file_name().to_string_lossy().into_owned();

    if !name.starts_with(&prefix) {
      return None;
    }

    runs(&name).map(|run| (run.started_at, name))
  });

  held.max().map_or(named, |(_, name)| name)
}

/// Where a kept send stands, read from the place its program carries it in, as that program writes its
/// sends down: a dsh pane's in its record and its inbox, a Claude Code pane's in the place's run and the
/// hooks' calls (docs/sessions.md, 「A restart hands the session over」).
pub fn standing(place: &Place, flight: &InFlight) -> Standing {
  standing_with(place, flight, || standing_on_hooks(place, flight))
}

// Where a kept send stands as its place's record or inbox say it, else as its hooks do.
fn standing_with(place: &Place, flight: &InFlight, on_hooks: impl FnOnce() -> Standing) -> Standing {
  let records = record_of(&place.path).1;
  let Some(span) = span_named(&records, &flight.run) else {
    if waiting_in_inbox(&place.path, &flight.run) {
      return Standing::Going;
    }

    return on_hooks();
  };

  standing_in(&records[span])
}

// Where a send of a Claude Code pane stands, which keeps no record of agency's but the place's run, its
// hooks' calls and the session's own transcript: going while the place's run is the send's, the program
// took it — a submit since the run began — and no end has closed it; ended once the hooks have closed the
// run, its answer or its error read from the transcript the hooks name, from the run's start; lost where
// the run is another's or the program never took it.
fn standing_on_hooks(place: &Place, flight: &InFlight) -> Standing {
  let Some(run) = run_of(place, flight) else {
    return Standing::Lost;
  };
  let hooks = read_hooks(&place.path, run.started_at);
  let closed_at = match closed_on_hooks(&run, &hooks) {
    Ok(closed_at) => closed_at,
    Err(standing) => return standing,
  };
  let (lines, session, _) = hooks_round(place, &hooks, run.started_at);

  ended_on_hooks(place, &hooks, closed_at, &lines, &session)
}

// The place's run, where it is the send's.
fn run_of(place: &Place, flight: &InFlight) -> Option<PlaceRun> {
  read_run(&place.path).filter(|run| !run.person && run.name.as_deref() == Some(flight.run.as_str()))
}

// When the hooks closed the send's run, else where the send stands without that.
fn closed_on_hooks(run: &PlaceRun, hooks: &[HookRecord]) -> Result<i64, Standing> {
  if !hooks.iter().any(|hook| hook.kind == "submit") {
    return Err(Standing::Lost);
  }

  run.ended_at.ok_or(Standing::Going)
}

// Where a send whose run the hooks closed stands, its transcript's lines from the run's start in hand.
fn ended_on_hooks(
  place: &Place,
  hooks: &[HookRecord],
  closed_at: i64,
  lines: &[Value],
  session: &str,
) -> Standing {
  let failure = failure_among(hooks).map(HookRecord::failure);

  // The hooks close the run as the send ends, and the program's last lines can reach its transcript after them:
  // until the transcript ends on the send's end the round is done with, or the program reported the failure that
  // ended it, the answer read would be the one before — a notice taken up at that end opens a send of its own,
  // whose lines are still to come. A transcript that never gets that line is read as it stands once the bound
  // is past.
  let written = at_round_end(lines, notices_of(place)) || failure.is_some();

  if !written && now_ms() - closed_at < RESIDENT_RUN.hooks_end_wait_ms as i64 {
    return Standing::Going;
  }

  Standing::Ended(came_of(lines, session, failure, notices_of(place)))
}

// The session a place's hooks name and the transcript they name for it, the latest naming each.
fn named_transcript(place: &Place, hooks: &[HookRecord]) -> (String, Option<PathBuf>) {
  let named = |key: &str| hooks.iter().rev().find_map(|hook| hook.payload.get(key).and_then(Value::as_str));
  let session = named("session_id").unwrap_or_default().to_owned();
  let transcript = named("transcript_path").map(|named| transcript_here(place, named, &session));

  (session, transcript)
}

// The round a Claude Code pane's run holds, read from the transcript its hooks name from the run's start, the
// latest naming it the one the round is in, the session they name and that transcript.
fn hooks_round(
  place: &Place,
  hooks: &[HookRecord],
  started_at: i64,
) -> (Vec<Value>, String, Option<PathBuf>) {
  let (session, transcript) = named_transcript(place, hooks);
  let lines = transcript
    .as_deref()
    .and_then(|transcript| transcript_since(transcript, started_at))
    .unwrap_or_default();

  (lines, session, transcript)
}

// A file's inode, length and time of writing; none where there is no file.
type FileStamp = Option<(u64, u64, Option<SystemTime>)>;

// What a round's lines were judged at: the reader's revision and how the program's notices come back.
type RoundAt = ((u64, u64, usize), Notices);

// A place's hook calls since a moment, read again only where their file is not as it was read.
#[derive(Default)]
struct HookCalls {
  // The file as it stood before the read, and the moment read from.
  read: Option<(FileStamp, i64)>,
  calls: Arc<Vec<HookRecord>>,
}

impl HookCalls {
  fn since(&mut self, place: &Place, since: i64) -> Arc<Vec<HookRecord>> {
    let file = std::fs::metadata(hooks_file(&place.path))
      .ok()
      .map(|meta| (meta.ino(), meta.len(), meta.modified().ok()));

    if self.read != Some((file, since)) {
      self.calls = Arc::new(read_hooks(&place.path, since));
      self.read = Some((file, since));
    }

    self.calls.clone()
  }
}

// How the line a place's program stands on reads its background work's notices.
fn notices_of(place: &Place) -> Notices {
  if crate::lines::place::carries_background(&place.path) {
    Notices::Apart
  } else {
    Notices::Joined
  }
}

/// How a picked-up send's round came to an end on its program's rest, with the line its run log carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HookEnd {
  /// The round is read as ended on a send's end its record is done with.
  Round(String),
  /// The session wrote nothing to the notice put to it and is ended: its send is handed back as one that did
  /// not end.
  Session(String),
}

impl HookEnd {
  /// The line the run log carries.
  pub fn line(&self) -> &str {
    match self {
      HookEnd::Round(line) | HookEnd::Session(line) => line,
    }
  }
}

/// How a picked-up send read off its place's hooks is over though their stop left the place's run open, in the
/// words its run log carries (docs/sessions.md, 「A restart hands the session over」, docs/agent-control.md,
/// 「What a round owes, read off the record」): the stop keeps the run open while the round's count still expects
/// a send, and the count can expect one none is coming for, so the door's own rest rule reads it, look after
/// look — the program at rest (`at_rest`, herdr's reading of its pane) on a send's end over a record unchanged
/// since the last look, with no background work of the round's still going, or on such a rest with a send still
/// coming past its bound. None where the send is not such a round's: a place whose run is not the send's, is
/// closed, or is a dsh pane's record.
pub fn hook_round_end(
  place: &Place,
  flight: &InFlight,
  round: Option<&HookedRound>,
  at_rest: bool,
  rest: &mut RoundRest,
  every: Duration,
) -> Option<HookEnd> {
  let Some(HookedRound { failed, read, .. }) =
    round.filter(|_| span_named(&record_of(&place.path).1, &flight.run).is_none())
  else {
    *rest = RoundRest::default();
    crate::run_waits::park(&flight.run, false);

    return None;
  };
  let going = read.work_going;

  // A program resting while the round waits only for its own background work is no work of its agent's, on a
  // picked-up send as on a live one (docs/role-agents.md, 「When an agent is busy」).
  crate::run_waits::park(&flight.run, going && at_rest);

  // This wait reads the place's hooks with no door standing: it holds no road to the program, so it waits no
  // wake out — the silence bound ends the round, or the session where one can be ended.
  let step = rest.step(RoundLook {
    lines: read.lines,
    at_rest,
    at_end: read.at_end,
    failure_reported: *failed,
    work_going: going,
    send_coming: read.send_coming,
    wake_after: None,
    kill_after: kill_looks(every),
  });

  match step {
    RestStep::Over => Some(HookEnd::Round(rest_end_line(&read.owed, read.ends))),
    RestStep::Kill => Some(HookEnd::Session(kill_line(&read.owed, read.ends))),
    RestStep::Wake | RestStep::Waiting => None,
  }
}

/// The round a picked-up send stands in, read off its place's hooks once a look and handed to every reading of
/// that look: when its run opened, the transcript its lines were read from, how its notices come back, whether
/// the program reported a failure and what the lines say.
#[derive(Clone, Debug)]
pub struct HookedRound {
  pub started_at: i64,
  pub transcript: Option<PathBuf>,
  pub notices: Notices,
  pub failed: bool,
  pub read: RoundRead,
}

/// What the lines a round holds say of it.
#[derive(Clone, Debug)]
pub struct RoundRead {
  /// How many lines the round holds.
  pub lines: usize,
  pub at_end: bool,
  /// Whether the round waits on background work of its own that still goes: the program resting on that stands
  /// in an open round rather than at its end, and a word for the job goes into it then (docs/agent-control.md,
  /// 「Words for a running job」).
  pub work_going: bool,
  pub send_coming: bool,
  pub answered: bool,
  pub shells: Vec<ShellLeft>,
  pub owed: Owed,
  /// How many sends of the round wrote their duration line.
  pub ends: usize,
  /// Whether the round's latest words are the program's own error, which ends a send that writes no closing line.
  pub rests_on_error: bool,
}

impl RoundRead {
  // `lines` are a round's, a null among them standing for a line the round does not hold.
  fn of(lines: &[Value], notices: Notices) -> Self {
    Self {
      lines: lines.iter().filter(|line| !line.is_null()).count(),
      at_end: at_round_end(lines, notices),
      work_going: notices == Notices::Joined && background_going(lines),
      send_coming: send_coming(lines, notices),
      answered: answer_written(lines, 0),
      shells: shells_left(lines),
      owed: sends_owed(lines, notices),
      ends: duration_ends(lines),
      rests_on_error: rests_on_error(lines, 0),
    }
  }
}

// The place's run, where it is the send's and still open.
fn open_run(place: &Place, flight: &InFlight) -> Option<PlaceRun> {
  run_of(place, flight).filter(|run| run.ended_at.is_none())
}

/// The round a picked-up send stands in, read off its place's hooks and the transcript they name, read whole.
/// None where the place holds no open run of this send.
pub fn hooked_round(place: &Place, flight: &InFlight) -> Option<HookedRound> {
  let run = open_run(place, flight)?;
  let hooks = read_hooks(&place.path, run.started_at);
  let (lines, _, transcript) = hooks_round(place, &hooks, run.started_at);
  let notices = notices_of(place);

  Some(HookedRound {
    started_at: run.started_at,
    transcript,
    notices,
    failed: failure_among(&hooks).is_some(),
    read: RoundRead::of(&lines, notices),
  })
}

/// The transcript a Claude Code pane in a place writes its send into, as this machine holds it: the one its hooks
/// name, where the place stands here; and for a place on a node, whose hooks name the node's path, that session's
/// record under the configuration directory and folder of the place's program as this machine reads them, where
/// the link brings the node's transcript back (docs/sessions.md, 「A restart hands the session over」).
pub fn transcript_here(place: &Place, named: &str, session: &str) -> PathBuf {
  let on_node = place.node().is_some() && !session.is_empty();
  let mirrored = on_node.then(|| place.program()).flatten().and_then(|program| {
    let config = program.command.env.get("CLAUDE_CONFIG_DIR").filter(|dir| !dir.is_empty())?;

    harness_providers::claude_code::ClaudeCode::records_under(
      Path::new(config),
      &program.command.cwd,
      session,
    )
    .into_iter()
    .next()
  });

  mirrored.unwrap_or_else(|| PathBuf::from(named))
}

// How a Claude Code send came out, read from its transcript's lines since it went in: its error, the
// failure its place recorded, no answer, or its round's answer. The failure its place recorded stands unless a
// send of the round wrote its end after an answer: the steps a send took before its failed request are no answer,
// and the program can write them and its error to the transcript only after its hook reported the failure.
fn came_of(
  lines: &[Value],
  session: &str,
  failure: Option<(String, Option<String>)>,
  notices: Notices,
) -> Came {
  let read = read_send(lines, 0);
  let answered = answered_since(lines, 0);

  if let Some((error, kind)) = send_error(&read, answer_written(lines, 0), failure) {
    return Came::Errored { error, kind };
  }

  if !answered {
    return Came::Failed(NO_ANSWER.to_owned());
  }

  let mut reply = read.reply(session, read.spend.clone());
  let round = read_round(lines, notices);

  if !round.text.is_empty() {
    reply.text = round.text;
  }

  reply.answers = round.answers;

  Came::Answered(Box::new(reply))
}

/// A send's pane of its own, which no place stands for — a role's send on Claude Code's own provider, a
/// job's among them: the execution its run opened, the pane and the program its liveness row names, the
/// session's transcript it reads, when the execution began, and the road and folder the row names.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnPane {
  pub execution: String,
  pub pane: Option<String>,
  pub transcript: std::path::PathBuf,
  pub session: String,
  pub program: Option<crate::door::liveness::Program>,
  pub started_at: i64,
  pub provider: String,
  pub model: String,
  pub effort: Option<String>,
  pub role: Option<String>,
  pub line: Option<String>,
  pub cwd: Option<String>,
}

/// The pane of its own a kept send went out in, found through the open execution its run opened and that
/// execution's liveness row; none where the run opened no such execution. The program is the one the row
/// names, else the process whose command line carries the session. A row that cannot be read is an error naming
/// the run.
pub async fn own_pane(db: &sea_orm::DatabaseConnection, run: &str) -> Result<Option<OwnPane>, String> {
  let row = one(
    db,
    r#"SELECT l."execution", l."pane", l."session", l."records", l."program_pid", l."program_birth",
              e."body"
       FROM "run_liveness" l JOIN "agent_executions" e ON e."id" = l."execution"
       WHERE l."run" = $1 AND (e."body"::jsonb)->>'endedAt' IS NULL
         AND COALESCE((e."body"::jsonb)->'resident', 'null'::jsonb) = 'null'::jsonb
       ORDER BY l."opened_at" DESC LIMIT 1"#,
    vec![run.into()],
  )
  .await
  .map_err(|why| format!("run {run}: its pane could not be read: {}", why.detail))?;
  let Some(row) = row else {
    return Ok(None);
  };
  let fault =
    |what: &str, why: &dyn std::fmt::Display| format!("run {run}: its {what} could not be read: {why}");
  let text = |column: &str| row.try_get::<Option<String>>("", column).map_err(|why| fault(column, &why));
  let Some(records) = text("records")? else {
    return Ok(None);
  };
  let records: Vec<String> = serde_json::from_str(&records).map_err(|why| fault("records", &why))?;
  let Some(body) = text("body")? else {
    return Ok(None);
  };
  let body: Value = serde_json::from_str(&body).map_err(|why| fault("body", &why))?;
  let session = text("session")?.unwrap_or_default();
  let pid = row
    .try_get::<Option<i64>>("", "program_pid")
    .map_err(|why| fault("program_pid", &why))?;
  let program = match pid.and_then(|pid| i32::try_from(pid).ok()) {
    Some(pid) => Some(crate::door::liveness::Program {
      pid,
      birth: text("program_birth")?,
    }),
    None => crate::door::liveness::program_of_session(&session),
  };

  let named = |key: &str| body.get(key).and_then(Value::as_str).map(str::to_owned);

  let (Some(execution), Some(transcript)) =
    (text("execution")?, records.first().map(std::path::PathBuf::from))
  else {
    return Ok(None);
  };

  Ok(Some(OwnPane {
    execution,
    pane: text("pane")?,
    transcript,
    session,
    program: program.clone(),
    started_at: body.get("startedAt").and_then(Value::as_i64).unwrap_or_default(),
    provider: named("provider").unwrap_or_default(),
    model: named("model").unwrap_or_default(),
    effort: named("effort"),
    role: named("role"),
    line: named("line"),
    cwd: program.and_then(|program| program_cwd(program.pid)),
  }))
}

// The folder a program stands in, as its own process names it.
fn program_cwd(pid: i32) -> Option<String> {
  std::fs::read_link(format!("/proc/{pid}/cwd"))
    .ok()
    .map(|path| path.to_string_lossy().into_owned())
}

// A thrown-away session's scope, remembered so its state answers by id while its picked-up send goes on
// (docs/sessions.md, 「A restart hands the session over」): the provider, model and folder its execution row
// names, and the role, line and folder the row and its program hold.
async fn carried_apart(ground: &Ground, flight: &InFlight, place: &Place, pane: Option<&OwnPane>) {
  let session = SessionId(flight.session.clone());

  if !crate::herdr_backend::is_apart(&session) {
    return;
  }

  let scope = match pane {
    Some(pane) => Some(Apart {
      provider: pane.provider.clone(),
      model: pane.model.clone(),
      effort: pane.effort.clone(),
      cwd: pane.cwd.clone().unwrap_or_default(),
      role: pane.role.clone(),
      line: pane.line.clone(),
      seat: flight.seat.clone(),
      ..Apart::default()
    }),
    None => {
      let cwd = place.running().and_then(|running| program_cwd(running.pid));
      let row = open_rows(ground, &flight.run).await.into_iter().next();

      row.map(|row| Apart {
        provider: row.text("provider").unwrap_or_default().to_owned(),
        model: row.text("model").unwrap_or_default().to_owned(),
        effort: row.text("effort").map(str::to_owned),
        cwd: cwd.unwrap_or_default(),
        role: row.text("role").map(str::to_owned),
        line: row.text("line").map(str::to_owned),
        seat: flight.seat.clone(),
        ..Apart::default()
      })
    }
  };

  if let Some(scope) = scope {
    crate::herdr_backend::remember_carried(ground, session, flight.agent.clone(), scope);
  }
}

/// Where a send in a pane of its own stands, read from its session's transcript since its execution began:
/// lost where the program never took it, no words handed over standing there, whatever the program is doing;
/// going while the round there is still working and its program stands; ended once the round has ended, its
/// answer or its error read from it; ended failed where the program is gone with the round open.
pub fn standing_in_pane(pane: &OwnPane) -> Standing {
  let lines = transcript_since(&pane.transcript, pane.started_at).unwrap_or_default();

  standing_in_lines(pane, &lines)
}

// Where a kept send in a pane of its own stands, read off its transcript's lines from the send's beginning.
fn standing_in_lines(pane: &OwnPane, lines: &[Value]) -> Standing {
  if !prompted_since(lines, 0) {
    return Standing::Lost;
  }

  // A pane of its own carries a role's send, whose line never carries its background apart.
  let round = read_round(lines, Notices::Joined);

  match round.state {
    RoundState::Interrupted => Standing::Ended(Came::Failed("the send was interrupted".to_owned())),
    RoundState::Ended if send_closed_since(lines, 0) => {
      Standing::Ended(came_of(lines, &pane.session, None, Notices::Joined))
    }
    // A send its failed request ended writes its error in the answer's place and no closing line, and its program
    // stands at rest on it: the send is over.
    _ if rests_on_error(lines, 0) => Standing::Ended(came_of(lines, &pane.session, None, Notices::Joined)),
    _ if pane.program.as_ref().is_some_and(crate::door::liveness::alive_here) => Standing::Going,
    _ => Standing::Gone,
  }
}

/// Whether the program a picked-up send stands on still runs: the process its pane of its own names, where it
/// has one and its place is on this machine, whatever place the send is read in, since a place a job's hooks
/// write into records no program of its own; the program its place records otherwise.
pub fn program_stands(place: &Place, own: Option<&OwnPane>) -> bool {
  match own {
    Some(own) if place.node().is_none() => {
      own.program.as_ref().is_some_and(crate::door::liveness::alive_here)
    }
    _ => place.program_alive().is_some(),
  }
}

// Why a send whose end its program wrote with no answer ended.
const NO_ANSWER: &str = "the pane program wrote no answer";

/// Where a send put into a place under a name stands, the sends put in under that name before it being
/// `before`: read from the place's record where the program took it, going where it waits in the inbox, and
/// lost where neither holds it.
pub fn standing_after(place: &Place, name: &str, before: usize) -> Standing {
  let records = record_of(&place.path).1;
  let Some(span) = span_named_after(&records, name, before) else {
    let taken = (0..).take_while(|count| span_named_after(&records, name, *count).is_some()).count();

    return if taken == before && waiting_in_inbox(&place.path, name) {
      Standing::Going
    } else {
      Standing::Lost
    };
  };

  standing_in(&records[span])
}

// Where a send stands, read from its lines of the record.
fn standing_in(lines: &[Value]) -> Standing {
  let provider = provider_named(lines).unwrap_or_default();
  let (state, error, reply) = read_run_on(lines, "", &provider);

  match state {
    State::Working => Standing::Going,
    State::Interrupted => Standing::Ended(Came::Failed("the send was interrupted".to_owned())),
    State::Ended => Standing::Ended(match error {
      Some(error) => Came::Failed(error),
      None if reply.text.is_empty() => Came::Failed(NO_ANSWER.to_owned()),
      None => Came::Answered(Box::new(reply)),
    }),
  }
}

// Why a send no record names ended.
const LOST: &str = "agency restarted while the send went, and no record its program keeps names it";
/// The ending of a job's send let go at the server's start for its job to be launched again: the end its repeated
/// send is answered with is no end of the job's, and `continues` names the session its program worked in.
pub const LET_GO: &str = "let-go";

// Why a send whose program went away while it was attached to ended.
const GONE: &str = "the pane program went away while the send was picked up after agency restarted";

// What a picked-up send's log says where it begins to follow the send, and where it cannot.
const FOLLOWS: &str = "The send was picked up again after agency restarted. Its log follows it from here.";
const CANNOT_FOLLOW: &str = "The send was picked up again after agency restarted, and its log cannot follow it: \
                             the record its program writes holds nothing this process can read.";
const NOTED: &str = "The send was picked up again after agency restarted.";

// Whether the line saying where the log stands with a picked-up send is written yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
  Nothing,
  Follows,
  Cannot,
}

/// A picked-up send's record read into its run log while the send goes on (docs/sessions.md, 「A restart
/// hands the session over」): what the process before this one filed is passed over, and each look files
/// what the record gained since, so a screen following the log follows the send rather than standing at the
/// line the restart left. Where no record this process can read names the send, the log says so instead.
struct Following {
  log: RunLog,
  source: String,
  // A Claude Code pane's transcript, read as it grows, how many of its lines are filed, and where the send's
  // own lines begin in it.
  tail: Option<Tail>,
  fed: usize,
  begins: usize,
  // The moment the send's lines begin at, how often the reader had read its record from the start when they
  // were last found, and whether the reader is armed on the transcript a place's hooks name.
  since: i64,
  restarts: u64,
  hooked: bool,
  calls: HookCalls,
  // The words put in to be read at once that the record does not show taken yet.
  timed: Vec<WordTiming>,
  // What the round's lines said when last read, and what they were read at.
  round: Option<(RoundAt, RoundRead)>,
  // A dsh pane's record, and how many of the send's progress and answer lines are filed.
  place: Option<PathBuf>,
  place_fed: usize,
  said: Said,
}

impl Following {
  /// The writer of a picked-up send's lines, armed on the record this look names where one names it.
  async fn of(ground: &Ground, flight: &InFlight, place: &Place, pane: Option<&OwnPane>) -> Self {
    let mut following = Self {
      log: RunLog::new(Target {
        agent: flight.agent.clone(),
        kind: AgentKind::of_job_or(flight.job, AgentKind::Unnamed),
        run: flight.run.clone(),
        chat_id: flight.chat_id,
        job_id: flight.job,
      }),
      source: String::new(),
      tail: None,
      fed: 0,
      begins: 0,
      since: 0,
      restarts: 0,
      hooked: false,
      calls: HookCalls::default(),
      timed: vec![],
      round: None,
      place: None,
      place_fed: 0,
      said: Said::Nothing,
    };

    following.arm(ground, flight, place, pane).await;

    following
  }

  // Arms the reader on the record this look names, where one names it and no reader stands yet.
  async fn arm(&mut self, ground: &Ground, flight: &InFlight, place: &Place, pane: Option<&OwnPane>) {
    if self.tail.is_some() || self.place.is_some() {
      return;
    }

    if let Some(pane) = pane {
      self.source = CLAUDE_CODE.to_owned();

      let read = reading(ground, flight, &pane.transcript, pane.started_at, false).await;

      self.armed(read, pane.started_at, false);

      return;
    }

    let (_, records) = record_of(&place.path);

    if let Some(span) = span_named(&records, &flight.run) {
      self.source = provider_named(&records[span]).unwrap_or_default();
      self.place = Some(place.path.clone());
      self.place_fed = filed(ground, flight).await;

      return;
    }

    // A Claude Code pane in a place keeps its send in the session's transcript its hooks name, not in the
    // place's own record.
    if let Some((transcript, since)) = claude_place(place, flight) {
      self.source = CLAUDE_CODE.to_owned();

      let read = reading(ground, flight, &transcript, since, true).await;

      self.armed(read, since, true);
    }
  }

  fn armed(&mut self, (tail, fed, begins): (Tail, usize, usize), since: i64, hooked: bool) {
    self.restarts = tail.restarts();
    self.tail = Some(tail);
    self.fed = fed;
    self.begins = begins;
    self.since = since;
    self.hooked = hooked;
    self.round = None;
    // Their places are lines of the record left behind.
    self.timed.clear();
  }

  // One look at the record the reader is armed on, each held word judged against what it read.
  fn look(&mut self) {
    self.read_on();

    if let Some(tail) = &self.tail {
      word_timing::note_taken(&mut self.timed, tail.lines());
    }
  }

  // The send's beginning found again wherever the record was read again from its start.
  fn read_on(&mut self) {
    let Some(tail) = &mut self.tail else { return };

    tail.look();

    if tail.restarts() == self.restarts {
      return;
    }

    let begins = Spots::of(tail.path(), self.since, None).begins;

    if begins != self.begins {
      let mut again = Tail::from_line(tail.path(), begins.min(self.fed));

      if self.hooked {
        again = again.stamped_from(self.since);
      }

      again.look();
      *tail = again;
      self.begins = begins;
    }

    self.restarts = tail.restarts();
    self.round = None;
  }

  // The lines of the send the reader holds, as its last look read them.
  fn send_lines(&self) -> &[Value] {
    self.tail.as_ref().and_then(|tail| tail.lines().get(self.begins..)).unwrap_or_default()
  }

  // Whether the reader is armed on the transcript a place's hooks name now.
  fn reads(&self, transcript: Option<&Path>) -> bool {
    self.hooked && transcript.is_some() && self.tail.as_ref().map(Tail::path) == transcript
  }

  // Turns a reader armed off a place's hooks to the transcript they name now, what the one it leaves still
  // holds unfiled filed first.
  async fn follow_hooks(&mut self, ground: &Ground, flight: &InFlight, place: &Place) {
    if !self.hooked {
      return;
    }

    let Some(run) = run_of(place, flight) else { return };
    let calls = self.calls.since(place, run.started_at);
    let Some(transcript) = named_transcript(place, &calls).1 else { return };

    if self.reads(Some(&transcript)) {
      return;
    }

    self.file(ground, flight).await;

    let read = reading(ground, flight, &transcript, run.started_at, true).await;

    self.armed(read, run.started_at, true);
  }

  // Where the send stands off its place's record or hooks, the lines of a closed run read off the reader where
  // it is armed on the transcript the hooks name.
  fn standing_in_place(&mut self, place: &Place, flight: &InFlight) -> Standing {
    if !self.hooked {
      return standing(place, flight);
    }

    standing_with(place, flight, || {
      let Some(run) = run_of(place, flight) else {
        return Standing::Lost;
      };
      let calls = self.calls.since(place, run.started_at);
      let closed_at = match closed_on_hooks(&run, &calls) {
        Ok(closed_at) => closed_at,
        Err(standing) => return standing,
      };
      let (session, transcript) = named_transcript(place, &calls);

      if !self.reads(transcript.as_deref()) {
        return standing_on_hooks(place, flight);
      }

      self.look();

      ended_on_hooks(place, &calls, closed_at, self.send_lines(), &session)
    })
  }

  // What the send came to off its place's hooks and the transcript they name, its program's error standing for
  // the end its hooks have not closed.
  fn came_in_place(&mut self, place: &Place, flight: &InFlight) -> Option<Came> {
    let run = run_of(place, flight)?;
    let calls = self.calls.since(place, run.started_at);
    let (session, transcript) = named_transcript(place, &calls);
    let failure = failure_among(&calls).map(HookRecord::failure);
    let notices = notices_of(place);

    if self.reads(transcript.as_deref()) {
      self.look();

      return Some(came_of(self.send_lines(), &session, failure, notices));
    }

    let (lines, session, _) = hooks_round(place, &calls, run.started_at);

    Some(came_of(&lines, &session, failure, notices))
  }

  // The round the send stands in off its place's hooks, its lines read off the reader where it is armed on the
  // transcript they name, and judged again only where they changed.
  fn round_in_place(&mut self, place: &Place, flight: &InFlight) -> Option<HookedRound> {
    if self.tail.is_none() {
      return hooked_round(place, flight);
    }

    let run = open_run(place, flight)?;
    let calls = self.calls.since(place, run.started_at);
    // A pane of its own is read off the record its program writes, any other off the one the hooks name.
    let transcript = if self.hooked {
      named_transcript(place, &calls).1
    } else {
      self.tail.as_ref().map(|tail| tail.path().to_owned())
    };

    if self.hooked && !self.reads(transcript.as_deref()) {
      return hooked_round(place, flight);
    }

    self.look();

    let notices = notices_of(place);
    let at = (self.tail.as_ref()?.revision(), notices);
    let read = match &self.round {
      Some((held, read)) if *held == at => read.clone(),
      _ => {
        let read = RoundRead::of(self.send_lines(), notices);

        self.round = Some((at, read.clone()));
        read
      }
    };

    Some(HookedRound {
      started_at: run.started_at,
      transcript,
      notices,
      failed: failure_among(&calls).is_some(),
      read,
    })
  }

  /// Files what the send's record gained since the last look, saying once where the log stands with it.
  async fn feed(&mut self, ground: &Ground, flight: &InFlight, place: &Place, pane: Option<&OwnPane>) {
    self.arm(ground, flight, place, pane).await;

    // The hooks can name another transcript between a look's start and here, where a send's end is read.
    if pane.is_none() {
      self.follow_hooks(ground, flight, place).await;
    }

    let armed = self.tail.is_some() || self.place.is_some();
    let say = match (armed, self.said) {
      (true, Said::Nothing | Said::Cannot) => Some((FOLLOWS, Said::Follows)),
      (false, Said::Nothing) => Some((CANNOT_FOLLOW, Said::Cannot)),
      _ => None,
    };

    if let Some((line, said)) = say {
      self.log.write(&ground.db, Line::note(line)).await;
      self.said = said;
    }

    if self.tail.is_some() {
      self.file(ground, flight).await;
      self.look();

      // What the send has written so far answers the output read under its own run.
      if let Some(tail) = &self.tail {
        shown(ground, flight, answer_since(tail.lines(), self.begins));
      }

      return;
    }

    let Some(path) = &self.place else { return };
    let (written, records) = record_of(path);
    let Some(span) = span_named(&records, &flight.run) else { return };

    shown(ground, flight, read_run_on(&records[span.clone()], "", &self.source).2.text);

    let mut seen = 0usize;
    let mut fresh = vec![];

    for (line, record) in written[span.clone()].iter().zip(&records[span]) {
      if matches!(record.get("kind").and_then(Value::as_str), Some("progress" | "answer")) {
        if seen >= self.place_fed {
          fresh.push(line.clone());
        }

        seen += 1;
      }
    }

    if !fresh.is_empty() {
      self.log.feed(&ground.db, &fresh, &self.source).await;
      self.place_fed += fresh.len();
    }
  }
}

impl Following {
  // Files the lines the reader's record gained, as they were written.
  async fn file(&mut self, ground: &Ground, flight: &InFlight) {
    self.look();

    let Some(tail) = &mut self.tail else { return };

    // A record replaced under the reader is read again from where its newest filed line stands.
    if tail.lines().len() < self.fed {
      let newest = newest_source(ground, flight).await;

      self.fed = Spots::of(tail.path(), i64::MAX, newest.as_deref()).resumed.unwrap_or(0);
    }

    let raw = tail.raw();

    if raw.len() > self.fed {
      self.log.feed(&ground.db, &raw[self.fed..], &self.source).await;
      self.fed = raw.len();
    }

    // The reader holds the send's lines from its beginning, and the lines as written until they are filed.
    tail.forget_before(self.begins.min(self.fed));
    tail.forget_raw_before(self.fed);
  }

  // Where the send in a pane of its own stands, read off the lines its reader holds rather than the transcript
  // parsed again; the transcript is read whole only where no reader is armed on it.
  fn standing_in(&mut self, pane: &OwnPane) -> Standing {
    self.look();

    match self.tail {
      Some(_) => standing_in_lines(pane, self.send_lines()),
      None => standing_in_pane(pane),
    }
  }
}

// What a picked-up send has written so far, shown to the output read under its own run.
fn shown(ground: &Ground, flight: &InFlight, text: String) {
  ground.outputs.shown(&SessionId(flight.session.clone()), text);
}

// One whole transcript read at a time by the pickup: every send in flight is picked up at once at start,
// several of them on the supervisor's one long transcript, and each is read through twice, a line at a time,
// before its reader holds only the lines from where the send begins.
static WHOLE_READS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

// A transcript read from the line the run's log last took out of it, else from the send's beginning: the
// transcript as it stands now, holding only the lines from where either begins, how many of its lines are
// filed, and where the send's lines begin.
async fn reading(
  ground: &Ground,
  flight: &InFlight,
  transcript: &Path,
  since: i64,
  stamped: bool,
) -> (Tail, usize, usize) {
  let newest = newest_source(ground, flight).await;
  let _one = WHOLE_READS.acquire().await;
  let spots = Spots::of(transcript, since, newest.as_deref());
  let fed = spots.resumed.unwrap_or(spots.begins).min(spots.count);
  let mut tail = Tail::from_line(transcript, spots.begins.min(fed));

  if stamped {
    tail = tail.stamped_from(since);
  }

  tail.look();

  (tail, fed, spots.begins)
}

// Where a picked-up send's lines stand in its transcript, read a line at a time so no more than one line is
// held while the whole is read.
struct Spots {
  // The first line stamped at or after the send began, else the end.
  begins: usize,
  // The line after the newest one the run's log filed, by the id that line carried; none where the
  // transcript no longer names it.
  resumed: Option<usize>,
  count: usize,
}

impl Spots {
  fn of(transcript: &Path, since: i64, newest: Option<&str>) -> Self {
    let mut begins = None;
    let mut resumed = None;
    let mut count = 0;

    crate::door::record::each_line(transcript, |at, record| {
      if begins.is_none() && stamped_since(&record, since) {
        begins = Some(at);
      }

      if newest.is_some_and(|newest| names_source(&record, newest)) {
        resumed = Some(at + 1);
      }

      count = at + 1;
    });

    Self {
      begins: begins.unwrap_or(count),
      resumed,
      count,
    }
  }
}

// The newest line of the run's log that came out of its program's record, by the id the record carried: where
// a transcript's lines are filed again, they begin after the record that id names.
async fn newest_source(ground: &Ground, flight: &InFlight) -> Option<String> {
  one(
    &ground.db,
    r#"SELECT "source_id" FROM "agent_log"
       WHERE "agent" = $1 AND "run" = $2 AND "source_id" IS NOT NULL
       ORDER BY "id" DESC LIMIT 1"#,
    vec![flight.agent.clone().into(), flight.run.clone().into()],
  )
  .await
  .ok()
  .flatten()
  .and_then(|row| row.try_get::<Option<String>>("", "source_id").ok().flatten())
}

// Whether a record is the one a filed line came from, by the id it carried.
fn names_source(record: &Value, newest: &str) -> bool {
  record.pointer("/message/id").and_then(Value::as_str) == Some(newest)
    || record.get("uuid").and_then(Value::as_str) == Some(newest)
}

// The transcript a Claude Code pane in a place writes its send into, and when that run began, where the
// place's run is the send's and its hooks name the session's transcript.
fn claude_place(place: &Place, flight: &InFlight) -> Option<(PathBuf, i64)> {
  let run = run_of(place, flight)?;
  let hooks = read_hooks(&place.path, run.started_at);

  Some((named_transcript(place, &hooks).1?, run.started_at))
}

/// Every send the process before this one left in flight, read at start from the place its program carries
/// it in: handed back where it ended, attached to where it goes on, the lease bound to its run then standing
/// as seen and its open execution rows kept as this process's own, ended as lost where nothing names it or
/// its program never took it, the pane of its own closed then. A job's lost send is let go, and its job is
/// launched again from the words it keeps.
pub async fn at_start(ground: &Arc<Ground>) -> Result<usize, Refusal> {
  let sends = in_flight(&ground.db).await?;
  let count = sends.len();

  for flight in sends {
    let name = place_name_of(&ground.roots.data, &flight);
    let place = Place::of(&ground.roots.data, &name);

    // The send answers the output read under the run it went in with, and a repeat of its send attaches to
    // it by its caller's key, from before its end is read until that end is handed back.
    ground.outputs.begun(&SessionId(flight.session.clone()), &flight.run);

    if let Some(key) = &flight.key {
      ground.send_keys.stand(&flight.session, key);
    }

    // A send whose record cannot be read is left as it stands, its job's send neither lost nor launched again,
    // and the reason is logged.
    let (now, pane) = match found(ground, &place, &flight).await {
      Ok(found) => found,
      Err(why) => {
        eprintln!("send {}: where it stands could not be read, so it is left as it is: {why}", flight.run);
        continue;
      }
    };
    // The pane of its own the send went out in, closed once its end is handed back, though the send is read
    // in its place: a job's send has its hooks write into a place of its own and stands in a pane of its own.
    let own = match &pane {
      Some(pane) => Some(pane.clone()),
      None => match own_pane(&ground.db, &flight.run).await {
        Ok(own) => own,
        Err(why) => {
          eprintln!("send {}: its pane could not be read, so it is left as it is: {why}", flight.run);
          continue;
        }
      },
    };
    // A send read going in the place its hooks write into has lost its program where the program of its pane
    // of its own no longer runs.
    let now = match now {
      Standing::Going if own.is_some() && !program_stands(&place, own.as_ref()) => Standing::Gone,
      now => now,
    };

    match now {
      Standing::Ended(came) => {
        let mut following = Following::of(ground, &flight, &place, pane.as_ref()).await;

        following.feed(ground, &flight, &place, pane.as_ref()).await;
        end_followed(ground, &place, own.as_ref(), &flight, &mut following, came).await;
        close_pane(ground, own.as_ref()).await;
      }
      // No program took a job's send, so the job is launched again from the words it keeps; the pane of its
      // own that stands on nothing is closed with its rows.
      Standing::Lost if flight.job.is_some() => {
        let_go(ground, &flight, own.as_ref(), None, "no program took it; its job is launched again").await
      }
      // A job's send whose program did not outlive the restart goes out again in a new program on the session
      // that program was working in, its job launched again after the pickup.
      Standing::Gone if let Some(job) = flight.job => {
        let worked = match &own {
          Some(own) => Some(resumed_from(own)),
          None => resident_worked(&open_rows(ground, &flight.run).await),
        };

        if let Some(worked) = &worked {
          let resumes = Moment::Resumes {
            worked: worked.clone(),
            words: RESIDENT_RUN.resumed_words.clone(),
          };

          job_listener::tell(ground, Some(job), resumes).await;
        }

        let_go(
          ground,
          &flight,
          own.as_ref(),
          worked.map(|worked| worked.session),
          "its program did not outlive the restart; its job is resumed",
        )
        .await
      }
      Standing::Gone => {
        let mut following = Following::of(ground, &flight, &place, pane.as_ref()).await;

        following.feed(ground, &flight, &place, pane.as_ref()).await;
        hand_back(ground, &place, &flight, Came::Failed(GONE.to_owned()), true).await;
        close_pane(ground, own.as_ref()).await;
      }
      Standing::Lost => {
        let why = lost_why(node_waited(&ground.db, &flight.run).await.as_deref());

        hand_back(ground, &place, &flight, Came::Failed(why), false).await;
        close_pane(ground, own.as_ref()).await;
      }
      Standing::Going => {
        // The adopted send stands as seen: the lease bound to its run is given back by its end, or by its
        // program found gone, and never waits on a sight of it this process would not have.
        if let Err(why) = crate::order_run::dispatch::seen_standing(&ground.db, &flight.run).await {
          eprintln!("{}: the lease bound to the adopted send was not marked seen: {why}", flight.run);
        }

        // Its rows are this process's from now, before any pass of the executions reads their collector.
        own_rows(ground, &flight.run).await;
        carried_apart(ground, &flight, &place, own.as_ref()).await;

        let ground = ground.clone();

        tokio::spawn(async move { attach(&ground, &name, place, pane, own, flight).await });
      }
    }
  }

  Ok(count)
}

// A job's kept send let go for its job to be launched again after the pickup: its output read ended, a send
// repeated under its key answered failed as the send's end, marked as let go, its rows and its pane of its own
// closed, and the send no longer kept, so the launches that follow the pickup take its job up.
async fn let_go(
  ground: &Ground,
  flight: &InFlight,
  own: Option<&OwnPane>,
  continues: Option<String>,
  why: &str,
) {
  ground.outputs.ended(&SessionId(flight.session.clone()), &flight.run);

  // A job's caller is the job itself, launched again from the words it keeps: here after this pickup, or by a
  // pipeline apart that reads this end.
  if let Some(key) = &flight.key {
    let end = SendEnd::failed(&flight.run, LOST.to_owned(), None);

    ground
      .send_keys
      .ended(
        &ground.db,
        &flight.session,
        key,
        &SendEnd {
          ending: Some(LET_GO.to_owned()),
          continues,
          ..end
        },
      )
      .await;
  }

  close_rows(ground, &flight.run, false).await;
  close_pane(ground, own).await;
  forget(&ground.db, &flight.run, why).await
}

/// The session a job's send a standing program carried worked in, read off that send's open row, since such a send
/// has no pane of its own: the session the row went out on, else the one the record the program writes names, on
/// the provider, model and effort the row names; none where no open row is a standing program's.
pub fn resident_worked(rows: &[Row]) -> Option<crate::job_listener::Resumed> {
  rows.iter().find_map(|row| {
    let resident = row.body.get("resident").filter(|resident| resident.is_object())?;
    let written = resident
      .get("record")
      .and_then(Value::as_str)
      .and_then(|record| Path::new(record).file_stem())
      .map(|stem| stem.to_string_lossy().into_owned());
    let session = row
      .text("sessionId")
      .map(str::to_owned)
      .filter(|session| !session.is_empty())
      .or(written)
      .filter(|session| !session.is_empty())?;

    Some(crate::job_listener::Resumed {
      provider: row.text("provider").unwrap_or_default().to_owned(),
      account: None,
      model: row.text("model").unwrap_or_default().to_owned(),
      session,
      effort: row.text("effort").map(str::to_owned),
      prefix: None,
    })
  })
}

/// The session a job's send whose program went away is resumed on: the one the transcript its program wrote
/// names, on the provider, model and effort its execution row names.
pub fn resumed_from(own: &OwnPane) -> crate::job_listener::Resumed {
  let written = own.transcript.file_stem().map(|stem| stem.to_string_lossy().into_owned());

  crate::job_listener::Resumed {
    provider: own.provider.clone(),
    account: None,
    model: own.model.clone(),
    session: written.filter(|stem| !stem.is_empty()).unwrap_or_else(|| own.session.clone()),
    effort: own.effort.clone(),
    prefix: None,
  }
}

// Where a kept send stands as the pickup reads it: in its place's record, else in a pane of its own, which a
// send no place names may have gone out in.
async fn found(
  ground: &Ground,
  place: &Place,
  flight: &InFlight,
) -> Result<(Standing, Option<OwnPane>), String> {
  let now = standing(place, flight);

  // A job's send still in its place's inbox, with no program recorded there and no pane of its own, was never taken:
  // the process that would have started its program is gone, so it is lost and its job is launched again, rather
  // than kept for a program nobody starts (docs/sessions.md, 「A restart hands the session over」).
  if now == Standing::Going
    && flight.job.is_some()
    && place.running().is_none()
    && waiting_in_inbox(&place.path, &flight.run)
    && own_pane(&ground.db, &flight.run).await?.is_none()
  {
    return Ok((Standing::Lost, None));
  }

  if now != Standing::Lost {
    return Ok((now, None));
  }

  Ok(match own_pane(&ground.db, &flight.run).await? {
    Some(pane) => (standing_in_pane(&pane), Some(pane)),
    None => (Standing::Lost, None),
  })
}

/// The sends this process carries that a restart would cut (docs/sessions.md, 「A restart hands the session
/// over」, what the deployment's quiet counts): each no job's, and one no program's record names yet, so the
/// pickup at the next start, reading as it does here, would find nothing to attach to. A job's send is left
/// out, since the lease pass takes its item again; a send waiting for its node's link, which the next start ends; a send this process does not carry, which the reap or the
/// next start ends; and a send of a supervisor removed, which ends with it.
pub async fn unresumable(ground: &Ground) -> Result<Vec<InFlight>, Refusal> {
  let mut cut = vec![];

  for flight in in_flight(&ground.db).await? {
    if flight.job.is_some() || !carried_here(&flight.run) || !agent_stands(ground, &flight).await {
      continue;
    }

    let place = Place::of(&ground.roots.data, &place_name_of(&ground.roots.data, &flight));

    // A send waiting for its node's link has started nothing, and the next server ends it with why
    // (docs/sessions.md, 「A restart hands the session over」), so the deployment waits on none.
    if found(ground, &place, &flight).await.map_err(Refusal::failed)?.0 == Standing::Lost
      && node_waited(&ground.db, &flight.run).await.is_none()
    {
      cut.push(flight);
    }
  }

  Ok(cut)
}

// Whether the agent a kept send is carried for still stands: a thrown-away session's send stands with its
// session, any other with the row of its agent's kind, so the sends of a supervisor removed are no work a restart would cut
// (docs/supervisors.md, 「Adding and removing a supervisor」). A row that cannot be read counts the send.
async fn agent_stands(ground: &Ground, flight: &InFlight) -> bool {
  if crate::herdr_backend::is_apart(&SessionId(flight.session.clone())) {
    return true;
  }

  // A checkout's session is scoped to the worker; every other a session keeps is a supervisor's.
  let row = match crate::herdr_backend::scope_of(&SessionId(flight.session.clone())).1 {
    agent_session::Scope::Worker => {
      crate::places::AgentRow::checkout_named(&ground.db, &flight.agent).await
    }
    _ => crate::places::AgentRow::supervisor_named(&ground.db, &flight.agent).await,
  };

  row.map_or(true, |row| row.is_some())
}

// A send the program goes on with, waited on with its place's program held, so no send of this process
// goes into it meanwhile, and handed back once the record says it ended; a program gone is a send gone. A
// cancellation of its run cuts it short with its surface's interrupt, as the door carrying a live send
// does: a job's send is handed back stopped at once, and its place and pane ended with it, while a send of
// no job is waited on and the record's end handed back as any other. A thrown-away session's place it was
// carried in is ended once the end is handed back, its session ending with its send, and the pane of the
// send's own, `own`, is closed, as the door closes it with its run, whether the send was read in it (`pane`) or
// in its place.
async fn attach(
  ground: &Ground,
  name: &str,
  place: Place,
  pane: Option<OwnPane>,
  own: Option<OwnPane>,
  flight: InFlight,
) {
  {
    let _held = hold(agent_lock_path(&ground.roots.data, name)).await;

    waited(ground, &place, pane.as_ref(), own.as_ref(), &flight, flight.clock()).await;
  }

  close_pane(ground, own.as_ref()).await;

  if crate::apart_places::is_apart_place(&ground.roots.data, name) {
    crate::apart_places::end(ground, name).await;
  }

  crate::apart_places::end_run_places(ground, &flight.run, name).await;
}

// A pane of the send's own closed once its end is handed back.
async fn close_pane(ground: &Ground, pane: Option<&OwnPane>) {
  if let (Some(herdr), Some(pane)) = (&ground.herdr, pane.and_then(|pane| pane.pane.as_deref())) {
    let _ = herdr.call("pane.close", json!({ "pane_id": pane }), None).await;
  }

  // Whatever the adopted run started ends with it (docs/run-groups.md).
  if let Some(own) = pane
    && let Some(line) = crate::run_groups::end_of_run(&ground.roots.data, &own.execution).await
  {
    println!("{line}");
  }
}

/// Whether a picked-up send's tool calls are held to the call clock, as its live send's were: a job's send,
/// a role session's and a supervisor's are, and a conversation a caller opened is not
/// (docs/agent-control.md, 「A run's tool calls are held to a clock」).
pub fn holds_call_clock(flight: &InFlight) -> bool {
  let session = agent_session::SessionId(flight.session.clone());

  flight.job.is_some() || !crate::herdr_backend::is_conversation(&session)
}

// An adopted send waited on until its end is handed back: read in its place, or in its pane of its own (`pane`),
// its program the one in its pane of its own (`own`) wherever it is read. Its record is read into the run log
// on every look, so the log follows the send as a live one's would. A
// job's send, a role session's and a supervisor's are held to the same tool clock as a door's: a blocked
// call is cut so the send can go on, and a stop cuts it — at once for a job's send, so the stop's words can
// be read for another's. A job's send past its bound is cut and its item released, and a call of a job's
// gone silent and idle is asked about. The asks opened on its calls close with it.
pub async fn waited(
  ground: &Ground,
  place: &Place,
  pane: Option<&OwnPane>,
  own: Option<&OwnPane>,
  flight: &InFlight,
  clock: ToolClock,
) {
  let mut asks = flight
    .job
    .map(|job| CallAsks::new(&flight.run, &flight.agent, job, JobService::of(ground.vars())));

  followed(ground, place, pane, own.or(pane), flight, clock, asks.as_mut()).await;

  if let Some(asks) = asks.as_mut() {
    asks.ended(&ground.db, &ground.events, None).await;
  }

  job_listener::tell(ground, flight.job, Moment::Ended).await;
}

#[allow(clippy::too_many_arguments)]
async fn followed(
  ground: &Ground,
  place: &Place,
  pane: Option<&OwnPane>,
  own: Option<&OwnPane>,
  flight: &InFlight,
  clock: ToolClock,
  mut asks: Option<&mut CallAsks>,
) {
  let every = Duration::from_millis(RESIDENT_RUN.inbox_poll_ms);
  let mut unseen = 0u32;
  let mut cut = false;
  let mut stop_seen_at: Option<i64> = None;
  let clocked = holds_call_clock(flight);
  let stop_bound_ms = clocked.then_some(clock.stop_bound_ms);
  let grace_ms = clock.in_process_grace_ms;
  let grace_cut = clock.in_process_grace_cut.clone();
  let mut in_process_cut: Option<InProcessCut> = None;
  // A job whose loop reached the stop count: the job and how many alike calls it made.
  let mut looped: Option<(i64, usize)> = None;
  // The alike-call run the job's send left before the restart, so the loop watch counts on from where it
  // stood rather than from nothing.
  let carried = match flight.job {
    Some(job) => settings::get(&ground.db, &crate::job_run::claude::send::job_clock_key(job))
      .await
      .ok()
      .flatten()
      .as_deref()
      .and_then(CallRun::read),
    None => None,
  };
  let progress =
    crate::door::stall::Progress::taken_up_carried(crate::door::stall::StallClock::policy(), carried);
  let mut tools = clocked.then(|| ToolWatch::stalling(clock.clone(), progress));
  // The same clock, kept for the commands this round may come to rest on once the send's own calls are all
  // answered (docs/agent-control.md, 「A command the round rests on is held to the same clock」).
  let mut resting = clocked.then(|| RestClock::taken_up(clock, crate::door::stall::StallClock::policy()));
  // The rest rule a send read off its place's hooks is ended by where their stop left its run open.
  let mut rest = RoundRest::default();
  let mut following = Following::of(ground, flight, place, pane).await;
  let provider = pane
    .map(|pane| pane.provider.as_str())
    .filter(|provider| !provider.is_empty())
    .unwrap_or(CLAUDE_CODE);
  // Words offered to the run while it goes, as the live door listens for them (docs/sessions.md, 「A restart
  // hands the session over」): every offer it did not take is answered refused as the send's end lets it go.
  let listening = takes_words_mid_send(provider).then(|| aside::listen(&flight.run));

  own_rows(ground, &flight.run).await;

  loop {
    let now = now_ms();

    if pane.is_none() {
      following.follow_hooks(ground, flight, place).await;
    }

    let standing = match pane {
      Some(pane) => following.standing_in(pane),
      None => following.standing_in_place(place, flight),
    };

    match standing {
      Standing::Ended(came) => {
        following.feed(ground, flight, place, pane).await;

        return end_followed(ground, place, own, flight, &mut following, came).await;
      }
      Standing::Lost => {
        following.feed(ground, flight, place, pane).await;

        return end_followed(ground, place, own, flight, &mut following, Came::Failed(LOST.to_owned()))
          .await;
      }
      Standing::Gone => {
        following.feed(ground, flight, place, pane).await;

        return end_followed(ground, place, own, flight, &mut following, Came::Failed(GONE.to_owned()))
          .await;
      }
      Standing::Going => {}
    }

    following.feed(ground, flight, place, pane).await;

    if let (Some(watch), Some(tail)) = (tools.as_mut(), following.tail.as_ref()) {
      watch.subagent_records(tail.path(), now);
    }

    following.look();

    // The calls are read off the send's own lines, since the reader keeps a place for every line before them.
    let records = following.tail.as_ref().and_then(|tail| tail.lines().get(following.begins..));
    let program = tool_program(place, own);

    if let (Some(watch), Some(records)) = (tools.as_mut(), records) {
      watch_tools(ground, flight, records, program, watch, asks.as_deref_mut(), &mut following.log, now)
        .await;
    }

    // A call with no process of its own is cut by words put into the working send, as the door cuts one:
    // the program ends the waiting call on them and hands the model a failed result. A program that does
    // not take them is ended at the cut's grace.
    let target = target_of(place, own);

    if let Some(watch) = tools.as_mut() {
      while let Some(cut) = watch.take_in_process_cut() {
        let said = format!("{}: the call {} was cut, its words put into the send", flight.run, cut.tool);

        println!("{said}");
        following.log.write(&ground.db, Line::note(&said)).await;

        if takes_words_mid_send(provider) {
          if let (Some(herdr), Some(target)) = (&ground.herdr, target.as_deref()) {
            let _ = prompt_with_lead(
              herdr,
              target,
              Put::Notice.lead(flight.on_chat()),
              &flight.wrapped(&cut.words),
            )
            .await;
          }
        } else {
          surface_interrupt(ground, &flight.run, own).await;
        }

        if in_process_cut.is_none() {
          in_process_cut = Some(cut);
        }
      }

      if !watch.in_process_cut_still() {
        in_process_cut = None;
      }

      // A call gone silent and idle is asked about as the door asks about one, and only a cut on it stops
      // the call, with words put into the send.
      while let Some(silent) = watch.take_silent() {
        let verdict = match asks.as_deref_mut() {
          Some(asks) => asks.hear(&ground.db, &ground.events, &silent).await,
          None => CallVerdict::NotAsked,
        };
        let answered = watch.answer(&flight.run, &silent.id, verdict, now).await;

        keep_notes(ground, &answered.lines, &mut following.log).await;

        if let (Some(words), true, Some(herdr), Some(target)) =
          (answered.words, takes_words_mid_send(provider), &ground.herdr, target.as_deref())
        {
          let _ =
            prompt_with_lead(herdr, target, Put::Notice.lead(flight.on_chat()), &flight.wrapped(&words))
              .await;
        }
      }

      for ended in watch.take_closed_asks() {
        if let Some(asks) = asks.as_deref_mut() {
          asks.ended(&ground.db, &ground.events, Some(&ended)).await;
        }
      }

      // The alike-call run goes back to its job whenever a pair moved it, so a later send or a further
      // restart counts on from it.
      if let Some(run) = watch.take_call_run()
        && let Some(job) = flight.job
        && let Some(words) = run.words()
        && let Err(why) =
          settings::set(&ground.db, &crate::job_run::claude::send::job_clock_key(job), &words).await
      {
        eprintln!("{}: the job's alike-call run was not kept: {}", flight.run, why.detail);
      }

      // A run of alike tool calls is told in the send itself, where its provider takes words mid-send
      // (docs/agent-control.md, 「A call made again and again is told in the send」).
      while let Some(count) = watch.take_repeated() {
        // Past the stop count the loop the words did not break ends the job's send and stops the job.
        if count >= policy::tool_clock::TOOL_CLOCK.stall.repeat_stop
          && let Some(job) = flight.job
        {
          looped = Some((job, count));
          break;
        }

        if let (true, Some(herdr), Some(target)) =
          (takes_words_mid_send(provider), &ground.herdr, target.as_deref())
        {
          let words = fill_marks(
            if flight.on_chat() {
              &TOOL_CLOCK.chat.repeat_words
            } else {
              &TOOL_CLOCK.stall.repeat_words
            },
            &[("count", &count.to_string())],
          );
          let _ =
            prompt_with_lead(herdr, target, Put::Notice.lead(flight.on_chat()), &flight.wrapped(&words))
              .await;
          println!("{}: {count} alike tool calls in a row told in its send", flight.run);
        }
      }

      // A job's send standing still is told to its item's orderer as a live send's is.
      while let Some(change) = watch.take_stall() {
        job_listener::tell(ground, flight.job, Moment::Stall(change)).await;
      }

      // A check that came to its end is kept with the state of the job's checkouts, and its send is told where
      // it failed again over checkouts nobody changed.
      while let Some(done) = watch.take_finished() {
        if let Some(looping) = job_listener::tell(ground, flight.job, Moment::RunFinished(done)).await {
          told_looping(ground, flight, &mut following.log, provider, target.as_deref(), &looping).await;
        }
      }
    }

    if let Some((job, count)) = looped.take() {
      let why =
        fill_marks(&policy::tool_clock::TOOL_CLOCK.stall.repeat_stop_why, &[("count", &count.to_string())]);

      if let Err(refused) = crate::queue::stops::mark_job_stopped(&ground.db, job, &why).await {
        eprintln!("{}: job {job} was not marked stopped for its loop: {}", flight.run, refused.detail);
      }

      job_listener::tell(ground, Some(job), Moment::Looped).await;

      println!("{}: {}", flight.run, why);
      following.log.write(&ground.db, Line::note(&why)).await;
      let _ = settings::forget(&ground.db, &crate::job_run::claude::send::job_clock_key(job)).await;
      surface_interrupt(ground, &flight.run, own).await;
      following.feed(ground, flight, place, pane).await;

      return end_followed(ground, place, own, flight, &mut following, Came::Failed(why)).await;
    }

    if let Some(cut) = &in_process_cut
      && tools.as_ref().is_some_and(|watch| watch.in_process_cut_still())
      && now - cut.at >= grace_ms
    {
      let why = fill_marks(&grace_cut, &[("tool", &cut.tool), ("seconds", &cut.seconds.to_string())]);

      if let Some(job) = flight.job
        && let Err(refused) = crate::queue::stops::mark_job_stopped(&ground.db, job, &why).await
      {
        eprintln!(
          "{}: job {job} was not marked stopped at a cut call's grace: {}",
          flight.run, refused.detail
        );
      }

      println!("{}: {}", flight.run, why);
      following.log.write(&ground.db, Line::note(&why)).await;
      surface_interrupt(ground, &flight.run, own).await;
      following.feed(ground, flight, place, pane).await;

      return end_followed(ground, place, own, flight, &mut following, Came::Failed(why)).await;
    }

    let looked = program_look(ground, place, own).await;
    // The round off the place's hooks is read once a look, where anything of this look reads it: the words
    // offered to the send, and on a pane not its own the commands it rests on and its rest rule.
    let round = (listening.is_some() || pane.is_none())
      .then(|| following.round_in_place(place, flight))
      .flatten();

    // A send over on the program's own error writes no closing line and, on a full window, leaves the program at
    // its own menu, which no notice or background work gets past: it is closed and the send ends here
    // (docs/agent-control.md, 「The order for putting in one send and waiting for it to end」).
    if pane.is_none()
      && round.as_ref().is_some_and(|round| round.read.rests_on_error)
      && let Some(now) = looked.as_ref().filter(|now| now.at_rest() || now.is("blocked"))
      // A job's send being stopped is left to the stop below, which closes the menu with the same keys.
      && !(flight.job.is_some() && cancelled(&ground.db, &[flight.run.as_str()]).await.unwrap_or(false))
    {
      if now.is("blocked") {
        following.log.write(&ground.db, Line::note(&DOOR_WORDS.notes.error_menu)).await;
        surface_interrupt(ground, &flight.run, own).await;
      }

      following.feed(ground, flight, place, pane).await;

      if let Some(came) = following.came_in_place(place, flight) {
        return end_followed(ground, place, own, flight, &mut following, came).await;
      }
    }

    let answered = match pane {
      Some(_) => answer_written(following.send_lines(), 0),
      None => answered_on_hooks(place, flight, round.as_ref()),
    };

    // A send past its bound that has not answered is cut, as the door cuts a live one: a job's with its item
    // released, its stop mark written first, so the end of the send reads it and the job ends stopped.
    if let Some(why) = over_bound(ground, flight, answered, now).await {
      // The send's program is cut short as the door cuts one past its bound, so it does not go on
      // working a job whose item and queue have been released.
      surface_interrupt(ground, &flight.run, own).await;
      following.feed(ground, flight, place, pane).await;

      return end_followed(ground, place, own, flight, &mut following, Came::Failed(why)).await;
    }

    // Whether a word went in on this look, after which what was read of the round is from before it.
    let handed = match &listening {
      Some(listening) => {
        let round = round.as_ref();

        took_words(
          ground,
          provider,
          flight.on_chat(),
          place,
          own,
          listening,
          looked.as_ref(),
          round,
          &mut following,
        )
        .await
      }
      None => false,
    };

    if !cut && cancelled(&ground.db, &[flight.run.as_str()]).await.unwrap_or(false) {
      cut = true;
      stop_seen_at = Some(now);

      let records = following.tail.as_ref().and_then(|tail| tail.lines().get(following.begins..));

      if let (Some(watch), Some(records)) = (tools.as_mut(), records) {
        cut_tools(ground, flight, records, program, watch, &mut following.log, now).await;
      }

      // A job's send is cut at once with the surface's interrupt, as the door cuts it, and handed back stopped
      // without waiting on the program's record: its place and pane end with the hand-back, taking the
      // program with them. A kept send of no job is interrupted as its own kind is and waited on.
      if flight.job.is_some() {
        surface_interrupt(ground, &flight.run, own).await;
        following.feed(ground, flight, place, pane).await;

        return end_followed(ground, place, own, flight, &mut following, Came::Stopped).await;
      } else {
        interrupt(ground, &flight.run, own).await;
      }
    } else if let (Some(seen), Some(bound)) = (stop_seen_at, stop_bound_ms)
      && now - seen >= bound
    {
      // Past the stop's bound the surface's own interrupt ends the send, and its end is handed back as a
      // stop. A job's stop mark was already written before the cancellation.
      surface_interrupt(ground, &flight.run, own).await;
      following.feed(ground, flight, place, pane).await;

      let why =
        format!("{}: the stop was not ended within its bound, so the send is interrupted", flight.run);

      println!("{why}");

      return end_followed(ground, place, own, flight, &mut following, Came::Failed(why)).await;
    }

    // A pane of its own reads its program on every look above.
    if pane.is_some() || handed {
      between_looks(listening.as_ref(), every).await;
      continue;
    }

    // A round resting on a command of its own holds that command to the same clock as its calls before its own
    // rest rule is read: the ask, the stall telling, and nothing cut but what a verdict cuts (docs/agent-control.md,
    // 「A command the round rests on is held to the same clock」).
    if let Some(resting) = resting.as_mut() {
      let waited = round
        .as_ref()
        .filter(|_| looked.as_ref().is_some_and(|looked| looked.at_rest()))
        .filter(|round| round.read.work_going);
      let shells: Vec<RestCall> = round
        .as_ref()
        .filter(|round| round.read.work_going)
        .map(|round| {
          round
            .read
            .shells
            .iter()
            .cloned()
            .map(|shell| RestCall {
              task: shell.task,
              command: shell.command,
              description: shell.description,
              started_at: shell.at,
            })
            .collect()
        })
        .unwrap_or_default();

      if let (Some(_), Some(program)) = (waited, program) {
        resting.note_records(following.send_lines(), 0, now);

        if let Some(record) = following.tail.as_ref().map(Tail::path) {
          resting.note_subagents(record, now);
        }

        rest_tools(
          ground,
          flight,
          program,
          &shells,
          resting,
          &mut RestTold {
            asks: asks.as_deref_mut(),
            log: &mut following.log,
            target: target.as_deref(),
            provider,
          },
          now,
        )
        .await;
      } else if round.is_some() {
        // A command that ended while the program woke, or with nothing of the round going, is handed over now,
        // since no later rest may come to look.
        resting.retire(&shells, now);
        rest_finished(ground, flight, resting, &mut following.log, target.as_deref(), provider).await;
      }
    }

    // A round whose count expects a send none is coming for is over on the door's rest rule: the place's run is
    // closed, and the next look reads the send's end from it. A send the record says is still coming holds that
    // rule off, up to its bound.
    if let Some(ended) = hook_round_end(
      place,
      flight,
      round.as_ref(),
      looked.is_some_and(|now| now.at_rest()),
      &mut rest,
      every,
    ) {
      let said = format!("{}: {}", flight.run, ended.line());

      println!("{said}");
      following.log.write(&ground.db, Line::note(&said)).await;

      // A session that wrote nothing to the notice put to it is ended here, and its send handed back as one
      // that did not end; its orderer is told by that end. The other is the round read as ended: the next
      // look reads the send's end from the run the hooks closed.
      if matches!(ended, HookEnd::Session(_)) {
        keep_left(ground, flight, place, own, &mut following).await;
        end_program(place).await;
        following.feed(ground, flight, place, pane).await;

        return end_followed(ground, place, own, flight, &mut following, Came::Failed(said)).await;
      }

      let _ = end_run(&place.path, now_ms());
      continue;
    }

    // The program gone is the send's end; read so on as many looks in a row as a pane gone is confirmed
    // on, so one read caught between its record's writes does not end a send that goes on.
    unseen = if program_stands(place, own) { 0 } else { unseen + 1 };

    if unseen >= RESIDENT_RUN.gone_looks {
      following.feed(ground, flight, place, pane).await;

      return end_followed(ground, place, own, flight, &mut following, Came::Failed(GONE.to_owned())).await;
    }

    between_looks(listening.as_ref(), every).await;
  }
}

// A followed send's end handed back, its running shells kept first.
async fn end_followed(
  ground: &Ground,
  place: &Place,
  own: Option<&OwnPane>,
  flight: &InFlight,
  following: &mut Following,
  came: Came,
) {
  keep_left(ground, flight, place, own, following).await;
  hand_back(ground, place, flight, came, true).await;
}

// A job's send ending with shells of its round still running keeps them, before anything ends its program, as
// the door's does (docs/run-groups.md, 「A job's background work kept past its end」). A place on a node runs
// them out of reach.
async fn keep_left(
  ground: &Ground,
  flight: &InFlight,
  place: &Place,
  own: Option<&OwnPane>,
  following: &mut Following,
) {
  let Some(job) = flight.job else { return };
  let in_place = || {
    place.program_alive().filter(|_| place.node().is_none()).map(|running| Program {
      pid: running.pid,
      birth: running.birth,
    })
  };
  let Some(program) = own.and_then(|own| own.program.clone()).or_else(in_place) else {
    return;
  };
  let execution = match own {
    Some(own) => own.execution.clone(),
    None => {
      let rows = open_rows(ground, &flight.run).await;

      rows.first().map_or_else(|| flight.run.clone(), |row| row.id().to_owned())
    }
  };
  let cwd = own
    .and_then(|own| own.cwd.clone())
    .or_else(|| place.program().map(|program| program.command.cwd.to_string_lossy().into_owned()))
    .unwrap_or_default();
  if following.tail.is_none() {
    return;
  }

  following.look();

  let round = following.send_lines();
  let leaving = Leaving {
    job,
    run: &flight.run,
    execution: &execution,
    cwd: &cwd,
  };

  keep_shells(&ground.roots.data, leaving, &program, round).await;
}

// Whether a picked-up send read off its place's hooks has answered: a send of its round wrote its end after an
// answer, or the hooks have closed its run, which they do once the round is over, ahead of the transcript's last
// lines.
fn answered_on_hooks(place: &Place, flight: &InFlight, round: Option<&HookedRound>) -> bool {
  match round {
    Some(round) => round.read.answered,
    None => read_run(&place.path)
      .is_some_and(|run| run.name.as_deref() == Some(flight.run.as_str()) && run.ended_at.is_some()),
  }
}

// What the program a picked-up send stands on is doing, as herdr reads its pane once a look; none where no
// herdr or pane answers. Its words and its rest rule both read this one look.
async fn program_look(
  ground: &Ground,
  place: &Place,
  pane: Option<&OwnPane>,
) -> Option<crate::door::looks::Look> {
  let (Some(herdr), Some(target)) = (&ground.herdr, target_of(place, pane)) else {
    return None;
  };

  let one_look = crate::door::looks::GoneConfirm {
    looks: 1,
    ..Default::default()
  };

  Some(crate::door::looks::status_of(herdr, &target, one_look).await)
}

// The pane words for a picked-up send are typed into: its own pane, else the pane of its place's program.
fn target_of(place: &Place, pane: Option<&OwnPane>) -> Option<String> {
  pane
    .and_then(|pane| pane.pane.clone())
    .or_else(|| place.running().and_then(|running| running.pane_id))
}

// The words offered to a picked-up send typed into its program wherever a word goes in — at work or at rest —
// one offer a look, each answered with what became of it.
// An offer this look cannot put in is answered by it, so the speaker waits a look and not the send's end. An
// offer is typed as its speaker composed it, a room's lines among them; only the door's own words are worded for
// the send's line.
#[allow(clippy::too_many_arguments)]
async fn took_words(
  ground: &Ground,
  provider: &str,
  on_chat: bool,
  place: &Place,
  pane: Option<&OwnPane>,
  listening: &aside::Listening,
  looked: Option<&crate::door::looks::Look>,
  round: Option<&HookedRound>,
  following: &mut Following,
) -> bool {
  let (Some(herdr), Some(target), Some(looked)) = (&ground.herdr, target_of(place, pane), looked) else {
    return false;
  };
  if !crate::door::resident::takes_word(looked.is("working"), looked.at_rest()) {
    listening.answer_standing(crate::door::resident::standing_outcome(looked.is("blocked")));

    return false;
  }

  let Some(offered) = listening.take() else { return false };

  // Only an open run of this send is marked: the place can stand on another's.
  if round.is_some() {
    push_run(&place.path, true);
  }

  // The program can read the words and call a tool of the send at once, so the numbers are noted first.
  let _ = note_pushed(&place.path, listening.run(), &offered.answers);

  let typed = tokio::time::Instant::now();
  let outcome = match prompt_with_lead(herdr, &target, Put::Joined.lead(on_chat), &offered.words).await {
    Ok(_) => AsideOutcome::Delivered,
    Err(fault) if crate::door::looks::is_blocked(&fault) => AsideOutcome::Waiting,
    Err(_) => AsideOutcome::Refused,
  };

  if let Some(round) = round {
    if matches!(outcome, AsideOutcome::Delivered) {
      // The keys have only now gone, so the mark's freshness runs from here.
      push_run(&place.path, true);

      let pace = if offered.now { RESIDENT_RUN.word_look_ms } else { RESIDENT_RUN.poll_ms };
      let held = written_down(following, round, Duration::from_millis(pace)).await;

      if offered.now && notices_of(place) == Notices::Apart {
        let timing = WordTiming::new(listening.run(), offered.at, typed);

        press_on(herdr, &target, provider, following, held, round, timing).await;
      }
    }

    push_run(&place.path, false);
  }

  let delivered = outcome == AsideOutcome::Delivered;

  listening.said(offered, outcome);

  delivered
}

// Waits, within the submit pace, until the round's transcript holds a word pushed after the lines it was read
// with, so the program's end hook finds either the push's mark or the word. Answers how many lines the reader held
// before the word, where it reads that transcript.
async fn written_down(following: &mut Following, round: &HookedRound, pace: Duration) -> Option<usize> {
  let transcript = round.transcript.as_ref()?;
  let held = following
    .tail
    .as_ref()
    .filter(|tail| tail.path() == transcript)
    .map(|tail| tail.lines().len());
  let by = tokio::time::Instant::now() + Duration::from_millis(RESIDENT_RUN.submit_ms);
  let mut written = || match held {
    Some(from) => {
      following.look();
      following.tail.as_ref().is_some_and(|tail| word_written_down(tail.lines(), from))
    }
    None => transcript_since(transcript, round.started_at)
      .is_some_and(|lines| word_written_down(&lines, round.read.lines)),
  };

  while !written() && tokio::time::Instant::now() < by {
    tokio::time::sleep(pace).await;
  }

  held
}

// As the door does for a send it watches: the keys that have a queued word read go only into a program herdr
// reads working.
async fn press_on(
  herdr: &herdr::Herdr,
  target: &str,
  provider: &str,
  following: &mut Following,
  held: Option<usize>,
  round: &HookedRound,
  mut timing: WordTiming,
) {
  let Some(transcript) = &round.transcript else { return };
  let read = match held {
    Some(_) => None,
    None => transcript_since(transcript, round.started_at),
  };
  let (at, lines) = match (held, &read, &following.tail) {
    (Some(at), _, Some(tail)) => (at, tail.lines()),
    (None, Some(lines), _) => (round.read.lines, lines.as_slice()),
    _ => return,
  };
  let keys = send_now_keys(provider);

  if word_written_down(lines, at) {
    timing.seen(at);
  }

  if !keys.is_empty()
    && sends_owed(lines.get(at..).unwrap_or_default(), Notices::Apart).queued > 0
    && status_of(herdr, target, GoneConfirm::default()).await.is("working")
    && let Err(fault) = send_keys(herdr, target, &keys).await
  {
    println!("the keys to read a word at once did not go: {fault}");
  }

  match read {
    Some(lines) => {
      timing.taken(&lines);
    }
    None => {
      following.timed.push(timing);
      following.look();
    }
  }
}

/// The program whose process tree a picked-up send's calls are read in: the pane's own program where the
/// send went out in a pane of its own, the place's standing program otherwise.
fn tool_program(place: &Place, pane: Option<&OwnPane>) -> Option<i32> {
  pane
    .and_then(|pane| pane.program.as_ref())
    .map(|program| program.pid)
    .or_else(|| place.program_alive().map(|running| running.pid))
}

/// A picked-up send's calls watched once, its lines kept as a live send's are: the unit's log and the run's
/// log. `records` is the send program's transcript as it stands, and `asks` the job's, through which a call
/// due for its stall is asked whether it waits on the job's own question.
#[allow(clippy::too_many_arguments)]
pub async fn watch_tools(
  ground: &Ground,
  flight: &InFlight,
  records: &[Value],
  program: Option<i32>,
  watch: &mut ToolWatch,
  asks: Option<&mut CallAsks>,
  log: &mut RunLog,
  now: i64,
) -> Vec<String> {
  let Some(program) = program else { return vec![] };
  let mut question = PickedUpQuestion {
    asks,
    db: &ground.db,
  };
  let notes = watch.look(&flight.run, records, 0, program, now, &mut question).await;

  // A send waiting on shell commands alone asks nothing of the model, on a picked-up send as on a live one
  // (docs/role-agents.md, 「When an agent is busy」).
  crate::run_waits::read_calls(&flight.run, records, 0);

  keep_notes(ground, &notes, log).await
}

/// A stop on a picked-up send: a call that is making no progress is cut so the stop's words can be read at
/// the next boundary.
pub async fn cut_tools(
  ground: &Ground,
  flight: &InFlight,
  records: &[Value],
  program: Option<i32>,
  watch: &mut ToolWatch,
  log: &mut RunLog,
  now: i64,
) -> Vec<String> {
  let Some(program) = program else { return vec![] };
  let notes = watch.cut_for_stop(&flight.run, records, 0, program, now).await;

  keep_notes(ground, &notes, log).await
}

// What a picked-up round's resting commands are answered and told through: the job's asks, the
// log the clock's lines go to, and where words are put when a cut ends a
// command.
struct RestTold<'a> {
  asks: Option<&'a mut CallAsks>,
  log: &'a mut RunLog,
  target: Option<&'a str>,
  provider: &'a str,
}

// The commands a picked-up round rests on read once, and what came of it carried out as a live round's are
// (docs/agent-control.md, 「A command the round rests on is held to the same clock」). Nothing here ends a
// command but a cut on its ask; the words it gives go into the resting program where its provider takes words
// mid-send, and stand in the log wherever they cannot go.
async fn rest_tools(
  ground: &Ground,
  flight: &InFlight,
  program: i32,
  shells: &[RestCall],
  resting: &mut RestClock,
  told: &mut RestTold<'_>,
  now: i64,
) {
  let said = resting.look(&flight.run, program, shells, now).await;

  keep_notes(ground, &said, told.log).await;

  while let Some(silent) = resting.take_silent() {
    let verdict = match told.asks.as_deref_mut() {
      Some(asks) => asks.hear(&ground.db, &ground.events, &silent).await,
      None => CallVerdict::NotAsked,
    };
    let answered = resting.answer(&flight.run, &silent.id, verdict, now).await;

    keep_notes(ground, &answered.lines, told.log).await;

    if let Some(words) = answered.words {
      let line = format!("{}: its background command was cut on its ask", flight.run);

      println!("{line}");
      told.log.write(&ground.db, Line::note(&line)).await;

      if takes_words_mid_send(told.provider)
        && let (Some(herdr), Some(target)) = (&ground.herdr, told.target)
      {
        let _ =
          prompt_with_lead(herdr, target, Put::Notice.lead(flight.on_chat()), &flight.wrapped(&words))
            .await;
      }
    }
  }

  for ended in resting.take_closed_asks() {
    if let Some(asks) = told.asks.as_deref_mut() {
      asks.ended(&ground.db, &ground.events, Some(&ended)).await;
    }
  }

  while let Some(change) = resting.take_stall() {
    job_listener::tell(ground, flight.job, Moment::Stall(change)).await;
  }

  rest_finished(ground, flight, resting, told.log, told.target, told.provider).await;

  while let Some(one) = resting.take_failing() {
    let counts = one.log.counts.unwrap_or_default();
    let lines = crate::door::resident::resting_lines(&one.log.lines);
    let words = fill_marks(
      if flight.on_chat() {
        &TOOL_CLOCK.chat.failing_words
      } else {
        &TOOL_CLOCK.round.failing_words
      },
      &[
        ("command", &one.command),
        ("minutes", &one.minutes.max(1).to_string()),
        ("failed", &counts.failed.to_string()),
        ("passed", &counts.passed.to_string()),
        ("log", &one.log.path),
        ("lines", &lines),
      ],
    );

    job_listener::tell(ground, flight.job, Moment::RunFailing(one)).await;

    let line = format!("{}: its background run was told as failing", flight.run);

    println!("{line}");
    told.log.write(&ground.db, Line::note(&line)).await;

    if takes_words_mid_send(told.provider)
      && let (Some(herdr), Some(target)) = (&ground.herdr, told.target)
    {
      let _ =
        prompt_with_lead(herdr, target, Put::Notice.lead(flight.on_chat()), &flight.wrapped(&words)).await;
    }
  }
}

// The commands the round rested on that came to their end, kept with the job's checks; the send is told where one
// failed again over checkouts nobody changed.
async fn rest_finished(
  ground: &Ground,
  flight: &InFlight,
  resting: &mut RestClock,
  log: &mut RunLog,
  target: Option<&str>,
  provider: &str,
) {
  while let Some(done) = resting.take_finished() {
    if let Some(looping) = job_listener::tell(ground, flight.job, Moment::RunFinished(done)).await {
      told_looping(ground, flight, log, provider, target, &looping).await;
    }
  }
}

// A job marked for a check it runs again over checkouts nobody changed: the log keeps the line and the send is told
// the same facts where its provider takes words mid-send.
async fn told_looping(
  ground: &Ground,
  flight: &InFlight,
  log: &mut RunLog,
  provider: &str,
  target: Option<&str>,
  looping: &Marked,
) {
  let line = format!("{}: {}", flight.run, looping.note);

  println!("{line}");
  log.write(&ground.db, Line::note(&line)).await;

  if takes_words_mid_send(provider)
    && let (Some(herdr), Some(target)) = (&ground.herdr, target)
  {
    let _ =
      prompt_with_lead(herdr, target, Put::Notice.lead(flight.on_chat()), &flight.wrapped(&looping.words))
        .await;
  }
}

// The clock's notes kept as a live send's are: each sentence in the unit's log, and each note with its fields
// in the run's log. Answers the sentences.
async fn keep_notes(ground: &Ground, notes: &[ClockNote], log: &mut RunLog) -> Vec<String> {
  let mut sentences = vec![];

  for note in notes {
    let sentence = note.sentence();

    println!("{sentence}");
    log.write(&ground.db, Line::clock(note)).await;
    sentences.push(sentence);
  }

  sentences
}

/// A picked-up send past its bound, with why it is cut; none for one within it, and none for one that has
/// answered, since the bound holds a send only until its answer, as the door's does. A job's send is held to the
/// job's own bound and its job marked stopped with the reason, so the send's end reads it and the job ends
/// stopped with its item's lease given back. A send no job holds is held to the bound of an adopted send, since
/// its caller went away with the process before (docs/sessions.md, 「A restart hands the session over」).
pub async fn over_bound(ground: &Ground, flight: &InFlight, answered: bool, now: i64) -> Option<String> {
  if answered {
    return None;
  }

  let Some(job) = flight.job else {
    let minutes = RESIDENT_RUN.adopted_bound_minutes.max(1);

    if now.saturating_sub(flight.started_at) < minutes_ms(minutes) {
      return None;
    }

    let why = fill_marks(&RESIDENT_RUN.adopted_cut, &[("minutes", &minutes.to_string())]);

    println!("{}: {why}", flight.run);

    return Some(why);
  };
  let bound_ms = minutes_ms(TOOL_CLOCK.send.bound_minutes);

  if now.saturating_sub(flight.started_at) < bound_ms {
    return None;
  }

  let minutes = (bound_ms / 60_000).max(1);
  let why = fill_marks(&TOOL_CLOCK.send.cut, &[("minutes", &minutes.to_string())]);

  if let Err(refused) = crate::queue::stops::mark_job_stopped(&ground.db, job, &why).await {
    eprintln!(
      "{}: job {job} was not marked stopped at its send's bound: {}",
      flight.run, refused.detail
    );
  }

  println!(
    "{}: the send passed its {minutes}-minute bound, so job {job} is marked stopped and the send is cut",
    flight.run
  );

  Some(why)
}

// A number of minutes in milliseconds, held at the largest a moment holds.
fn minutes_ms(minutes: u64) -> i64 {
  i64::try_from(minutes).unwrap_or(i64::MAX / 60_000).saturating_mul(60_000)
}

// A picked-up send ended by the surface's own interrupt: the keys its provider cuts a send with, typed into
// the pane its execution row names.
async fn surface_interrupt(ground: &Ground, run: &str, pane: Option<&OwnPane>) {
  let Some(herdr) = &ground.herdr else { return };
  let Some(keys) = harness_providers::provider("claude-code")
    .and_then(|provider| provider.declared().resident.as_ref())
    .map(|resident| resident.interrupt.clone())
  else {
    return;
  };
  let target = match pane.and_then(|pane| pane.pane.clone()) {
    Some(pane) => Some(pane),
    None => open_rows(ground, run)
      .await
      .into_iter()
      .next()
      .and_then(|row| row.text("paneId").map(str::to_owned)),
  };
  let Some(target) = target else { return };

  let _ = herdr.call("pane.send_keys", json!({ "pane_id": target, "keys": keys }), None).await;
}

// A kept send cut short: its surface's interrupt typed into the pane of each open row it put in, at once;
// a role's send in a pane of its own is told the stop words, as the door tells a run that is no chat round.
async fn interrupt(ground: &Ground, run: &str, pane: Option<&OwnPane>) {
  let Some(herdr) = &ground.herdr else { return };

  if let Some(pane) = pane.and_then(|pane| pane.pane.as_deref()) {
    let words = &policy::run_stop::RUN_STOP.instruction;
    let _ = prompt_with_lead(herdr, pane, Put::Joined.lead(false), words).await;

    return;
  }

  for row in open_rows(ground, run).await {
    let directory = ground.roots.data.join("executions").join(row.id());
    let body = Value::Object(row.body);

    Stops::interrupt_resident(&ground.db, herdr, &body, &directory, true).await;
  }
}

/// The open execution rows a send put in under a run left behind, kept as this process's own while it waits on
/// them, so no pass of the executions reads their collector as gone.
pub async fn own_rows(ground: &Ground, run: &str) {
  for row in open_rows(ground, run).await {
    publish_envelope(&ground.roots.data, row.id(), None);
  }
}

/// The open execution rows a send put in under a run left behind, closed on how the send came out.
pub async fn close_rows(ground: &Ground, run: &str, answered: bool) {
  for mut row in open_rows(ground, run).await {
    let state = if answered { "exited" } else { "cancelled" };

    publish_envelope(&ground.roots.data, row.id(), Some(state));
    row.set("state", json!(state));
    row.set("endedAt", json!(now_ms()));
    row.set("reconciliationEvidence", json!("picked up again after agency restarted"));

    if let Err(why) = row.save(&ground.db).await {
      eprintln!("{run}: the execution row was not closed: {}", why.detail);
    }
  }
}

// The open execution rows a send's program put in under its run: a dsh pane's send names its run on its
// row, and a Claude Code pane's is named by the send's liveness row, which names the run and its execution.
async fn open_rows(ground: &Ground, run: &str) -> Vec<Row> {
  all(
    &ground.db,
    r#"SELECT "body" FROM "agent_executions"
       WHERE ("body"::jsonb)->>'endedAt' IS NULL
         AND (("body"::jsonb)->'inboxSend'->>'name' = $1
              OR "id" IN (SELECT "execution" FROM "run_liveness" WHERE "run" = $1))"#,
    vec![run.into()],
  )
  .await
  .unwrap_or_default()
  .iter()
  .filter_map(|row| row.try_get::<String>("", "body").ok())
  .filter_map(|body| serde_json::from_str::<Map<String, Value>>(&body).ok())
  .map(|body| Row { body })
  .collect()
}

// How many of a send's record lines its run log already holds: each progress and answer line is filed once,
// as the line it is, by whichever process read it.
async fn filed(ground: &Ground, flight: &InFlight) -> usize {
  one(
    &ground.db,
    r#"SELECT COUNT(*) AS "filed" FROM "agent_log"
       WHERE "agent" = $1 AND "run" = $2 AND "kind" IN ('progress', 'answer')"#,
    vec![flight.agent.clone().into(), flight.run.clone().into()],
  )
  .await
  .ok()
  .flatten()
  .and_then(|row| row.try_get::<i64>("", "filed").ok())
  .unwrap_or(0)
  .max(0) as usize
}

/// A kept send's end handed back through the path a live send's end takes: what of its record its run log
/// lacks filed there with the end, its execution row and its place's run closed, its road and spend
/// published for a chat send, its run in the ledger closed where it is no job's, its end published as `session.changed` under its
/// run, a job ended with it, and the send no longer kept.
pub async fn hand_back(ground: &Ground, place: &Place, flight: &InFlight, came: Came, noted: bool) {
  let db = &ground.db;

  crate::run_waits::released(&flight.run);
  let (written, records) = record_of(&place.path);
  let rows = open_rows(ground, &flight.run).await;
  // What the send's own program left says of the session it worked in, the road it went out on and the effort it
  // answered at, read while its execution row still stands open — off its pane of its own, or off the row of the
  // standing program that carried it: a job's review goes on in that session (docs/sessions.md, 「A restart hands
  // the session over」).
  let worked = match flight.job {
    Some(_) => match own_pane(db, &flight.run).await {
      Ok(Some(pane)) => Some(resumed_from(&pane)),
      Ok(None) => resident_worked(&rows),
      Err(why) => {
        eprintln!(
          "send {}: its pane could not be read, so no session is kept for its job: {why}",
          flight.run
        );
        None
      }
    },
    None => None,
  };
  let source = rows
    .first()
    .and_then(|row| row.text("provider").map(str::to_owned))
    .or_else(|| span_named(&records, &flight.run).and_then(|span| provider_named(&records[span])))
    .unwrap_or_default();
  let mut log = RunLog::new(Target {
    agent: flight.agent.clone(),
    kind: AgentKind::of_job_or(flight.job, AgentKind::Unnamed),
    run: flight.run.clone(),
    chat_id: flight.chat_id,
    job_id: flight.job,
  });

  if let Some(span) = span_named(&records, &flight.run) {
    let skip = filed(ground, flight).await;
    let mut seen = 0;
    let rest: Vec<String> = written[span.clone()]
      .iter()
      .zip(&records[span])
      .filter(|(_, record)| {
        let filed = matches!(record.get("kind").and_then(Value::as_str), Some("progress" | "answer"));

        if filed {
          seen += 1;
        }

        filed && seen > skip
      })
      .map(|(line, _)| line.clone())
      .collect();

    log.feed(db, &rest, &source).await;
  }

  let answered = matches!(came, Came::Answered(_));

  if !noted {
    log.write(db, Line::note(NOTED)).await;
  }

  log
    .write(
      db,
      Line {
        kind: "end",
        text: match &came {
          Came::Answered(_) => SUPERVISOR_RUNNER.log.answered.clone(),
          Came::Failed(why) => why.clone(),
          Came::Errored { error, .. } => error.clone(),
          Came::Stopped => "the send was stopped from outside".to_owned(),
        },
        state: Some(if answered { "succeeded" } else { "failed" }),
        ..Line::default()
      },
    )
    .await;

  close_rows(ground, &flight.run, answered).await;

  let _ = end_run(&place.path, now_ms());
  crate::herdr_backend::forget_carried(ground, &SessionId(flight.session.clone()));

  let (mut end, spent) = match &came {
    Came::Answered(reply) => (
      SendEnd {
        compacted: reply.compacted,
        ..SendEnd::answered_of(&flight.run, reply.text.clone(), reply.answers.clone())
      },
      spent_of(&reply.spend),
    ),
    Came::Failed(why) => (SendEnd::failed(&flight.run, why.clone(), None), None),
    Came::Errored { error, kind } => (
      SendEnd {
        failure: Some(crate::job_run::claude::send::failure_of(&{
          let mut failed = crate::job_run::claude::failure::of_errored(error, kind.as_deref(), &flight.run);

          rest_met_limit(ground, place, flight, &source, &rows, &mut failed).await;
          failed
        })),
        engine_error: Some(EngineError { kind: kind.clone() }),
        ending: Some("errored".to_owned()),
        ..SendEnd::failed(&flight.run, error.clone(), None)
      },
      None,
    ),
    Came::Stopped => (
      SendEnd {
        failure: Some(Failure::Stopped),
        ..SendEnd::of(&flight.run, Outcome::Stopped)
      },
      None,
    ),
  };

  if flight.job.is_none() {
    // A send no program's record names walked no road anybody could read.
    if let Some(chat_id) = flight.chat_id.filter(|_| !source.is_empty()) {
      let reply = match &came {
        Came::Answered(reply) => Some(reply.as_ref()),
        Came::Failed(_) | Came::Errored { .. } | Came::Stopped => None,
      };

      ground.events.publish(road_walked(chat_id, flight, &source, reply));
    }

    if let Came::Answered(reply) = &came {
      spend_told(ground, flight, reply).await;
    }

    close_session_run(ground, flight.ledger, &end, spent, None).await;
  }

  if end.ending.is_none() {
    end.ending = Some(crate::herdr_backend::ending_of(&end).to_owned());
  }

  ground.events.publish(SessionChanged {
    session: flight.session.clone(),
    run: flight.run.clone(),
    at: now_ms(),
    waiting: None,
    end: Some(end.clone()),
  });
  ground.outputs.ended(&SessionId(flight.session.clone()), &flight.run);

  // Kept under the caller's key before the send is let go of, so a repeat of its send is answered with it.
  if let Some(key) = &flight.key {
    ground.send_keys.ended(db, &flight.session, key, &end).await;
  }

  if let Some(job) = flight.job {
    // The session the program worked in is kept for the review's next send before the end is written, however
    // that end came: an earlier send's session never stands in its place.
    let ended = Moment::PickedUpEnded {
      worked,
      prefix: end.prefix.clone(),
      end: Box::new(end),
    };

    job_listener::tell(ground, Some(job), ended).await;
  }

  forget(db, &flight.run, "its end was handed back").await;
}

// A limit a picked-up send ended on rests its login as one the account walk passes over does: the login its
// place's latest reading names, for the model its execution row went out on. The failure names the login only
// once the rest is written.
async fn rest_met_limit(
  ground: &Ground,
  place: &Place,
  flight: &InFlight,
  provider: &str,
  rows: &[Row],
  failed: &mut claude::failure::Failure,
) {
  if !matches!(failed, claude::failure::Failure::Limit { .. })
    || !harness_providers::provider(provider).is_some_and(|provider| provider.holds_logins())
  {
    return;
  }

  // Only a place that carries this send's run holds the readings of this send's program.
  if run_of(place, flight).is_none() {
    return;
  }

  let Some(model) = rows.iter().find_map(|row| row.text("model")).filter(|model| !model.is_empty()) else {
    return;
  };
  let login = read_status(&place.path, flight.started_at)
    .into_iter()
    .rev()
    .find_map(|record| record.login);
  let Some(login) = login else { return };
  let accounts = match claude_accounts::accounts(&ground.db).await {
    Ok(accounts) => accounts,
    Err(why) => {
      eprintln!("{}: the accounts were not read, so no login is rested: {}", flight.run, why.error);
      return;
    }
  };
  let Some(account) = account_of_login(&accounts, &login, &ground.roots.data)
    .and_then(|id| accounts.iter().find(|account| account.id == id))
  else {
    return;
  };
  let mut rested = failed.clone();
  let walking = Walking {
    ground,
    model,
    accounts: &[],
  };

  match rest_limit(&walking, account, &mut rested).await {
    Ok(()) => *failed = rested,
    Err(why) => eprintln!("{}: the login {} was not rested: {}", flight.run, account.id, why.message()),
  }
}

/// A send whose program died with its run still open: closed with the moment and the reason, as the
/// program's own end would close it, so the room's send is free and the words it did not answer wait for
/// the next send. A pane that is still standing but whose send's collector is gone is left alone. Each send
/// is read in the place its program carries it in, and only where that place's run is the send's: the run
/// of another send, an earlier one in the agent's own place among them, says nothing of this one. A send
/// this process still carries is its own end's to close, and is left to it.
pub async fn reap_dead(ground: &Ground) -> usize {
  let mut closed = 0;

  for flight in in_flight(&ground.db).await.unwrap_or_default() {
    if carried_here(&flight.run) {
      continue;
    }

    let place = Place::of(&ground.roots.data, &place_name_of(&ground.roots.data, &flight));
    let Some(run) = crate::door::place_run::read_run(&place.path)
      .filter(|run| run.name.as_deref() == Some(flight.run.as_str()))
    else {
      continue;
    };

    if run.ended_at.is_some() {
      forget(&ground.db, &flight.run, "its place's run has ended").await;
      continue;
    }

    let rows = open_rows(ground, &flight.run).await;
    let dead = rows.iter().any(|row| crate::queue::reconcile::resident_gone(&row.body));

    if !dead {
      continue;
    }

    let (pid, birth) = rows
      .iter()
      .find_map(|row| {
        let resident = row.body.get("resident")?;
        Some((
          resident.get("pid").and_then(Value::as_i64),
          resident.get("birth").and_then(Value::as_str).map(str::to_owned),
        ))
      })
      .unwrap_or((None, None));
    let reason = format!(
      "The send died silent: run {} in room {:?} on pid {:?} birth {:?} had no end.",
      flight.run, flight.chat_id, pid, birth
    );

    crate::door::place_run::end_run(&place.path, now_ms()).ok();
    hand_back(ground, &place, &flight, Came::Failed(reason), false).await;
    closed += 1;
  }

  closed
}

// The road a picked-up chat send walked, from its start to now.
fn road_walked(chat_id: i64, flight: &InFlight, provider: &str, reply: Option<&Reply>) -> RoadWalked {
  let spend = reply.map_or(&[][..], |reply| reply.spend.as_slice());
  let sum = |pick: fn(&crate::door::record::ModelSpend) -> Option<i64>| {
    spend.iter().map(pick).fold(None, crate::run_ledger::added)
  };

  RoadWalked {
    stage: "chat".to_owned(),
    chat_id,
    run: flight.run.clone(),
    provider: reply.map_or_else(|| provider.to_owned(), |reply| reply.mode.clone()),
    model: reply.and_then(|reply| reply.model.clone()).unwrap_or_default(),
    outcome: if reply.is_some() { "answered" } else { "error" },
    ms: now_ms() - flight.started_at,
    input_tokens: sum(|one| one.input_tokens),
    output_tokens: sum(|one| one.output_tokens),
    cache_read_tokens: sum(|one| one.cache_read_tokens),
    cache_write_tokens: sum(|one| one.cache_write_tokens),
    context_ratio: reply.and_then(|reply| reply.context_ratio),
  }
}

// What a picked-up chat send spent, written and published as a live send's is.
async fn spend_told(ground: &Ground, flight: &InFlight, reply: &Reply) {
  if let Err(why) =
    note_answer(&ground.db, &flight.agent, &reply.mode, reply.model.as_deref(), reply.effort.as_deref())
      .await
  {
    eprintln!("{}: its last answer was not written: {}", flight.agent, why.detail);
  }

  if let Some(session) = &reply.session_id
    && let Err(why) = crate::supervisor_run::sessions::touch_answered(&ground.db, session).await
  {
    eprintln!("{}: when its session answered was not written: {}", flight.agent, why.detail);
  }

  let account = slot_account(&reply.mode, reply.account.as_deref());

  if let Some(spent) =
    UsageSpent::of(&flight.agent, Some(&flight.run), now_ms() / 1000, &reply.spend, |_| account.clone())
  {
    ground.events.publish(spent);
  }
}
