//! A plugin of the maker's own items shared into their company's catalogue (docs/person-nodes.md, 「Shared apps」):
//! each item's source read where it stands, filed into one bundle and handed to the catalogue.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bmo_agency_client::{CatalogueApp, CataloguePartRef, CatalogueShare};
use serde_json::{Value, json};

use super::{
  APP, Asked, DEFAULT_LANGUAGE, DEFAULT_TARGETS, Fault, Kept, LOCALES, MCP, Reader, SKILL, STAGING, entry,
  kept_json, listed, needs, offer_to_company, owners, share_reviewed, spawn_keep, spawn_review,
};
use crate::personal_apps::{self, Fault as AppFault};
use crate::places::Ground;

const APP_FILE: &str = "tool.toml";
const MCP_FILE: &str = "mcp.toml";
const MEMORY_FILE: &str = "memory.toml";
const PLUGIN_FILE: &str = "bmo-extension.toml";

/// A file the catalogue reads, staged under the data root and taken away as it goes out of hand.
pub(super) struct Staged(std::path::PathBuf);

impl Staged {
  pub(super) fn write(ground: &Ground, what: &str, text: &str) -> Result<Self, Fault> {
    let folder = ground.roots.data.join(STAGING);
    let file = folder.join(format!("{what}-{}.json", crate::skills::fresh_version()));

    std::fs::create_dir_all(&folder)
      .and_then(|()| std::fs::write(&file, text))
      .map_err(|why| Fault::App(AppFault::Refused(format!("the {what} could not be staged: {why}"))))?;

    Ok(Self(file))
  }

  pub(super) fn path(&self) -> String {
    self.0.to_string_lossy().into_owned()
  }
}

impl Drop for Staged {
  fn drop(&mut self) {
    let _ = std::fs::remove_file(&self.0);
  }
}

// One item read for a share: its name and the files of its folder.
struct Item {
  kind: String,
  name: String,
  files: BTreeMap<String, String>,
}

impl Item {
  // The folder of a bundle it is filed in: an app or an MCP server by the file it holds, whichever it was asked as.
  fn folder(&self) -> (&'static str, &'static str, &'static str) {
    if self.kind == SKILL {
      ("skills", "skills", "SKILL.md")
    } else if self.files.contains_key(MCP_FILE) {
      ("mcp", "mcp_servers", MCP_FILE)
    } else {
      ("apps", "apps", APP_FILE)
    }
  }
}

// The items the ask names, each checked: one item of the plugin's own name where it names none.
fn asked_parts(asked: &CatalogueShare, name: &str) -> Result<Vec<CataloguePartRef>, Fault> {
  let parts = if asked.parts.is_empty() {
    let kind = asked.kind.as_deref().map(str::trim).filter(|kind| !kind.is_empty()).unwrap_or(APP);

    vec![CataloguePartRef {
      kind: kind.to_owned(),
      name: name.to_owned(),
    }]
  } else {
    asked.parts.clone()
  };
  let mut seen = BTreeSet::new();

  for part in &parts {
    let (kind, name) = (part.kind.as_str(), part.name.as_str());

    match kind {
      APP | MCP if personal_apps::app_name(name) => {}
      SKILL if crate::skills::skill_name(name) => {}
      APP | MCP | SKILL => return Err(Fault::BadRequest(format!("{name:?} is no {kind}'s name"))),
      other => return Err(Fault::BadRequest(format!("{other} is no kind: app, skill or mcp"))),
    }

    // Apps and MCP servers stand in one folder of the person's PC, so they share their names.
    if !seen.insert((kind == SKILL, name)) {
      return Err(Fault::BadRequest(format!("{name:?} is named twice")));
    }
  }

  Ok(parts)
}

// Refuses an item that is a copy installed from a plugin: what somebody else shared is not the person's to share.
fn own(apps: &[Kept], account: &str, part: &CataloguePartRef) -> Result<(), Fault> {
  let skill = part.kind == SKILL;
  let held = apps.iter().find(|app| {
    app
      .installs
      .get(account)
      .and_then(|copy| app.version(&copy.version))
      .is_some_and(|version| {
        app
          .parts(version)
          .iter()
          .any(|one| one.name == part.name && (if skill { one.kind == SKILL } else { one.on_pc() }))
      })
  });

  match held {
    Some(app) => Err(Fault::Forbidden(format!(
      "{} is a copy installed from {}, which is not the person's to share",
      part.name, app.id
    ))),
    None => Ok(()),
  }
}

async fn read(ground: &Ground, account: &str, part: &CataloguePartRef) -> Result<Item, Fault> {
  let files = if part.kind == SKILL {
    crate::skills::own_source(&ground.roots.data, account, &part.name)?.1
  } else {
    pc_source(ground, account, &part.name).await?
  };

  Ok(Item {
    kind: part.kind.clone(),
    name: part.name.clone(),
    files,
  })
}

// The source of the version of an app or an MCP server the person's PC points at.
async fn pc_source(ground: &Ground, account: &str, name: &str) -> Result<BTreeMap<String, String>, Fault> {
  let runner = personal_apps::runner(ground, account).await?;
  let kept = personal_apps::ask(&runner, &json!({ "owner": account, "versions": {} })).await?;

  personal_apps::expect(&kept, "versions")?;

  let version = kept.last["tools"][name]["current"]
    .as_str()
    .ok_or_else(|| Fault::NotFound(format!("the account {account} has no app {name} in place")))?
    .to_owned();
  let source = personal_apps::ask(
    &runner,
    &json!({ "owner": account, "source": { "tool": name, "version": version } }),
  )
  .await?;

  personal_apps::expect(&source, "source")?;

  serde_json::from_value(source.last["files"].clone())
    .map_err(|why| Fault::App(AppFault::Refused(format!("the source of {name} does not read: {why}"))))
}

// A record's text as a manifest writes it, each locale somebody wrote; none where it holds none.
fn written(kept: &Kept, by_locale: &BTreeMap<String, String>, one: &str) -> Option<toml::Value> {
  let said: toml::Table = by_locale
    .iter()
    .filter(|(locale, _)| !kept.machine.contains(locale))
    .map(|(locale, text)| (locale.clone(), text.as_str().into()))
    .collect();

  if said.is_empty() {
    (!one.trim().is_empty()).then(|| one.into())
  } else {
    Some(said.into())
  }
}

// The items as a plugin's bundle: each in its own folder under a manifest naming them, their one memory pack at the
// root, and carried into that manifest the dependencies their own manifests name, the publisher of the item bearing
// the plugin's name and the texts the plugin already stands under.
fn filed(name: &str, items: Vec<Item>, kept: Option<&Kept>) -> Result<BTreeMap<String, String>, Fault> {
  let mut bundle = BTreeMap::new();
  let mut contributes = toml::Table::new();
  let mut needed: BTreeMap<&str, Vec<toml::Value>> = BTreeMap::new();
  let mut publisher = None;

  for mut item in items {
    let (folder, point, file) = item.folder();
    let inside = format!("{folder}/{}", item.name);

    if let Some(pack) = item.files.remove(MEMORY_FILE) {
      if bundle.insert(MEMORY_FILE.to_owned(), pack).is_some() {
        return Err(Fault::BadRequest(format!("more than one item carries a {MEMORY_FILE}")));
      }

      contributes.insert("memory_packs".to_owned(), vec![MEMORY_FILE].into());
    }

    if let Some(manifest) = item.files.get(PLUGIN_FILE) {
      let manifest: toml::Table = manifest
        .parse()
        .map_err(|why| Fault::BadRequest(format!("{inside}/{PLUGIN_FILE} does not read: {why}")))?;

      if item.name == name {
        publisher = manifest.get("publisher").cloned();
      }

      for key in ["dependencies", "pack"] {
        for one in manifest.get(key).and_then(toml::Value::as_array).into_iter().flatten() {
          let held = needed.entry(key).or_default();

          if !held.contains(one) {
            held.push(one.clone());
          }
        }
      }
    }

    let listed = contributes.entry(point).or_insert_with(|| toml::Value::Array(Vec::new()));

    if let toml::Value::Array(listed) = listed {
      listed.push(format!("{inside}/{file}").into());
    }

    bundle.extend(item.files.into_iter().map(|(path, text)| (format!("{inside}/{path}"), text)));
  }

  let mut manifest = toml::Table::new();

  manifest.insert("name".to_owned(), name.into());

  let texts = kept.map(|kept| {
    [
      ("display_name", written(kept, &kept.titles, &kept.title)),
      ("description", written(kept, &kept.descriptions, &kept.description)),
    ]
  });

  for (key, value) in texts.into_iter().flatten().chain([("publisher", publisher)]) {
    if let Some(value) = value {
      manifest.insert(key.to_owned(), value);
    }
  }

  for (key, held) in needed {
    manifest.insert(key.to_owned(), held.into());
  }

  manifest.insert("contributes".to_owned(), contributes.into());
  bundle.insert(PLUGIN_FILE.to_owned(), manifest.to_string());

  Ok(bundle)
}

/// A plugin of the maker's items shared with the targets named: judged against their ceiling, each item read with its
/// source — an app's or an MCP server's from their PC, a skill's from their skills at home — kept in the catalogue
/// under the maker's language, `en` where none is named, and reviewed after. One item of the plugin's own name is the
/// bundle itself; anything else is filed in folders under a manifest.
pub async fn share(
  ground: &Arc<Ground>,
  reader: &Reader,
  asked: &CatalogueShare,
) -> Result<CatalogueApp, Fault> {
  let Reader::Person(maker) = reader else {
    return Err(Fault::Forbidden("the administrator shares no personal app".to_owned()));
  };
  let name = asked.name.trim();
  let language = asked
    .language
    .as_deref()
    .map(str::trim)
    .filter(|language| !language.is_empty())
    .unwrap_or(DEFAULT_LANGUAGE);
  let parts = asked_parts(asked, name)?;

  if !LOCALES.iter().any(|(locale, _)| *locale == language) {
    return Err(Fault::BadRequest(format!("{language} is no language: ko, en, ja or zh-CN")));
  }

  let account = reader.account();

  personal_apps::may_make(ground, &account).await?;

  let targets: Vec<Value> = if asked.targets.is_empty() {
    DEFAULT_TARGETS.iter().map(|scope| json!({ *scope: true })).collect()
  } else {
    asked.targets.clone()
  };
  let mut judged = Asked::default();

  for target in &targets {
    for scope in needs(ground, &mut judged, maker, target).await? {
      if !maker.ceiling.contains(&scope) {
        return Err(Fault::ScopeWithheld(scope));
      }
    }
  }

  let (apps, _) = listed(ground, maker.company, None).await?;
  let mut items = Vec::new();

  for part in &parts {
    own(&apps, &account, part)?;
    items.push(read(ground, &account, part).await?);
  }

  let id = format!("{account}-{name}");
  let kept = apps.iter().find(|app| app.id == id);
  let foldered = kept.is_some_and(|app| {
    app
      .latest()
      .is_some_and(|version| app.parts(version).iter().any(|part| !part.path.is_empty()))
  });
  let files = match items.as_mut_slice() {
    // A plugin already filed in folders stays so, its items keeping their places from version to version.
    [only] if only.name == name && !foldered => std::mem::take(&mut only.files),
    _ => filed(name, items, kept)?,
  };

  let bundle = Staged::write(ground, "source", &json!({ "files": files }).to_string())?;
  let listing = asked
    .listing
    .as_ref()
    .map(|listing| Staged::write(ground, "listing", &json!(listing).to_string()))
    .transpose()?;
  let version = crate::skills::fresh_version();
  let company = maker.company.to_string();
  let unit = maker.home().to_string();
  let targets_said = Value::Array(targets).to_string();
  let (bundle_said, listing_said) = (bundle.path(), listing.as_ref().map(Staged::path));
  let mut words = vec![
    "share",
    "--company",
    &company,
    "--maker",
    &account,
    "--unit",
    &unit,
    "--version",
    &version,
    "--targets",
    &targets_said,
    "--bundle",
    &bundle_said,
    "--language",
    language,
  ];

  if let Some(listing) = &listing_said {
    words.extend(["--listing", listing.as_str()]);
  }

  if share_reviewed(ground, maker.person).await {
    words.push("--review-required");
  }

  let shared = kept_json(ground, &words).await?;
  let id = shared["id"].as_str().unwrap_or_default().to_owned();
  let key = shared["key"].as_str().unwrap_or_default().to_owned();

  owners::file(ground, maker.company, &[(id.as_str(), shared["owner"].as_str().unwrap_or(&account))]).await;
  offer_to_company(ground, &key, maker.company, maker.person).await?;

  spawn_review(ground, maker.company, account.parse().ok(), &id, &version);

  let holders: Vec<String> = shared["installs"]
    .as_object()
    .map(|copies| copies.keys().cloned().collect())
    .unwrap_or_default();

  spawn_keep(ground, holders);
  entry(ground, reader, &id).await
}
