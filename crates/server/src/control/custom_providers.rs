//! The custom providers (docs/providers.md): a provider the owner adds, in the form every provider but Codex
//! answers — its label, protocol, key, addresses with their most requests at once, and the models it lists —
//! added, changed and removed. Its addresses are laid on every model it lists as addresses of that model the
//! provider owns, so the gateway, the placement of a session and the count of a model's runs read them as any
//! other address; the model's settings stay on the model.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use axum::http::StatusCode;
use harness_machine::keys;
use harness_providers::ARCHIVE_PROVIDERS;
use policy::control_words::CONTROL_WORDS;
use policy::fill_marks;
use policy::registry::REGISTRY;
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};
use serde_json::{Map, Value, json};

use super::Refused;
use super::fault::{Fault, refused};
use super::registry::{self, ANTHROPIC, Address, OPENAI};
use crate::now_ms;
use crate::text::length;
use store::{all, one, run};

/// A model list as a change names it: each model's key, with the settings saved on it beside.
type Listed = Vec<(String, Map<String, Value>)>;

/// One address of a custom provider.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomAddress {
  pub node: String,
  pub url: String,
  pub most_runs: Option<i64>,
}

/// One custom provider as its rows keep it.
#[derive(Clone, Debug, PartialEq)]
pub struct Custom {
  pub name: String,
  pub label: String,
  pub protocol: String,
  pub key_file: Option<String>,
  pub enabled: bool,
  pub addresses: Vec<CustomAddress>,
  /// The registry's models it lists, by their keys, in its order.
  pub models: Vec<String>,
  /// Its owner: a person's account, or an organisation unit, never both (docs/providers.md, 「Who owns a custom
  /// provider」).
  pub owner_account: Option<i64>,
  pub owner_unit: Option<i64>,
  /// The headers every request to its addresses carries beside its key, by name (docs/providers.md, 「The form」).
  pub headers: BTreeMap<String, String>,
}

impl Custom {
  /// The node label its address `node` is laid on a model under: the provider's name and the address's own label
  /// joined (docs/providers.md, 「A custom provider's addresses on its models」).
  pub fn laid_node(&self, node: &str) -> String {
    format!("{}-{node}", self.name)
  }
}

/// Every custom provider, in the order they were added.
pub async fn every<C: ConnectionTrait>(db: &C) -> Result<Vec<Custom>, Refused> {
  let rows = all(db, "SELECT * FROM custom_providers ORDER BY added_at, name", vec![]).await?;
  let addresses =
    all(db, "SELECT * FROM custom_provider_addresses ORDER BY provider, position, node", vec![]).await?;
  let models = all(db, "SELECT * FROM custom_provider_models ORDER BY provider, position", vec![]).await?;
  let mut read = vec![];

  for row in rows {
    let name: String = row.try_get("", "name")?;
    let mut held = vec![];
    let mut listed = vec![];

    for address in &addresses {
      if address.try_get::<String>("", "provider")? == name {
        held.push(CustomAddress {
          node: address.try_get("", "node")?,
          url: address.try_get("", "url")?,
          most_runs: address.try_get("", "most_runs")?,
        });
      }
    }

    for model in &models {
      if model.try_get::<String>("", "provider")? == name {
        listed.push(model.try_get("", "registration")?);
      }
    }

    read.push(Custom {
      label: row.try_get("", "label")?,
      protocol: row.try_get("", "protocol")?,
      key_file: row.try_get("", "key_file")?,
      enabled: row.try_get::<i64>("", "enabled")? == 1,
      addresses: held,
      models: listed,
      owner_account: row.try_get("", "owner_account")?,
      owner_unit: row.try_get("", "owner_unit")?,
      headers: kept_headers(&row.try_get::<String>("", "headers")?),
      name,
    });
  }

  Ok(read)
}

/// One custom provider, or none.
pub async fn named<C: ConnectionTrait>(db: &C, name: &str) -> Result<Option<Custom>, Refused> {
  Ok(every(db).await?.into_iter().find(|one| one.name == name))
}

/// What a custom provider answers of the form: its own fields, and each model it lists with the model's own
/// settings (docs/providers.md, 「The form」).
pub async fn form<C: ConnectionTrait>(db: &C, custom: &Custom) -> Result<Map<String, Value>, Refused> {
  let mut models = vec![];

  for key in &custom.models {
    let Some(held) = registry::registration(db, key).await? else {
      continue;
    };

    models.push(json!({
      "key": held.name,
      "label": held.label,
      "model": held.model,
      "contextTokens": held.context_tokens,
      "answerTokens": held.answer_tokens,
      "thinking": held.thinking,
    }));
  }

  let addresses: Vec<Value> = custom
    .addresses
    .iter()
    .map(|address| json!({ "node": address.node, "url": address.url, "mostRuns": address.most_runs }))
    .collect();
  let mut shown = Map::new();

  shown.insert("name".into(), json!(custom.name));
  shown.insert("code".into(), json!(custom.name));
  shown.insert("label".into(), json!(custom.label));
  shown.insert("enabled".into(), json!(custom.enabled));
  shown.insert("builtIn".into(), json!(false));
  shown.insert("road".into(), json!(registry::PROVIDER));
  shown.insert("protocol".into(), json!(custom.protocol));
  shown.insert("keyFile".into(), json!(custom.key_file));
  shown.insert("addresses".into(), json!(addresses));
  shown.insert("models".into(), json!(models));
  shown.insert("account".into(), json!(custom.owner_account));
  shown.insert("unit".into(), json!(custom.owner_unit));
  shown.insert("headers".into(), json!(custom.headers));

  Ok(shown)
}

// The headers a provider's row keeps: its JSON object, each name with a text value.
fn kept_headers(kept: &str) -> BTreeMap<String, String> {
  match serde_json::from_str(kept) {
    Ok(Value::Object(named)) => named
      .into_iter()
      .filter_map(|(name, value)| value.as_str().map(|value| (name, value.to_owned())))
      .collect(),
    _ => BTreeMap::new(),
  }
}

// A label no other provider is shown by, case aside: a built-in one by its declaration's label, a custom one by its
// own.
async fn label_free<C: ConnectionTrait>(db: &C, label: &str, name: &str) -> Result<(), Fault> {
  let folded = label.to_lowercase();
  let mut others: Vec<(String, String)> = ARCHIVE_PROVIDERS
    .iter()
    .filter_map(|one| Some(((*one).to_owned(), harness_providers::provider(one)?.declared().label.clone())))
    .collect();

  others.extend(every(db).await?.into_iter().map(|one| (one.name, one.label)));

  match others
    .into_iter()
    .find(|(other, shown)| other != name && shown.to_lowercase() == folded)
  {
    Some((other, _)) => refused(
      "label",
      fill_marks(&CONTROL_WORDS.providers.label_taken, &[("label", label), ("other", &other)]),
    ),
    None => Ok(()),
  }
}

fn checked_label(named: &Value) -> Result<String, Fault> {
  match named.as_str().map(str::trim) {
    Some(label) if !label.is_empty() && length(label) <= REGISTRY.label_most => Ok(label.to_owned()),
    _ => refused(
      "label",
      fill_marks(&CONTROL_WORDS.providers.label, &[("most", &REGISTRY.label_most.to_string())]),
    ),
  }
}

fn checked_protocol(named: &Value) -> Result<String, Fault> {
  match named.as_str() {
    Some(protocol @ (OPENAI | ANTHROPIC)) => Ok(protocol.to_owned()),
    _ => refused("protocol", CONTROL_WORDS.providers.protocol.as_str()),
  }
}

// The key's file under the data root's `env/`: a secret the console saved there, or a key file a model's own address
// held, which an address the provider takes in keeps naming (docs/providers.md, 「The form」).
fn checked_key(named: &Value) -> Result<Option<String>, Fault> {
  match named {
    Value::Null => Ok(None),
    Value::String(file)
      if registry::checked_key_file(Some(file.trim())).is_ok() && !file.trim().is_empty() =>
    {
      Ok(Some(file.trim().to_owned()))
    }
    _ => refused("keyFile", CONTROL_WORDS.registry.key_file_name.as_str()),
  }
}

// The addresses a change names, each checked against the provider's protocol and the joined node label its models
// hold it under.
fn checked_addresses(named: &Value, name: &str, protocol: &str) -> Result<Vec<CustomAddress>, Fault> {
  let Some(listed) = named.as_array().filter(|listed| !listed.is_empty()) else {
    return refused("addresses", CONTROL_WORDS.providers.addresses.as_str());
  };
  let mut seen = BTreeSet::new();
  let mut read = vec![];

  for one in listed {
    let (Some(node), Some(url)) = (
      one.get("node").and_then(Value::as_str).map(str::trim),
      one.get("url").and_then(Value::as_str).map(str::trim),
    ) else {
      return refused("addresses", CONTROL_WORDS.providers.addresses.as_str());
    };

    registry::checked_node(node)?;

    let joined = format!("{name}-{node}");

    if registry::checked_node(&joined).is_err() {
      return refused(
        "addresses",
        fill_marks(
          &CONTROL_WORDS.providers.node_long,
          &[("node", node), ("provider", name), ("joined", &joined)],
        ),
      );
    }

    if !seen.insert(node.to_owned()) {
      return refused("addresses", fill_marks(&CONTROL_WORDS.providers.node_twice, &[("node", node)]));
    }

    let most_runs = match one.get("mostRuns") {
      None | Some(Value::Null) => None,
      Some(most) => Some(registry::address_most(most)?),
    };

    read.push(CustomAddress {
      node: node.to_owned(),
      url: registry::checked_address(url, protocol)?,
      most_runs,
    });
  }

  Ok(read)
}

// The headers a change names: an object of header names, each letters, digits and hyphens, with a text value on one
// line; null or an empty object for none. A value is no secret, since the key stands in its file alone
// (docs/providers.md, 「The form」).
fn checked_headers(named: &Value) -> Result<BTreeMap<String, String>, Fault> {
  let refusal = || refused("headers", CONTROL_WORDS.providers.headers.as_str());
  let listed = match named {
    Value::Null => return Ok(BTreeMap::new()),
    Value::Object(listed) => listed,
    _ => return refusal(),
  };
  let mut read = BTreeMap::new();

  for (name, value) in listed {
    let Some(value) = value.as_str() else {
      return refusal();
    };

    if name.is_empty()
      || !name.chars().all(|one| one.is_ascii_alphanumeric() || one == '-')
      || value.contains(['\r', '\n'])
    {
      return refusal();
    }

    read.insert(name.clone(), value.to_owned());
  }

  Ok(read)
}

// The models a change names, each a key with the settings it names beside it, which are saved on the model.
// A provider's owner: a person's account and an organisation unit, one of them at most.
type Owner = (Option<i64>, Option<i64>);

// The owner a body names, where it names one: `account`, a person's id, or `unit`, never both; null for either takes
// that axis away. None where the body names neither.
fn checked_owner(body: &Value) -> Result<Option<Owner>, Fault> {
  match (body.get("account"), body.get("unit")) {
    (None, None) => Ok(None),
    (Some(account), None) => Ok(Some((registry::checked_account(account)?, None))),
    (None, Some(unit)) => Ok(Some((None, registry::checked_unit(unit)?))),
    (Some(_), Some(_)) => refused("account", CONTROL_WORDS.providers.one_owner.as_str()),
  }
}

fn checked_models(named: &Value) -> Result<Listed, Fault> {
  let Some(listed) = named.as_array() else {
    return refused("models", CONTROL_WORDS.providers.models.as_str());
  };
  let mut seen = BTreeSet::new();
  let mut read = vec![];

  for one in listed {
    let (key, settings) = match one {
      Value::String(key) => (key.trim().to_owned(), Map::new()),
      Value::Object(entry) => {
        let Some(key) = entry.get("key").and_then(Value::as_str).map(str::trim) else {
          return refused("models", CONTROL_WORDS.providers.models.as_str());
        };
        let settings = entry
          .iter()
          .filter(|(field, _)| {
            matches!(field.as_str(), "model" | "contextTokens" | "answerTokens" | "thinking")
          })
          .map(|(field, value)| (field.clone(), value.clone()))
          .collect();

        (key.to_owned(), settings)
      }
      _ => return refused("models", CONTROL_WORDS.providers.models.as_str()),
    };

    if !seen.insert(key.clone()) {
      return refused("models", fill_marks(&CONTROL_WORDS.providers.model_twice, &[("model", &key)]));
    }

    read.push((key, settings));
  }

  Ok(read)
}

/// A provider's change in one transaction, with the key files it leaves nobody naming taken away once it commits.
struct Change<'a, C> {
  db: &'a C,
  data_root: &'a Path,
  gone: Vec<Address>,
}

impl<C: ConnectionTrait> Change<'_, C> {
  // Every model the list names saved where the entry names settings, or made where the registry holds none of the
  // key, and held to what a custom provider's model may be.
  async fn models(&mut self, models: &[(String, Map<String, Value>)]) -> Result<(), Fault> {
    for (key, settings) in models {
      let held = registry::registration(self.db, key).await?;

      if held.is_none() && settings.is_empty() {
        return refused("models", fill_marks(&CONTROL_WORDS.providers.not_registered, &[("model", key)]));
      }

      if !settings.is_empty() {
        let gone =
          registry::saved_on(self.db, self.data_root, key, &Value::Object(settings.clone())).await?;

        self.gone.extend(gone);
      }

      if registry::registration(self.db, key)
        .await?
        .is_some_and(|held| held.card_service.is_some())
      {
        return refused("models", fill_marks(&CONTROL_WORDS.providers.card_model, &[("model", key)]));
      }
    }

    Ok(())
  }

  async fn write(&self, custom: &Custom, made: bool) -> Result<(), Fault> {
    match made {
      true => {
        run(
          self.db,
          "INSERT INTO custom_providers (name, label, protocol, key_file, enabled, added_at, owner_account, owner_unit,
             headers)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
          vec![
            custom.name.as_str().into(),
            custom.label.as_str().into(),
            custom.protocol.as_str().into(),
            custom.key_file.clone().into(),
            i64::from(custom.enabled).into(),
            (now_ms() / 1000).into(),
            custom.owner_account.into(),
            custom.owner_unit.into(),
            json!(custom.headers).to_string().into(),
          ],
        )
        .await?;
      }
      false => {
        run(
          self.db,
          "UPDATE custom_providers SET label = $1, protocol = $2, key_file = $3, enabled = $4, owner_account = $5,
             owner_unit = $6, headers = $7 WHERE name = $8",
          vec![
            custom.label.as_str().into(),
            custom.protocol.as_str().into(),
            custom.key_file.clone().into(),
            i64::from(custom.enabled).into(),
            custom.owner_account.into(),
            custom.owner_unit.into(),
            json!(custom.headers).to_string().into(),
            custom.name.as_str().into(),
          ],
        )
        .await?;
      }
    }

    run(
      self.db,
      "DELETE FROM custom_provider_addresses WHERE provider = $1",
      vec![custom.name.as_str().into()],
    )
    .await?;
    run(
      self.db,
      "DELETE FROM custom_provider_models WHERE provider = $1",
      vec![custom.name.as_str().into()],
    )
    .await?;

    for (position, address) in custom.addresses.iter().enumerate() {
      run(
        self.db,
        "INSERT INTO custom_provider_addresses (provider, node, position, url, most_runs) VALUES ($1, $2, $3, $4, $5)",
        vec![
          custom.name.as_str().into(),
          address.node.as_str().into(),
          (position as i64).into(),
          address.url.as_str().into(),
          address.most_runs.into(),
        ],
      )
      .await?;
    }

    for (position, model) in custom.models.iter().enumerate() {
      run(
        self.db,
        "INSERT INTO custom_provider_models (provider, registration, position) VALUES ($1, $2, $3)",
        vec![custom.name.as_str().into(), model.as_str().into(), (position as i64).into()],
      )
      .await?;
    }

    Ok(())
  }

  // The provider's addresses taken off every model, then, where it is on, laid on each model it lists. A model's own
  // address at the same address as one of the provider's is taken in by it, so one engine is never two addresses
  // of one model; a model's own address under the joined label is refused.
  async fn lay(&mut self, custom: &Custom) -> Result<(), Fault> {
    // Where sessions were placed on the addresses laid before, so laying them again moves no session's send.
    let placed: Vec<(String, String, Option<i64>, i64)> = all(
      self.db,
      "SELECT registration, node, placed_at, placed_weight FROM registered_model_addresses WHERE provider = $1",
      vec![custom.name.as_str().into()],
    )
    .await?
    .iter()
    .map(|row| {
      Ok((
        row.try_get::<String>("", "registration")?,
        row.try_get::<String>("", "node")?,
        row.try_get::<Option<i64>>("", "placed_at")?,
        row.try_get::<i64>("", "placed_weight")?,
      ))
    })
    .collect::<Result<_, sea_orm::DbErr>>()?;

    run(
      self.db,
      "DELETE FROM registered_model_addresses WHERE provider = $1",
      vec![custom.name.as_str().into()],
    )
    .await?;

    if !custom.enabled {
      return Ok(());
    }

    for model in &custom.models {
      let Some(held) = registry::registration(self.db, model).await? else {
        return refused("models", fill_marks(&CONTROL_WORDS.providers.not_registered, &[("model", model)]));
      };

      for address in &custom.addresses {
        let node = custom.laid_node(&address.node);

        if held.addresses.iter().any(|other| other.node == node) {
          return refused(
            "addresses",
            fill_marks(&CONTROL_WORDS.providers.node_taken, &[("model", model), ("node", &node)]),
          );
        }

        // Its key file stays where it stands: the provider may name it, and a key is never lost to a change.
        for own in held
          .addresses
          .iter()
          .filter(|own| own.provider.is_none() && own.reach_port.is_none() && own.url == address.url)
        {
          run(
            self.db,
            "DELETE FROM registered_model_addresses WHERE registration = $1 AND node = $2",
            vec![model.as_str().into(), own.node.as_str().into()],
          )
          .await?;
        }

        let last = one(
          self.db,
          "SELECT MAX(position) AS position FROM registered_model_addresses WHERE registration = $1",
          vec![model.as_str().into()],
        )
        .await?
        .map(|row| row.try_get::<Option<i64>>("", "position"))
        .transpose()?
        .flatten();

        let (placed_at, placed_weight) = placed
          .iter()
          .find(|(registration, was, _, _)| registration == model && *was == node)
          .map_or((None, 0), |(_, _, at, weight)| (*at, *weight));

        run(
          self.db,
          "INSERT INTO registered_model_addresses (registration, node, position, url, key_file, key_owned, role_files,
           protocol, provider, most_runs, placed_at, placed_weight) VALUES ($1, $2, $3, $4, $5, 0, 0, $6, $7, $8, $9, $10)",
          vec![
            model.as_str().into(),
            node.as_str().into(),
            (last.unwrap_or(0) + 1).into(),
            address.url.as_str().into(),
            custom.key_file.clone().into(),
            custom.protocol.as_str().into(),
            custom.name.as_str().into(),
            address.most_runs.into(),
            placed_at.into(),
            placed_weight.into(),
          ],
        )
        .await?;
      }
    }

    Ok(())
  }

  // A model the change touched that something names and that it left with no address is refused, naming what names
  // it, so nothing named is offered nowhere (docs/own-llm.md, 「Where it is set」).
  async fn none_left_bare(&self, touched: &BTreeSet<String>) -> Result<(), Fault> {
    for model in touched {
      let Some(held) = registry::registration(self.db, model).await? else {
        continue;
      };

      if held.offered() {
        continue;
      }

      let naming = registry::referrers(self.db, model).await?;

      if !naming.is_empty() {
        return refused(
          "models",
          fill_marks(
            &CONTROL_WORDS.registry.in_use,
            &[
              ("what", &fill_marks(&CONTROL_WORDS.registry.last_address, &[("name", model)])),
              ("names", &naming.join(", ")),
            ],
          ),
        );
      }
    }

    Ok(())
  }
}

/// The code a name another provider holds is refused with.
pub const NAME_TAKEN: &str = "provider-name-taken";

fn conflict(error: String) -> Fault {
  Fault::Failed(Refused::new(StatusCode::CONFLICT, error).with_code(NAME_TAKEN))
}

// A transaction holding the providers' own lock, so two changes of the providers never read past each other: a name
// two adds both find free, or a list two changes both rewrite.
async fn locked(db: &DatabaseConnection) -> Result<sea_orm::DatabaseTransaction, Fault> {
  let written = db.begin().await?;

  run(&written, "SELECT pg_advisory_xact_lock(hashtext('custom_providers'))", vec![]).await?;

  Ok(written)
}

/// The models a custom provider lists, which a run on the registry's road names (docs/providers.md).
pub fn listed(custom: &Custom) -> &[String] {
  &custom.models
}

// The transaction committed, then the key files it left nobody naming taken away.
async fn committed(
  written: sea_orm::DatabaseTransaction,
  data_root: &Path,
  gone: Vec<Address>,
) -> Result<(), Fault> {
  written.commit().await?;

  for address in gone {
    keys::remove(data_root, address.key_file.as_deref(), address.key_owned);
  }

  Ok(())
}

/// `POST /providers`: a custom provider added from the whole form, its addresses laid on its models in the same
/// transaction; its name.
pub async fn added(
  db: &DatabaseConnection,
  data_root: &Path,
  body: &Value,
  person: Option<i64>,
) -> Result<String, Fault> {
  let name = body.get("name").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned();

  registry::checked_name(&name)?;

  let label = match body.get("label") {
    None | Some(Value::Null) => name.clone(),
    Some(label) => checked_label(label)?,
  };
  let protocol = checked_protocol(body.get("protocol").unwrap_or(&Value::Null))?;
  let key_file = checked_key(body.get("keyFile").unwrap_or(&Value::Null))?;
  let addresses = checked_addresses(body.get("addresses").unwrap_or(&Value::Null), &name, &protocol)?;
  let models = checked_models(body.get("models").unwrap_or(&json!([])))?;
  let headers = checked_headers(body.get("headers").unwrap_or(&Value::Null))?;
  let enabled = match body.get("enabled") {
    None | Some(Value::Null) => true,
    Some(Value::Bool(on)) => *on,
    Some(_) => return refused("enabled", CONTROL_WORDS.providers.fields.as_str()),
  };
  // Every provider is someone's: the owner the body names, else the person who adds it (docs/providers.md, 「Who owns
  // a custom provider」).
  let (owner_account, owner_unit) = match checked_owner(body)? {
    Some(owner) => owner,
    None => (person, None),
  };

  if owner_account.is_none() && owner_unit.is_none() {
    return refused("account", CONTROL_WORDS.providers.owner_needed.as_str());
  }

  let written = locked(db).await?;

  if ARCHIVE_PROVIDERS.contains(&name.as_str()) || named(&written, &name).await?.is_some() {
    return Err(conflict(fill_marks(&CONTROL_WORDS.providers.name_taken, &[("name", &name)])));
  }

  label_free(&written, &label, &name).await?;

  let mut change = Change {
    db: &written,
    data_root,
    gone: vec![],
  };
  let custom = Custom {
    name: name.clone(),
    label,
    protocol,
    key_file,
    enabled,
    addresses,
    models: models.iter().map(|(key, _)| key.clone()).collect(),
    owner_account,
    owner_unit,
    headers,
  };

  change.models(&models).await?;
  change.write(&custom, true).await?;
  change.lay(&custom).await?;

  let gone = std::mem::take(&mut change.gone);

  committed(written, data_root, gone).await?;

  Ok(name)
}

// The custom provider `name` names, refused as unknown where none stands.
async fn held(written: &sea_orm::DatabaseTransaction, name: &str) -> Result<Custom, Fault> {
  named(written, name).await?.ok_or_else(|| {
    Fault::Failed(Refused::new(
      StatusCode::NOT_FOUND,
      fill_marks(&CONTROL_WORDS.providers.unknown, &[("name", name)]),
    ))
  })
}

/// `PATCH /providers/{name}` on a custom provider: the fields the change names, every other one as it stands, and
/// its addresses laid again on every model it lists, all in one transaction.
pub async fn changed(
  db: &DatabaseConnection,
  data_root: &Path,
  name: &str,
  body: &Value,
) -> Result<(), Fault> {
  let written = locked(db).await?;
  let held = held(&written, name).await?;
  let Some(asked) = body.as_object() else {
    return refused("body", CONTROL_WORDS.providers.fields.as_str());
  };

  if let Some(field) = asked.keys().find(|field| {
    !matches!(
      field.as_str(),
      "label"
        | "protocol"
        | "keyFile"
        | "addresses"
        | "models"
        | "headers"
        | "enabled"
        | "account"
        | "unit"
    )
  }) {
    return refused(field, CONTROL_WORDS.providers.fields.as_str());
  }

  let mut custom = held.clone();

  if let Some(label) = asked.get("label") {
    custom.label = checked_label(label)?;
    label_free(&written, &custom.label, name).await?;
  }

  if let Some(protocol) = asked.get("protocol") {
    custom.protocol = checked_protocol(protocol)?;
  }

  if let Some(key) = asked.get("keyFile") {
    custom.key_file = checked_key(key)?;
  }

  if let Some(headers) = asked.get("headers") {
    custom.headers = checked_headers(headers)?;
  }

  // Its owner given to a person's account or a unit; a provider is never left owned by no one.
  if let Some((account, unit)) = checked_owner(body)? {
    if account.is_none() && unit.is_none() {
      return refused("account", CONTROL_WORDS.providers.owner_needed.as_str());
    }

    (custom.owner_account, custom.owner_unit) = (account, unit);
  }

  // The addresses as the change names them, else as they stand, held to the protocol either way.
  let addresses = asked.get("addresses").cloned().unwrap_or_else(|| {
    json!(
      held
        .addresses
        .iter()
        .map(|one| json!({ "node": one.node, "url": one.url, "mostRuns": one.most_runs }))
        .collect::<Vec<_>>()
    )
  });

  custom.addresses = checked_addresses(&addresses, name, &custom.protocol)?;

  let models = match asked.get("models") {
    Some(models) => checked_models(models)?,
    None => held.models.iter().map(|key| (key.clone(), Map::new())).collect(),
  };

  custom.models = models.iter().map(|(key, _)| key.clone()).collect();

  match asked.get("enabled") {
    None => {}
    Some(Value::Bool(on)) => custom.enabled = *on,
    Some(_) => return refused("enabled", CONTROL_WORDS.providers.fields.as_str()),
  }

  let touched: BTreeSet<String> = held.models.iter().chain(&custom.models).cloned().collect();
  let mut change = Change {
    db: &written,
    data_root,
    gone: vec![],
  };

  change.models(&models).await?;
  change.write(&custom, false).await?;
  change.lay(&custom).await?;

  // A provider switched off lays no address, as the owner's switch leaves a model; on, a change that would leave a
  // named model with none is refused.
  if custom.enabled {
    change.none_left_bare(&touched).await?;
  }

  let gone = std::mem::take(&mut change.gone);

  committed(written, data_root, gone).await
}

/// `DELETE /providers/{name}` on a custom provider: it and the addresses it laid taken away, refused where a model
/// something names would be left with no address.
pub async fn removed(db: &DatabaseConnection, data_root: &Path, name: &str) -> Result<(), Fault> {
  let written = locked(db).await?;
  let held = held(&written, name).await?;
  let change = Change {
    db: &written,
    data_root,
    gone: vec![],
  };

  run(
    &written,
    "DELETE FROM registered_model_addresses WHERE provider = $1",
    vec![name.into()],
  )
  .await?;
  run(&written, "DELETE FROM custom_provider_models WHERE provider = $1", vec![name.into()]).await?;
  run(&written, "DELETE FROM custom_provider_addresses WHERE provider = $1", vec![name.into()]).await?;
  run(&written, "DELETE FROM custom_providers WHERE name = $1", vec![name.into()]).await?;
  run(&written, "DELETE FROM provider_peak_hours WHERE provider = $1", vec![name.into()]).await?;
  run(&written, "DELETE FROM account_rest_hours WHERE provider = $1", vec![name.into()]).await?;
  if held.enabled {
    change.none_left_bare(&held.models.iter().cloned().collect()).await?;
  }

  committed(written, data_root, vec![]).await
}

/// The code a built-in provider's refusal answers with.
pub const BUILT_IN: &str = "built-in";

/// The refusal a built-in provider gives a removal, or a change naming a field of the form beyond its switch and
/// workspace (docs/providers.md, 「Built-in and custom providers」).
pub fn built_in(name: &str) -> Refused {
  Refused::new(StatusCode::CONFLICT, fill_marks(&CONTROL_WORDS.providers.built_in, &[("name", name)]))
    .with_code(BUILT_IN)
}
