//! The agency service: sessions, places, lines, the co-worker pool, control routes and verbs (docs/api.md).
//! This is its ground: what every handler stands on, the refusal it answers with, the store's place, the
//! clock helper, the deployment's configuration, the clients of the services agency calls, the bus its
//! events and hooks go through, and its readiness; the conversational agents' settings as their rows
//! declare them; and the members of the places and the watches that stand on nothing but this.

pub mod access;
pub mod account_isolation;
pub mod agent_answers;
pub mod agent_capacity;
pub mod agent_functions;
mod agent_passed;
mod agent_pictures;
pub mod agent_roles;
pub mod apart_places;
pub mod apart_sessions;
pub mod app_guidance;
pub mod apps;
pub mod asker;
pub mod attachments;
pub mod background_tasks;
pub mod builtins;
pub mod call_keys;
pub mod cards;
pub mod catalogue;
pub mod catalogue_github;
pub mod catalogue_index;
pub mod catalogue_pictures;
pub mod catalogue_registry;
pub mod chain;
pub mod chain_settings;
pub mod chat_stand_in;
pub mod clock;
pub mod command_reading;
pub mod command_scope;
pub mod credentials;
pub mod designed;
pub mod peak_hours;
pub mod pocket_catalogue;
pub mod role_agents;
pub mod stop_guard;
pub mod supply;

/// A supervisor's runs (docs/supervisors.md): its guard, its handoff, the point its reset cuts it off at, its
/// runs going, its room sessions, and what its reset tells the units holding the rest of it.
pub mod supervisor_run {
  pub mod going;
  pub mod guard;
  pub mod handoff;
  pub mod live_road;
  pub mod overtaken;
  pub mod own_rooms;
  pub mod prompt_change;
  pub mod replacement;
  pub mod reset;
  pub mod room_settings;
  pub mod run;
  pub mod sessions;
}
pub mod config;
pub mod control;
pub mod conversational;
pub mod deployed;
pub mod door;
pub mod drain;
pub mod events;
pub mod gate_kinds;
pub mod handoff;
pub mod handoff_files;
pub mod herdr_backend;
pub mod hooks;
pub mod host_run;
pub mod installed_items;
pub mod item_words;
pub mod job_facts;
pub mod job_hold;
pub mod job_listener;
pub mod label_values;

/// What a job's Claude send comes to (docs/run-records.md, 「Why a run died」), the walk of the logins that
/// carries it and the renewal of a login near its end before a send goes out on it, the reset a worker's
/// sessions are carried out by, and the OpenRouter tap and what it read.
pub mod job_run {
  pub mod claude {
    pub mod failure;
    pub mod renewal;
    pub mod reset;
    pub mod send;
    pub mod walk;
  }
  pub mod openrouter;
  pub mod openrouter_tap;
}

/// The keepalive agency keeps beside the supervisors' warming: the logins' watch, and the warming of an
/// agent's kept session.
pub mod keepalive {
  pub mod agents;
  pub mod logins;
}
pub mod lines;
pub mod live_review;
pub mod local_ai;
pub mod mcp;
pub mod minted_token;
pub mod node_seats;
pub mod notice_settings;
pub mod openapi;
pub mod order;
pub mod order_run;
pub mod organisation;
pub mod outbox;
pub mod overrun_settings;
pub mod paid_calls;
pub mod peers;
pub mod person_nodes;
pub mod personal_apps;
pub mod personal_voices;
pub mod places;
pub mod platform_items;
pub mod platform_reads;
pub mod program;
pub mod prompt_layers;
pub mod queue;
pub mod readiness;
pub mod relations;
pub mod relays;
pub mod repositories;
pub mod rest;
pub mod road;
pub mod role_roads;
mod role_trials;
pub mod rooms;
pub mod run_acting;
pub mod run_clock;
pub mod run_groups;
pub mod run_ledger;
pub mod run_log;
pub mod run_pickup;
pub mod run_sweep;
pub mod run_waits;
pub mod secret_spaces;
pub mod seeds;
pub mod send_keys;
pub mod session_output;
pub mod session_questions;
pub mod session_temps;
pub mod session_tools;
pub mod skills;
pub mod sleep;
pub mod stand_in;
pub mod streaming;
pub mod supervisor_choices;
pub mod supervisor_homes;
pub mod supervisor_limits;
pub mod supervisors;
pub mod text;
pub mod translate;
pub mod transport_road;
pub mod usage_sources;
pub mod usage_windows;
pub mod word_files;

pub mod verbs;

/// The machine's watches agency keeps: the links to the work nodes (docs/work-nodes.md, 「The link」), and
/// this machine's room and the pressure on it (docs/agent-control.md, 「Room on the machine」).
pub mod watches {
  pub mod availability;
  pub mod background_work;
  pub mod disk;
  pub mod links;
  pub mod machine;
  pub mod memory;
  pub mod pressure;
  pub mod processors;
  pub mod pull_requests;
  pub mod recall;
  pub mod units;
}
pub mod worker_english;
pub mod worker_session;

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use sea_orm::DatabaseConnection;
use serde_json::json;

use crate::config::Config;
use crate::events::Bus;
use crate::hooks::Hooks;
use crate::peers::{PeerFault, Peers};
use crate::readiness::Readiness;

/// The version the agency's MCP server names itself at: the set's version the build was made at, which the
/// testbed hands the build as `BMO_VERSION`, else the manifest's placeholder (bmo-chat's
/// `docs/conventions.md`, 「Versions」).
pub const VERSION: &str = match option_env!("BMO_VERSION") {
  Some(version) => version,
  None => env!("CARGO_PKG_VERSION"),
};

/// What every handler stands on: the store, the deployment's configuration, the services agency calls,
/// the bus its events are published on and its hooks registered with, and whether its places have
/// stood once since it started.
#[derive(Clone)]
pub struct Service {
  pub db: DatabaseConnection,
  pub config: Arc<Config>,
  pub peers: Peers,
  pub events: Bus,
  pub hooks: Hooks,
  pub readiness: Arc<Readiness>,
}

impl Service {
  /// The service on its store, calling each peer the configuration addresses, with no subscriber and no
  /// hook registered.
  pub fn new(db: DatabaseConnection, config: Config) -> Self {
    let peers = Peers::of(&config.peers);

    Self {
      db,
      config: Arc::new(config),
      peers,
      events: Bus::default(),
      hooks: Hooks::default(),
      readiness: Arc::default(),
    }
  }
}

/// A refusal: the status it is answered with, its kebab-case code, and an English sentence naming why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
  pub status: StatusCode,
  pub code: String,
  pub detail: String,
}

impl Refusal {
  pub fn new(status: StatusCode, code: impl Into<String>, detail: impl Into<String>) -> Self {
    Self {
      status,
      code: code.into(),
      detail: detail.into(),
    }
  }

  pub fn bad(code: impl Into<String>, detail: impl Into<String>) -> Self {
    Self::new(StatusCode::BAD_REQUEST, code, detail)
  }

  pub fn forbidden(code: impl Into<String>, detail: impl Into<String>) -> Self {
    Self::new(StatusCode::FORBIDDEN, code, detail)
  }

  pub fn absent(code: impl Into<String>, detail: impl Into<String>) -> Self {
    Self::new(StatusCode::NOT_FOUND, code, detail)
  }

  /// A failure the service did not expect, said in its own words.
  pub fn failed(detail: impl Into<String>) -> Self {
    Self::new(StatusCode::INTERNAL_SERVER_ERROR, "failed", detail)
  }
}

impl std::fmt::Display for Refusal {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    out.write_str(&self.detail)
  }
}

impl std::error::Error for Refusal {}

impl From<store::Fault> for Refusal {
  fn from(fault: store::Fault) -> Self {
    Self::new(StatusCode::INTERNAL_SERVER_ERROR, "store-failed", format!("the store: {fault}"))
  }
}

impl From<sea_orm::DbErr> for Refusal {
  fn from(error: sea_orm::DbErr) -> Self {
    store::Fault::from(error).into()
  }
}

impl From<PeerFault> for Refusal {
  fn from(fault: PeerFault) -> Self {
    let (status, code) = match &fault {
      PeerFault::Refused { .. } => (StatusCode::CONFLICT, "peer-refused"),
      PeerFault::Unreachable { .. } => (StatusCode::BAD_GATEWAY, "peer-unreachable"),
      PeerFault::Failed { .. } | PeerFault::Malformed { .. } => (StatusCode::BAD_GATEWAY, "peer-failed"),
    };

    Self::new(status, code, fault.to_string())
  }
}

impl IntoResponse for Refusal {
  fn into_response(self) -> Response {
    (self.status, Json(json!({ "code": self.code, "error": self.detail }))).into_response()
  }
}

/// The most connections the server's pool opens on the store at once.
pub const STORE_CONNECTIONS: u32 = 16;

/// The store's place as every reader of it reads it (docs/store.md, 「Connecting」), or none where nothing
/// names one.
pub fn archive_place(data_root: &Path) -> Option<String> {
  store::place::place(data_root)
}

/// Builds a future straight onto the heap, in a frame of its own that ends before it is polled. A send's futures
/// are large, and a caller that builds one in place, even to box it, keeps a stack slot its size in every poll of
/// an unoptimised build, which a send's nested callers add up past a test thread's stack.
#[inline(never)]
pub(crate) fn on_heap<F: Future>(make: impl FnOnce() -> F) -> std::pin::Pin<Box<F>> {
  Box::pin(make())
}

/// Now, in the epoch milliseconds agency's own columns keep.
pub fn now_ms() -> i64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}
