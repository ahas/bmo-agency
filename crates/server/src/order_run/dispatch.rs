//! The role slots (docs/role-slots.md): every run of a role asks a slot of it before its program launches,
//! waits in the role's line, is let in under the role's cap on the provider its order — or the road its
//! caller fixed — has quota on, is bound to the run it launched and given back with what it came to; and an
//! owner reserves slots of a role ahead. The labels and keys of a consumer's work arrive with each request;
//! nothing here reads its orders.

mod ending;
mod judging;
mod line;
mod requests;
mod reservations;
mod seats;

pub use ending::*;
pub use judging::*;
pub use line::*;
pub use requests::*;
pub use reservations::*;
pub use seats::*;

use std::sync::LazyLock;

use regex::Regex;
use sea_orm::{ConnectionTrait, DatabaseConnection, QueryResult, TransactionTrait};
use serde::{Deserialize, Serialize};
use store::{all, one, run};

use crate::agent_roles::{self, AgentRole};
use crate::control::claude_accounts::Carrying;
use crate::events::{Bus, Event};
use crate::order::{Entry, Order};
use crate::peak_hours::{self, Peaks};
use crate::places::Ground;
use crate::road::{self, Ask, Row};
use crate::role_agents::RoleAgent;

/// What a branch of a work order asks a slot as.
pub const COWORK: &str = "cowork";
/// What a job's run asks a slot as.
pub const JOB: &str = "job";

/// The shape a request's, an owner's and a reservation's key is held to.
pub static KEY: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9:._/@-]{0,499}$").expect("a pattern"));
static SOURCE: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9_-]{0,63}$").expect("a pattern"));

/// Why a slot step did not go through, in one English sentence.
pub type Fault = String;

fn faulted(why: impl std::fmt::Display) -> Fault {
  why.to_string()
}

/// The most slots a reservation holds.
pub const MOST_SEATS: i64 = 128;

/// A text the line keeps: trimmed, not empty, within its length and with no null in it.
pub fn text(value: &str, what: &str, most: usize) -> Result<String, Fault> {
  let clean = value.trim();

  if clean.is_empty() || clean.encode_utf16().count() > most || clean.contains('\0') {
    return Err(format!("Invalid {what}"));
  }

  Ok(clean.to_owned())
}
