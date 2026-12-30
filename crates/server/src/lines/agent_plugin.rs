//! The plugin a run is handed where its agent or its role names skills (docs/role-agents.md, 「What a run
//! reads off its agent」): a folder of the list's own under the agents root, holding the manifest of the role's
//! plugin and the skills named alone, each copied from the first of the release's plugins that carries it,
//! else from the folder a service of this machine offers it in (docs/launch-lines.md, 「What plugs into a
//! line」). A run of a plugin no list narrows holds its own skills and those offered to its bundle.
//! It is written whole whenever what it should hold differs from what it holds, so a release that moved a
//! skill's text and a list that changed both reach the next run. The skills of a person's attached to the run's
//! holder join it (docs/person-nodes.md, 「Attaching skills and MCP servers」). A supervisor is handed a plugin of
//! its own holding agency's own skills, those the release carries in its `skills/`, and the skills attached to it
//! (docs/supervisors.md, 「What a supervisor is handed」).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use sha2::{Digest, Sha256};

use super::{Trees, fault, plugged};
use crate::Refusal;
use crate::skills::{SKILL_FILE, front_matter};
use crate::supervisor_run::own_rooms::place_named;

// Every plugin the release carries: the `plugin` folder of each agent folder under the prompts, by name.
fn plugins(trees: &Trees) -> Vec<PathBuf> {
  let Ok(read) = std::fs::read_dir(trees.code.join("prompts").join("agents")) else {
    return vec![];
  };
  let mut held: Vec<PathBuf> = read
    .filter_map(Result::ok)
    .map(|entry| entry.path().join("plugin"))
    .filter(|plugin| plugin.join("skills").is_dir())
    .collect();

  held.sort();
  held
}

/// Agency's own skills the release carries beside its code, each folder of its `skills/` holding a `SKILL.md`, by
/// name: those a line whose carries name `own` hands its program.
pub fn own(trees: &Trees) -> Vec<(String, PathBuf)> {
  let Ok(read) = std::fs::read_dir(trees.code.join("skills")) else {
    return vec![];
  };
  let mut held: Vec<(String, PathBuf)> = read
    .filter_map(Result::ok)
    .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path()))
    .filter(|(_, folder)| folder.join("SKILL.md").is_file())
    .collect();

  held.sort();
  held
}

/// The names of every skill a plugin of the release carries or a service offers, which an agent may name as its
/// own.
pub fn carried(trees: &Trees) -> BTreeSet<String> {
  carried_folders(trees).into_keys().chain(offered(trees).into_keys()).collect()
}

/// One skill a service offers, and the bundles whose plugin takes it.
pub struct Offered {
  pub service: String,
  pub folder: PathBuf,
  bundles: Vec<String>,
}

/// Every skill the services offer by name, the first offer of a name standing; one the release carries is the
/// release's, so it is none of these.
pub fn offered(trees: &Trees) -> BTreeMap<String, Offered> {
  let released = carried_folders(trees);
  let mut found = BTreeMap::new();

  for offer in plugged::skill_folders(&trees.data) {
    let Ok(read) = std::fs::read_dir(&offer.folder) else { continue };

    for entry in read.filter_map(Result::ok).filter(|entry| entry.path().join("SKILL.md").is_file()) {
      let name = entry.file_name().to_string_lossy().into_owned();

      if !released.contains_key(&name) {
        found.entry(name).or_insert_with(|| Offered {
          service: offer.name.clone(),
          folder: entry.path(),
          bundles: offer.bundles.clone(),
        });
      }
    }
  }

  found
}

/// The bundle `base`, a plugin of the release, is: the name of the folder it stands in.
pub fn bundle_of(base: &Path) -> &str {
  base
    .parent()
    .and_then(Path::file_name)
    .and_then(|name| name.to_str())
    .unwrap_or_default()
}

// The `audience` a skill's front matter names to keep it for a maintainer's runs.
const MAINTAINER_AUDIENCE: &str = "maintainer";

/// Of the skills `names` of a run of `base`, a role's plugin, those it is handed: all where the person it works for
/// is a maintainer, else those not kept for maintainers.
pub fn for_audience(trees: &Trees, base: &Path, mut names: Vec<String>, maintainer: bool) -> Vec<String> {
  if !maintainer {
    names.retain(|name| !found(trees, base, name).is_some_and(|folder| for_maintainers(&folder)));
  }

  names
}

fn for_maintainers(folder: &Path) -> bool {
  std::fs::read_to_string(folder.join(SKILL_FILE))
    .ok()
    .and_then(|text| front_matter(&text).ok())
    .and_then(|front| front.audience)
    .is_some_and(|audience| audience == MAINTAINER_AUDIENCE)
}

/// The skills a run handed `base`, a role's plugin, holds where no list names them: the plugin's own and those
/// offered to its bundle, as its audience is given them.
pub fn bundle_skills(trees: &Trees, base: &Path, maintainer: bool) -> Vec<String> {
  let bundle = bundle_of(base);
  let mut names: BTreeSet<String> = held_in(base).into_iter().collect();

  names.extend(
    offered(trees)
      .into_iter()
      .filter(|(_, skill)| skill.bundles.iter().any(|one| one == bundle))
      .map(|(name, _)| name),
  );

  for_audience(trees, base, names.into_iter().collect(), maintainer)
}

/// Every skill a plugin of the release carries, by name, with the folder of the first plugin carrying it.
pub fn carried_folders(trees: &Trees) -> BTreeMap<String, PathBuf> {
  let mut found = BTreeMap::new();

  for entry in plugins(trees)
    .iter()
    .filter_map(|plugin| std::fs::read_dir(plugin.join("skills")).ok())
    .flatten()
    .filter_map(Result::ok)
    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
  {
    found
      .entry(entry.file_name().to_string_lossy().into_owned())
      .or_insert_with(|| entry.path());
  }

  found
}

// Every file under a folder, as its path from the folder, in order.
fn files_under(root: &Path) -> Vec<PathBuf> {
  let mut found = vec![];
  let mut open = vec![root.to_owned()];

  while let Some(dir) = open.pop() {
    let Ok(read) = std::fs::read_dir(&dir) else { continue };

    for entry in read.filter_map(Result::ok) {
      let path = entry.path();

      if path.is_dir() {
        open.push(path);
      } else if let Ok(inside) = path.strip_prefix(root) {
        found.push(inside.to_owned());
      }
    }
  }

  found.sort();
  found
}

// One skill's folder copied whole.
fn copy_skill(from: &Path, to: &Path) -> Result<(), Refusal> {
  for inside in files_under(from) {
    let target = to.join(&inside);

    if let Some(dir) = target.parent() {
      std::fs::create_dir_all(dir).map_err(|why| fault(format!("{}: {why}", dir.display())))?;
    }

    std::fs::copy(from.join(&inside), &target)
      .map_err(|why| fault(format!("{}: {why}", target.display())))?;
  }

  Ok(())
}

/// The folder of a skill a list names: from `base`, the role's plugin, where it carries it, else from the first other
/// plugin of the release that does, else from the service offering it; none where neither has it.
pub fn found(trees: &Trees, base: &Path, skill: &str) -> Option<PathBuf> {
  std::iter::once(base.to_owned())
    .chain(plugins(trees))
    .map(|plugin| plugin.join("skills").join(skill))
    .find(|folder| folder.is_dir())
    .or_else(|| offered(trees).remove(skill).map(|offered| offered.folder))
}

/// Whose skills a plugin is placed for: an agent's own, its role's, a supervisor's attached skills, or a bundle's
/// where no list narrows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose<'a> {
  Agent(&'a str),
  Role(&'a str),
  Bundle(&'a str),
  Supervisor(&'a str),
  /// A room's place whose room sets its supervisor's skills.
  Room(&'a str),
}

// The folder under the agents root the plugins of rooms with skills of their own stand in, by place.
const ROOM_SKILLS: &str = "room-skills";

/// The variable a program of a room with skills of its own carries, naming which it holds: a program started on
/// other skills is another program, so the next send stands it again.
pub const ROOM_SKILLS_VARIABLE: &str = "BMO_ROOM_SKILLS";

/// The value of `ROOM_SKILLS_VARIABLE` for a program handed `plugin`, none where it is no room's own.
pub fn room_skills_variable(trees: &Trees, plugin: Option<&Path>) -> Option<(String, String)> {
  let plugin = plugin.filter(|plugin| plugin.starts_with(trees.agents.join(ROOM_SKILLS)))?;
  let held = Sha256::digest(held_in(plugin).join("\n").as_bytes());

  Some((ROOM_SKILLS_VARIABLE.to_owned(), format!("{held:x}")))
}

/// The folders of the plugins placed for the rooms of `supervisor`.
pub fn room_homes(agents: &Path, supervisor: &str) -> Vec<PathBuf> {
  let Ok(read) = std::fs::read_dir(agents.join(ROOM_SKILLS)) else {
    return vec![];
  };

  read
    .filter_map(Result::ok)
    .filter(|entry| {
      place_named(&entry.file_name().to_string_lossy()).is_some_and(|(of, _)| of == supervisor)
    })
    .map(|entry| entry.path())
    .collect()
}

/// The manifest a supervisor's own plugin carries, which no plugin of the release gives it.
const SUPERVISOR_MANIFEST: &str = r#"{"name":"supervisor-skills","description":"Agency's own skills for a supervisor and the skills attached to it."}"#;

/// The names of the skills a plugin folder holds.
pub fn held_in(plugin: &Path) -> Vec<String> {
  let Ok(read) = std::fs::read_dir(plugin.join("skills")) else {
    return vec![];
  };
  let mut names: Vec<String> = read
    .filter_map(Result::ok)
    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .collect();

  names.sort();
  names
}

impl Whose<'_> {
  // The folder the list's plugin stands in, under the agents root.
  fn home(self, trees: &Trees) -> PathBuf {
    match self {
      Self::Agent(agent) => trees.agents.join("role-agents").join(agent),
      Self::Role(role) => trees.agents.join("role-skills").join(role),
      Self::Bundle(bundle) => trees.agents.join("bundle-skills").join(bundle),
      Self::Supervisor(supervisor) => trees.agents.join("supervisor-skills").join(supervisor),
      Self::Room(place) => trees.agents.join(ROOM_SKILLS).join(place),
    }
  }

  fn said(self) -> String {
    match self {
      Self::Agent(agent) => format!("the agent {agent}"),
      Self::Role(role) => format!("the role {role}"),
      Self::Bundle(bundle) => format!("the bundle {bundle}"),
      Self::Supervisor(supervisor) => format!("the supervisor {supervisor}"),
      Self::Room(place) => format!("the room place {place}"),
    }
  }
}

/// The plugin folder of a list of skills, holding `skills` alone under the manifest of `base`, the role's
/// plugin: each skill from `base` where it carries it, else from the first other plugin of the release that
/// does, else from the service offering it. A skill neither has is left out, and said. Each of `attached`, a skill's name and
/// its folder, joins them under its name in order, one whose name the list holds already left out and said: a
/// supervisor's own skills come first there, so one attached under the same name never stands in for them. The
/// folder stands under the agents root at the same path run after run, so the command a run goes out on names it
/// the same way every time.
pub fn placed(
  trees: &Trees,
  base: &Path,
  whose: Whose<'_>,
  skills: &[String],
  attached: &[(String, PathBuf)],
) -> Result<PathBuf, Refusal> {
  let home = whose.home(trees);
  let target = home.join("plugin");
  let manifest = match whose {
    Whose::Supervisor(_) | Whose::Room(_) => SUPERVISOR_MANIFEST.as_bytes().to_vec(),
    _ => std::fs::read(base.join(".claude-plugin").join("plugin.json")).unwrap_or_default(),
  };
  let mut sources: Vec<(String, PathBuf)> = vec![];

  for skill in skills {
    if sources.iter().any(|(held, _)| held == skill) {
      continue;
    }

    match found(trees, base, skill) {
      Some(folder) => sources.push((skill.clone(), folder)),
      None => eprintln!(
        "agency: {} names the skill {skill}, which neither this release nor a service carries",
        whose.said()
      ),
    }
  }

  for (skill, folder) in attached {
    if sources.iter().any(|(held, _)| held == skill) {
      eprintln!(
        "agency: {} holds the skill {skill} already, so the one attached is left out",
        whose.said()
      );
    } else {
      sources.push((skill.clone(), folder.clone()));
    }
  }

  // Runs share a role's or a bundle's folder, so one writes it at a time.
  static PLACING: Mutex<()> = Mutex::new(());
  let _placing = PLACING.lock().unwrap_or_else(PoisonError::into_inner);

  // What the folder should hold, as one digest: the manifest and every file of every skill it names.
  let mut digest = Sha256::new();

  digest.update(&manifest);

  for (skill, folder) in &sources {
    digest.update(skill.as_bytes());

    for inside in files_under(folder) {
      digest.update(inside.to_string_lossy().as_bytes());
      digest.update(std::fs::read(folder.join(&inside)).unwrap_or_default());
    }
  }

  let stamp = format!("{:x}", digest.finalize());
  let stamp_path = home.join("plugin.stamp");

  if target.is_dir() && std::fs::read_to_string(&stamp_path).is_ok_and(|held| held.trim() == stamp) {
    return Ok(target);
  }

  // Written beside its place and moved into it whole.
  let fresh = home.join("plugin.new");
  let _ = std::fs::remove_dir_all(&fresh);

  std::fs::create_dir_all(fresh.join("skills"))
    .map_err(|why| fault(format!("{}: {why}", fresh.display())))?;

  if !manifest.is_empty() {
    let folder = fresh.join(".claude-plugin");

    std::fs::create_dir_all(&folder).map_err(|why| fault(format!("{}: {why}", folder.display())))?;
    std::fs::write(folder.join("plugin.json"), &manifest)
      .map_err(|why| fault(format!("{}: {why}", folder.display())))?;
  }

  for (skill, folder) in &sources {
    copy_skill(folder, &fresh.join("skills").join(skill))?;
  }

  let _ = std::fs::remove_dir_all(&target);

  std::fs::rename(&fresh, &target).map_err(|why| fault(format!("{}: {why}", target.display())))?;
  std::fs::write(&stamp_path, &stamp).map_err(|why| fault(format!("{}: {why}", stamp_path.display())))?;

  Ok(target)
}
