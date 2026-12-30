//! `bmo-agency app-guidance-ready --live <tree>`: asked before a release whose prompts hold places for the apps'
//! guidance stands over one whose prompts hold none (docs/prompt-layers.md, 「What an app says」). A first
//! installation, a machine with no brain and a release after that one pass unasked.

use std::path::Path;

use super::{Answer, VerbError, deployment_setting};
use crate::app_guidance::filled;
use crate::config::Config;
use crate::peers::brain;

const PLACE: &str = "{{app:";

fn holds_places(folder: &Path) -> std::io::Result<bool> {
  for entry in std::fs::read_dir(folder)? {
    let path = entry?.path();
    let holds = if path.is_dir() {
      holds_places(&path)?
    } else {
      path.extension().is_some_and(|kind| kind == "md") && std::fs::read_to_string(&path)?.contains(PLACE)
    };

    if holds {
      return Ok(true);
    }
  }

  Ok(false)
}

/// The answer for the release standing over the one at `live`, the brain's address read through `variable`,
/// else from the data root's settings.
pub async fn run(
  data_root: &Path,
  live: &Path,
  variable: impl Fn(&str) -> Option<String>,
) -> Result<Answer, VerbError> {
  let passed = |why: &str| Ok(vec![format!("app guidance: {why}")].into());
  let prompts = live.join("prompts");

  if !prompts.is_dir() {
    return passed("no release serves yet");
  }

  let standing = holds_places(&prompts)
    .map_err(|why| VerbError::Refused(format!("{} could not be read: {why}", prompts.display())))?;

  if standing {
    return passed("the release serving already holds its places");
  }

  let named = |name: &str| variable(name).or_else(|| deployment_setting(data_root, name));
  let config = Config::read(named)
    .map_err(VerbError::Refused)?
    .under_key(tool_call::account_service::identity_key(data_root).as_deref());

  if config.peers.brain.is_none() {
    return passed("no brain is deployed");
  }

  filled(brain::client(config.peers.brain).as_ref(), data_root).await.map_err(|why| {
    VerbError::Refused(format!(
      "app guidance: {why}. The apps that say these go live first, their holder declared to the brain"
    ))
  })?;

  passed("the brain holds a piece for every place")
}
