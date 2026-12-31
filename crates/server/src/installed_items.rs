//! The items a plugin holds, placed for one account and taken away (docs/person-nodes.md, 「Installed items」): an
//! app and an MCP server on its PC, a skill in its skills at home, a persona, a system prompt and a voice as pieces
//! agency keeps.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use axum::http::StatusCode;
use bmo_agency_client::CataloguePart;
use serde_json::json;
use tokio::sync::OwnedMutexGuard;

use crate::control::Refused;
use crate::personal_apps::{self, Fault as AppFault};
use crate::places::Ground;

mod content;
mod own;

pub use content::*;
pub use own::own_item;

/// The kinds of item a plugin holds.
pub const APP: &str = "app";
pub const SKILL: &str = "skill";
pub const MCP: &str = "mcp";
pub const PERSONA: &str = "persona";
pub const SYSTEM_PROMPT: &str = "system-prompt";
pub const MEMORY_PACK: &str = "memory-pack";
pub const VOICE: &str = "voice";

/// The files a content item's piece is read off, by kind.
pub(crate) const PERSONA_FILE: &str = "persona.md";
const PROMPT_FILE: &str = "prompt.md";
pub(crate) const VOICE_FILE: &str = "voice.toml";

/// The kinds whose whole is a text: nothing of theirs is placed on a PC or written into a folder, and what stands of
/// them stands in a brain, in a prompt or in the voice service while the copy stands.
pub const CONTENT: [&str; 4] = [PERSONA, SYSTEM_PROMPT, MEMORY_PACK, VOICE];

/// Why something was not done to an account's items.
#[derive(Debug)]
pub enum Fault {
  App(AppFault),
  NameTaken(String),
  Skill(crate::skills::Fault),
  NotFound(String),
  BadRequest(String),
  /// Nothing fills the speech slot, so no voice can be read to be shared.
  NoSpeech,
  VoiceNotReady(String),
  SpeechFailed(String),
}

impl From<AppFault> for Fault {
  fn from(fault: AppFault) -> Self {
    match fault {
      AppFault::Refused(why) if why.contains("that is no copy of") => Self::NameTaken(why),
      other => Self::App(other),
    }
  }
}

impl From<crate::skills::Fault> for Fault {
  fn from(fault: crate::skills::Fault) -> Self {
    match fault {
      crate::skills::Fault::NameTaken(why) => Self::NameTaken(why),
      other => Self::Skill(other),
    }
  }
}

impl From<Fault> for Refused {
  fn from(fault: Fault) -> Self {
    match fault {
      Fault::App(fault) => fault.into(),
      Fault::NameTaken(why) => Refused::new(StatusCode::CONFLICT, why).with_code("name-taken"),
      Fault::Skill(fault) => fault.into(),
      Fault::NotFound(what) => Refused::new(StatusCode::NOT_FOUND, what).with_code("not-found"),
      Fault::BadRequest(why) => Refused::new(StatusCode::BAD_REQUEST, why),
      Fault::NoSpeech => {
        Refused::new(StatusCode::CONFLICT, "Nothing here speaks, so no voice can be shared.")
          .with_code("no-speech")
      }
      Fault::VoiceNotReady(name) => {
        Refused::new(StatusCode::CONFLICT, format!("The voice {name} is not ready to be shared."))
          .with_code("voice-not-ready")
      }
      Fault::SpeechFailed(why) => Refused::new(StatusCode::BAD_GATEWAY, why).with_code("upstream-failed"),
    }
  }
}

/// Whether an item of the kind is placed on the person's PC.
pub fn on_pc(kind: &str) -> bool {
  kind != SKILL && !CONTENT.contains(&kind)
}

/// What makes an item the same one from one version to the next: apps and MCP servers share the PC's names.
pub(crate) fn slot<'a>(kind: &'a str, name: &'a str) -> (&'a str, &'a str) {
  (if on_pc(kind) { "pc" } else { kind }, name)
}

fn same(one: &CataloguePart, other: &CataloguePart) -> bool {
  slot(&one.kind, &one.name) == slot(&other.kind, &other.name)
}

/// The item a content item's piece is kept under: the plugin's key, or a path below it for one of several.
pub(crate) fn piece_name(app_key: &str, kind: &str, name: &str, path: &str) -> String {
  if path.is_empty() { app_key.to_owned() } else { format!("{app_key}/{kind}/{name}") }
}

/// The files of the folder `path` of a bundle by their paths inside it, the whole bundle where it is the bundle.
pub(crate) fn folder_files(path: &str, bundle: &BTreeMap<String, String>) -> BTreeMap<String, String> {
  if path.is_empty() {
    return bundle.clone();
  }

  bundle
    .iter()
    .filter_map(|(file, text)| {
      let inner = file.strip_prefix(path)?.strip_prefix('/')?;

      Some((inner.to_owned(), text.clone()))
    })
    .collect()
}

/// The plugin a copy is of: its id in its company's catalogue, and the app key it stands on the chain under.
#[derive(Clone, Copy, Debug)]
pub struct Plugin<'a> {
  pub id: &'a str,
  pub key: &'a str,
}

/// A version's copy to put in place: the bundle's files and source hash, its items, the items of every version, and
/// whether the account holds no copy yet.
pub struct Placing<'a> {
  pub version: &'a str,
  pub hash: &'a str,
  pub files: &'a BTreeMap<String, String>,
  pub parts: &'a [CataloguePart],
  pub every: &'a [CataloguePart],
  pub first: bool,
}

/// The hold every change of an account's copy of a plugin is made under, its items placed or dropped one at a time.
/// `install`, `remove` and `adopt` are called under it and take it not themselves.
pub async fn hold(account: &str, id: &str) -> OwnedMutexGuard<()> {
  personal_apps::hold(account, &format!("plugin:{id}")).lock_owned().await
}

// The names of the account's tools put at home for this plugin, then the others: under its key, or an MCP server's own
// key recorded as the plugin's.
async fn homed(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
) -> Result<(BTreeSet<String>, BTreeSet<String>), Fault> {
  let tools = personal_apps::listed_tools(ground, account).await?;
  let plugins = crate::attachments::server_plugins(&ground.db, account)
    .await
    .map_err(|why| AppFault::Refused(format!("the MCP servers' record was not read: {}", why.detail)))?;
  let mut ours = BTreeSet::new();
  let mut others = BTreeSet::new();

  for tool in tools {
    let Some(name) = tool["name"].as_str() else { continue };
    let key = tool["app"].as_str().unwrap_or_default();

    if key == plugin.key || plugins.get(key).is_some_and(|of| of == plugin.key) {
      ours.insert(name.to_owned());
    } else {
      others.insert(name.to_owned());
    }
  }

  Ok((ours, others))
}

// The items of any version that stand for the account as this plugin's copy, the content pieces aside.
async fn standing(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  every: &[CataloguePart],
) -> Result<Vec<CataloguePart>, Fault> {
  let ours = if every.iter().any(|part| on_pc(&part.kind)) {
    homed(ground, account, plugin).await?.0
  } else {
    BTreeSet::new()
  };

  Ok(
    every
      .iter()
      .filter(|part| {
        if on_pc(&part.kind) {
          return ours.contains(&part.name);
        }

        part.kind == SKILL
          && crate::skills::one(&ground.roots.data, account, &part.name)
            .and_then(|held| held.received)
            .is_some_and(|(of, _)| of == plugin.id)
      })
      .cloned()
      .collect(),
  )
}

/// Refused where a name the items would take is held by something else of the account's, or where they need a PC that
/// is not connected; nothing is written.
pub async fn check(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  parts: &[CataloguePart],
) -> Result<(), Fault> {
  for part in parts.iter().filter(|part| part.kind == SKILL) {
    let held = crate::skills::one(&ground.roots.data, account, &part.name);

    if held.is_some_and(|held| held.received.is_none_or(|(of, _)| of != plugin.id)) {
      return Err(Fault::NameTaken(format!(
        "the account {account} holds a skill {} that is no copy of {}",
        part.name, plugin.id
      )));
    }
  }

  if parts.iter().any(|part| on_pc(&part.kind)) {
    personal_apps::runner(ground, account).await?;

    let others = homed(ground, account, plugin).await?.1;

    if let Some(part) = parts.iter().find(|part| on_pc(&part.kind) && others.contains(&part.name)) {
      return Err(Fault::NameTaken(format!(
        "the account {account} holds an app {} that is no copy of {}",
        part.name, plugin.id
      )));
    }
  }

  Ok(())
}

/// The account's copy moved onto a version, every item it holds placed and what it holds no more dropped, then
/// `recorded` run. A name already taken or a PC not connected places nothing; a first install that fails, its record
/// included, takes back what it placed, and a failed update stays as it stands until it is asked again.
pub async fn install<E: From<Fault>>(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  placing: Placing<'_>,
  recorded: impl Future<Output = Result<(), E>>,
) -> Result<(), E> {
  check(ground, account, plugin, placing.parts).await?;

  let before = standing(ground, account, plugin, placing.every).await?;
  let moved = async {
    move_onto(ground, account, plugin, &placing, &before).await?;
    recorded.await
  }
  .await;

  if moved.is_err() {
    if placing.first {
      take_back(ground, account, plugin, placing.every, &before).await;
    }

    settle_voices(ground, account).await;
  }

  moved
}

async fn move_onto(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  placing: &Placing<'_>,
  before: &[CataloguePart],
) -> Result<(), Fault> {
  let mut ordered: Vec<&CataloguePart> = placing.parts.iter().collect();

  // The PC's items first: theirs are the places likeliest to refuse.
  ordered.sort_by_key(|part| !on_pc(&part.kind));

  for part in ordered {
    place(ground, account, plugin, part, placing).await?;
  }

  for part in before.iter().filter(|old| !placing.parts.iter().any(|part| same(part, old))) {
    drop_item(ground, account, part).await?;
  }

  let pieces: Vec<String> = placing
    .parts
    .iter()
    .filter(|part| [PERSONA, SYSTEM_PROMPT, VOICE].contains(&part.kind.as_str()))
    .map(|part| piece_name(plugin.key, &part.kind, &part.name, &part.path))
    .collect();

  forget_pieces(ground, account, plugin.key, &pieces).await;
  Ok(())
}

// One item of a version's source put in its place for the account.
async fn place(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  part: &CataloguePart,
  placing: &Placing<'_>,
) -> Result<(), Fault> {
  if CONTENT.contains(&part.kind.as_str()) {
    return stand_content(ground, account, plugin, part, placing).await;
  }

  let files = folder_files(&part.path, placing.files);
  let hash = if part.path.is_empty() {
    placing.hash.to_owned()
  } else {
    node_link::keeping::source_hash(&files)
  };

  if part.kind == SKILL {
    let held = personal_apps::hold(account, &format!("skill:{}", part.name));
    let _held = held.lock().await;
    let of = (plugin.id, placing.version);

    crate::skills::receive(&ground.roots.data, account, &part.name, &files, &hash, of)?;
    return Ok(());
  }

  place_on_pc(ground, account, plugin, part, &files, &hash).await
}

// A content item's piece stood; a memory pack places nothing, its lessons settled from the copy.
async fn stand_content(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  part: &CataloguePart,
  placing: &Placing<'_>,
) -> Result<(), Fault> {
  let file = match part.kind.as_str() {
    PERSONA => PERSONA_FILE,
    SYSTEM_PROMPT => PROMPT_FILE,
    // The voice service is settled from the piece (「settle_voices」).
    VOICE => VOICE_FILE,
    _ => return Ok(()),
  };
  let files = folder_files(&part.path, placing.files);
  let text = files
    .get(file)
    .ok_or_else(|| AppFault::Refused(format!("the item {} carries no {file}", plugin.id)))?;
  let item = piece_name(plugin.key, &part.kind, &part.name, &part.path);

  stand_piece(ground, account, &item, &part.kind, text, placing.version).await
}

async fn place_on_pc(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  part: &CataloguePart,
  files: &BTreeMap<String, String>,
  hash: &str,
) -> Result<(), Fault> {
  let runner = personal_apps::runner(ground, account).await?;
  let held = personal_apps::hold(account, &part.name);
  let _held = held.lock().await;
  let received = personal_apps::ask(
    &runner,
    &json!({
      "owner": account,
      "receive": { "tool": part.name, "files": files, "hash": hash, "app": plugin.id },
    }),
  )
  .await?;

  personal_apps::expect(&received, "received")?;

  // An MCP server held in a folder of the bundle stands under a key of its own.
  let apart = part.kind == MCP && !part.path.is_empty();
  let key = if apart {
    crate::attachments::part_key(account, &part.name)
  } else {
    plugin.key.to_owned()
  };
  // An MCP server's place carries what its version asks for (docs/person-nodes.md, 「MCP servers」).
  let asks = &part.permissions;
  let carried = (part.kind == MCP).then_some((asks.network.as_slice(), asks.secrets.as_slice()));

  if apart {
    record_plugin(ground, account, plugin, &part.name, &key).await?;
  }

  personal_apps::put_received(ground, &runner, account, &part.name, Some(&key), carried).await?;

  // Again: a listing read between the row's writing and the put takes the row away.
  if apart {
    record_plugin(ground, account, plugin, &part.name, &key).await?;
  }

  Ok(())
}

// The plugin an MCP server's own key came in, so the plugin's switch reaches it.
async fn record_plugin(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  name: &str,
  key: &str,
) -> Result<(), Fault> {
  crate::attachments::record_part(&ground.db, account, name, key, plugin.key)
    .await
    .map_err(|why| {
      AppFault::Refused(format!("the record of the account's MCP servers was not written: {}", why.detail))
        .into()
    })
}

// One item standing for the account taken away; a content piece goes with `forget_pieces`.
async fn drop_item(ground: &Ground, account: &str, part: &CataloguePart) -> Result<(), Fault> {
  if part.kind == SKILL {
    crate::skills::drop_copy(ground, account, &part.name).await?;
  } else {
    personal_apps::remove(ground, account, &part.name).await?;
  }

  Ok(())
}

// What a first install placed before it failed, taken away; what cannot be is said, and the first failure stands.
async fn take_back(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  every: &[CataloguePart],
  before: &[CataloguePart],
) {
  let said = |fault: Fault| {
    eprintln!(
      "installed items: {account}'s install of {} was not taken back whole: {}",
      plugin.id,
      Refused::from(fault).error
    )
  };

  match standing(ground, account, plugin, every).await {
    Ok(standing) => {
      for part in standing.iter().filter(|part| !before.iter().any(|old| same(old, part))) {
        if let Err(why) = drop_item(ground, account, part).await {
          said(why);
        }
      }
    }
    Err(why) => said(why),
  }

  forget_pieces(ground, account, plugin.key, &[]).await;
}

/// The account's copy taken away whole. An item of the PC's that stands on a computer not heard is taken out at home.
pub async fn remove(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  every: &[CataloguePart],
) -> Result<(), Fault> {
  for part in standing(ground, account, plugin, every).await? {
    drop_item(ground, account, &part).await?;
  }

  forget_pieces(ground, account, plugin.key, &[]).await;
  Ok(())
}

/// Every item of the account's copy that can be taken as its own, and its content pieces let go.
pub async fn adopt(
  ground: &Ground,
  account: &str,
  plugin: Plugin<'_>,
  every: &[CataloguePart],
) -> Result<(), Fault> {
  let mut standing = standing(ground, account, plugin, every).await?;

  // The PC is asked for once and its items adopted first, so one not connected leaves every item as it was.
  standing.sort_by_key(|part| !on_pc(&part.kind));

  let runner = match standing.iter().any(|part| on_pc(&part.kind)) {
    true => Some(personal_apps::runner(ground, account).await?),
    false => None,
  };

  for part in standing {
    match &runner {
      Some(runner) if on_pc(&part.kind) => {
        let adopted =
          personal_apps::ask(runner, &json!({ "owner": account, "adopt": { "tool": part.name } })).await?;

        personal_apps::expect(&adopted, "adopted")?;
        personal_apps::put(ground, account, &part.name).await?;
      }
      _ => crate::skills::adopt(&ground.roots.data, account, &part.name)?,
    }
  }

  forget_pieces(ground, account, plugin.key, &[]).await;
  Ok(())
}
