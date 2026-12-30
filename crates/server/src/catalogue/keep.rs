//! Each person's copies kept to what the chain and the catalogue say as their PC is heard.

use bmo_agency_client::CatalogueIcon;
use bmo_brain_client::DeclaredMemory;
use policy::organisation::ORGANISATION;
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use store::{all, run};

use super::{
  Asked, Fault, Kept, KeptVersion, PERSONA, Part, SYSTEM_PROMPT, VOICE, drop_copy, install_version,
  kept_picture, listed, one, place_of,
};
use crate::catalogue_pictures;
use crate::control::Refused;
use crate::personal_apps::Fault as AppFault;
use crate::places::Ground;
use crate::{chain, personal_apps};

// One keeping of an account's copies at a time: a keeping asked while one runs waits for it, then keeps again.
static KEEPING: LazyLock<std::sync::Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>> =
  LazyLock::new(Default::default);

/// The account whose copies are kept again as an agent's brain is born (docs/supervisors.md, 「Adding and removing
/// a supervisor」): its owner's, where the brain was newly made, so a memory pack no holder could stand before the
/// account owned a brain stands in it; none where the brain was kept, is not deployed or failed, or it has no owner.
pub fn kept_on_birth(birth: bmo_agency_client::BrainBirth, owner: Option<i64>) -> Option<String> {
  (birth == bmo_agency_client::BrainBirth::Made)
    .then_some(owner)
    .flatten()
    .map(|owner| owner.to_string())
}

/// The accounts' copies kept in the background, each account's keepings one at a time (「keep」); what fails is
/// logged, since nobody waits on it.
pub fn spawn_keep(ground: &Arc<Ground>, accounts: Vec<String>) {
  for account in accounts {
    let ground = ground.clone();

    tokio::spawn(async move {
      if let Err(why) = keep(&ground, &account).await {
        eprintln!("catalogue: the copies of account {account} were not kept: {why}");
      }
    });
  }
}

/// The person's copies kept to what the chain and the catalogue say (docs/person-nodes.md, 「Keeping the copies」):
/// a copy no longer offered taken away, one on an older version moved where the newest asks for nothing more, and one
/// a unit turned on for them installed where they hold none. Nothing of an app or an MCP server is done where their PC
/// has no runner; their skills stand at home and are kept whatever their PC is.
pub async fn keep(ground: &Ground, account: &str) -> Result<(), String> {
  let held = KEEPING
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .entry(account.to_owned())
    .or_default()
    .clone();
  let _held = held.lock().await;

  keep_now(ground, account).await
}

async fn keep_now(ground: &Ground, account: &str) -> Result<(), String> {
  let said = |fault: Fault| Refused::from(fault).error;
  let person: i64 = account.parse().map_err(|_| format!("{account} is no person's account"))?;
  let pc = personal_apps::runner(ground, account).await.is_ok();

  let place = place_of(ground, person).await.map_err(said)?;
  let (apps, _) = listed(ground, place.company, None).await.map_err(said)?;
  let mut asked = Asked::default();
  let may_install = asked.flag(ground, person, ORGANISATION.personal_apps.install.key.as_str(), true).await;

  for app in &apps {
    let Some(latest) = app.latest() else { continue };
    let copy = app.installs.get(account);
    let from = copy.and_then(|copy| app.version(&copy.version));
    // A copy is taken away only on the chain's word that the app is no longer offered, never on its silence.
    let Ok(offered) = asked.resolved(ground, person, &app.setting("offered")).await else {
      continue;
    };
    let offered = chain::flag(offered.as_ref(), true);
    // Nothing that stands or would stand on the PC is touched while it is not heard.
    let on_pc = |version: &KeptVersion| app.parts(version).iter().any(Part::on_pc);
    let needs_pc = match copy {
      // A recall waits for the PC only where all the copy holds is there: a skill or a prompt goes whatever it is.
      Some(_) if !offered => from.is_some_and(|from| app.parts(from).iter().all(Part::on_pc)),
      Some(_) => from.is_some_and(on_pc) || on_pc(latest),
      None => on_pc(latest),
    };

    if needs_pc && !pc {
      continue;
    }

    let done = match copy {
      Some(_) if !offered => drop_copy(ground, account, app, place.company).await,
      Some(copy) if copy.version != latest.version && latest.approved() => {
        if from.is_none_or(|from| app.grows(from, latest)) {
          Ok(())
        } else {
          install_version(
            ground,
            account,
            app,
            &latest.version,
            &copy.how,
            place.company,
            Some(&copy.version),
          )
          .await
        }
      }
      Some(_) => Ok(()),
      None => {
        let on = asked.resolved(ground, person, &app.setting("on")).await.ok().flatten();
        let by_unit = on.as_ref().is_some_and(|on| {
          on["value"] == true && on["from"].as_str().is_some_and(|from| from.starts_with("unit:"))
        });

        if by_unit && offered && may_install && app.withdrawn.is_none() && latest.approved() {
          install_version(ground, account, app, &latest.version, "unit", place.company, None).await
        } else {
          Ok(())
        }
      }
    };

    if let Err(fault) = done {
      eprintln!("catalogue: {account}'s copy of {} was not kept: {}", app.id, said(fault));
    }
  }

  // The copies as they now stand decide whose brains hold each item's memory pack.
  let (apps, _) = listed(ground, place.company, None).await.map_err(said)?;
  settle_lessons(ground, account, &apps).await;
  settle_voices(ground, account).await;

  Ok(())
}

// The most characters the brain takes as a situation.
const SITUATION_MOST: usize = 300;

/// A version's memory pack as the lessons a holder declares (agency's `docs/person-nodes.md`, 「Shared apps」):
/// each keyed under the item's key, written by the holder, and only a tip or a check that reads whole.
pub fn pack_lessons(app_key: &str, holder: &str, memories: &[Value]) -> Vec<DeclaredMemory> {
  memories
    .iter()
    .filter_map(|lesson| {
      let text =
        |field: &str| lesson.get(field).and_then(Value::as_str).filter(|text| !text.trim().is_empty());
      let kind = text("type").filter(|kind| *kind == "tip" || *kind == "check")?;
      let words = |field: &str| {
        let said: Vec<String> = lesson
          .get(field)?
          .as_array()?
          .iter()
          .filter_map(Value::as_str)
          .map(str::to_owned)
          .collect();
        (!said.is_empty()).then_some(said)
      };
      let (mut situations, matters) = (words("situations"), words("matters"));
      let mut always = lesson.get("always").and_then(Value::as_bool).filter(|always| *always);
      // A kept version may say when by a recall condition alone: that text is its situation, where the brain
      // takes so many characters, and it stands before every turn.
      if situations.is_none() && matters.is_none() && always.is_none() {
        let condition = text("recallCondition")?;
        situations = (condition.chars().count() <= SITUATION_MOST).then(|| vec![condition.to_owned()]);
        always = Some(true);
      }

      Some(DeclaredMemory {
        key: format!("{app_key}.{}", text("key")?),
        kind: kind.to_owned(),
        text: text("text")?.to_owned(),
        actor_name: Some(holder.to_owned()),
        importance: lesson.get("importance").and_then(Value::as_i64),
        situations,
        matters,
        always,
        ..Default::default()
      })
    })
    .collect()
}

// A content item's text, without the front matter its kind file opens on: the piece an agent is given.
fn piece_body(text: &str) -> &str {
  let Some(after) = text.strip_prefix("---") else {
    return text.trim();
  };

  // Front matter closes on a line of its own; a body merely opening on three dashes is no marked-up piece, and
  // a piece read whole is better than a body cut at whatever the text happens to quote.
  match after.split_once("\n---") {
    Some((_, body)) if body.starts_with(['\n', '\r', ' ']) => {
      body.trim_start_matches(['\n', '\r', ' ']).trim()
    }
    _ => text.trim(),
  }
}

// The piece an installed content item left stood for the account, over any piece of the same item that stood.
pub(super) async fn stand_piece(
  ground: &Ground,
  account: &str,
  item: &str,
  kind: &str,
  text: &str,
  version: &str,
) -> Result<(), Fault> {
  run(
    &ground.db,
    r#"INSERT INTO "catalogue_pieces" ("account", "item", "kind", "text", "version", "at")
       VALUES ($1, $2, $3, $4, $5, $6)
       ON CONFLICT ("account", "item")
       DO UPDATE SET "kind" = EXCLUDED."kind", "text" = EXCLUDED."text",
                     "version" = EXCLUDED."version", "at" = EXCLUDED."at" "#,
    vec![
      account.into(),
      item.into(),
      kind.into(),
      piece_body(text).into(),
      version.into(),
      crate::now_ms().into(),
    ],
  )
  .await
  .map_err(|why| Fault::App(AppFault::Refused(format!("the piece could not be stood: {why}"))))?;

  Ok(())
}

// The pieces of a plugin taken away for the account, those named `kept` aside, and what was chosen of them: its
// one piece stands under the app's key, and each of several under a path below it.
pub(super) async fn forget_pieces(ground: &Ground, account: &str, key: &str, kept: &[String]) {
  let under = format!("{key}/");
  let mut gone = r#""account" = $1 AND ("item" = $2 OR starts_with("item", $3))"#.to_owned();
  let mut values: Vec<sea_orm::Value> = vec![account.into(), key.into(), under.into()];

  for item in kept {
    values.push(item.as_str().into());
    gone.push_str(&format!(r#" AND "item" <> ${}"#, values.len()));
  }

  let forgotten = async {
    let written = ground.db.begin().await?;

    // Pieces first: a choice being written holds its piece's row, so it is either refused or taken away here.
    for table in ["catalogue_pieces", "supervisor_choices"] {
      run(&written, &format!(r#"DELETE FROM "{table}" WHERE {gone}"#), values.clone()).await?;
    }

    Ok::<_, store::Fault>(written.commit().await?)
  };

  if let Err(why) = forgotten.await {
    eprintln!("catalogue: the pieces of {key} for {account} were not taken away: {why}");
  }
}

/// The system-prompt pieces an account holds, each item's on its own, in the order of the items' keys: composed
/// into the person's instruction layer while the copies stand (`docs/prompt-layers.md`, 「The installed pieces」).
pub async fn prompt_pieces<C: ConnectionTrait>(db: &C, account: &str) -> Vec<String> {
  all(
    db,
    r#"SELECT "text" FROM "catalogue_pieces" WHERE "account" = $1 AND "kind" = $2 ORDER BY "item""#,
    vec![account.into(), SYSTEM_PROMPT.into()],
  )
  .await
  .unwrap_or_default()
  .iter()
  .filter_map(|row| row.try_get::<String>("", "text").ok())
  .filter(|text| !text.trim().is_empty())
  .collect()
}

// One item's memory pack and the account's installed voices settled as its copy now stands, after a change the
// person asked for.
pub(super) async fn settle_one(ground: &Ground, account: &str, company: i64, id: &str) {
  if let Ok(app) = one(ground, company, id).await {
    settle_lessons(ground, account, std::slice::from_ref(&app)).await;
  }

  settle_voices(ground, account).await;
}

// What an installed voice's name at the speech service opens with.
const INSTALLED_VOICE: &str = "i-";

/// The name an installed voice goes by at the speech service: `i-` and 16 hex digits of the account and the item.
pub fn installed_voice_name(account: &str, item: &str) -> String {
  voice_name(INSTALLED_VOICE, account, item)
}

/// The name a voice a person added goes by there: `o-` and 16 hex digits of the account and its name.
pub fn own_voice_name(account: &str, name: &str) -> String {
  voice_name(crate::supervisor_choices::OWN_VOICE, account, name)
}

fn voice_name(prefix: &str, account: &str, held: &str) -> String {
  let digest = Sha256::digest(format!("{account}/{held}"));

  format!("{prefix}{}", hex::encode(&digest[..8]))
}

// A voice piece, the `voice.toml` its item carries, which the tool host has held to its rules.
#[derive(Deserialize)]
struct VoicePiece {
  voice: VoiceTable,
  reading: Reading,
  file: Vec<VoiceFile>,
  origin: Origin,
}

#[derive(Deserialize)]
struct VoiceTable {
  title: Value,
  speaks: String,
  source: String,
  license: String,
  license_url: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct Reading {
  reference_words: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  temperature: Option<f64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  top_p: Option<f64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  breaths: Option<bool>,
  #[serde(skip_serializing_if = "Option::is_none")]
  gain_db: Option<f64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  speed: Option<f64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pauses: Option<f64>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  names: Vec<ReadingName>,
}

#[derive(Deserialize, Serialize)]
struct ReadingName {
  written: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  latin: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  other: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  address: Option<bool>,
}

#[derive(Deserialize, Serialize)]
struct VoiceFile {
  name: String,
  path: String,
  sha256: String,
  bytes: u64,
}

#[derive(Deserialize)]
struct Origin {
  repository: String,
  commit: String,
}

/// What the speech service is asked of a voice piece: its `PUT /voices/{voiceName}` body.
fn asked_voice(item: &str, piece: &str) -> Result<Value, toml::de::Error> {
  let VoicePiece {
    voice,
    reading,
    file,
    origin,
  } = toml::from_str(piece)?;
  let mut asked = json!({
    "item": item,
    "title": voice.title,
    "speaks": voice.speaks,
    "source": voice.source,
    "license": voice.license,
    "repository": origin.repository,
    "commit": origin.commit,
    "reading": reading,
    "files": file,
  });

  if let Some(url) = voice.license_url {
    asked["licenseUrl"] = url.into();
  }

  Ok(asked)
}

/// The account's installed voices at the speech service held to the voice pieces that stand for it: each piece
/// written, and every installed voice no piece stands for removed. A service that does not answer is logged and
/// asked again at the next settling.
pub async fn settle_voices(ground: &Ground, account: &str) {
  // One settling of an account at a time, so none writes a voice from pieces another has seen taken away. No
  // tool's name holds a colon, so this hold is no tool's.
  let held = personal_apps::hold(account, "settle:voices");
  let _held = held.lock().await;
  let said = |why: &dyn std::fmt::Display| {
    eprintln!("catalogue: the voices of {account} were not settled: {why}");
  };
  // A read that fails ends here: taken for no pieces, it would remove every installed voice.
  let rows = match all(
    &ground.db,
    r#"SELECT "item", "text" FROM "catalogue_pieces" WHERE "account" = $1 AND "kind" = $2 ORDER BY "item""#,
    vec![account.into(), VOICE.into()],
  )
  .await
  {
    Ok(rows) => rows,
    Err(why) => return said(&why),
  };
  let mut wanted = BTreeMap::new();

  for row in rows {
    match (row.try_get::<String>("", "item"), row.try_get::<String>("", "text")) {
      (Ok(item), Ok(piece)) => wanted.insert(installed_voice_name(account, &item), (item, piece)),
      (Err(why), _) | (_, Err(why)) => return said(&why),
    };
  }

  let standing = match ground.peers.voices.list(account).await {
    Ok(Some(standing)) => standing,
    Ok(None) => return,
    Err(why) => return said(&why),
  };

  for (name, (item, piece)) in &wanted {
    match asked_voice(item, piece) {
      Ok(asked) => {
        if let Err(why) = ground.peers.voices.put(account, name, &asked).await {
          said(&why);
        }
      }
      Err(why) => said(&format_args!("the voice.toml of {item} does not read: {why}")),
    }
  }

  let gone = |name: &&str| name.starts_with(INSTALLED_VOICE) && !wanted.contains_key(*name);

  for name in standing.iter().map(|voice| voice.name.as_str()).filter(gone) {
    if let Err(why) = ground.peers.voices.delete(account, name).await {
      said(&why);
    }
  }
}

// The holder an item's memory pack stands under for one account: one key per copy, so a copy's lessons are
// stood and taken away apart from every other account's.
fn lessons_holder(app: &Kept, account: &str) -> String {
  format!("app-{}-{account}", app.key)
}

/// Each item's memory pack stood in the brains of an account's agents while the account holds a copy, the
/// lessons of the copy's version, and taken away where it holds none or the version carries none (agency's
/// `docs/person-nodes.md`, 「Shared apps」). Each lesson is keyed under its item, so no maker's key stands over
/// another holder's, and only tips and checks stand, as the catalogue checked them.
async fn settle_lessons(ground: &Ground, account: &str, apps: &[Kept]) {
  for app in apps {
    // A persona once stood in the brain, so a plugin carrying one has its holder settled still.
    let content = app
      .versions
      .iter()
      .any(|version| app.parts(version).iter().any(|part| part.kind == PERSONA));

    if !content && !app.versions.iter().any(|version| !version.memories.is_empty()) {
      continue;
    }

    let holder = lessons_holder(app, account);
    let lessons = app
      .installs
      .get(account)
      .and_then(|copy| app.version(&copy.version))
      .map(|version| pack_lessons(&app.key, &holder, &version.memories))
      .unwrap_or_default();

    let done = if lessons.is_empty() {
      ground.peers.brain.let_go_holder(&holder).await
    } else {
      ground.peers.brain.hold(&holder, account, &lessons).await
    };

    if let Err(why) = done {
      eprintln!("catalogue: the lessons of {} for {account} were not settled: {why}", app.id);
    }
  }
}

// Which nodes' links were heard at the last pass, so a node heard again is kept once.
static HEARD: LazyLock<std::sync::Mutex<BTreeSet<String>>> = LazyLock::new(Default::default);
static PERSONAS_KEPT: AtomicBool = AtomicBool::new(false);

/// One pass of the copies' keeping: each account whose PC's link is heard now and was not at the last pass has its
/// copies kept, in the background.
pub async fn pass(ground: &Arc<Ground>) -> Result<(), String> {
  let nodes = crate::person_nodes::every(&ground.db).await.map_err(|why| why.detail)?;
  let mut heard_now = BTreeSet::new();
  let mut fresh = Vec::new();

  for node in nodes {
    if crate::watches::links::link_heard(&ground.roots.data, &node.node) {
      heard_now.insert(node.node.clone());

      if !HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&node.node) {
        fresh.push(node.owner_account.clone());
      }
    }
  }

  *HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = heard_now;

  // A persona stood in a brain by an earlier release goes at that account's next keeping, which an account with no
  // PC has none of unasked, so each start keeps every persona's holder once.
  if !PERSONAS_KEPT.load(Ordering::Relaxed) {
    let holders = all(
      &ground.db,
      r#"SELECT DISTINCT "account" FROM "catalogue_pieces" WHERE "kind" = $1"#,
      vec![PERSONA.into()],
    )
    .await
    .map_err(|why| why.to_string())?;

    for row in holders {
      let account: String = row.try_get("", "account").map_err(|why| why.to_string())?;

      if !fresh.contains(&account) {
        fresh.push(account);
      }
    }

    PERSONAS_KEPT.store(true, Ordering::Relaxed);
  }
  spawn_keep(ground, fresh);
  Ok(())
}

/// One persona or voice installed for an account.
pub(crate) struct Installed {
  pub kind: String,
  pub item: String,
  /// Its titles by locale, as the catalogue records them.
  pub titles: BTreeMap<String, String>,
  /// The id of the plugin holding it.
  pub app: String,
  pub icon: Option<CatalogueIcon>,
}

/// The personas and voices standing for the account, each with the titles the catalogue gives it.
pub(crate) async fn installed_choices(ground: &Ground, account: &str) -> Result<Vec<Installed>, Fault> {
  let person: i64 = account
    .parse()
    .map_err(|_| Fault::BadRequest(format!("{account} is no person's account")))?;
  let standing: BTreeSet<String> = all(
    &ground.db,
    r#"SELECT "item" FROM "catalogue_pieces" WHERE "account" = $1 AND "kind" IN ($2, $3)"#,
    vec![account.into(), PERSONA.into(), VOICE.into()],
  )
  .await
  .and_then(|rows| rows.iter().map(|row| Ok(row.try_get::<String>("", "item")?)).collect())
  .map_err(|why| Fault::App(AppFault::Refused(format!("the pieces were not read: {why}"))))?;

  if standing.is_empty() {
    return Ok(Vec::new());
  }

  let (apps, _) = listed(ground, place_of(ground, person).await?.company, None).await?;
  let mut installed = Vec::new();

  for app in &apps {
    let Some(version) = app.installs.get(account).and_then(|copy| app.version(&copy.version)) else {
      continue;
    };

    for part in app.parts(version) {
      let item = part.piece(&app.key);

      if standing.contains(&item) {
        installed.push(Installed {
          kind: part.kind,
          item,
          titles: part.titles,
          app: app.id.clone(),
          icon: app.listing.icon.clone(),
        });
      }
    }
  }

  Ok(installed)
}

/// The picture of a persona standing for the account, its plugin's icon: none where the account holds no such
/// persona or its plugin's icon is no file.
pub(crate) async fn persona_picture(
  ground: &Ground,
  account: &str,
  item: &str,
) -> Result<Option<(String, Vec<u8>)>, Fault> {
  let held = installed_choices(ground, account).await?;
  let Some(persona) = held.into_iter().find(|one| one.kind == PERSONA && one.item == item) else {
    return Ok(None);
  };
  let Some(icon) = persona.icon else {
    return Ok(None);
  };

  if let Some(svg) = icon.svg {
    return Ok(Some((catalogue_pictures::SVG.to_owned(), svg.into_bytes())));
  }

  let Some(picture) = icon.picture else {
    return Ok(None);
  };
  let person = account
    .parse()
    .map_err(|_| Fault::BadRequest(format!("{account} is no person's account")))?;
  let company = place_of(ground, person).await?.company;

  kept_picture(ground, company, &persona.app, &picture.sha256).await.map(Some)
}
