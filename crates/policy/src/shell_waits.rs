//! How long a job's shell call may wait (docs/live-claude-guard.md, 「The same hook refuses the shell habits that
//! stall a job」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShellWaits {
  /// The plain sleeps of one call, added up.
  pub slept_seconds: u64,
  /// The most one call may wait on a condition, and the longest sleep between two of its looks.
  pub watched_seconds: u64,
  pub interval_seconds: u64,
  /// The window the calls' waits are added up over, and what they may come to.
  pub recent_window_seconds: u64,
  pub recent_total_seconds: u64,
  /// What a waiting verb that names no timeout waits.
  pub unnamed_wait_seconds: u64,
}

crate::part!(pub SHELL_WAITS: ShellWaits = "shell-waits.toml");
