//! The memory the work running in the background shares (docs/api.md, 「settings」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackgroundMemory {
  pub percent: u64,
  pub short_percent: u64,
  pub enough_percent: u64,
  pub release_share_percent: u64,
  pub floor_percent: u64,
  pub give_back_mb: u64,
  pub refaults_per_second: u64,
  pub pressure_percent: u64,
  pub pass_seconds: u64,
  pub hold_seconds: u64,
  pub unswapped_units: Vec<String>,
  pub command_memory_gb: u64,
  pub command_swap_gb: u64,
  pub command_move_ms: u64,
  pub command_poll_ms: u64,
  pub command_ended: CommandEnded,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandEnded {
  pub own: String,
  pub shared: String,
  pub machine: String,
  pub unread: String,
}

crate::part!(pub BACKGROUND_MEMORY: BackgroundMemory = "background-memory.toml");
