//! A job's calls on a paid key: the bounds of a permit and what the verb says (docs/paid-calls.md).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct PaidCalls {
  pub calls_most_for_usd: i64,
  pub open_hours: i64,
  pub cost_wait_seconds: u64,
  pub cost_poll_millis: u64,
  pub refused_fields: Vec<String>,
  pub purpose_most: usize,
  pub words: PaidCallsWords,
  pub gateway: PermitGatewayWords,
  pub guard: PaidKeyWords,
}

/// What the job guard says as it refuses a command that would spend on a paid key.
#[derive(Debug, Deserialize)]
pub struct PaidKeyWords {
  pub key_file: String,
  pub gateway_key: String,
  pub keyed_cli: String,
}

/// What the gateway says as it refuses a call on a permit's key.
#[derive(Debug, Deserialize)]
pub struct PermitGatewayWords {
  pub ended: String,
  pub spent: String,
  pub unpriced: String,
  pub pending: String,
  pub route: String,
  pub model: String,
  pub field: String,
  pub unread: String,
}

#[derive(Debug, Deserialize)]
pub struct PaidCallsWords {
  pub usage: String,
  pub not_a_job: String,
  pub grant_in_job: String,
  pub no_job: String,
  pub no_account: String,
  pub limit: String,
  pub purpose: String,
  pub long_name: String,
  pub free: String,
  pub not_yours: String,
  pub not_served: String,
  pub not_served_question: String,
  pub not_served_why: String,
  pub not_served_add: String,
  pub asked: String,
  pub question: String,
  pub why: String,
  pub option_grant: String,
  pub option_own: String,
  pub limit_calls: String,
  pub limit_usd: String,
  pub unknown: String,
  pub not_this_job: String,
  pub already_granted: String,
  pub closed_already: String,
  pub granted: String,
  pub closed: String,
  pub none: String,
  pub listed: String,
  pub listed_unpriced: String,
  pub listed_waiting: String,
  pub listed_open: String,
  pub state_waiting: String,
  pub state_open: String,
  pub state_spent: String,
  pub state_expired: String,
  pub state_closed: String,
}

crate::part!(pub PAID_CALLS: PaidCalls = "paid-calls.toml");
