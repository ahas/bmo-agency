//! The model registry as it stands (docs/own-llm.md, 「Registered models」): every registration with
//! its addresses, in the order the registry lists them: registrations by when they were added, then by
//! name; a registration's addresses by their place in it, then by node.

use std::collections::{BTreeMap, BTreeSet};

use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row};

use crate::number;

/// One registered model: what it is called and asked for, and where it is served.
#[derive(Clone, Debug, PartialEq)]
pub struct Registration {
  pub name: String,
  pub label: String,
  pub model: String,
  /// Its own window; none on a registration naming a card service, whose runs read the one its card opened.
  pub context_tokens: Option<i64>,
  pub answer_tokens: i64,
  pub thinking: bool,
  pub walked: bool,
  pub keeps_research: bool,
  /// The arbiter service its engine is, none where it is served at addresses of its own
  /// (docs/own-llm.md, 「An engine the card master stands」).
  pub card_service: Option<String>,
  /// Whether the card service's instances keep role files (docs/own-llm.md, 「Role files」).
  pub role_files: bool,
  /// The account it belongs to, none for the platform's (docs/own-llm.md, 「What a registration holds」).
  pub owner_account: Option<i64>,
  /// The organisation unit it is filed under instead, whose people's runs reach it on a reservation naming
  /// the unit; never both owners (docs/supply.md, 「Owned supply」).
  pub owner_unit: Option<i64>,
  /// How many requests its engine is sent at once, none for no number of its own (docs/own-llm.md, 「What a
  /// registration holds」).
  pub most_runs: Option<i64>,
  /// Whether it is a reranker, served on the gateway's rerank route (docs/own-llm.md, 「A reranker」).
  pub reranker: bool,
  /// Its own addresses; a registration naming a card service holds none, and its reader lays the
  /// instances the master reports standing here in their place.
  pub addresses: Vec<RegisteredAddress>,
}

/// One node a registration is served on.
#[derive(Clone, Debug, PartialEq)]
pub struct RegisteredAddress {
  pub node: String,
  /// The address: an OpenAI-compatible chat completions address, or an Anthropic-compatible messages address
  /// where its protocol says so.
  pub url: String,
  /// The shape it is asked in, `openai` or `anthropic` (docs/providers.md, 「The form」).
  pub protocol: String,
  /// The custom provider that laid it, none for the model's own address (docs/providers.md, 「A custom
  /// provider's addresses on its models」).
  pub provider: Option<String>,
  /// The provider's own label of the address, which its seat is counted under across every model it serves.
  pub provider_node: Option<String>,
  /// How many requests it is sent at once, none for no limit of its own (docs/providers.md, 「One model at
  /// several addresses」).
  pub most_runs: Option<i64>,
  /// The key's file under the data root's `env/`, absent where the address takes no key.
  pub key_file: Option<String>,
  /// Whether agency wrote that file.
  pub key_owned: bool,
  /// When the address was last given a new session, in seconds.
  pub placed_at: Option<i64>,
  /// Whether the instance behind it keeps role files (docs/own-llm.md, 「Role files」).
  pub role_files: bool,
  /// The port of this machine's loopback the address is asked at, its owner's PC's link carrying it there; none
  /// where it is asked as it stands (docs/own-llm.md, 「A person's local AI」).
  pub reach_port: Option<i64>,
  /// The headers every request to it carries beside its key, by name: the custom provider's that laid it, none
  /// for a model's own address (docs/providers.md, 「The form」).
  pub headers: BTreeMap<String, String>,
}

// An integer column, however the writer stored it.
fn whole(row: &AnyRow, column: &str) -> Result<Option<i64>, sqlx::Error> {
  Ok(number(row, column)?.map(|value| value as i64))
}

fn flag(row: &AnyRow, column: &str) -> Result<bool, sqlx::Error> {
  Ok(whole(row, column)? == Some(1))
}

/// Every registration with its addresses.
pub async fn registrations(store: &mut AnyConnection) -> Result<Vec<Registration>, sqlx::Error> {
  let models = sqlx::query(
    "SELECT name, label, model, context_tokens, answer_tokens, thinking, walked, keeps_research, \
     card_service, role_files, owner_account, owner_unit, most_runs FROM registered_models ORDER BY added_at, name",
  )
  .fetch_all(&mut *store)
  .await?;
  let addresses = sqlx::query(
    "SELECT registration, node, url, key_file, key_owned, placed_at, role_files, reach_port, protocol, provider, \
     most_runs FROM registered_model_addresses ORDER BY registration, position, node",
  )
  .fetch_all(&mut *store)
  .await?;
  // A store a deployment has not yet migrated to the providers' headers reads as none, so the gateway keeps serving
  // every registration across the deployment rather than nothing until the server has migrated.
  let laid_by = provider_headers(store).await.unwrap_or_else(|why| {
    eprintln!("store: the custom providers' headers could not be read, so none are carried: {why}");
    BTreeMap::new()
  });
  // Likewise a store not yet migrated to the reranker mark reads as holding no reranker.
  let rerankers = rerankers(store).await.unwrap_or_else(|why| {
    eprintln!("store: the reranker marks could not be read, so none is served as one: {why}");
    BTreeSet::new()
  });

  let mut read = Vec::with_capacity(models.len());
  for row in &models {
    let name: String = row.try_get("name")?;
    let mut served = Vec::new();
    for address in &addresses {
      if address.try_get::<String, _>("registration")? != name {
        continue;
      }
      let node: String = address.try_get("node")?;
      let provider: Option<String> = address.try_get("provider")?;
      let headers = provider
        .as_ref()
        .and_then(|provider| laid_by.get(provider))
        .cloned()
        .unwrap_or_default();
      served.push(RegisteredAddress {
        provider_node: provider
          .as_deref()
          .and_then(|provider| node.strip_prefix(&format!("{provider}-")))
          .map(str::to_owned),
        node,
        url: address.try_get("url")?,
        protocol: address.try_get("protocol")?,
        provider,
        most_runs: whole(address, "most_runs")?,
        key_file: address.try_get("key_file")?,
        key_owned: flag(address, "key_owned")?,
        placed_at: whole(address, "placed_at")?,
        role_files: flag(address, "role_files")?,
        reach_port: whole(address, "reach_port")?,
        headers,
      });
    }
    read.push(Registration {
      label: row.try_get("label")?,
      model: row.try_get("model")?,
      context_tokens: whole(row, "context_tokens")?,
      answer_tokens: whole(row, "answer_tokens")?.unwrap_or(0),
      thinking: flag(row, "thinking")?,
      walked: flag(row, "walked")?,
      keeps_research: flag(row, "keeps_research")?,
      card_service: row.try_get("card_service")?,
      role_files: flag(row, "role_files")?,
      owner_account: whole(row, "owner_account")?,
      owner_unit: whole(row, "owner_unit")?,
      most_runs: whole(row, "most_runs")?,
      reranker: rerankers.contains(&name),
      addresses: served,
      name,
    });
  }
  Ok(read)
}

/// The names of the registrations marked as rerankers.
async fn rerankers(store: &mut AnyConnection) -> Result<BTreeSet<String>, sqlx::Error> {
  let rows = sqlx::query("SELECT name FROM registered_models WHERE reranker = 1")
    .fetch_all(&mut *store)
    .await?;

  rows.iter().map(|row| row.try_get("name")).collect()
}

/// Each custom provider's headers, by its name: the JSON object its row keeps, each name with a text value; an
/// entry of any other shape is passed over, since the provider's form refuses one.
async fn provider_headers(
  store: &mut AnyConnection,
) -> Result<BTreeMap<String, BTreeMap<String, String>>, sqlx::Error> {
  let rows = sqlx::query("SELECT name, headers FROM custom_providers").fetch_all(&mut *store).await?;
  let mut read = BTreeMap::new();

  for row in &rows {
    let kept: String = row.try_get("headers")?;
    let Ok(serde_json::Value::Object(named)) = serde_json::from_str(&kept) else {
      continue;
    };
    let headers = named
      .into_iter()
      .filter_map(|(name, value)| value.as_str().map(|value| (name, value.to_owned())))
      .collect();

    read.insert(row.try_get("name")?, headers);
  }

  Ok(read)
}
