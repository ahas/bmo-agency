//! What the run lines take of what plugs in (docs/launch-lines.md, 「What plugs into a line」): each line's part of
//! the placed tools as the tool host answers it, and the MCP servers and skill folders the services of this
//! machine offer by a file each in the data root's `env/harness-servers/` and `env/harness-skills/`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use bmo_pocket_client::Line;
use policy::run_lines::{Held, Hosted, RUN_LINES};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::places::Ground;

/// The line a supervisor's sends go out on, the one whose configuration holds the machine's servers.
const CHAT_LINE: &str = "chat";

/// The line name a tool states what a supervisor of the administrator's account holds beside its line under.
const ADMINISTRATOR: &str = "administrator";

/// How long the tool host's answer is read again from memory.
const KEPT_FOR: Duration = Duration::from_secs(60);

const SERVERS: &str = "env/harness-servers";

const SKILLS: &str = "env/harness-skills";

/// One MCP server a service of this machine offers the programs run here, named as its file is.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HarnessServer {
  #[serde(skip)]
  pub name: String,
  pub command: String,
  #[serde(default)]
  pub args: Vec<String>,
  #[serde(default)]
  pub env: BTreeMap<String, String>,
  /// The supervisor capability it stands under.
  pub held: String,
  /// Whether it is handed the variables naming whom the program acts as.
  #[serde(default)]
  pub owner: bool,
  /// Whether the tool host's entries of its capability stand beside it on this machine too.
  #[serde(default)]
  pub hosted_at_home: bool,
}

/// The folder of skills one service of this machine offers the programs run here, named as its file is.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HarnessSkills {
  #[serde(skip)]
  pub name: String,
  /// Holds a folder for each skill; a file naming none offers no skill.
  #[serde(default)]
  pub folder: PathBuf,
  /// The agent folders under the release's prompts whose plugin takes the skills.
  #[serde(default)]
  pub bundles: Vec<String>,
}

/// The line policy with what plugs in laid over it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines {
  parts: BTreeMap<String, Line>,
  servers: Vec<HarnessServer>,
}

impl Lines {
  pub fn new(parts: BTreeMap<String, Line>, servers: Vec<HarnessServer>) -> Self {
    Self { parts, servers }
  }

  pub fn capabilities(&self, line: &str) -> Vec<String> {
    let taken = self.parts.get(line).map(|part| &part.taken.capabilities);

    joined(RUN_LINES.capabilities(line), taken)
  }

  pub fn namespaces(&self, line: &str) -> Vec<String> {
    let taken = self.parts.get(line).map(|part| &part.taken.namespaces);

    joined(RUN_LINES.namespaces(line), taken)
  }

  pub fn shown(&self, line: &str) -> Vec<String> {
    let taken = self.parts.get(line).map(|part| &part.taken.shown);

    joined(RUN_LINES.shown(line), taken)
  }

  /// What a supervisor's tool limit names beside the tool host's capabilities on the line: the policy's, then each
  /// capability a placed tool or a server of this machine stands under.
  pub fn held(&self, line: &str) -> Vec<Held> {
    let mut held = RUN_LINES.held(line).to_vec();
    let servers: &[HarnessServer] = if line == CHAT_LINE { &self.servers } else { &[] };

    for (capability, taken) in self.parts.get(line).into_iter().flat_map(|part| &part.held) {
      entry(&mut held, capability).hosted = Some(Hosted {
        namespaces: taken.namespaces.iter().cloned().collect(),
        capabilities: taken.capabilities.iter().cloned().collect(),
        shown: taken.shown.iter().cloned().collect(),
        at_home: servers.iter().any(|server| &server.held == capability && server.hosted_at_home),
      });
    }

    for server in servers {
      entry(&mut held, &server.held).servers.push(server.name.clone());
    }

    held
  }

  pub fn servers(&self) -> &[HarnessServer] {
    &self.servers
  }

  /// The capabilities a placed tool gives a supervisor of the administrator's account.
  pub fn administrator_capabilities(&self) -> Vec<String> {
    self
      .parts
      .get(ADMINISTRATOR)
      .map_or_else(Vec::new, |part| part.taken.capabilities.iter().cloned().collect())
  }

  // The entries whose call opens a branch, as a program calls them.
  fn branches(&self) -> BTreeSet<String> {
    self
      .parts
      .values()
      .flat_map(|part| &part.taken.branches)
      .filter_map(|entry| entry.split_once('/'))
      .map(|(namespace, name)| format!("mcp__{namespace}__{name}"))
      .collect()
  }
}

fn joined(policy: &[String], taken: Option<&BTreeSet<String>>) -> Vec<String> {
  let added = taken.into_iter().flatten().filter(|one| !policy.contains(one));

  policy.iter().chain(added).cloned().collect()
}

fn entry<'a>(held: &'a mut Vec<Held>, capability: &str) -> &'a mut Held {
  let at = held.iter().position(|one| one.capability == capability).unwrap_or_else(|| {
    held.push(Held {
      capability: capability.to_owned(),
      servers: Vec::new(),
      tools: Vec::new(),
      hosted: None,
    });
    held.len() - 1
  });

  &mut held[at]
}

/// The tool host's answers kept for a minute. A line it does not answer for keeps what it last answered, so a
/// restart of the host narrows no session.
#[derive(Default)]
pub struct Plugged {
  kept: Mutex<Kept>,
}

#[derive(Clone, Default)]
struct Kept {
  at: Option<Instant>,
  parts: BTreeMap<String, Line>,
}

impl Plugged {
  fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
    self.kept.lock().unwrap_or_else(PoisonError::into_inner)
  }
}

/// The lines as they stand now.
pub async fn current(ground: &Ground) -> Arc<Lines> {
  let mut kept = ground.plugged.kept().clone();

  if kept.at.is_none_or(|at| at.elapsed() >= KEPT_FOR) {
    let mut answered = true;
    let asked = RUN_LINES.names().into_iter().filter(|line| !RUN_LINES.namespaces(line).is_empty());

    for line in asked.chain([ADMINISTRATOR]) {
      match super::token::line_part(ground, line).await {
        Ok(part) => {
          kept.parts.insert(line.to_owned(), part);
        }
        Err(why) => {
          eprintln!("agency: the tool host's part of the {line} line was not read: {why}");
          answered = false;
          break;
        }
      }
    }

    kept.at = answered.then(Instant::now);
    *ground.plugged.kept() = kept.clone();
  }

  let lines = Lines::new(kept.parts, servers(&ground.roots.data));

  crate::run_log::lines::plug_branches(lines.branches());

  Arc::new(lines)
}

/// The servers the files of the data root name, in the order of their names.
pub fn servers(data_root: &Path) -> Vec<HarnessServer> {
  offered(&data_root.join(SERVERS), "server")
    .into_iter()
    .map(|(name, server)| HarnessServer { name, ..server })
    .collect()
}

/// The skill folders the files of the data root name, in the order of their names.
pub fn skill_folders(data_root: &Path) -> Vec<HarnessSkills> {
  offered(&data_root.join(SKILLS), "skill folder")
    .into_iter()
    .map(|(name, skills)| HarnessSkills { name, ..skills })
    .collect()
}

// Each TOML file of a folder under its stem, in the order of the names; one that does not read is left out and
// said.
fn offered<T: DeserializeOwned>(folder: &Path, what: &str) -> Vec<(String, T)> {
  let Ok(files) = std::fs::read_dir(folder) else {
    return Vec::new();
  };
  let mut paths: Vec<_> = files
    .flatten()
    .map(|file| file.path())
    .filter(|path| path.extension().is_some_and(|extension| extension == "toml"))
    .collect();

  paths.sort();
  paths
    .iter()
    .filter_map(|path| {
      let read = std::fs::read_to_string(path)
        .map_err(|why| why.to_string())
        .and_then(|text| toml::from_str::<T>(&text).map_err(|why| why.to_string()));

      match read {
        Ok(offer) => Some((path.file_stem()?.to_string_lossy().into_owned(), offer)),
        Err(why) => {
          eprintln!("agency: {} names no {what}: {why}", path.display());
          None
        }
      }
    })
    .collect()
}
