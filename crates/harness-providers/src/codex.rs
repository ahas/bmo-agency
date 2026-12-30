//! Codex: present where the gateway's key file and its members' key files stand private under the data
//! root, and its models the members of its road (docs/provider-presence.md). Its program is Claude Code on
//! agency's gateway.

use policy::providers::Declared;
use policy::providers::codex::CODEX;

use crate::member;
use crate::{PlaceCache, Provider};

pub struct Codex;

/// The reasoning effort of a Codex run that does not think.
const NO_THINKING: &str = "none";

/// The effort a Codex run whose road turns thinking off goes out at (docs/provider-order.md, 「Effort and
/// thinking」).
const THINKING_OFF: &str = "low";

impl Provider for Codex {
  fn name(&self) -> &'static str {
    "codex"
  }

  fn effort_without_thinking(&self) -> bool {
    false
  }

  fn declared(&self) -> &'static Declared {
    &CODEX.declared
  }

  // No member publishes a cache lifetime, so nothing keeps a place warm.
  fn place_cache(&self, _model: &str, _upstream: Option<&str>) -> Result<PlaceCache, String> {
    Err("Codex's members publish no cache lifetime, so there is no clock to keep one warm by.".to_owned())
  }

  member::gateway_member!(CODEX);

  // A run whose road turns thinking off goes out at `low`; a level the run chose reaches it where its model takes
  // it, and the mapping's word otherwise.
  fn run_effort(
    &self,
    mapped: Option<&str>,
    thinking: Option<bool>,
    level: Option<&str>,
    levels: &[String],
  ) -> Option<String> {
    if thinking == Some(false) {
      return Some(THINKING_OFF.to_owned());
    }

    match level {
      Some(level) if levels.iter().any(|one| one == level) => Some(level.to_owned()),
      _ => mapped.map(str::to_owned),
    }
  }

  // `none` is the reasoning effort of a Codex run that does not think, as its catalogue gives a model that thinks
  // by no default.
  fn run_thinks(&self, switch: Option<bool>, effort: &str, held: Option<bool>) -> bool {
    switch.unwrap_or_else(|| effort != NO_THINKING && crate::level_thinks(effort, held))
  }
}
