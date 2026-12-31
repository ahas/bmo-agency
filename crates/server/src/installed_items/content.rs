//! What stands of a plugin's content items for an account: the pieces agency keeps, the voices at the speech
//! service and the lessons in the brains of the account's agents (docs/person-nodes.md, 「Installed items」).

use bmo_brain_client::DeclaredMemory;
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use store::{all, run};

use super::{Fault, SYSTEM_PROMPT, VOICE};
use crate::personal_apps::{self, Fault as AppFault};
use crate::places::Ground;

// The most characters the brain takes as a situation.
const SITUATION_MOST: usize = 300;

/// A version's memory pack as the lessons a holder declares (agency's `docs/person-nodes.md`, 「Installed items」):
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
    eprintln!("installed items: the pieces of {key} for {account} were not taken away: {why}");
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
    eprintln!("installed items: the voices of {account} were not settled: {why}");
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

/// An item's memory pack stood in the brains of an account's agents, taken away where `memories` holds none. Each
/// copy's lessons stand under a holder of its own, so they are stood and taken away apart from every other
/// account's.
pub async fn settle_lessons(ground: &Ground, account: &str, app_key: &str, memories: &[Value]) {
  let holder = format!("app-{app_key}-{account}");
  let lessons = pack_lessons(app_key, &holder, memories);
  let done = if lessons.is_empty() {
    ground.peers.brain.let_go_holder(&holder).await
  } else {
    ground.peers.brain.hold(&holder, account, &lessons).await
  };

  if let Err(why) = done {
    eprintln!("installed items: the lessons of {app_key} for {account} were not settled: {why}");
  }
}
