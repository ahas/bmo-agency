//! The disk writes the work running in the background shares (docs/agent-control.md, 「The background work's
//! disk」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackgroundDisk {
  pub pass_seconds: u64,
  pub slow_read_ms: f64,
  pub other_reads_per_second: u64,
  pub start_mb: u64,
  pub floor_mb: u64,
  pub calm_seconds: u64,
  pub raise_percent: u64,
  pub lift_above_mb: u64,
  pub writer_mb: u64,
}

crate::part!(pub BACKGROUND_DISK: BackgroundDisk = "background-disk.toml");
