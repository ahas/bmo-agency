//! What an agent place's records are read for before a line is written (docs/agent-control.md, 「A record
//! holds no secret」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordSecrets {
  /// The words a saved value's key ends in, alone or after `api`, where the value is a secret's.
  pub secret_words: Vec<String>,
  /// The fewest characters a saved value counts at.
  pub least_characters: usize,
  /// The largest saved file read, in bytes.
  pub saved_file_most_bytes: u64,
  /// The most saved files read.
  pub saved_files_most: usize,
  /// The secret shapes a session's own record is read for, by name, beside the saved values.
  pub session_shapes: Vec<String>,
  /// Whether a reading of the sessions' records rewrites them, or counts alone.
  pub session_rewrite: bool,
  /// How long a session's own record stands unchanged before it is read again, in minutes.
  pub session_quiet_minutes: u64,
  /// How often the server reads the session records changed since its last reading, in minutes.
  pub session_sweep_minutes: u64,
  /// How deep under the data root a login home is looked for, in folders.
  pub login_home_depth: usize,
}

crate::part!(pub RECORD_SECRETS: RecordSecrets = "record-secrets.toml");
