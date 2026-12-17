//! A send's caller key (docs/api.md, 「sessions」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendKeys {
  /// How long a keyed send's end is kept after it ended, in seconds.
  pub kept_seconds: u64,
}

crate::part!(pub SEND_KEYS: SendKeys = "send-keys.toml");
