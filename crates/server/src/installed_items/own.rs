//! An item of the account's own, read where it stands as the files a share files.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{APP, Fault, MCP, SKILL, VOICE, VOICE_FILE, own_voice_name};
use crate::personal_apps::{self, Fault as AppFault};
use crate::places::Ground;

/// The files of an item of the account's own: an app or an MCP server as its PC points at it, a skill at home that is
/// no copy, or a voice the person added, under the title and description where they are named.
pub async fn own_item(
  ground: &Ground,
  account: &str,
  kind: &str,
  name: &str,
  title: Option<&str>,
  description: Option<&str>,
) -> Result<BTreeMap<String, String>, Fault> {
  let named = match kind {
    APP | MCP => personal_apps::app_name(name),
    SKILL | VOICE => crate::skills::skill_name(name),
    other => return Err(Fault::BadRequest(format!("{other} is no kind: app, skill, mcp or voice"))),
  };

  if !named {
    return Err(Fault::BadRequest(format!("{name:?} is no {kind}'s name")));
  }

  Ok(match kind {
    SKILL => crate::skills::own_source(&ground.roots.data, account, name)?.1,
    VOICE => {
      let file = voice_file(ground, account, name, title, description).await?;

      BTreeMap::from([(VOICE_FILE.to_owned(), file)])
    }
    _ => pc_source(ground, account, name).await?,
  })
}

// A voice of the person's own as the `voice.toml` its item carries: where its files stand and what they are, as the
// speech service holds them, and none of their bytes.
async fn voice_file(
  ground: &Ground,
  account: &str,
  name: &str,
  title: Option<&str>,
  description: Option<&str>,
) -> Result<String, Fault> {
  let said = |text: Option<&str>| text.map(str::trim).filter(|text| !text.is_empty()).map(Value::from);
  let held = ground
    .peers
    .voices
    .list(account)
    .await
    .map_err(|why| Fault::SpeechFailed(why.to_string()))?
    .ok_or(Fault::NoSpeech)?;
  let voice_name = own_voice_name(account, name);
  let voice = held
    .iter()
    .find(|voice| voice.name == voice_name)
    .ok_or_else(|| Fault::NotFound(format!("the account {account} has no voice {name} of its own")))?;
  let asked = match voice.kept.as_ref() {
    Some(kept) if voice.ready() => &kept.asked,
    _ => return Err(Fault::VoiceNotReady(name.to_owned())),
  };
  let title = said(title).unwrap_or_else(|| asked.title.clone());
  let description = said(description).unwrap_or_else(|| title.clone());
  let mut table = json!({
    "name": name,
    "title": title,
    "description": description,
    "speaks": asked.speaks,
    "source": asked.source,
    "license": asked.license,
  });

  if let Some(url) = &asked.license_url {
    table["license_url"] = json!(url);
  }

  // The service answers its reading in its wire's keys; a `voice.toml` writes them as TOML does.
  let reading: serde_json::Map<String, Value> = asked
    .reading
    .iter()
    .map(|(key, value)| {
      let key = match key.as_str() {
        "referenceWords" => "reference_words",
        "topP" => "top_p",
        "gainDb" => "gain_db",
        key => key,
      };

      (key.to_owned(), value.clone())
    })
    .collect();
  let file = json!({
    "voice": table,
    "reading": reading,
    "file": asked.files,
    "origin": { "repository": asked.repository, "commit": asked.commit },
  });

  toml::to_string(&file)
    .map_err(|why| Fault::BadRequest(format!("the voice {name} was not written: {why}")))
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
    .map_err(|why| AppFault::Refused(format!("the source of {name} does not read: {why}")).into())
}
