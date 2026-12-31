//! The words of the one road resolution (docs/cache-fallback.md, 「One road resolution」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roads {
  pub reasons: Reasons,
  pub logins: Logins,
  pub closed: Closed,
  pub job: Job,
  pub blocks: Blocks,
}

/// Why a provider cannot answer now.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reasons {
  /// A provider the owner turned off.
  pub off: String,
  /// No quota left, with `{window}`, the window read full.
  pub quota: String,
  /// A balance at or below zero, with `{amount}` and `{currency}`.
  pub balance: String,
  /// No login of a provider that holds logins is open.
  pub no_login: String,
  /// No login of a provider that holds logins is carried for the run: no person and no unit stands behind it, or
  /// none of their own or lent to them is registered.
  pub none_carried: String,
  /// A provider on a named road that does not list the model named, with `{model}`.
  pub unlisted: String,
  /// The key a gateway road names is turned off, with `{key}`.
  pub key_off: String,
  /// The key a gateway road names was found refused by its provider, with `{key}`.
  pub key_refused: String,
  /// The key a gateway road names is no longer held, or is a key of another road, with `{key}`.
  pub key_gone: String,
  /// The provider is at its peak hours, for an agent that rests through them, with `{until}`.
  pub peak: String,
  /// The model gateway does not open the model to the agent's owner.
  pub not_owner: String,
}

/// Why one login cannot answer now, each with `{account}`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Logins {
  pub off: String,
  /// With `{until}`.
  pub resting: String,
  /// One model resting on the login, with `{model}` and `{until}`.
  pub model_resting: String,
  pub person: String,
  /// A login never signed in on this machine, or one whose credential file is gone.
  pub no_login: String,
  pub key: String,
  pub balance: String,
  /// A login that names no owner, which no run is offered.
  pub no_owner: String,
  /// A login a road names that belongs to neither whom the run is for nor their organisation.
  pub not_carried: String,
}

/// The sentence a closed road is refused or held with.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Closed {
  pub head: String,
  /// The head where the caller named the road.
  pub named: String,
  /// With `{provider}` and `{reason}`.
  pub provider: String,
  /// With `{at}`.
  pub reopens: String,
  /// With `{provider}` and `{command}`.
  pub person: String,
  /// With `{provider}` and `{reason}`: one closed provider as a wait names it.
  pub brief: String,
}

/// A job launched again on the next road.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
  /// With `{from}` and `{why}`.
  pub continued: String,
  /// With `{roads}`.
  pub moved: String,
  /// With `{road}` and `{why}`.
  pub road: String,
  /// With `{road}`.
  pub fallback_blocked: String,
  /// With `{road}` and `{why}`.
  pub picked_up_waits: String,
  /// How often a job waiting for a road asks again, in seconds.
  pub wait_seconds: u64,
  /// How long a look at whether the model gateway answers waits, in seconds.
  pub gateway_look_seconds: u64,
}

/// How long a road a walk left for its provider's failure stays blocked, and the words of its block.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blocks {
  /// An outage, in seconds.
  pub outage_seconds: i64,
  /// A refused access, in seconds.
  pub access_seconds: i64,
  /// A refused access whose words say the balance is spent, in seconds.
  pub balance_seconds: i64,
  /// A limit whose failure names no reset, in seconds.
  pub limit_seconds: i64,
  /// The most a server error naming when it can answer again keeps its road closed, in seconds.
  pub retry_after_most_seconds: i64,
  /// With `{kind}` and `{why}`.
  pub reason: String,
  /// With `{until}` and `{reason}`.
  pub passed: String,
  /// With `{until}` and `{reason}`.
  pub refused: String,
}

crate::part!(pub ROADS: Roads = "roads.toml");
