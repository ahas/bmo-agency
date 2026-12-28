//! What an engine behind a registration says of itself (docs/harness-machine.md, 「An engine's
//! health」): asked at each of the registration's addresses, with the key its file holds where it names one,
//! the first in order that answers giving it.

use std::path::Path;
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::stream::FuturesOrdered;
use policy::registry::REGISTRY;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::keys;

// The largest integer a double holds exactly, which JavaScript calls a safe integer.
const SAFE_MOST: i64 = (1 << 53) - 1;

/// One address of a registration, as its row names it.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Address {
  pub url: String,
  pub key_file: Option<String>,
  /// The port of this machine's loopback the address is asked at through its owner's PC, none where it is asked
  /// as it stands.
  pub reach_port: Option<i64>,
}

/// Why the engine stands aside and until when, in seconds since the epoch.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Aside {
  pub reason: String,
  pub until: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineHealth {
  /// The context of the cards it holds now, or none while it holds none.
  pub context: Option<i64>,
  /// The model file it serves.
  pub model: Option<String>,
  /// The requests it has in hand, answered or waiting their turn.
  pub in_hand: Option<i64>,
  pub aside: Option<Aside>,
  /// Whether it is known only from the model list: the server lists its models and says nothing of itself.
  pub listed_only: bool,
}

fn whole(value: Option<&Value>, least: i64) -> Option<i64> {
  let number = value?.as_number()?;
  let held = number.as_i64().or_else(|| {
    number
      .as_f64()
      .filter(|float| float.fract() == 0.0 && float.abs() <= SAFE_MOST as f64)
      .map(|float| float as i64)
  })?;

  (least..=SAFE_MOST).contains(&held).then_some(held)
}

/// The health an engine's answer says: a value of the wrong shape is none.
pub fn read_health(said: &Value) -> Option<EngineHealth> {
  if !said.is_object() {
    return None;
  }

  let aside = said.get("aside").and_then(|aside| {
    Some(Aside {
      reason: aside.get("reason")?.as_str()?.to_owned(),
      until: aside.get("until").filter(|until| until.is_number())?.clone(),
    })
  });

  Some(EngineHealth {
    context: whole(said.get("context"), 1),
    model: said
      .get("model")
      .and_then(Value::as_str)
      .filter(|model| !model.is_empty())
      .map(str::to_owned),
    in_hand: whole(said.get("in_hand"), 0),
    aside,
    listed_only: false,
  })
}

/// Where an address is asked: as written, or at its port of this machine's loopback in place of its own host and
/// port where it is reached through its owner's PC, keeping its path (docs/own-llm.md, 「A person's local AI」).
pub fn reached(address: &str, reach_port: Option<i64>) -> Option<url::Url> {
  let mut parsed = url::Url::parse(address).ok()?;

  if let Some(port) = reach_port.and_then(|port| u16::try_from(port).ok()) {
    let _ = parsed.set_scheme("http");
    let _ = parsed.set_host(Some("127.0.0.1"));
    let _ = parsed.set_port(Some(port));
  }

  Some(parsed)
}

// Where an address's server lists its models: beside the path its client posts to, else under its own.
fn model_list(address: &url::Url) -> url::Url {
  let mut list = address.clone();
  let path = address.path().trim_end_matches('/');
  let base = path
    .strip_suffix("/chat/completions")
    .or_else(|| path.strip_suffix("/messages"))
    .unwrap_or(path);

  list.set_path(&format!("{base}/models"));
  list
}

// One GET under the address's key, none where no answer came within the client's time limit.
async fn get(client: &reqwest::Client, url: url::Url, key: Option<&str>) -> Option<reqwest::Response> {
  let request = client.get(url);
  let request = match key {
    Some(key) => request.bearer_auth(key),
    None => request,
  };

  request.send().await.ok()
}

// The health one address gives: what its `/health` says, or, where it serves none, that it lists its models.
async fn ask(client: &reqwest::Client, address: &url::Url, key: Option<&str>) -> Option<EngineHealth> {
  let health = address.join("/health").ok()?;
  let answer = get(client, health, key).await?;
  let status = answer.status();

  if status.is_success() {
    let body = answer.bytes().await.ok()?;

    if body.trim_ascii().is_empty() {
      return Some(EngineHealth::default());
    }

    if let Some(said) = serde_json::from_slice::<Value>(&body).ok().as_ref().and_then(read_health) {
      return Some(said);
    }
  } else if status != StatusCode::NOT_FOUND && status != StatusCode::METHOD_NOT_ALLOWED {
    return None;
  }

  let listed = get(client, model_list(address), key).await?;

  listed.status().is_success().then(|| EngineHealth {
    listed_only: true,
    ..EngineHealth::default()
  })
}

/// The health of the engine behind a registration's addresses, or none where no address answers with one — a
/// registration served by another operator's front may give none. The addresses are asked at once, so one that
/// never answers holds the caller no longer than its own time limit; an address whose key file cannot be read
/// is not asked.
pub async fn health(data_root: &Path, addresses: &[Address]) -> Option<EngineHealth> {
  health_within(data_root, addresses, Duration::from_secs(REGISTRY.health_timeout_seconds)).await
}

/// [`health`] with each request waiting `limit` at most.
pub async fn health_within(
  data_root: &Path,
  addresses: &[Address],
  limit: Duration,
) -> Option<EngineHealth> {
  let client = reqwest::Client::builder().timeout(limit).build().ok()?;
  let mut asked: FuturesOrdered<_> = addresses
    .iter()
    .filter_map(|address| {
      let key = match &address.key_file {
        Some(file) => Some(keys::read(data_root, file)?),
        None => None,
      };
      let url = reached(&address.url, address.reach_port)?;
      let client = &client;

      Some(async move { ask(client, &url, key.as_deref()).await })
    })
    .collect();

  while let Some(said) = asked.next().await {
    if said.is_some() {
      return said;
    }
  }

  None
}
