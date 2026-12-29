//! The scope of its own a live talk's program starts in (docs/agent-control.md).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TalkScope {
  pub prefix: String,
  pub slice: String,
  pub cpu_weight: u64,
  pub memory_max_gb: u64,
  pub memory_swap_max_gb: u64,
  pub oom_policy: String,
  pub wait_ms: u64,
  pub poll_ms: u64,
}

crate::part!(pub TALK_SCOPE: TalkScope = "talk-scope.toml");
