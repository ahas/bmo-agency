//! How the digests an earlier pass of agency's took out of the sessions' own records are mended
//! (docs/agent-control.md, 「A session record's digests are mended」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordDigests {
  /// How long a session's record stands unchanged before it is mended, in minutes.
  pub quiet_minutes: u64,
  /// How deep under the data root a login home is looked for, in folders.
  pub login_home_depth: usize,
}

crate::part!(pub RECORD_DIGESTS: RecordDigests = "record-digests.toml");
