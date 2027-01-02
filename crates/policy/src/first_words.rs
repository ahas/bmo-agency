//! The program that says a live talk's first words (docs/supervisors.md, 「A talk's first words」): how large its
//! session grows, how long one send of it may go and how often its text is looked at.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirstWords {
  pub session_tokens: i64,
  pub send_bound_seconds: u64,
  pub look_ms: u64,
}

crate::part!(pub FIRST_WORDS: FirstWords = "first-words.toml");
