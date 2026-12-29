//! The supervisors as the store keeps them (docs/supervisors.md, 「What a supervisor row holds」): every field
//! of a supervisor's row is read off it at every use.

use std::collections::BTreeMap;

use axum::http::StatusCode;
use sea_orm::{ConnectionTrait, QueryResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use store::{Fault, all, one};

use crate::Refusal;
use crate::order::{Entry, Order};
use crate::road::Road;
use crate::rooms::Stays;

crate::room_stays!(Stays {
  table: "supervisors",
  stays: "TRUE",
  why: "a supervisor is its account's, never a room's: its row names only the room its session last ran in",
});

/// The mark a supervisor of an account leads its system prompt with (docs/agent-ownership.md, 「What the
/// supervisor's row carries」): a short digest of the account, which says nothing of it.
pub fn account_mark(account: i64) -> String {
  use sha2::{Digest, Sha256};

  let digest = Sha256::digest(format!("account:{account}").as_bytes());
  let short: String = digest.iter().take(6).map(|byte| format!("{byte:02x}")).collect();

  format!("[tenant {short}]")
}

/// A system prompt led by its supervisor's account mark, where the supervisor belongs to an account.
pub async fn account_led<C: ConnectionTrait>(db: &C, agent: &str, system: String) -> String {
  match named(db, agent).await {
    Ok(Some(supervisor)) => match supervisor.owner_account {
      Some(account) => format!("{}\n{system}", account_mark(account)),
      None => system,
    },
    _ => system,
  }
}

/// The variable a supervisor's program holds the account it acts for in, the user's id as a decimal number, which
/// what it writes names and what it reads is held to (docs/agent-ownership.md, 「What the supervisor's row
/// carries」): its owner account.
pub const ACCOUNT_VARIABLE: &str = "BMO_OWNER_ACCOUNT";

/// The variable that marks a run of a supervisor serving the platform as the deployment's own, so its model requests
/// stay on the road's own key (docs/own-llm.md, 「The keys」).
pub const DEPLOYMENT_RUN_VARIABLE: &str = "BMO_DEPLOYMENT_RUN";

/// The variables that name whom a program acts as toward the services that keep an owner, the artifact service
/// among them: the account.
pub const OWNER_VARIABLES: [&str; 1] = [ACCOUNT_VARIABLE];

/// Every name a program holds of the supervisor it runs for or that ordered it, the whole of what
/// `own_variables` returns: the one that names its owner, and beside it the mark of a deployment's own run.
/// A road that composes a program's environment of its own hands the program these names. Whom a program acts
/// for, and whose key its requests go out on, are the program's own and never one send's
/// (`docs/agent-ownership.md`, 「What the supervisor's row carries」, `docs/own-llm.md`, 「The keys」).
pub const SUPERVISOR_VARIABLES: [&str; 2] = [ACCOUNT_VARIABLE, DEPLOYMENT_RUN_VARIABLE];

/// The variables a program holds of the supervisor it runs for or that ordered it: its owner account. A name the
/// store holds no supervisor under holds none. A supervisor filed under no account is refused, 422
/// `no-owner`: nothing acts in place of the owner it lacks (docs/agent-ownership.md, 「What the supervisor's row
/// carries」).
pub async fn own_variables<C: ConnectionTrait>(
  db: &C,
  agent: &str,
) -> Result<Vec<(String, String)>, Refusal> {
  let Some(supervisor) = named(db, agent).await? else {
    return Ok(Vec::new());
  };

  match supervisor.owner_account {
    Some(account) => {
      // A supervisor serving the platform runs as its account as any supervisor does: its requests go out on its
      // account's call key (docs/supervisors.md, 「Serving the platform」).
      Ok(vec![(ACCOUNT_VARIABLE.to_owned(), account.to_string())])
    }
    None => Err(Refusal::new(
      StatusCode::UNPROCESSABLE_ENTITY,
      "no-owner",
      format!(
        "The supervisor {agent} is filed under no account, so it runs for nobody: file it under an account"
      ),
    )),
  }
}

/// One supervisor as its row holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Supervisor {
  pub name: String,
  pub label: Option<String>,
  pub owner_account: Option<i64>,
  /// Its call names as the row keeps them, one line joined by commas (docs/supervisors.md, 「Its call names」).
  pub aliases: Option<String>,
  /// The words its answers carry before them in its owner's own account, an emoji among them as its owner writes
  /// it; none keeps the default (docs/supervisors.md, 「Its name tag」).
  pub name_tag: Option<String>,
  pub icon: Option<String>,
  pub prompts: Option<String>,
  pub brain_folder: Option<String>,
  pub voice: Option<String>,
  pub session_scope: String,
  pub prompt_shape: String,
  /// The repository its TODO items go to.
  pub repository: Option<String>,
  /// The first road of its list, where its row names one (docs/provider-order.md, 「A row's roads, in their
  /// order」).
  pub road: Option<Entry>,
  /// The roads after its first, in order.
  pub later: Vec<Entry>,
  /// The road of its list its owner chose to run on now, apart from its rank; none for the first of the list.
  pub road_in_use: Option<Road>,
  /// For each provider, whether its prefix is kept warm while idle there.
  pub warming: BTreeMap<String, bool>,
  pub fold_ratio: f64,
  /// The rank of the demands of the runs for it, where it holds one.
  pub card_rank: Option<u32>,
  /// The road the researches it asks go out on (docs/supervisors.md, 「The road its researches take」).
  pub research_road: ResearchRoad,
  pub builtin: bool,
  /// Whether it serves the platform: it stands on this machine, carries the platform's rulebooks and reaches the
  /// platform's apps and key by that role, whichever account it is filed under (docs/supervisors.md, 「Serving the
  /// platform」).
  pub serves_platform: bool,
  /// What its last send went out on.
  pub last_mode: Option<String>,
  pub last_model: Option<String>,
  pub last_effort: Option<String>,
  pub session_id: Option<String>,
  /// The one room it answers; none for a supervisor that answers any room it is put in (docs/supervisors.md,
  /// 「A supervisor of one room」).
  pub bound_room: Option<i64>,
}

impl Supervisor {
  pub fn of(row: &QueryResult) -> Result<Self, Fault> {
    let warming: String = row.try_get("", "warming")?;
    let provider: Option<String> = row.try_get("", "provider")?;
    let model: Option<String> = row.try_get("", "model")?;
    let road = provider
      .filter(|provider| !provider.is_empty())
      .zip(model)
      .map(|(provider, model)| Entry {
        provider,
        account: row
          .try_get::<Option<String>>("", "account")
          .ok()
          .flatten()
          .filter(|account| !account.is_empty()),
        model,
        effort: row
          .try_get::<Option<String>>("", "effort")
          .ok()
          .flatten()
          .filter(|effort| !effort.is_empty()),
        thinking: row
          .try_get::<Option<String>>("", "thinking")
          .ok()
          .flatten()
          .filter(|thinking| !thinking.is_empty()),
        thinking_budget: row.try_get("", "thinking_budget").ok().flatten(),
        answer_tokens: row.try_get("", "answer_tokens").ok().flatten(),
        advisor: row
          .try_get::<Option<String>>("", "advisor")
          .ok()
          .flatten()
          .filter(|advisor| !advisor.is_empty()),
        subagent_model: None,
      });

    Ok(Self {
      name: row.try_get("", "name")?,
      label: row.try_get("", "label")?,
      owner_account: row.try_get("", "owner_account")?,
      aliases: row.try_get("", "aliases")?,
      name_tag: row.try_get("", "name_tag")?,
      icon: row.try_get("", "icon")?,
      prompts: row.try_get("", "prompts")?,
      brain_folder: row.try_get("", "brain_folder")?,
      voice: row.try_get("", "voice")?,
      session_scope: row.try_get("", "session_scope")?,
      prompt_shape: row.try_get("", "prompt_shape")?,
      repository: row.try_get("", "repository")?,
      road,
      later: row
        .try_get::<Option<String>>("", "fallbacks")
        .ok()
        .flatten()
        .and_then(|kept| serde_json::from_str(&kept).ok())
        .unwrap_or_default(),
      road_in_use: row
        .try_get::<Option<String>>("", "road_in_use")
        .ok()
        .flatten()
        .and_then(|kept| serde_json::from_str(&kept).ok()),
      warming: serde_json::from_str(&warming).unwrap_or_default(),
      fold_ratio: row.try_get("", "fold_ratio")?,
      card_rank: row.try_get::<Option<i32>>("", "card_rank")?.and_then(|rank| u32::try_from(rank).ok()),
      research_road: row
        .try_get::<Option<String>>("", "research_road")
        .ok()
        .flatten()
        .and_then(|kept| serde_json::from_str(&kept).ok())
        .unwrap_or_default(),
      builtin: row.try_get::<i64>("", "builtin")? != 0,
      serves_platform: row.try_get::<i64>("", "serves_platform")? != 0,
      last_mode: row.try_get("", "last_mode")?,
      last_model: row.try_get("", "last_model")?,
      last_effort: row.try_get("", "last_effort")?,
      session_id: row.try_get("", "session_id")?,
      bound_room: row.try_get("", "bound_room_id")?,
    })
  }

  /// The words beside its label that call it in a room, in the order they were written: the line its row keeps
  /// them in, split at its commas, since no call name holds one.
  pub fn call_names(&self) -> Vec<String> {
    self
      .aliases
      .iter()
      .flat_map(|line| line.split(','))
      .map(str::trim)
      .filter(|name| !name.is_empty())
      .map(str::to_owned)
      .collect()
  }

  /// The road it runs on now, which its sends and a run that follows it go out on; none where its row names no
  /// road (docs/provider-order.md, 「Runs on another's road」).
  pub fn road(&self) -> Option<Entry> {
    self.roads().into_iter().next()
  }

  /// Every road of its list, by rank (docs/provider-order.md, 「A row's roads, in their order」).
  pub fn ranked(&self) -> Vec<Entry> {
    self.road.iter().cloned().chain(self.later.iter().cloned()).collect()
  }

  /// The position by rank of the road it runs on now: the first where its row marks none its list holds.
  pub fn in_use(&self) -> usize {
    let mark = self.road_in_use.as_ref();

    mark
      .and_then(|mark| self.ranked().iter().position(|road| mark.names(road)))
      .unwrap_or(0)
  }

  /// Every road of its list as a send walks them: the one in use, then the others by rank.
  pub fn roads(&self) -> Vec<Entry> {
    let mut roads = self.ranked();
    let at = self.in_use();

    if at > 0 {
      roads[..=at].rotate_right(1);
    }

    roads
  }

  /// The roads the researches it asks go out on before any a research agent follows or holds, in order: none
  /// where they go out on the research agents' own (docs/supervisors.md, 「The road its researches take」).
  pub fn research_roads(&self) -> Vec<Entry> {
    match &self.research_road {
      ResearchRoad::Agent => Vec::new(),
      ResearchRoad::Supervisor => self.roads(),
      ResearchRoad::Chosen(road) => vec![road.clone()],
    }
  }

  /// Its roads as the road judgement takes them: as a send walks them, nothing forced over them
  /// (docs/provider-order.md, 「Whether a road can answer」).
  pub fn order(&self) -> Order {
    Order {
      entries: self.roads(),
      forced: None,
    }
  }
}

/// Which road the researches a supervisor asks go out on (docs/supervisors.md, 「The road its researches take」),
/// as its row keeps it and its answer shows it: the research agents' own, the supervisor's own roads, or one
/// road chosen for them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ResearchRoad {
  #[default]
  Agent,
  Supervisor,
  Chosen(Entry),
}

/// The line a row keeps these call names in, joined by a comma and a space, or none for no name.
pub fn call_names_line(names: &[String]) -> Option<String> {
  (!names.is_empty()).then(|| names.join(", "))
}

/// Every supervisor the store holds, by name.
pub async fn every<C: ConnectionTrait>(db: &C) -> Result<Vec<Supervisor>, Fault> {
  all(db, r#"SELECT * FROM "supervisors" ORDER BY "name""#, vec![])
    .await?
    .iter()
    .map(Supervisor::of)
    .collect()
}

/// The supervisors that answer any room they are put in, by name: the ones an account's supervisor is picked among
/// (docs/supervisors.md, 「A supervisor of one room」).
pub async fn unbound<C: ConnectionTrait>(db: &C) -> Result<Vec<Supervisor>, Fault> {
  let mut held = every(db).await?;

  held.retain(|supervisor| supervisor.bound_room.is_none());

  Ok(held)
}

/// The supervisor of `account`: the one `name` names where it is that account's, of one room or not, else the
/// first by name of the account's supervisors that answer any room; none where it has neither.
pub async fn of_account<C: ConnectionTrait>(
  db: &C,
  account: i64,
  name: Option<&str>,
) -> Result<Option<Supervisor>, Fault> {
  if let Some(name) = name
    && let Some(supervisor) = named(db, name).await?
    && supervisor.owner_account == Some(account)
  {
    return Ok(Some(supervisor));
  }

  Ok(
    unbound(db)
      .await?
      .into_iter()
      .find(|supervisor| supervisor.owner_account == Some(account)),
  )
}

/// Whether the supervisor may work the item: one of one room only an item belonging to that room, any other any
/// item. The room an item was merely asked in grants nothing.
pub fn may_work(supervisor: &Supervisor, item: &Value) -> bool {
  supervisor
    .bound_room
    .is_none_or(|room| crate::queue::orderer::own_room_of(item) == Some(room))
}

/// The supervisor of this name, where the store holds one.
pub async fn named<C: ConnectionTrait>(db: &C, name: &str) -> Result<Option<Supervisor>, Fault> {
  one(db, r#"SELECT * FROM "supervisors" WHERE "name" = $1"#, vec![name.into()])
    .await?
    .as_ref()
    .map(Supervisor::of)
    .transpose()
}
