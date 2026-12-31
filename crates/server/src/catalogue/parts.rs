//! The items a plugin's versions hold, as the catalogue records them (docs/person-nodes.md, 「Shared apps」), and
//! what of them is reviewed.

use std::collections::{BTreeMap, BTreeSet};

use bmo_agency_client::{CataloguePart, CataloguePartTool, CataloguePartVoice};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Asks, Kept, KeptVersion, PERSONA};
use crate::installed_items;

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
    installed_items::on_pc(&self.kind)
  }

  // What makes it the same item from one version to the next.
  fn slot(&self) -> (&str, &str) {
    installed_items::slot(&self.kind, &self.name)
  }

  // The item its piece is kept under.
  pub(super) fn piece(&self, app_key: &str) -> String {
    installed_items::piece_name(app_key, &self.kind, &self.name, &self.path)
  }

  /// The files of its folder by their paths inside it, the whole bundle where it is the bundle.
  pub fn files(&self, bundle: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    installed_items::folder_files(&self.path, bundle)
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

  pub(super) fn plugin(&self) -> installed_items::Plugin<'_> {
    installed_items::Plugin {
      id: &self.id,
      key: &self.key,
    }
  }

  // The version's items as they are handed to be placed.
  pub(super) fn placed(&self, version: &KeptVersion) -> Vec<CataloguePart> {
    self.parts(version).iter().map(|part| part.wire(&self.key)).collect()
  }

  // Every item any version holds, each once, as the newest version holding it says it.
  pub(super) fn every_part(&self) -> Vec<CataloguePart> {
    let mut seen = BTreeSet::new();
    let mut parts = Vec::new();

    for version in self.versions.iter().rev() {
      for part in self.parts(version) {
        let (class, name) = part.slot();

        if seen.insert((class.to_owned(), name.to_owned())) {
          parts.push(part.wire(&self.key));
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
