//! The items a plugin holds (docs/person-nodes.md, 「Shared apps」), and how each is checked, placed and dropped for
//! one account: an app and an MCP server on its PC, a skill in its skills at home, a persona and a system prompt as
//! pieces agency keeps.

use std::collections::{BTreeMap, BTreeSet};

use bmo_agency_client::{CataloguePart, CataloguePartTool, CataloguePartVoice};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
  Asks, CONTENT, Fault, Kept, KeptVersion, MCP, PERSONA, SKILL, SYSTEM_PROMPT, VOICE, VOICE_FILE,
};
use crate::personal_apps::{self, Fault as AppFault};
use crate::places::Ground;

/// The file a content item's piece is read off, by kind.
const PERSONA_FILE: &str = "persona.md";
const PROMPT_FILE: &str = "prompt.md";

/// One item a version holds, as the catalogue records it: `path` its folder in the bundle, empty where the whole
/// bundle is the item.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Part {
  pub kind: String,
  pub name: String,
  pub path: String,
  pub titles: BTreeMap<String, String>,
  pub descriptions: BTreeMap<String, String>,
  pub permissions: Asks,
  pub tools: Vec<CataloguePartTool>,
  pub hooks: Vec<String>,
  /// What is shown of a voice before it is installed.
  pub voice: Option<CataloguePartVoice>,
}

impl Part {
  pub(super) fn wire(&self, app_key: &str) -> CataloguePart {
    CataloguePart {
      kind: self.kind.clone(),
      name: self.name.clone(),
      path: self.path.clone(),
      titles: self.titles.clone(),
      descriptions: self.descriptions.clone(),
      permissions: self.permissions.wire(),
      tools: self.tools.clone(),
      hooks: self.hooks.clone(),
      server: None,
      voice: self.voice.clone(),
      piece: (self.kind == PERSONA).then(|| self.piece(app_key)),
    }
  }

  /// Whether it is placed on the person's PC.
  pub(super) fn on_pc(&self) -> bool {
    self.kind != SKILL && !CONTENT.contains(&self.kind.as_str())
  }

  // What makes it the same item from one version to the next: apps and MCP servers share the PC's names.
  fn slot(&self) -> (&str, &str) {
    let class = if self.on_pc() { "pc" } else { self.kind.as_str() };

    (class, &self.name)
  }

  /// Whether two versions' items are the same one.
  pub(super) fn same(&self, other: &Self) -> bool {
    self.slot() == other.slot()
  }

  // The item its piece is kept under.
  pub(super) fn piece(&self, app_key: &str) -> String {
    if self.path.is_empty() {
      app_key.to_owned()
    } else {
      format!("{app_key}/{}/{}", self.kind, self.name)
    }
  }

  // Whether the account's copy stands under a key of its own: an MCP server held in a folder of the bundle.
  fn keyed_apart(&self) -> bool {
    self.kind == MCP && !self.path.is_empty()
  }

  /// The files of its folder by their paths inside it, the whole bundle where it is the bundle.
  pub fn files(&self, bundle: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    if self.path.is_empty() {
      return bundle.clone();
    }

    bundle
      .iter()
      .filter_map(|(path, text)| {
        let inner = path.strip_prefix(&self.path)?.strip_prefix('/')?;

        Some((inner.to_owned(), text.clone()))
      })
      .collect()
  }
}

impl Kept {
  /// The items a version holds; a record kept without them holds the one item it names.
  pub(super) fn parts(&self, version: &KeptVersion) -> Vec<Part> {
    if !version.parts.is_empty() {
      return version.parts.clone();
    }

    vec![Part {
      kind: self.kind.clone(),
      name: self.name.clone(),
      permissions: version.permissions.clone(),
      titles: self.titles.clone(),
      descriptions: self.descriptions.clone(),
      ..Part::default()
    }]
  }

  // Every item any version holds, each once, as the newest version holding it says it.
  fn every_part(&self) -> Vec<Part> {
    let mut seen = BTreeSet::new();
    let mut parts = Vec::new();

    for version in self.versions.iter().rev() {
      for part in self.parts(version) {
        let (class, name) = part.slot();

        if seen.insert((class.to_owned(), name.to_owned())) {
          parts.push(part);
        }
      }
    }

    parts
  }

  /// Whether a copy moving from `from` to `to` takes on anything its holder has not agreed to: a new item, or an item
  /// asking for more or running commands on more events.
  pub(super) fn grows(&self, from: &KeptVersion, to: &KeptVersion) -> bool {
    let before = self.parts(from);

    to.permissions.grows_over(&from.permissions)
      || self.parts(to).iter().any(|part| {
        before.iter().find(|one| one.slot() == part.slot()).is_none_or(|one| {
          part.permissions.grows_over(&one.permissions)
            || part.hooks.iter().any(|hook| !one.hooks.contains(hook))
        })
      })
  }
}

// The names of the account's tools put at home for this plugin: under its key, or an MCP server's own key recorded as
// the plugin's.
async fn homed(
  ground: &Ground,
  account: &str,
  app: &Kept,
) -> Result<(BTreeSet<String>, BTreeSet<String>), Fault> {
  let tools = personal_apps::listed_tools(ground, account).await?;
  let plugins = crate::attachments::server_plugins(&ground.db, account).await.map_err(|why| {
    Fault::App(AppFault::Refused(format!("the MCP servers' record was not read: {}", why.detail)))
  })?;
  let mut ours = BTreeSet::new();
  let mut others = BTreeSet::new();

  for tool in tools {
    let Some(name) = tool["name"].as_str() else { continue };
    let key = tool["app"].as_str().unwrap_or_default();

    if key == app.key || plugins.get(key).is_some_and(|plugin| *plugin == app.key) {
      ours.insert(name.to_owned());
    } else {
      others.insert(name.to_owned());
    }
  }

  Ok((ours, others))
}

/// The items of any version that stand for the account as this plugin's copy, the content pieces aside.
pub(super) async fn standing(ground: &Ground, account: &str, app: &Kept) -> Result<Vec<Part>, Fault> {
  let every = app.every_part();
  let ours = if every.iter().any(Part::on_pc) {
    homed(ground, account, app).await?.0
  } else {
    BTreeSet::new()
  };

  Ok(
    every
      .into_iter()
      .filter(|part| {
        if part.on_pc() {
          return ours.contains(&part.name);
        }

        part.kind == SKILL
          && crate::skills::one(&ground.roots.data, account, &part.name)
            .and_then(|held| held.received)
            .is_some_and(|(of, _)| of == app.id)
      })
      .collect(),
  )
}

/// Refused where a name the items would take is held by something else of the account's, or where they need a PC that
/// is not connected; nothing is written.
pub(super) async fn check_names(
  ground: &Ground,
  account: &str,
  app: &Kept,
  parts: &[Part],
) -> Result<(), Fault> {
  for part in parts.iter().filter(|part| part.kind == SKILL) {
    let held = crate::skills::one(&ground.roots.data, account, &part.name);

    if held.is_some_and(|held| held.received.is_none_or(|(of, _)| of != app.id)) {
      return Err(Fault::NameTaken(format!(
        "the account {account} holds a skill {} that is no copy of {}",
        part.name, app.id
      )));
    }
  }

  if parts.iter().any(Part::on_pc) {
    personal_apps::runner(ground, account).await?;

    let others = homed(ground, account, app).await?.1;

    if let Some(part) = parts.iter().find(|part| part.on_pc() && others.contains(&part.name)) {
      return Err(Fault::NameTaken(format!(
        "the account {account} holds an app {} that is no copy of {}",
        part.name, app.id
      )));
    }
  }

  Ok(())
}

/// One item of a version's source put in its place for the account.
pub(super) async fn place(
  ground: &Ground,
  account: &str,
  app: &Kept,
  part: &Part,
  version: &str,
  bundle: &BTreeMap<String, String>,
  bundle_hash: &str,
) -> Result<(), Fault> {
  let files = part.files(bundle);
  let hash = if part.path.is_empty() {
    bundle_hash.to_owned()
  } else {
    node_link::keeping::source_hash(&files)
  };

  if CONTENT.contains(&part.kind.as_str()) {
    let file = match part.kind.as_str() {
      PERSONA => PERSONA_FILE,
      SYSTEM_PROMPT => PROMPT_FILE,
      // The voice service is settled from the piece (「settle_voices」).
      VOICE => VOICE_FILE,
      // A memory pack places nothing: its lessons are settled from the version the catalogue keeps.
      _ => return Ok(()),
    };
    let text = files
      .get(file)
      .ok_or_else(|| Fault::App(AppFault::Refused(format!("the item {} carries no {file}", app.id))))?;

    return super::stand_piece(ground, account, &part.piece(&app.key), &part.kind, text, version).await;
  }

  if part.kind == SKILL {
    let held = personal_apps::hold(account, &format!("skill:{}", part.name));
    let _held = held.lock().await;

    crate::skills::receive(&ground.roots.data, account, &part.name, &files, &hash, (&app.id, version))?;
    return Ok(());
  }

  let runner = personal_apps::runner(ground, account).await?;
  let held = personal_apps::hold(account, &part.name);
  let _held = held.lock().await;
  let received = personal_apps::ask(
    &runner,
    &json!({
      "owner": account,
      "receive": { "tool": part.name, "files": files, "hash": hash, "app": app.id },
    }),
  )
  .await?;

  personal_apps::expect(&received, "received")?;

  let key = if part.keyed_apart() {
    crate::attachments::part_key(account, &part.name)
  } else {
    app.key.clone()
  };

  // An MCP server's place carries what its version asks for (docs/person-nodes.md, 「MCP servers」).
  let asks = &part.permissions;
  let carried = (part.kind == MCP).then_some((asks.network.as_slice(), asks.secrets.as_slice()));

  record_plugin(ground, account, app, part, &key).await?;
  personal_apps::put_received(ground, &runner, account, &part.name, Some(&key), carried).await?;
  // Again: a listing read between the row's writing and the put takes the row away.
  record_plugin(ground, account, app, part, &key).await
}

// The plugin an MCP server's own key came in, so the plugin's switch reaches it.
async fn record_plugin(
  ground: &Ground,
  account: &str,
  app: &Kept,
  part: &Part,
  key: &str,
) -> Result<(), Fault> {
  if !part.keyed_apart() {
    return Ok(());
  }

  crate::attachments::record_part(&ground.db, account, &part.name, key, &app.key)
    .await
    .map_err(|why| {
      Fault::App(AppFault::Refused(format!(
        "the record of the account's MCP servers was not written: {}",
        why.detail
      )))
    })
}

/// One item standing for the account taken away; a content piece goes with `forget_pieces`.
pub(super) async fn drop(ground: &Ground, account: &str, part: &Part) -> Result<(), Fault> {
  if part.kind == SKILL {
    crate::skills::drop_copy(ground, account, &part.name).await?;
  } else {
    personal_apps::remove(ground, account, &part.name).await?;
  }

  Ok(())
}

/// The content pieces the items stand as.
pub(super) fn pieces(app: &Kept, parts: &[Part]) -> Vec<String> {
  parts
    .iter()
    .filter(|part| [PERSONA, SYSTEM_PROMPT, VOICE].contains(&part.kind.as_str()))
    .map(|part| part.piece(&app.key))
    .collect()
}

/// A version's source as each item's review is handed it (docs/launch-lines.md, 「The app review」): the whole where
/// the version holds one item; else each item its own folder under its heading, and the memory pack, which stands in
/// no item's folder, on its own.
pub fn review_inputs(
  parts: &[Part],
  asks: &Asks,
  lessons: usize,
  files: &BTreeMap<String, String>,
) -> Vec<(String, String)> {
  if let [only] = parts {
    return vec![(only.name.clone(), super::review_input(&only.kind, asks, lessons, &json!(files)))];
  }

  let mut inputs: Vec<(String, String)> = parts
    .iter()
    .map(|part| {
      let files: Value = json!(part.files(files));

      (
        format!("{} {}", part.kind, part.name),
        super::review_input(&part.kind, &part.permissions, 0, &files),
      )
    })
    .collect();

  if lessons > 0 {
    let pack: BTreeMap<&String, &String> = files.iter().filter(|(path, _)| *path == MEMORY_FILE).collect();

    inputs.push((
      super::MEMORY_PACK.to_owned(),
      super::review_input(super::MEMORY_PACK, &Asks::default(), lessons, &json!(pack)),
    ));
  }

  inputs
}

const MEMORY_FILE: &str = "memory.toml";
