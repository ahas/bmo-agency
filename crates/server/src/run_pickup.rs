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

mod adopting;
mod followed;
mod following;
mod handing_back;
mod standing;
mod watching;

pub use adopting::*;
use followed::{Followed, Panes};
pub use following::*;
pub use handing_back::*;
pub use standing::*;
pub use watching::*;

use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use agent_session::{Apart, EngineError, Failure, Outcome, SendEnd, SessionId};
use herdr::Herdr;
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
  HookRecord, PlaceRun, end_run, failure_among, hooks_file, last_bound, note_pushed, push_run, read_hooks,
  read_run, read_status, transcript_since,
};
use crate::door::record::{
  CLAUDE_CODE, Notices, Owed, Reply, RoundState, ShellLeft, Tail, UsageSpent, answer_written,
  answered_since, at_round_end, background_going, duration_ends, prompted_since, read_round, read_send,
  rests_on_error, send_closed_since, send_coming, send_error, sends_owed, shells_left, stamped_since,
  word_written_down, written_since,
};
use crate::door::resident::{
  AsideOutcome, Put, RestStep, RoundLook, RoundRest, account_of_login, between_looks, kill_line,
  kill_looks, rest_end_line, send_now_keys, takes_words_mid_send, unwritten_looks,
};
use crate::door::stall::{CallRun, Standstill};
use crate::door::stand::end_program;
use crate::door::tool_clock::{
  CallVerdict, ClockNote, InProcessCut, RestCall, RestClock, ToolClock, Watch as ToolWatch, tool_uses,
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
use crate::supervisor_run::own_rooms::Lane;
use crate::usage_windows::TokenReadings;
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
  /// Why the session hands over, where the send is the handoff send agency asks itself, whose answer is the note.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub handoff: Option<crate::supervisor_run::handoff::Why>,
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

  /// The call clock the send is held to.
  pub fn clock(&self) -> ToolClock {
    ToolClock::from(&TOOL_CLOCK.call)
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

impl Carrying {
  pub fn run(&self) -> &str {
    &self.0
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
