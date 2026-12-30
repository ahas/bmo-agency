//! The repositories as the store keeps them (docs/repositories.md, 「What a repository row holds」): a place
//! runs work in, never an agent; every field is read off its row at every use.

use std::path::Path;

use policy::agent_renames::{AGENT_RENAMES, AgentRename};
use sea_orm::{ConnectionTrait, QueryResult};
use store::{Fault, all, one};

/// A provider and one model of it, as a repository's pin (docs/repositories.md, 「A pinned model」), an item's
/// model and a row's forced provider (docs/provider-order.md, 「What a road is」) name one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
  pub provider: String,
  pub model: String,
}

impl Pin {
  /// The pin two columns hold, none where either is missing or empty.
  pub fn of_parts(provider: Option<String>, model: Option<String>) -> Option<Self> {
    provider
      .filter(|provider| !provider.trim().is_empty())
      .zip(model.filter(|model| !model.trim().is_empty()))
      .map(|(provider, model)| Self { provider, model })
  }

  /// The pin as JSON answers it.
  pub fn view(&self) -> serde_json::Value {
    serde_json::json!({ "provider": self.provider, "model": self.model })
  }
}

/// The label an item names the model its job runs on with, beside its role (docs/repositories.md, 「An agent an
/// item names」).
pub const MODEL_LABEL: &str = "model";

/// The label an item names the role its job runs as with (docs/repositories.md, 「A role an item names」).
pub const ROLE_LABEL: &str = "role";

/// The label an item names the agent its job runs on with (docs/repositories.md, 「An agent an item names」).
pub const AGENT_LABEL: &str = "agent";

/// The label an item names the account it is for with, in digits.
pub const ACCOUNT_LABEL: &str = "account";

/// The label an item names the other repositories its job is lent a checkout of with, comma-separated
/// (docs/worker-slots.md, 「A checkout lent to a job」).
pub const REPOSITORIES_LABEL: &str = "repositories";

/// The repositories an item's labels name to be lent, each once, in the order named; none where the label is
/// absent or names nothing.
pub fn named_repositories(labels: &serde_json::Value) -> Vec<String> {
  let mut named: Vec<String> = vec![];

  for name in labels[REPOSITORIES_LABEL].as_str().unwrap_or_default().split(',').map(str::trim) {
    if !name.is_empty() && !named.iter().any(|kept| kept == name) {
      named.push(name.to_owned());
    }
  }

  named
}

/// The value of a label that names nothing, as an absent or empty one.
pub const AUTO: &str = "auto";

/// What an item's labels name under `key`, trimmed; none where the label is absent, empty or `auto`.
pub fn named_by<'a>(labels: &'a serde_json::Value, key: &str) -> Option<&'a str> {
  labels[key].as_str().map(str::trim).filter(|named| !named.is_empty() && *named != AUTO)
}

/// The key of a label naming the agent one stage of a job runs on: `agent-<stage>`, the stage's `key` in the
/// policy (docs/repositories.md, 「An agent an item names」).
pub fn stage_agent_label(stage: &str) -> String {
  format!("{AGENT_LABEL}-{stage}")
}

/// The key of a label naming the model one stage of a job runs on: `model-<stage>`.
pub fn stage_model_label(stage: &str) -> String {
  format!("{MODEL_LABEL}-{stage}")
}

/// What one stage of a job's plan names for its seat: its own `agent-<stage>` or `model-<stage>` where the item
/// names one, else, for the first stage alone, the item's own `agent` or `model`, an agent standing over a model;
/// and the role the stage runs as.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StageSeat {
  pub agent: Option<String>,
  pub model: Option<String>,
  pub role: Option<String>,
}

/// The seat an item's labels name for stage `stage` of the plan, the stage's own labels over the item's own: an
/// agent over a model. The item's own `agent` and `model` name the first stage alone (`first`), since each stage
/// after it runs as its role where the item names nothing of it (docs/repositories.md, 「An agent an item names」).
/// `role` is the role the stage runs as.
pub fn stage_seat(labels: &serde_json::Value, stage: &str, role: &str, first: bool) -> StageSeat {
  let stage_agent = named_by(labels, &stage_agent_label(stage));
  let stage_model = named_by(labels, &stage_model_label(stage));
  let (agent, model) = if let Some(agent) = stage_agent {
    (Some(agent), None)
  } else if let Some(model) = stage_model {
    (None, Some(model))
  } else if first {
    if let Some(agent) = named_by(labels, AGENT_LABEL) {
      (Some(agent), None)
    } else {
      (None, named_by(labels, MODEL_LABEL))
    }
  } else {
    (None, None)
  };

  StageSeat {
    agent: agent.map(str::to_owned),
    model: model.map(str::to_owned),
    role: (!role.is_empty()).then(|| role.to_owned()),
  }
}

/// One repository as its row holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
  pub name: String,
  pub label: Option<String>,
  pub owner_account: Option<i64>,
  /// The organisation unit it belongs to in place of an account, whose people's agents alone work on it
  /// (docs/repositories.md, 「An organisation's repository」).
  pub owner_unit: Option<i64>,
  /// The base checkout, where its jobs work.
  pub path: String,
  /// The work node the base checkout stands on, where it stands on one.
  pub node: Option<String>,
  /// The paths of the documents a run's prefix carries here, in order.
  pub prefix_documents: Vec<String>,
  pub preamble: Option<String>,
  /// The prompt folder under `prompts/agents/` its rules are read from.
  pub rules: Option<String>,
  pub dev_command: Option<String>,
  pub pin: Option<Pin>,
  /// Whether it is an umbrella: a folder holding other repositories' checkouts, whose own tree its jobs never
  /// write (docs/worker-slots.md, 「An umbrella repository」).
  pub umbrella: bool,
  /// Whether host work goes to it, an item naming no repository; one row at most holds it (docs/worker-slots.md,
  /// 「Host work」).
  pub host: bool,
  pub downgrade_heal: bool,
}

impl Repository {
  /// Whether its jobs work in support checkouts made on this machine, one for each launch: its base stands
  /// here (docs/worker-slots.md, 「A checkout for every launch」). A base on a work node is its own machine's one
  /// checkout.
  pub fn grows(&self) -> bool {
    self.node.as_deref().is_none_or(str::is_empty)
  }

  pub fn of(row: &QueryResult) -> Result<Self, Fault> {
    let documents: Option<String> = row.try_get("", "prefix_documents")?;
    let provider: Option<String> = row.try_get("", "pinned_provider")?;
    let model: Option<String> = row.try_get("", "pinned_model")?;

    Ok(Self {
      name: row.try_get("", "name")?,
      label: row.try_get("", "label")?,
      owner_account: row.try_get("", "owner_account")?,
      owner_unit: row.try_get("", "owner_unit")?,
      path: row.try_get("", "path")?,
      node: row.try_get("", "node")?,
      prefix_documents: documents.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default(),
      preamble: row.try_get("", "preamble")?,
      rules: row.try_get("", "prompts")?,
      dev_command: row.try_get("", "dev_command")?,
      pin: Pin::of_parts(provider, model),
      umbrella: row.try_get::<i64>("", "umbrella")? != 0,
      host: row.try_get::<i64>("", "host")? != 0,
      downgrade_heal: row.try_get::<i64>("", "downgrade_heal")? != 0,
    })
  }
}

/// Every repository the store holds, by name.
pub async fn every<C: ConnectionTrait>(db: &C) -> Result<Vec<Repository>, Fault> {
  all(db, r#"SELECT * FROM "repositories" ORDER BY "name""#, vec![])
    .await?
    .iter()
    .map(Repository::of)
    .collect()
}

/// The repository of this name, or of the name it has now where it stood under this one before a rename
/// (docs/policy.md, 「The renames」), where the store holds one.
pub async fn named<C: ConnectionTrait>(db: &C, name: &str) -> Result<Option<Repository>, Fault> {
  if let Some(held) = exactly_named(db, name).await? {
    return Ok(Some(held));
  }

  match now_named(name) {
    Some(now) => exactly_named(db, &now).await,
    None => Ok(None),
  }
}

/// The repository whose row holds this very name, where the store holds one.
pub async fn exactly_named<C: ConnectionTrait>(db: &C, name: &str) -> Result<Option<Repository>, Fault> {
  one(db, r#"SELECT * FROM "repositories" WHERE "name" = $1"#, vec![name.into()])
    .await?
    .as_ref()
    .map(Repository::of)
    .transpose()
}

/// The repository host work goes to, an item naming no repository, where one is marked (docs/worker-slots.md,
/// 「Host work」).
pub async fn host<C: ConnectionTrait>(db: &C) -> Result<Option<Repository>, Fault> {
  one(db, r#"SELECT * FROM "repositories" WHERE "host" = 1"#, vec![])
    .await?
    .as_ref()
    .map(Repository::of)
    .transpose()
}

/// The repository host work goes to, added where no row holds the mark: a repository with no directory, its folder
/// `worker-homes/<name>/` under the data root, named as the policy names it, marked and filed under the account whose
/// work first needs it, so an item naming no repository always goes to an empty workbench (docs/worker-slots.md,
/// 「Host work」). None only where that name already stands on a row that is not marked, which is somebody's own
/// repository and is never taken over.
pub async fn host_or_added<C: ConnectionTrait>(
  db: &C,
  data_root: &Path,
  account: i64,
) -> Result<Option<Repository>, Fault> {
  if let Some(host) = host(db).await? {
    return Ok(Some(host));
  }

  let name = policy::workers::WORKERS.host_repository.clone();
  let folder = data_root.join(HOST_HOMES).join(&name);

  std::fs::create_dir_all(&folder)
    .map_err(|why| Fault::new(format!("the folder {} could not be made: {why}", folder.display())))?;

  let now = crate::now_ms();

  store::run(
    db,
    r#"INSERT INTO "repositories" ("name", "path", "created_at", "updated_at", "host", "owner_account")
       SELECT $1, $2, $3, $3, 1, $4 WHERE NOT EXISTS (SELECT 1 FROM "repositories" WHERE "host" = 1)
       ON CONFLICT DO NOTHING"#,
    vec![
      name.clone().into(),
      folder.to_string_lossy().into_owned().into(),
      now.into(),
      account.into(),
    ],
  )
  .await?;

  host(db).await
}

/// The folder under the data root a repository added with no directory works in, one folder by its name
/// (docs/worker-bench.md, 「Working directory」).
pub const HOST_HOMES: &str = "worker-homes";

/// The name a checkout or a repository has now where this is a name it stood under before a rename the policy
/// declares (docs/policy.md, 「The renames」); none for a name no rename moved.
pub fn now_named(name: &str) -> Option<String> {
  now_named_by(&AGENT_RENAMES.renames, name)
}

/// The name a checkout or a repository has now by these renames; none for a name none of them moved.
pub fn now_named_by(renames: &[AgentRename], name: &str) -> Option<String> {
  renames.iter().find_map(|rename| renamed(&rename.from, &rename.to, name))
}

/// The name a checkout has once its repository is renamed from `from` to `to`: the repository's own for its base,
/// and a support worktree's or a node checkout's, whose names follow their repository's; none for a checkout of
/// another repository.
pub fn renamed(from: &str, to: &str, name: &str) -> Option<String> {
  let rest = name.strip_prefix(from)?;
  let follows = rest.is_empty()
    || rest.strip_prefix("-w").is_some_and(|slot| slot.parse::<i64>().is_ok())
    || rest.strip_prefix('@').is_some_and(|node| !node.is_empty());

  follows.then(|| format!("{to}{rest}"))
}
