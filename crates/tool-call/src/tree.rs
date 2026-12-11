//! The tree agency's tools read `prompts/` from (docs/tools.md, 「A tool's folder」).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The tree holding agency's prompts: the nearest folder above `here` whose `prompts/` holds `agents/`, which is the
/// deploy tree a tool is placed in; else the tree `BMO_DEPLOY_DIR` names; else agency's own deploy link under the
/// home folder. A `prompts/` of another shape, the data root's personas above the tool host's copy of a tool, is
/// passed by. Where none of those is named, `BMO_DEPLOY_DIR` and `HOME` are named as missing.
pub fn prompts_tree(here: &Path) -> Result<PathBuf, String> {
  prompts_tree_in(here, std::env::var_os("BMO_DEPLOY_DIR"), std::env::var_os("HOME"))
}

/// `prompts_tree` with the `BMO_DEPLOY_DIR` and `HOME` values given, for a test that sets no process variable.
pub fn prompts_tree_in(
  here: &Path,
  deploy: Option<OsString>,
  home: Option<OsString>,
) -> Result<PathBuf, String> {
  if let Some(tree) = here.ancestors().find(|tree| tree.join("prompts").join("agents").is_dir()) {
    return Ok(tree.to_path_buf());
  }

  match (deploy, home) {
    (Some(named), _) if !named.is_empty() => Ok(PathBuf::from(named)),
    (_, Some(home)) if !home.is_empty() => Ok(PathBuf::from(home).join(".local/share/bmo-agency/deploy")),
    _ => Err(
      "agency's prompts tree is not named: no folder above the tool holds prompts/agents, and neither BMO_DEPLOY_DIR nor HOME is set"
        .to_owned(),
    ),
  }
}
