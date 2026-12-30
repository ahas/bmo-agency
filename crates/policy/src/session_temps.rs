//! The temporary folders of agents' sessions (docs/sessions.md, 「A session's temporary folders」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionTemps {
  pub keep_hours: u64,
  pub large_gb: u64,
  pub pass_seconds: u64,
  /// How long a node's link is waited on to take a request.
  pub ask_seconds: u64,
}

crate::part!(pub SESSION_TEMPS: SessionTemps = "session-temps.toml");
