//! A folder trusted in a login's configuration, the way the CLI itself keeps it (docs/agent-control.md,
//! 「A first interactive run stops at the trust-this-folder check」): the folder's entry in the login's
//! global configuration file, so an interactive program never stops on the question, and the CLI's plugin
//! recommendation (「A send's end stops at a plugin recommendation」) and its question how an old session is
//! resumed (「A program resumed after hours stops at the resume question」) settled in the same file.
//!
//! The file is the CLI's own, so it is changed by that one entry and written back whole in its own key
//! order, under the CLI's own lock — a directory beside it.

use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use serde_json::Value;
use serde_json::value::RawValue;

const CONFIG_NAME: &str = ".claude.json";
const TRUST_KEY: &str = "hasTrustDialogAccepted";
const ONBOARDED_KEY: &str = "hasCompletedOnboarding";
// The CLI's own top-level marks, each settling one of its questions for every session of the login: its plugin
// recommendation declined (docs/agent-control.md, 「A send's end stops at a plugin recommendation」), and an old,
// long session resumed whole without asking (「A program resumed after hours stops at the resume question」).
const SETTLED_KEYS: [&str; 2] = ["lspRecommendationDisabled", "resumeReturnDismissed"];

// How old a lock may be before it is taken as one its holder left behind: the CLI's holder touches its
// lock every few seconds while it holds it, so an untouched one is a holder gone, not a slow one.
const LOCK_STALE: Duration = Duration::from_secs(10);
// How often a held lock is looked at again.
const LOCK_LOOK: Duration = Duration::from_millis(25);
// How long a lock held by a live holder is waited for before the write is given up.
const LOCK_GIVE_UP: Duration = Duration::from_secs(30);

/// How a folder stands in one configuration file once asked to be trusted there.
#[derive(Debug, PartialEq, Eq)]
pub enum Trust {
  Trusted,
  Written,
  NoConfigDir,
  Unreadable,
}

impl Trust {
  /// The word a shell reading the outcome is told it by.
  pub fn word(&self) -> &'static str {
    match self {
      Self::Trusted => "trusted",
      Self::Written => "written",
      Self::NoConfigDir => "no-config-dir",
      Self::Unreadable => "unreadable",
    }
  }

  /// Whether the folder stands trusted in the file now.
  pub fn holds(&self) -> bool {
    matches!(self, Self::Trusted | Self::Written)
  }
}

// The CLI's lock taken: made once nobody holds it, waited for while its holder holds it, and a holder's
// left behind — untouched past its age — taken away. Whether it was taken: a lock that cannot be made for
// any reason but being held, or held past the give-up span, is not.
fn take_lock(lock: &Path) -> bool {
  let began = Instant::now();

  loop {
    match std::fs::create_dir(lock) {
      Ok(()) => return true,
      Err(why) if why.kind() != ErrorKind::AlreadyExists => return false,
      Err(_) => {}
    }

    let stale = std::fs::metadata(lock)
      .and_then(|meta| meta.modified())
      .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age > LOCK_STALE));

    if stale {
      let _ = std::fs::remove_dir(lock);
      continue;
    }

    if began.elapsed() > LOCK_GIVE_UP {
      return false;
    }

    std::thread::sleep(LOCK_LOOK);
  }
}

// The file changed under the CLI's lock, the lock let go of after; nothing changed where it was not taken.
fn under_lock(file: &Path, change: impl FnOnce(&Path) -> Trust) -> Trust {
  let lock = PathBuf::from(format!("{}.lock", file.display()));

  if !take_lock(&lock) {
    return Trust::Unreadable;
  }

  let changed = change(file);

  let _ = std::fs::remove_dir(&lock);

  changed
}

// The configuration read as the CLI keeps it, its top-level entries in their order, and whether the file was
// there: a file that is not there reads as an empty configuration, one that is not the CLI's as none.
fn read_config(file: &Path) -> Option<(IndexMap<String, Box<RawValue>>, bool)> {
  let present = file.exists();
  let text = if present { std::fs::read_to_string(file).ok()? } else { "{}".into() };

  serde_json::from_str(&text).ok().map(|config| (config, present))
}

// The configuration written back whole beside the file and moved over it, keeping the file's mode, or the
// owner's alone for a new one.
fn write_back(file: &Path, present: bool, config: &IndexMap<String, Box<RawValue>>) -> Trust {
  let Ok(body) = serde_json::to_string_pretty(config) else { return Trust::Unreadable };
  let mode = if present {
    std::fs::metadata(file).map_or(0o600, |meta| meta.permissions().mode() & 0o777)
  } else {
    0o600
  };
  let fresh = PathBuf::from(format!("{}.trust-{}", file.display(), std::process::id()));
  let written = std::fs::write(&fresh, format!("{body}\n"))
    .and_then(|()| std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(mode)))
    .and_then(|()| std::fs::rename(&fresh, file));

  if written.is_err() {
    let _ = std::fs::remove_file(&fresh);

    return Trust::Unreadable;
  }

  Trust::Written
}

fn entry_trusts(entry: Option<&Value>) -> bool {
  entry.and_then(|entry| entry.get(TRUST_KEY)) == Some(&Value::Bool(true))
}

fn write_trusted(file: &Path, folder: &str) -> Trust {
  let Some((mut config, present)) = read_config(file) else { return Trust::Unreadable };
  let mut projects: IndexMap<String, Value> = config
    .get("projects")
    .and_then(|projects| serde_json::from_str(projects.get()).ok())
    .unwrap_or_default();

  let settled = SETTLED_KEYS
    .iter()
    .all(|key| config.get(*key).is_some_and(|settled| settled.get() == "true"));
  let trusted = entry_trusts(projects.get(folder));

  if trusted && settled {
    return Trust::Trusted;
  }

  if !trusted {
    let mut entry = match projects.get(folder) {
      Some(Value::Object(kept)) => kept.clone(),
      _ => serde_json::Map::new(),
    };

    entry.insert(TRUST_KEY.into(), Value::Bool(true));
    projects.insert(folder.to_owned(), Value::Object(entry));

    let Ok(projects) = serde_json::value::to_raw_value(&projects) else {
      return Trust::Unreadable;
    };

    config.insert("projects".into(), projects);
  }

  for key in SETTLED_KEYS {
    let Ok(yes) = RawValue::from_string("true".to_owned()) else {
      return Trust::Unreadable;
    };

    config.insert(key.into(), yes);
  }

  write_back(file, present, &config)
}

/// The folder written as trusted in the file and the CLI's settled questions marked there, every other
/// entry kept as it stood. Nothing is written where the folder is already trusted and the questions
/// already marked, where the configuration directory is not there — no login
/// lives in it — where the file is there and is not the CLI's configuration, or where the CLI's lock beside
/// it could not be taken (docs/agent-control.md, 「A first interactive run stops at the trust-this-folder
/// check」).
pub fn trust_folder(file: &Path, folder: &str) -> Trust {
  if !file.parent().is_some_and(Path::exists) {
    return Trust::NoConfigDir;
  }

  under_lock(file, |file| write_trusted(file, folder))
}

fn write_onboarded(file: &Path) -> Trust {
  let Some((config, present)) = read_config(file) else { return Trust::Unreadable };

  if config.get(ONBOARDED_KEY).is_some_and(|done| done.get() == "true") {
    return Trust::Trusted;
  }

  let Ok(dark) = RawValue::from_string("\"dark\"".to_owned()) else {
    return Trust::Unreadable;
  };
  let mut written: IndexMap<String, Box<RawValue>> = IndexMap::from([("theme".to_owned(), dark)]);
  let Ok(done) = RawValue::from_string("true".to_owned()) else {
    return Trust::Unreadable;
  };

  written.extend(config);
  written.insert(ONBOARDED_KEY.to_owned(), done);

  write_back(file, present, &written)
}

/// The configuration a home holding no login is started on, its first-run question — the colour theme
/// — answered, every other entry kept as it stood (docs/own-llm.md, 「Claude Code in the pane」).
pub fn mark_onboarded(file: &Path) -> Trust {
  if !file.parent().is_some_and(Path::exists) {
    return Trust::NoConfigDir;
  }

  under_lock(file, write_onboarded)
}

// The CLI's own record of the API keys handed in its environment that it was told to use or not to use, each
// kept by the last characters it keeps of a key (docs/agent-control.md, 「A run on an api-key account stops at
// the custom API key question」).
const KEY_RESPONSES: &str = "customApiKeyResponses";
const KEY_KEPT_CHARS: usize = 20;

fn kept_of(key: &str) -> String {
  let chars: Vec<char> = key.chars().collect();

  chars[chars.len().saturating_sub(KEY_KEPT_CHARS)..].iter().collect()
}

fn write_approved(file: &Path, key: &str) -> Trust {
  let Some((mut config, present)) = read_config(file) else { return Trust::Unreadable };
  let mut responses: serde_json::Map<String, Value> = config
    .get(KEY_RESPONSES)
    .and_then(|responses| serde_json::from_str(responses.get()).ok())
    .unwrap_or_default();
  let kept = Value::String(kept_of(key));
  let listed = |responses: &serde_json::Map<String, Value>, list: &str| {
    responses.get(list).and_then(Value::as_array).is_some_and(|keys| keys.contains(&kept))
  };

  if listed(&responses, "approved") && !listed(&responses, "rejected") {
    return Trust::Trusted;
  }

  for (list, keep) in [("approved", true), ("rejected", false)] {
    let mut keys: Vec<Value> = responses.get(list).and_then(Value::as_array).cloned().unwrap_or_default();

    keys.retain(|held| held != &kept);

    if keep {
      keys.push(kept.clone());
    }

    responses.insert(list.to_owned(), Value::Array(keys));
  }

  let Ok(responses) = serde_json::value::to_raw_value(&responses) else {
    return Trust::Unreadable;
  };

  config.insert(KEY_RESPONSES.to_owned(), responses);

  write_back(file, present, &config)
}

/// The API key a login is handed in its environment written as one the CLI is to use, and taken off the keys it is
/// not to use, every other entry kept as it stood, so a program started on it never stops at the question
/// whether to use the key. Nothing is written where the key already stands approved, where no login lives in the
/// directory, where the file is not the CLI's configuration or where the CLI's lock could not be taken.
pub fn approve_key(file: &Path, key: &str) -> Trust {
  if !file.parent().is_some_and(Path::exists) {
    return Trust::NoConfigDir;
  }

  under_lock(file, |file| write_approved(file, key))
}

/// A program's login readied just before the program starts (docs/work-nodes.md, 「The logins on a node」): the
/// file's directory made where it is not, the login's first-run screens marked as passed, the API key it is handed
/// approved where it is handed one, and the program's folder trusted in it.
pub fn ready_login(file: &Path, folder: &Path, key: Option<&str>) -> Trust {
  if let Some(dir) = file.parent() {
    let _ = std::fs::create_dir_all(dir);
  }

  mark_onboarded(file);

  if let Some(key) = key.filter(|key| !key.trim().is_empty()) {
    approve_key(file, key.trim());
  }

  match folder.to_str() {
    Some(folder) => trust_folder(file, folder),
    None => Trust::Unreadable,
  }
}

/// The configuration file of a configuration directory.
pub fn config_file(dir: &Path) -> PathBuf {
  dir.join(CONFIG_NAME)
}
