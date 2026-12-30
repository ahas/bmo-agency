use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

/// The system's temporary folder as the programs take it.
pub fn temp_base() -> PathBuf {
  std::env::var_os("CLAUDE_CODE_TMPDIR")
    .filter(|set| !set.is_empty())
    .map_or_else(std::env::temp_dir, PathBuf::from)
}

/// The folder this account's programs on this machine write under.
pub fn programs_temp_root() -> PathBuf {
  temp_base().join(format!("claude-{}", rustix::process::getuid().as_raw()))
}

/// The name of a session's folder under `s/`: the first eight bytes of the id's SHA-256, modulo 10^12.
pub fn folder_name(session: &str) -> String {
  let digest = Sha256::digest(session.as_bytes());
  let mut first = [0; 8];

  first.copy_from_slice(&digest[..8]);
  format!("{:012}", u64::from_be_bytes(first) % 1_000_000_000_000)
}

pub(crate) fn is_folder_name(name: &str) -> bool {
  name.len() == 12 && name.bytes().all(|byte| byte.is_ascii_digit())
}

pub(crate) fn is_session_id(name: &str) -> bool {
  name.len() == 36 && uuid::Uuid::try_parse(name).is_ok()
}

pub(crate) fn is_project(name: &str) -> bool {
  name.starts_with('-')
}

/// Whether an entry of the temporary folder is named as a programs' root: `claude-<digits>`.
pub(crate) fn is_root_name(name: &str) -> bool {
  name
    .strip_prefix("claude-")
    .is_some_and(|uid| !uid.is_empty() && uid.bytes().all(|byte| byte.is_ascii_digit()))
}

// The name of the folder a path under a root stands in, where it stands in one.
fn name_under(rest: &str) -> Option<String> {
  let (first, after) = rest.split_once('/')?;

  if first == "s" {
    after.get(..12).filter(|name| is_folder_name(name)).map(str::to_owned)
  } else if is_project(first) {
    after.get(..36).filter(|id| is_session_id(id)).map(folder_name)
  } else {
    None
  }
}

/// The folder names a text mentions by a path under `root`.
pub(crate) fn mentioned(text: &str, root: &Path) -> Vec<String> {
  let Some(root) = root.to_str() else { return vec![] };
  let prefix = format!("{root}/");

  text
    .match_indices(&prefix)
    .filter_map(|(at, _)| name_under(&text[at + prefix.len()..]))
    .collect()
}
