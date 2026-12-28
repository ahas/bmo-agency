//! The processors the work running in the background shares (docs/api.md, 「settings」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackgroundProcessors {
  pub percent: u64,
  pub pass_seconds: u64,
  pub session_units: Vec<String>,
  pub unbound_slices: Vec<String>,
  pub spared_units: Vec<String>,
}

crate::part!(pub BACKGROUND_PROCESSORS: BackgroundProcessors = "background-processors.toml");
