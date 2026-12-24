//! The agents' sleep (docs/sleep.md): the deployment's clock, the hour and window a sleep goes out in, the pass's
//! clocks, the budget, the instruction, the wait for a tending and what its owner is
//! alerted with.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sleep {
  pub utc_offset_hours: i32,
  pub hour: u32,
  pub window_hours: u32,
  pub tick_seconds: u64,
  pub start_delay_seconds: u64,
  pub budget_tokens: u64,
  pub instruction: String,
  pub tending_poll_seconds: u64,
  pub tending_wait_minutes: i64,
  pub unreached_percent: i64,
  pub missed_order: String,
  pub unreached_order: String,
}

crate::part!(pub SLEEP: Sleep = "sleep.toml");
