//! A role's agents as the store keeps them (docs/role-agents.md): one row a seat of a role, with the one road
//! its runs go out on, read at every use so a change the owner makes holds from the next admission.

use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, QueryResult, TransactionTrait};
use serde::Serialize;
use store::{Fault, all, one, run};

use policy::roles::Sessions;

use crate::order::Entry;
use crate::road::Road;

/// One agent as its row holds it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgent {
  /// Its key, which every reference names it by and which never changes.
  pub name: String,
  /// The name a screen and a person show it by, none where its key stands for it; unique among the agents of
  /// its owner, and never a reference (docs/role-agents.md, 「What an agent row holds」).
  pub label: Option<String>,
  pub role: String,
  /// The login account whose seat it is, none for the deployment's own (docs/role-agents.md).
  pub owner_account: Option<i64>,
  /// The organisation unit whose seat it is, none where it is no unit's.
  pub owner_unit: Option<i64>,
  /// The node its runs stand on, its home node (docs/role-agents.md, 「What an agent is」): none for this
  /// machine, the deployment's default; else a hub node the node service keeps, which no other account owns
  /// alone or which this agent's account stands on.
  pub home_node: Option<String>,
  /// Its road: the provider and model its runs go out on, both or neither. An agent naming neither follows
  /// the supervisor that asks it.
  pub provider: Option<String>,
  /// The account its first road goes out on, where the provider holds logins (docs/role-agents.md, 「An agent's
  /// roads」).
  pub account: Option<String>,
  pub model: Option<String>,
  pub effort: Option<String>,
  /// `on`, `off`, or none for the provider's own.
  pub thinking: Option<String>,
  /// The most tokens its runs may spend thinking, where the provider's program reads a cap; none for the
  /// program's own (docs/provider-order.md, 「Effort and thinking」).
  pub thinking_budget: Option<i64>,
  pub answer_tokens: Option<i64>,
  /// The model its program may consult, none for none (docs/provider-order.md, 「The advisor」).
  pub advisor: Option<String>,
  /// The model its subagents run on, none for the program's own choice (docs/provider-order.md, 「The subagent
  /// model」).
  pub subagent_model: Option<String>,
  pub enabled: bool,
  /// Whether its session's cache is kept warm between runs.
  pub keeps_cache: bool,
  /// The queue it takes work of its own from, by its name: the global place or one project's, never several
  /// (docs/role-agents.md, 「The place a seat belongs to」). None for a seat of no place, which asks for nothing
  /// and is let in on the runs that name it by its key alone.
  pub place: Option<String>,
  /// Whether it rests: a resting seat asks for no item of its own, and still takes a run that names it
  /// (docs/role-agents.md, 「A seat at rest」).
  pub rest: bool,
  /// Whether it rests while its road's provider is at its peak hours (docs/peak-hours.md).
  pub peak_rest: bool,
  /// Until when, in epoch seconds, it was told to work through the peak; none where it was not.
  pub peak_work_until: Option<i64>,
  /// Whether it is used in places (docs/role-agents.md, 「A seat copied into a place」): off, it is copied into
  /// no project and its copies take no work.
  pub place_use: bool,
  /// A declaration the agents people are given are made from, which takes no run and no launch seats
  /// (docs/role-agents.md, 「What an agent is」).
  pub declared: bool,
  /// For a row a service brought, a declaration or a seat given of one, the service that brought it and removes it:
  /// such a declaration belongs to no link, supplies no seat to anyone by itself and locks nothing, and such a seat is
  /// no person's own (docs/role-agents.md, 「What an agent row holds」).
  pub declared_by: Option<String>,
  /// For a declaration, whether the people given an agent of it may change that agent (docs/role-agents.md, 「The
  /// agents an account is given」).
  pub editable: bool,
  /// For a declaration, the groups of its settings held fixed on the agents given of it, where it names them; none
  /// where its `editable` switch alone says it, every group held where that is off (`fixed_groups`).
  pub fixed: Vec<String>,
  /// For a declaration, whether it locks its role: no link below it declares the role, and the declarations of its
  /// link stand for every person under it (docs/role-agents.md, 「The agents an account is given」).
  pub locked: bool,
  /// For a seat, whether the declarations' reach switched it off because its declaration no longer gave it, so it is
  /// switched on again once that declaration does (docs/role-agents.md, 「The agents an account is given」).
  pub withdrawn: bool,
  /// The declaration an agent was given of, where it was given of one.
  pub declared_from: Option<String>,
  /// The seat it was copied of into its place, where it is a copy (docs/role-agents.md, 「A seat copied into a
  /// place」).
  pub copied_from: Option<String>,
  /// Whether its runs keep their sessions (docs/agent-roles.md, 「A role's sessions」).
  #[serde(serialize_with = "sessions_word")]
  pub sessions: Sessions,
  /// Its compaction threshold, none where its role's stands.
  pub fold_ratio: Option<f64>,
  /// What it lays over its role's preset, each none where the role's own stands.
  pub prompt: Option<String>,
  /// By provider, the text in place of its role's provider prompt, an empty one giving none; a provider it does not
  /// name follows its role (docs/role-agents.md, 「What an agent row holds」).
  pub provider_prompts: BTreeMap<String, String>,
  pub bundles: Option<Vec<String>>,
  pub skills: Option<Vec<String>>,
  /// The built-in MCP tools it is held off, by the built-in extension's name (docs/person-nodes.md, 「Built-in
  /// skills and MCP tools」); none held off where empty.
  pub mcp_off: Vec<String>,
  pub added_at: i64,
  /// Whether a run of it a supervisor asks goes out on that supervisor's road while its own road stands where
  /// none does, none where its role's setting stands (docs/role-agents.md, 「An agent that follows its asker」).
  pub follows_asker: Option<bool>,
  /// Its fallback roads in order, asked only where the road before them cannot answer for a clear reason
  /// (docs/role-agents.md, 「An agent's fallback roads」).
  pub fallbacks: Vec<Entry>,
  /// The road of its list its runs go out on now, as the road's provider, account and model name it: none for
  /// the first of the list, which also stands where the list holds no road the mark names (docs/role-agents.md,
  /// 「An agent's roads」).
  pub road_in_use: Option<Road>,
  /// For a copy, the settings its project set for itself, which its source's changes do not reach (docs/role-agents.md,
  /// 「A seat copied into a place」).
  pub overrides: Vec<String>,
  /// For a copy, whether its source is gone: it is kept off until its work ends and then removed.
  pub ending: bool,
}

/// A group of an agent's settings a declaration holds fixed or leaves its people free to change as one
/// (docs/role-agents.md, 「The agents an account is given」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
  /// Its roads: provider, credential, model, effort, thinking, answer ceiling, advisor, subagent model, its further
  /// roads and whether it follows its asker.
  Roads,
  /// Its switch.
  Switch,
  /// The prompt it lays over its role's.
  Instructions,
  /// The skills and MCP tools it is handed: its bundles, its built-in skills and the built-in MCP tools it is held
  /// off (docs/person-nodes.md, 「Built-in skills and MCP tools」).
  Extensions,
  /// How its sessions run: whether its cache is kept, its sessions and its compaction threshold.
  Settings,
}

impl Group {
  pub const ALL: [Self; 5] =
    [Self::Roads, Self::Switch, Self::Instructions, Self::Extensions, Self::Settings];

  /// The word the group is written and stored by.
  pub fn word(self) -> &'static str {
    match self {
      Self::Roads => "roads",
      Self::Switch => "switch",
      Self::Instructions => "instructions",
      Self::Extensions => "extensions",
      Self::Settings => "settings",
    }
  }

  /// The group a word names.
  pub fn named(word: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|group| group.word() == word.trim())
  }

  /// The group a field of an agent's body belongs to, none for a field that is the person's own: its label, its
  /// place, whether it rests and its home.
  pub fn of_field(field: &str) -> Option<Self> {
    match field {
      "provider" | "account" | "model" | "effort" | "thinking" | "thinkingBudget" | "answerTokens"
      | "advisor" | "subagentModel" | "followsAsker" | "roads" => Some(Self::Roads),
      "enabled" | "placeUse" => Some(Self::Switch),
      "prompt" | "providerPrompts" => Some(Self::Instructions),
      "bundles" | "skills" | "mcpOff" => Some(Self::Extensions),
      "keepsCache" | "sessions" | "foldRatio" => Some(Self::Settings),
      _ => None,
    }
  }
}

// The sessions setting as the routes write it.
fn sessions_word<S: serde::Serializer>(sessions: &Sessions, serializer: S) -> Result<S::Ok, S::Error> {
  serializer.serialize_str(sessions.word())
}

// A list a row keeps as JSON text, none where the row keeps none or it does not read.
fn list(row: &QueryResult, name: &str) -> Result<Option<Vec<String>>, Fault> {
  Ok(
    row
      .try_get::<Option<String>>("", name)?
      .and_then(|kept| serde_json::from_str(&kept).ok()),
  )
}

impl RoleAgent {
  pub fn of(row: &QueryResult) -> Result<Self, Fault> {
    let text = |name: &str| -> Result<Option<String>, Fault> {
      Ok(row.try_get::<Option<String>>("", name)?.filter(|held| !held.trim().is_empty()))
    };

    Ok(Self {
      name: row.try_get("", "name")?,
      label: text("label")?,
      role: row.try_get("", "role")?,
      provider: text("provider")?,
      account: row
        .try_get::<Option<String>>("", "account")
        .ok()
        .flatten()
        .filter(|held| !held.trim().is_empty()),
      model: text("model")?,
      effort: text("effort")?,
      thinking: text("thinking")?,
      thinking_budget: row.try_get("", "thinking_budget")?,
      answer_tokens: row.try_get("", "answer_tokens")?,
      advisor: text("advisor")?,
      subagent_model: text("subagent_model")?,
      enabled: row.try_get::<i64>("", "enabled")? != 0,
      keeps_cache: row.try_get::<i64>("", "keeps_cache")? != 0,
      place: text("place")?,
      rest: row.try_get::<i64>("", "rest")? != 0,
      peak_rest: row.try_get::<i64>("", "peak_rest")? != 0,
      peak_work_until: row.try_get("", "peak_work_until")?,
      place_use: row.try_get::<i64>("", "place_use")? != 0,
      declared: row.try_get::<i64>("", "declared")? != 0,
      declared_by: text("declared_by")?,
      editable: row.try_get::<i64>("", "editable")? != 0,
      fixed: list(row, "fixed")?.unwrap_or_default(),
      locked: row.try_get::<i64>("", "locked")? != 0,
      withdrawn: row.try_get::<i64>("", "withdrawn")? != 0,
      declared_from: text("declared_from")?,
      copied_from: text("copied_from")?,
      sessions: Sessions::of(&row.try_get::<String>("", "sessions")?).unwrap_or_default(),
      fold_ratio: row.try_get("", "fold_ratio")?,
      prompt: text("prompt")?,
      provider_prompts: row
        .try_get::<Option<String>>("", "provider_prompts")?
        .and_then(|kept| serde_json::from_str(&kept).ok())
        .unwrap_or_default(),
      bundles: list(row, "bundles")?,
      skills: list(row, "skills")?,
      mcp_off: list(row, "mcp_off")?.unwrap_or_default(),
      added_at: row.try_get("", "added_at")?,
      owner_account: row.try_get("", "owner_account")?,
      owner_unit: row.try_get("", "owner_unit")?,
      home_node: row.try_get("", "home_node")?,
      follows_asker: row.try_get::<Option<i64>>("", "follows_asker")?.map(|on| on != 0),
      fallbacks: row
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
      overrides: list(row, "overrides")?.unwrap_or_default(),
      ending: row.try_get::<i64>("", "ending")? != 0,
    })
  }

  /// The groups of a declaration's settings its people may not change on the agents given of it: those it names,
  /// else every group where it is not editable, else none.
  pub fn fixed_groups(&self) -> Vec<Group> {
    if self.editable {
      return Vec::new();
    }

    let named: Vec<Group> = self.fixed.iter().filter_map(|word| Group::named(word)).collect();

    if named.is_empty() { Group::ALL.to_vec() } else { named }
  }

  /// A declaration's fixed groups set: editable where it holds none fixed.
  pub fn set_fixed(&mut self, groups: &[Group]) {
    self.editable = groups.is_empty();
    self.fixed = Group::ALL
      .iter()
      .filter(|group| groups.contains(group))
      .map(|group| group.word().to_owned())
      .collect();
  }

  /// The place its name is told apart and it is counted in: its project's, else the global place, a seat of no
  /// place counted with it (docs/role-agents.md, 「The place a seat belongs to」).
  pub fn counted_place(&self) -> &str {
    self.place.as_deref().unwrap_or(crate::queue::GLOBAL_PLACE)
  }

  /// The name it is shown by: its label, else its key.
  pub fn shown(&self) -> &str {
    self.label.as_deref().unwrap_or(&self.name)
  }

  /// Every road a run of it may go out on, in the order they are asked (docs/role-agents.md, 「An agent's roads」):
  /// its first road, kept on its row, then the rest; none where it holds no road and follows its asker.
  pub fn roads(&self) -> Vec<Entry> {
    self.entry().into_iter().chain(self.fallbacks.iter().cloned()).collect()
  }

  /// The position by rank in `roads` of the road it runs on now: the first where its row marks none its list
  /// holds.
  pub fn in_use(&self) -> usize {
    self
      .road_in_use
      .as_ref()
      .and_then(|mark| self.roads().iter().position(|road| mark.names(road)))
      .unwrap_or(0)
  }

  /// Every road of its list as a run walks them: the one in use, then those after it, then those before it.
  pub fn walk(&self) -> Vec<Entry> {
    let mut roads = self.roads();
    let at = self.in_use();

    roads.rotate_left(at);

    roads
  }

  /// The road it runs on now, none where it follows its asker.
  pub fn road(&self) -> Option<Entry> {
    self.walk().into_iter().next()
  }

  /// The road its runs go out on, none where it follows the supervisor that asks it.
  pub fn entry(&self) -> Option<Entry> {
    Some(Entry {
      provider: self.provider.clone()?,
      account: self.account.clone(),
      model: self.model.clone()?,
      effort: self.effort.clone(),
      thinking: self.thinking.clone(),
      thinking_budget: self.thinking_budget,
      answer_tokens: self.answer_tokens,
      advisor: self.advisor.clone(),
      subagent_model: self.subagent_model.clone(),
    })
  }

  /// Whether a run of it a supervisor asks goes out on that supervisor's road (docs/role-agents.md, 「An agent
  /// that follows its asker」): an agent that names no road always does, and one that names a road does where its
  /// own setting says so, else where its role's, `role_follows`, does.
  pub fn follows(&self, role_follows: bool) -> bool {
    self.entry().is_none() || self.follows_asker.unwrap_or(role_follows)
  }

  /// Whether its road is this provider and model.
  pub fn on(&self, provider: &str, model: &str) -> bool {
    self.provider.as_deref() == Some(provider) && self.model.as_deref() == Some(model)
  }

  /// Whether any road of it, its first or a fallback, is this provider and model.
  pub fn holds(&self, provider: &str, model: &str) -> bool {
    self.roads().iter().any(|road| road.provider == provider && road.model == model)
  }

  /// Whether it may carry a run whose checkout stands on `node`, none for a checkout on this machine: an agent
  /// that names a home of another node may not, and one that names none may stand wherever its run is placed
  /// (docs/role-agents.md, 「What an agent is」).
  pub fn stands_on(&self, node: Option<&str>) -> bool {
    match (node, self.home_node.as_deref()) {
      (Some(node), Some(home)) => home == node,
      _ => true,
    }
  }

  /// Whether its road runs the model an item's `model` label names (docs/repositories.md, 「An agent an item
  /// names」): the label is its model as the road names it, or its provider and model as `<provider>/<model>`.
  /// A model's own name may hold a `/`, so the whole label is matched as a model before it is split.
  pub fn runs(&self, named: &str) -> bool {
    let (Some(provider), Some(model)) = (self.provider.as_deref(), self.model.as_deref()) else {
      return false;
    };

    model == named || named.split_once('/') == Some((provider, model))
  }

  /// The logins its runs walk: its owner's, a unit's or a person's, none where it names no owner.
  pub fn carrying(&self) -> crate::control::claude_accounts::Carrying {
    crate::control::claude_accounts::Carrying::of_owner(self.owner_account, self.owner_unit)
  }

  /// Whether the account may take this seat at all: filed under it. A row filed under a unit is a declaration,
  /// which no run takes (docs/role-agents.md, 「The agents an account is given」). The account is its id in digits
  /// as the slot's line holds it, none for the deployment's own, which takes the platform's seats alone.
  pub fn may_take(&self, account: Option<&str>) -> bool {
    match (self.owner_account, self.owner_unit) {
      (Some(owner), _) => Some(owner.to_string().as_str()) == account,
      (None, Some(_)) => false,
      (None, None) => account.is_none(),
    }
  }

  /// Whether a job's launch may seat it (docs/role-agents.md, 「Which agent a run takes」): a seat its launcher's
  /// account may take, and never a declaration.
  fn launch_may_take(&self, launcher: &Launcher) -> bool {
    !self.declared && self.may_take(launcher.account.map(|owner| owner.to_string()).as_deref())
  }

  /// Why a run of it may not do its work in this machine's own space, the platform's, where nothing places it on a
  /// node its owner owns: an agent of a unit, or of an account the relations do not answer `admin` on the platform
  /// (`platform_owner`); none for an agent of no account or of such an administrator's (docs/role-agents.md, 「What an
  /// agent is」).
  pub fn foreign_here(&self, platform_owner: bool) -> Option<String> {
    let whose = match (self.owner_account, self.owner_unit) {
      (_, Some(unit)) => format!("unit {unit}"),
      (Some(account), None) if !platform_owner => format!("account {account}"),
      _ => return None,
    };

    Some(format!(
      "foreign-machine: the agent {} of {whose} has no node its owner owns to do its work on, and this machine's \
       own space is the platform's; give the agent a home node of its owner's",
      self.name
    ))
  }

  /// Whether it is a candidate for an item naming this model in this role, for this launcher: switched on, of
  /// the role, on a road that runs the model, and a seat the launch may take (docs/role-agents.md, 「Which agent
  /// a run takes」).
  pub fn candidate_for(&self, role: &str, model: &str, launcher: &Launcher) -> bool {
    self.role == role && self.runs(model) && self.untaken_for(role, model, launcher).is_none()
  }

  /// Why this seat takes no run that names no agent: it belongs to another place than the one the run is for,
  /// or to no place at all. None where it stands in the place the run is for (docs/role-agents.md, 「The place
  /// a seat belongs to」, 「Which agent a run takes」). Every path that lets in a run naming no agent — the
  /// role's line, a start naming no seat, the candidates an item's `model` label is read from — asks this and
  /// no other, so a run of one place never reaches another place's seat.
  pub fn closed_to_unnamed(&self, for_place: &str) -> Option<String> {
    match self.place {
      None => Some("of no place, so it takes only the runs that name it".to_owned()),
      Some(_) => self.of_another_place(for_place),
    }
  }

  /// Why a run of `for_place` is none of this seat's however it is named: it belongs to another place. None for a
  /// seat of that place or of no place.
  fn of_another_place(&self, for_place: &str) -> Option<String> {
    let place = self.place.as_deref().filter(|place| *place != for_place)?;

    Some(format!("of the place {place}, which takes no run of {for_place}"))
  }

  /// Whether this seat takes a run that names no agent, judged by `closed_to_unnamed`.
  pub fn open_to_unnamed(&self, for_place: &str) -> bool {
    self.closed_to_unnamed(for_place).is_none()
  }

  /// Why an agent of the role on the model is no candidate for this launcher, none where it is one or where it
  /// is of another role or road, which the refusal names apart.
  pub fn untaken_for(&self, role: &str, model: &str, launcher: &Launcher) -> Option<String> {
    if self.role != role || !self.runs(model) {
      return None;
    }
    if !self.enabled {
      return Some("switched off".to_owned());
    }
    if let Some(why) = self.closed_to_unnamed(launcher.run_place()) {
      return Some(why);
    }
    if self.launch_may_take(launcher) {
      return None;
    }

    Some(self.seat_closed_to(launcher))
  }

  // Why the launcher may not take this seat, said of whose seat it is.
  fn seat_closed_to(&self, launcher: &Launcher) -> String {
    if self.declared {
      return "a declaration the agents people are given are made from, which takes no run".to_owned();
    }

    let launching = match launcher.account {
      Some(account) => format!("a launch of account {account}"),
      None => "the deployment's own launch, of no account,".to_owned(),
    };

    match (self.owner_account, self.owner_unit) {
      (Some(account), _) => format!("filed under account {account}, which {launching} may not take"),
      (None, Some(unit)) => {
        format!("filed under unit {unit}, outside the path {launching} may take seats on")
      }
      (None, None) => format!("the deployment's own seat, which {launching} may not take"),
    }
  }
}

/// Whom a run of a role is for, which says the seats it may be let in on: the account it is for, the node it runs on
/// where it stands on one, and the place it serves (docs/role-agents.md, 「Which agent a run takes」).
#[derive(Clone, Debug)]
pub struct Taker {
  pub account: Option<String>,
  pub node: Option<String>,
  pub place: String,
}

impl Taker {
  /// A run of this account, the deployment's own where none, on no node of its own, for the global place.
  pub fn of_account(account: Option<String>) -> Self {
    Self {
      account,
      node: None,
      place: crate::queue::GLOBAL_PLACE.to_owned(),
    }
  }
}

/// An agent a launch may seat. Only its launcher's seat judgement makes one, `Launcher::seat` for an agent named
/// and `Launcher::candidates` for a model, so every run that takes an agent has passed that one judgement
/// (docs/role-agents.md, 「Which agent a run takes」).
#[derive(Clone, Debug)]
pub struct Seated(RoleAgent);

impl Seated {
  /// The agent seated.
  pub fn into_agent(self) -> RoleAgent {
    self.0
  }
}

impl std::ops::Deref for Seated {
  type Target = RoleAgent;

  fn deref(&self) -> &RoleAgent {
    &self.0
  }
}

/// What an item's labels seat its job on, for one launcher: the agent its `agent` label names, which stands over
/// a `model` label, the candidates of its role for the model its `model` label names, or, where it names neither,
/// the free agents of the role the stage runs as.
pub enum ItemSeats {
  Named(Box<Seated>),
  Model {
    model: String,
    candidates: Vec<Seated>,
  },
  Role {
    candidates: Vec<Seated>,
  },
}

/// Why an item's labels seat nothing: they name neither an agent nor a model, the agent they name is none the
/// agency registers, or it stands on a seat the launch may not take, said with whose seat it is.
pub enum Unseated {
  Unnamed,
  Unknown(String),
  Refused {
    agent: String,
    why: String,
  },
  /// A label two or more agents the launch may take read alike, each by its key.
  Ambiguous {
    label: String,
    keys: Vec<String>,
  },
}

impl Unseated {
  /// The refusal's code and sentence, the item called `item` in it; none for an item naming nothing, whose
  /// sentence each caller words.
  pub fn refusal(&self, item: &str) -> Option<(&'static str, String)> {
    match self {
      Self::Unnamed => None,
      Self::Unknown(name) => Some((
        "unknown-agent",
        format!("{item} names agent={name}, which is no agent the agency registers"),
      )),
      Self::Refused { agent, why } => {
        Some(("seat-refused", format!("{item} names agent={agent}, whose seat is {why}")))
      }
      Self::Ambiguous { label, keys } => Some((
        "agent-ambiguous",
        format!(
          "{item} names agent={label}, which {} agents it may take read alike: {}; name one by its key",
          keys.len(),
          keys.join(", ")
        ),
      )),
    }
  }
}

/// The one way a run takes an agent from what its item names (docs/role-agents.md, 「Which agent a run takes」):
/// `agent` and `model` as the item's labels name them, `auto` and blank read as none, for the role it runs as,
/// a launch of `account` and a run of `for_place` — the place its item stands in. A named agent is seated only
/// on a seat the launch may take and of no other place, a key of another place's seat read as its copy in this
/// one; a model's candidates are those the launch may take in the run's place, possibly
/// none. An item naming neither takes a free agent of `role`; an agent that names
/// no road of its own is one of them only where `follow` says the supervisor that ordered the job names a road
/// for it to follow.
pub async fn item_seats(
  ground: &crate::places::Ground,
  agent: Option<&str>,
  model: Option<&str>,
  role: &str,
  account: Option<i64>,
  for_place: &str,
  follow: bool,
) -> Result<Result<ItemSeats, Unseated>, Fault> {
  if let Some(name) = agent {
    if let Some(held) = named(&ground.db, name).await? {
      let launcher = Launcher::of(ground, account).await?.for_place(for_place);

      let copy = match held.of_another_place(launcher.run_place()) {
        Some(_) => standing_copy(&ground.db, &held.name, launcher.run_place()).await?,
        None => None,
      };
      let held = copy.filter(|copy| launcher.may_seat(copy)).unwrap_or(held);

      return Ok(launcher.seat(held).map(|seated| ItemSeats::Named(Box::new(seated))));
    }

    // No key: a label, read among the agents whose seats this launch may take, case aside.
    let held = every(&ground.db).await?;
    let launcher = Launcher::of(ground, account).await?.for_place(for_place);
    let wanted = name.to_lowercase();
    let mut alike: Vec<RoleAgent> = held
      .into_iter()
      .filter(|agent| agent.label.as_deref().is_some_and(|label| label.to_lowercase() == wanted))
      .filter(|agent| launcher.may_seat(agent))
      .collect();

    // The seats of the launch's own place first: a copy keeps the label of the seat it was made of.
    if alike.iter().any(|agent| agent.counted_place() == launcher.run_place()) {
      alike.retain(|agent| agent.counted_place() == launcher.run_place());
    }

    return Ok(match alike.len() {
      0 => Err(Unseated::Unknown(name.to_owned())),
      1 => launcher.seat(alike.remove(0)).map(|seated| ItemSeats::Named(Box::new(seated))),
      _ => Err(Unseated::Ambiguous {
        label: name.to_owned(),
        keys: alike.into_iter().map(|agent| agent.name).collect(),
      }),
    });
  }

  let held = of_role(&ground.db, role).await?;
  let launcher = Launcher::of(ground, account).await?.for_place(for_place);
  let Some(model) = model else {
    let candidates = held
      .into_iter()
      .filter(|agent| agent.enabled)
      .filter(|agent| launcher.may_seat(agent))
      .filter(|agent| agent.open_to_unnamed(launcher.run_place()))
      .filter(|agent| agent.entry().is_some() || follow)
      .map(Seated)
      .collect();

    return Ok(Ok(ItemSeats::Role { candidates }));
  };

  Ok(Ok(ItemSeats::Model {
    model: model.to_owned(),
    candidates: launcher.candidates(held, role, model),
  }))
}

/// Who launches a job, as the seats its launch may take are judged (docs/role-agents.md, 「Which agent a run
/// takes」): the launching supervisor's account, none for the deployment's own; and the place the launch is for,
/// whose seats a run of it naming no agent takes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launcher {
  pub account: Option<i64>,
  /// The place the launch is for, none for the global one (docs/role-agents.md, 「The place a seat belongs
  /// to」): an item's launch is for the place its item stands in, and every other run for the global place.
  pub run_place: Option<String>,
}

impl Launcher {
  /// The launcher of this account, for the global place.
  pub async fn of(_ground: &crate::places::Ground, account: Option<i64>) -> Result<Self, Fault> {
    Ok(Self {
      account,
      run_place: None,
    })
  }

  /// The same launcher for a run of one place: the item's `queue` for an item's launch, and every launch that
  /// carries no item the global place.
  pub fn for_place(mut self, place: &str) -> Self {
    self.run_place = (place != crate::queue::GLOBAL_PLACE).then(|| place.to_owned());

    self
  }

  /// The place whose seats an unnamed run of this launch takes.
  pub fn run_place(&self) -> &str {
    self.run_place.as_deref().unwrap_or(crate::queue::GLOBAL_PLACE)
  }

  /// The agent seated where this launch may take its seat and it is of the run's place or of none, whatever else
  /// it is: one named runs alone may take, or switched off, is seated all the same, a run naming it being what
  /// takes it; else why not.
  pub fn seat(&self, agent: RoleAgent) -> Result<Seated, Unseated> {
    let why = if agent.launch_may_take(self) {
      agent.of_another_place(self.run_place())
    } else {
      Some(agent.seat_closed_to(self))
    };

    match why {
      None => Ok(Seated(agent)),
      Some(why) => Err(Unseated::Refused {
        agent: agent.name,
        why,
      }),
    }
  }

  /// The candidates among `agents` for an item naming `model` in `role`, by name as they are handed.
  pub fn candidates(&self, agents: Vec<RoleAgent>, role: &str, model: &str) -> Vec<Seated> {
    agents
      .into_iter()
      .filter(|agent| agent.candidate_for(role, model, self))
      .map(Seated)
      .collect()
  }

  /// Whether this launch may take the agent's seat, as the queue's standing reads the agents a launch could
  /// take without seating any.
  pub fn may_seat(&self, agent: &RoleAgent) -> bool {
    agent.launch_may_take(self)
  }
}

/// A role's agents with their roads, as a refusal for a model none of them runs names them: one an agent, its
/// road, and whether it is switched off.
pub fn roads_held(role: &str, agents: &[RoleAgent]) -> String {
  let lines: Vec<String> = agents
    .iter()
    .filter(|agent| agent.role == role)
    .map(|agent| {
      let road = match (&agent.provider, &agent.model) {
        (Some(provider), Some(model)) => format!("{provider}/{model}"),
        _ => "the asking supervisor's road".to_owned(),
      };
      let off = if agent.enabled { "" } else { ", switched off" };

      format!("- {}: {road}{off}", agent.name)
    })
    .collect();

  if lines.is_empty() {
    format!("(the {role} role holds no agent)")
  } else {
    lines.join("\n")
  }
}

/// The agents of a role on a model that a launch of this account for this place may not take, a line each with
/// why, as a refusal with no candidate names them; empty where no agent of the role runs the model at all
/// (docs/repositories.md, 「An agent an item names」).
pub async fn untaken(
  ground: &crate::places::Ground,
  role: &str,
  model: &str,
  account: Option<i64>,
  for_place: &str,
) -> Result<String, Fault> {
  let held = of_role(&ground.db, role).await?;
  let launcher = Launcher::of(ground, account).await?.for_place(for_place);
  let lines: Vec<String> = held
    .iter()
    .filter_map(|agent| {
      let why = agent.untaken_for(role, model, &launcher)?;
      let road = match (&agent.provider, &agent.model) {
        (Some(provider), Some(model)) => format!("{provider}/{model}"),
        _ => "the asking supervisor's road".to_owned(),
      };

      Some(format!("- {}: {road}, {why}", agent.name))
    })
    .collect();

  Ok(lines.join("\n"))
}

/// Every agent the store holds, by role and then by name: its seats, never a declaration, which no run takes.
pub async fn every<C: ConnectionTrait>(db: &C) -> Result<Vec<RoleAgent>, Fault> {
  all(
    db,
    r#"SELECT * FROM "role_agents" WHERE "declared" = 0 ORDER BY "role", "name""#,
    vec![],
  )
  .await?
  .iter()
  .map(RoleAgent::of)
  .collect()
}

/// A role's agents, by name: they stand in no order of priority, and a run naming no agent takes any that is free.
pub async fn of_role<C: ConnectionTrait>(db: &C, role: &str) -> Result<Vec<RoleAgent>, Fault> {
  all(
    db,
    r#"SELECT * FROM "role_agents" WHERE "role" = $1 AND "declared" = 0 ORDER BY "name""#,
    vec![role.into()],
  )
  .await?
  .iter()
  .map(RoleAgent::of)
  .collect()
}

/// Every declaration the store holds that belongs to a link, by role and then by name: the settings and the road the
/// agents people are given start from (docs/role-agents.md, 「What an agent is」). A declaration a service brought
/// is no link's and stands in `service_declarations`.
pub async fn declarations<C: ConnectionTrait>(db: &C) -> Result<Vec<RoleAgent>, Fault> {
  all(
    db,
    r#"SELECT * FROM "role_agents" WHERE "declared" = 1 AND "declared_by" IS NULL ORDER BY "role", "name""#,
    vec![],
  )
  .await?
  .iter()
  .map(RoleAgent::of)
  .collect()
}

/// The declarations the service `declared_by` brought, by name.
pub async fn service_declarations<C: ConnectionTrait>(
  db: &C,
  declared_by: &str,
) -> Result<Vec<RoleAgent>, Fault> {
  all(
    db,
    r#"SELECT * FROM "role_agents" WHERE "declared" = 1 AND "declared_by" = $1 ORDER BY "name""#,
    vec![declared_by.into()],
  )
  .await?
  .iter()
  .map(RoleAgent::of)
  .collect()
}

/// The seats given of the declaration `declaration`, by name.
pub async fn given_of<C: ConnectionTrait>(db: &C, declaration: &str) -> Result<Vec<RoleAgent>, Fault> {
  all(
    db,
    r#"SELECT * FROM "role_agents" WHERE "declared_from" = $1 AND "declared" = 0 ORDER BY "name""#,
    vec![declaration.into()],
  )
  .await?
  .iter()
  .map(RoleAgent::of)
  .collect()
}

/// The agent of this name, where the store holds one.
/// The logins a run of the agent named walks: its seat's owner's where it is a seat, its supervisor's owner's where it is
/// a supervisor, none where it is neither or names no owner.
pub async fn carrying_of<C: ConnectionTrait>(
  db: &C,
  name: &str,
) -> crate::control::claude_accounts::Carrying {
  use crate::control::claude_accounts::Carrying;

  if let Ok(Some(agent)) = named(db, name).await {
    return agent.carrying();
  }

  match crate::supervisors::named(db, name).await {
    Ok(Some(supervisor)) => Carrying::of_owner(supervisor.owner_account, None),
    _ => Carrying::Nobody,
  }
}

pub async fn named<C: ConnectionTrait>(db: &C, name: &str) -> Result<Option<RoleAgent>, Fault> {
  one(db, r#"SELECT * FROM "role_agents" WHERE "name" = $1"#, vec![name.into()])
    .await?
    .as_ref()
    .map(RoleAgent::of)
    .transpose()
}

/// Another agent of the same owner and place that reads alike with `agent`: shown by the name `agent` is shown by,
/// keyed by it, or shown by `agent`'s key; none where no other does (docs/role-agents.md, 「What an agent row
/// holds」). Names are told apart as a person reads them, case aside.
pub async fn shown_twin<C: ConnectionTrait>(db: &C, agent: &RoleAgent) -> Result<Option<RoleAgent>, Fault> {
  let (shown, key) = (agent.shown().to_lowercase(), agent.name.to_lowercase());

  Ok(every(db).await?.into_iter().find(|other| {
    let other_shown = other.shown().to_lowercase();

    other.name != agent.name
      && other.owner_account == agent.owner_account
      && other.owner_unit == agent.owner_unit
      && other.counted_place() == agent.counted_place()
      && (other_shown == shown || other.name.to_lowercase() == shown || other_shown == key)
  }))
}

/// The platform's declaration of the role that is on, whose settings an agent of the role starts from where no
/// declaration of the person's own links stands (docs/role-agents.md, 「The agents an account is given」); none where
/// the platform declares no such agent.
pub fn declaration_of<'a>(held: &'a [RoleAgent], role: &str) -> Option<&'a RoleAgent> {
  held.iter().find(|agent| {
    agent.role == role
      && agent.declared
      && agent.declared_by.is_none()
      && agent.enabled
      && agent.owner_unit.is_none()
  })
}

/// The name an agent added with none is given, numbered among its owner's own agents of the role alone: a person's
/// as a seat of theirs is named, their role and their mark (docs/role-agents.md, 「What an agent is」), and the
/// platform's its role and the first number no agent of the role holds.
pub async fn next_name<C: ConnectionTrait>(
  db: &C,
  role: &str,
  owner_account: Option<i64>,
) -> Result<String, Fault> {
  let held: Vec<String> = every(db).await?.into_iter().map(|agent| agent.name).collect();

  Ok(free_name(role, owner_account, &held))
}

/// The first name `next_name` gives that none of `held` holds.
pub fn free_name(role: &str, owner_account: Option<i64>, held: &[String]) -> String {
  let named = |index: usize| match owner_account {
    Some(account) => crate::organisation::composition::seat_name(role, account, index),
    None => format!("{role}-{:02}", index + 1),
  };

  (0..).map(named).find(|name| !held.contains(name)).unwrap_or_else(|| named(0))
}

// A list as a row keeps it, none where the agent sets none.
fn kept(list: &Option<Vec<String>>) -> Option<String> {
  list
    .as_ref()
    .map(|list| serde_json::to_string(list).unwrap_or_else(|_| "[]".to_owned()))
}

/// What keeps an agent from being written alone.
#[derive(Debug)]
pub enum Clash {
  /// An add whose key another agent took.
  Named,
  /// Another agent of the same owner reads alike with it.
  Shown(Box<RoleAgent>),
}

/// The agent checked and written as one step (docs/role-agents.md, 「Every write of an agent row is checked and
/// written as one step」): inside one transaction holding the store's lock on agent rows, an add (`fresh`) is
/// refused where its key is taken and any write where another agent of its owner reads alike with it, so two
/// writes arriving at once are judged one after the other. Nothing is written on a clash.
pub async fn write_alone<C: ConnectionTrait + TransactionTrait>(
  db: &C,
  agent: &RoleAgent,
  fresh: bool,
) -> Result<Result<(), Clash>, Fault> {
  let transaction = db.begin().await?;

  run(&transaction, r#"SELECT pg_advisory_xact_lock(hashtext('role_agents'))"#, vec![]).await?;

  if fresh && named(&transaction, &agent.name).await?.is_some() {
    return Ok(Err(Clash::Named));
  }

  if let Some(twin) = shown_twin(&transaction, agent).await? {
    return Ok(Err(Clash::Shown(Box::new(twin))));
  }

  write(&transaction, agent).await?;
  transaction.commit().await?;

  Ok(Ok(()))
}

/// The copy of the seat `source` that stands in `place`, ending ones aside.
async fn standing_copy<C: ConnectionTrait>(
  db: &C,
  source: &str,
  place: &str,
) -> Result<Option<RoleAgent>, Fault> {
  one(
    db,
    r#"SELECT * FROM "role_agents"
       WHERE "copied_from" = $1 AND "place" = $2 AND "ending" = 0 ORDER BY "added_at" LIMIT 1"#,
    vec![source.into(), place.into()],
  )
  .await?
  .as_ref()
  .map(RoleAgent::of)
  .transpose()
}

/// The seat `source` stands as in `place` (docs/role-agents.md, 「A seat copied into a place」), and whether it was
/// made now: the copy of it already there, else one of its whole row and every road under the same owner, checked
/// and written as one step. A copy keeps its source's label unless an agent of that place already reads alike, and
/// an agent that reads alike with it under its role's too refuses it.
pub async fn copy_alone<C: ConnectionTrait + TransactionTrait>(
  db: &C,
  source: &RoleAgent,
  place: &str,
) -> Result<Result<(RoleAgent, bool), Box<RoleAgent>>, Fault> {
  let transaction = db.begin().await?;

  run(&transaction, r#"SELECT pg_advisory_xact_lock(hashtext('role_agents'))"#, vec![]).await?;

  if let Some(copy) = standing_copy(&transaction, &source.name, place).await? {
    return Ok(Ok((copy, false)));
  }

  let mut held = all(&transaction, r#"SELECT "name" FROM "role_agents""#, vec![])
    .await?
    .iter()
    .map(|row| row.try_get::<String>("", "name").map_err(Fault::from))
    .collect::<Result<Vec<String>, Fault>>()?;

  // The names a person's own set is numbered by stay free for it: a seat supplied to them is found by its name.
  if let Some(account) = source.owner_account {
    held.extend(
      (0..policy::organisation::ORGANISATION.own_agents.most_agents)
        .map(|index| crate::organisation::composition::seat_name(&source.role, account, index)),
    );
  }

  let mut copy = RoleAgent {
    name: free_name(&source.role, source.owner_account, &held),
    place: Some(place.to_owned()),
    copied_from: Some(source.name.clone()),
    declared_from: None,
    declared_by: None,
    withdrawn: false,
    added_at: crate::now_ms(),
    peak_work_until: None,
    road_in_use: None,
    overrides: Vec::new(),
    ending: false,
    ..source.clone()
  };

  if let Some(twin) = label_fitted(&transaction, &mut copy).await? {
    return Ok(Err(Box::new(twin)));
  }

  write(&transaction, &copy).await?;

  let copy = named(&transaction, &copy.name).await?.unwrap_or(copy);

  transaction.commit().await?;

  Ok(Ok((copy, true)))
}

/// The refusal of switching a copy on while its source's place use is off (docs/role-agents.md, 「A seat copied
/// into a place」), none for any other agent.
pub async fn place_use_refused<C: ConnectionTrait>(
  db: &C,
  agent: &RoleAgent,
) -> Result<Option<crate::control::Refused>, Fault> {
  let Some(source) = agent.copied_from.as_deref() else {
    return Ok(None);
  };

  if agent.ending {
    return Ok(Some(
      crate::control::Refused::new(
        axum::http::StatusCode::CONFLICT,
        format!(
          "The agent {} is a copy of {source} that is gone; it is removed once its work ends.",
          agent.name
        ),
      )
      .with_code("source-removed"),
    ));
  }

  let Some(source) = named(db, source).await? else {
    return Ok(None);
  };

  if source.place_use {
    return Ok(None);
  }

  Ok(Some(
    crate::control::Refused::new(
      axum::http::StatusCode::CONFLICT,
      format!(
        "The agent {} is a copy of {}, whose place use is off; switch place use on before switching the copy on.",
        agent.name, source.name
      ),
    )
    .with_code("place-use-off"),
  ))
}

/// The label an agent written with none is given (docs/role-agents.md, 「What an agent row holds」): its role's label,
/// numbered from 2 past every name another agent of the same owner and place is shown or keyed by, case aside. A role's
/// label is never empty (docs/agent-roles.md, 「A role's label」); an agent of a role the store does not hold is
/// refused naming that role.
pub async fn given_label<C: ConnectionTrait>(db: &C, agent: &RoleAgent) -> Result<String, Fault> {
  let role = crate::agent_roles::named(db, &agent.role)
    .await?
    .map(|role| role.label)
    .ok_or_else(|| Fault::new(crate::agent_roles::unknown(&agent.role)))?;
  let taken: Vec<String> = every(db)
    .await?
    .into_iter()
    .filter(|other| {
      other.name != agent.name
        && other.owner_account == agent.owner_account
        && other.owner_unit == agent.owner_unit
        && other.counted_place() == agent.counted_place()
    })
    .flat_map(|other| [other.shown().to_lowercase(), other.name.to_lowercase()])
    .collect();

  Ok(
    (1..)
      .map(|number| if number == 1 { role.clone() } else { format!("{role} {number}") })
      .find(|label| {
        !taken.contains(&label.to_lowercase()) && label.to_lowercase() != agent.name.to_lowercase()
      })
      .unwrap_or(role),
  )
}

/// The settings a copy follows its source in, by the names `overrides` holds them under (docs/role-agents.md, 「A
/// seat copied into a place」).
pub const FOLLOWED: [&str; 14] = [
  "label",
  "homeNode",
  "roads",
  "followsAsker",
  "enabled",
  "peakRest",
  "prompt",
  "providerPrompts",
  "bundles",
  "skills",
  "mcpOff",
  "keepsCache",
  "sessions",
  "foldRatio",
];

impl RoleAgent {
  /// Whether this copy holds `setting` as its project's own.
  pub fn overrides_setting(&self, setting: &str) -> bool {
    self.overrides.iter().any(|held| held == setting)
  }

  /// Whether `source` is the seat this copy stands as: the one it was copied of, under the same owner.
  pub fn copy_of(&self, source: &RoleAgent) -> bool {
    self.copied_from.as_deref() == Some(source.name.as_str())
      && self.owner_account == source.owner_account
      && self.owner_unit == source.owner_unit
  }

  /// This copy with every setting it does not hold as its own laid to `source`'s value, and its switch set as
  /// the rules read it: off where it is ending, off where the source's place use is off (the mark of a copy
  /// switched on by itself is dropped there and a mark of one switched off stays), its own where it holds the
  /// switch, else the source's.
  pub fn follow(&mut self, source: &RoleAgent) {
    let own = |setting: &str| self.overrides_setting(setting);
    let (label, home, roads, asker, prompt, bundles, skills, mcp_off, cache, sessions, fold) = (
      own("label"),
      own("homeNode"),
      own("roads"),
      own("followsAsker"),
      own("prompt"),
      own("bundles"),
      own("skills"),
      own("mcpOff"),
      own("keepsCache"),
      own("sessions"),
      own("foldRatio"),
    );

    if !label {
      self.label = source.label.clone();
    }

    if !home {
      self.home_node = source.home_node.clone();
    }

    if !roads {
      self.provider = source.provider.clone();
      self.account = source.account.clone();
      self.model = source.model.clone();
      self.effort = source.effort.clone();
      self.thinking = source.thinking.clone();
      self.thinking_budget = source.thinking_budget;
      self.answer_tokens = source.answer_tokens;
      self.advisor = source.advisor.clone();
      self.subagent_model = source.subagent_model.clone();
      self.fallbacks = source.fallbacks.clone();
    }

    if !asker {
      self.follows_asker = source.follows_asker;
    }

    if !self.overrides_setting("peakRest") {
      self.peak_rest = source.peak_rest;
    }

    if !self.peak_rest {
      self.peak_work_until = None;
    }

    if !prompt {
      self.prompt = source.prompt.clone();
    }

    if !self.overrides_setting("providerPrompts") {
      self.provider_prompts = source.provider_prompts.clone();
    }

    if !bundles {
      self.bundles = source.bundles.clone();
    }

    if !skills {
      self.skills = source.skills.clone();
    }

    if !mcp_off {
      self.mcp_off = source.mcp_off.clone();
    }

    if !cache {
      self.keeps_cache = source.keeps_cache;
    }

    if !sessions {
      self.sessions = source.sessions;
    }

    if !fold {
      self.fold_ratio = source.fold_ratio;
    }

    if self.ending {
      self.enabled = false;
    } else if !source.place_use {
      if self.enabled_overridden_on() {
        self.overrides.retain(|held| held != "enabled");
      }

      self.enabled = false;
    } else if !self.overrides_setting("enabled") {
      self.enabled = source.enabled;
    }
  }

  /// The settings this agent holds differently from `before`, by the names `overrides` holds them under.
  pub fn changed_from(&self, before: &RoleAgent) -> Vec<&'static str> {
    let list = |list: &Option<Vec<String>>| list.clone().unwrap_or_default();
    let roads = |agent: &RoleAgent| {
      (
        agent.provider.clone(),
        agent.account.clone(),
        agent.model.clone(),
        agent.effort.clone(),
        agent.thinking.clone(),
        agent.thinking_budget,
        agent.answer_tokens,
        agent.advisor.clone(),
        agent.subagent_model.clone(),
        agent.fallbacks.clone(),
      )
    };

    [
      ("label", self.label != before.label),
      ("homeNode", self.home_node != before.home_node),
      ("roads", roads(self) != roads(before)),
      ("followsAsker", self.follows_asker != before.follows_asker),
      ("enabled", self.enabled != before.enabled),
      ("peakRest", self.peak_rest != before.peak_rest),
      ("prompt", self.prompt != before.prompt),
      ("providerPrompts", self.provider_prompts != before.provider_prompts),
      ("bundles", list(&self.bundles) != list(&before.bundles)),
      ("skills", self.skills != before.skills),
      ("mcpOff", self.mcp_off != before.mcp_off),
      ("keepsCache", self.keeps_cache != before.keeps_cache),
      ("sessions", self.sessions != before.sessions),
      ("foldRatio", self.fold_ratio != before.fold_ratio),
    ]
    .into_iter()
    .filter_map(|(setting, changed)| changed.then_some(setting))
    .collect()
  }

  /// Where this agent is a copy, the settings it holds differently from `before` added to those its project holds
  /// as its own.
  pub fn hold_changes(&mut self, before: &RoleAgent) {
    if self.copied_from.is_none() {
      return;
    }

    for setting in self.changed_from(before) {
      if !self.overrides_setting(setting) {
        self.overrides.push(setting.to_owned());
      }
    }
  }

  // Whether the copy holds its switch as its own and has it on.
  fn enabled_overridden_on(&self) -> bool {
    self.overrides_setting("enabled") && self.enabled
  }
}

/// The agents that are copies of `source` and not ending, in the order they were made.
async fn live_copies<C: ConnectionTrait>(db: &C, source: &RoleAgent) -> Result<Vec<RoleAgent>, Fault> {
  Ok(
    all(
      db,
      r#"SELECT * FROM "role_agents" WHERE "copied_from" = $1 AND "ending" = 0 ORDER BY "added_at", "name""#,
      vec![source.name.clone().into()],
    )
    .await?
    .iter()
    .map(RoleAgent::of)
    .collect::<Result<Vec<_>, Fault>>()?
    .into_iter()
    .filter(|copy| copy.copy_of(source))
    .collect(),
  )
}

/// A copy's shown name where another agent of its place reads alike with it: its role's name stands for it, and the
/// agent that reads alike with that too, none where none does.
pub async fn label_fitted<C: ConnectionTrait>(
  db: &C,
  copy: &mut RoleAgent,
) -> Result<Option<RoleAgent>, Fault> {
  if shown_twin(db, copy).await?.is_some() {
    copy.label = None;
  }

  shown_twin(db, copy).await
}

/// The agent written whole, and with it what follows it (docs/role-agents.md, 「A seat copied into a place」): a copy
/// takes its source's value for every setting it does not hold as its own, and a source writes each copy of it
/// again so. Added where the store holds none of its name, and every field replaced where it holds one; one with no
/// label is given its role's (`given_label`).
pub async fn write<C: ConnectionTrait>(db: &C, agent: &RoleAgent) -> Result<(), Fault> {
  let mut agent = agent.clone();

  if let Some(source) = &agent.copied_from
    && let Some(source) = named(db, source).await?.filter(|source| agent.copy_of(source))
  {
    agent.follow(&source);
    label_fitted(db, &mut agent).await?;
  }

  store_row(db, &agent).await?;

  if agent.copied_from.is_none() && !agent.declared {
    for mut copy in live_copies(db, &agent).await? {
      copy.follow(&agent);
      label_fitted(db, &mut copy).await?;
      store_row(db, &copy).await?;
    }
  }

  Ok(())
}

async fn store_row<C: ConnectionTrait>(db: &C, agent: &RoleAgent) -> Result<(), Fault> {
  let label = match &agent.label {
    Some(label) => label.clone(),
    None => given_label(db, agent).await?,
  };
  run(
    db,
    r#"INSERT INTO "role_agents"
         ("name", "role", "provider", "model", "effort", "thinking", "answer_tokens", "enabled",
          "keeps_cache", "fold_ratio", "prompt", "bundles", "skills", "added_at", "sessions",
          "owner_account", "owner_unit", "home_node", "advisor", "follows_asker", "fallbacks", "label", "account",
          "place", "rest", "place_use", "declared", "editable", "declared_from", "fixed", "locked",
          "withdrawn", "mcp_off", "thinking_budget", "copied_from", "declared_by", "subagent_model", "road_in_use",
          "overrides", "ending", "peak_rest", "peak_work_until", "provider_prompts")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21,
         $22, $23, $24, $25, $26, $27, $28, $29, $30, $31, $32, $33, $34, $35, $36, $37, $38, $39, $40, $41, $42, $43)
       ON CONFLICT ("name") DO UPDATE SET
         "role" = excluded."role", "provider" = excluded."provider", "model" = excluded."model",
         "effort" = excluded."effort", "thinking" = excluded."thinking",
         "thinking_budget" = excluded."thinking_budget",
         "answer_tokens" = excluded."answer_tokens", "enabled" = excluded."enabled",
         "keeps_cache" = excluded."keeps_cache",
         "fold_ratio" = excluded."fold_ratio", "prompt" = excluded."prompt", "bundles" = excluded."bundles",
         "skills" = excluded."skills", "sessions" = excluded."sessions",
         "owner_account" = excluded."owner_account", "owner_unit" = excluded."owner_unit",
         "home_node" = excluded."home_node", "advisor" = excluded."advisor",
         "follows_asker" = excluded."follows_asker", "fallbacks" = excluded."fallbacks",
         "label" = excluded."label", "account" = excluded."account", "place" = excluded."place",
         "rest" = excluded."rest", "place_use" = excluded."place_use",
         "declared" = excluded."declared", "editable" = excluded."editable",
         "declared_from" = excluded."declared_from", "fixed" = excluded."fixed", "locked" = excluded."locked",
         "withdrawn" = excluded."withdrawn", "mcp_off" = excluded."mcp_off",
         "copied_from" = excluded."copied_from", "declared_by" = excluded."declared_by",
         "subagent_model" = excluded."subagent_model", "road_in_use" = excluded."road_in_use",
         "overrides" = excluded."overrides", "ending" = excluded."ending",
         "peak_rest" = excluded."peak_rest", "peak_work_until" = excluded."peak_work_until",
         "provider_prompts" = excluded."provider_prompts""#,
    vec![
      agent.name.clone().into(),
      agent.role.clone().into(),
      agent.provider.clone().into(),
      agent.model.clone().into(),
      agent.effort.clone().into(),
      agent.thinking.clone().into(),
      agent.answer_tokens.into(),
      i64::from(agent.enabled).into(),
      i64::from(agent.keeps_cache).into(),
      agent.fold_ratio.into(),
      agent.prompt.clone().into(),
      kept(&agent.bundles).into(),
      kept(&agent.skills).into(),
      agent.added_at.into(),
      agent.sessions.word().into(),
      agent.owner_account.into(),
      agent.owner_unit.into(),
      agent.home_node.clone().into(),
      agent.advisor.clone().into(),
      agent.follows_asker.map(i64::from).into(),
      serde_json::to_string(&agent.fallbacks).unwrap_or_else(|_| "[]".to_owned()).into(),
      Some(label).into(),
      agent.account.clone().into(),
      agent.place.clone().into(),
      i64::from(agent.rest).into(),
      i64::from(agent.place_use).into(),
      i64::from(agent.declared).into(),
      i64::from(agent.editable).into(),
      agent.declared_from.clone().into(),
      (!agent.fixed.is_empty()).then(|| serde_json::to_string(&agent.fixed).unwrap_or_default()).into(),
      i64::from(agent.locked).into(),
      i64::from(agent.withdrawn).into(),
      (!agent.mcp_off.is_empty()).then(|| serde_json::to_string(&agent.mcp_off).unwrap_or_default()).into(),
      agent.thinking_budget.into(),
      agent.copied_from.clone().into(),
      agent.declared_by.clone().into(),
      agent.subagent_model.clone().into(),
      agent.road_in_use.as_ref().and_then(|road| serde_json::to_string(road).ok()).into(),
      (!agent.overrides.is_empty()).then(|| serde_json::to_string(&agent.overrides).unwrap_or_default()).into(),
      i64::from(agent.ending).into(),
      i64::from(agent.peak_rest).into(),
      agent.peak_work_until.into(),
      (!agent.provider_prompts.is_empty())
        .then(|| serde_json::to_string(&agent.provider_prompts).unwrap_or_default())
        .into(),
    ],
  )
  .await?;

  Ok(())
}

/// Moves the road an agent runs on from `from`, the one its row marked when the run read it, to `to`: done
/// only where the row still marks `from`, so runs admitted together never move it back. Whether it moved.
pub async fn road_moved<C: ConnectionTrait>(
  db: &C,
  agent: &str,
  from: Option<&Road>,
  to: &Entry,
) -> Result<bool, Fault> {
  let text = |road: &Road| serde_json::to_string(road).ok();
  let moved = run(
    db,
    r#"UPDATE "role_agents" SET "road_in_use" = $1
       WHERE "name" = $2 AND "road_in_use" IS NOT DISTINCT FROM $3"#,
    vec![text(&Road::of(to)).into(), agent.into(), from.and_then(text).into()],
  )
  .await?;

  Ok(moved > 0)
}

/// A role's agents as a supervisor naming one for a job reads them (docs/repositories.md, 「An agent an item
/// names」): a line an agent, with its road, and whether it is switched off or busy now.
pub async fn listing<C: ConnectionTrait>(db: &C, role: &str) -> Result<String, Fault> {
  let busy = busy(db, role).await?;
  let lines: Vec<String> = of_role(db, role)
    .await?
    .iter()
    .map(|agent| {
      let road = match (&agent.provider, &agent.model) {
        (Some(provider), Some(model)) => {
          let effort = agent.effort.as_deref().map(|effort| format!(" at {effort}")).unwrap_or_default();

          format!("{provider}/{model}{effort}")
        }
        _ => "the asking supervisor's road".to_owned(),
      };
      let standing = if !agent.enabled {
        "switched off"
      } else if busy.contains(&agent.name) {
        "carries a run now"
      } else {
        "free"
      };

      let shown = agent.label.as_deref().map(|label| format!(" (shown as {label})")).unwrap_or_default();

      format!("- {}{shown}: {road}, {standing}", agent.name)
    })
    .collect();

  Ok(if lines.is_empty() {
    format!("(the {role} role holds no agent)")
  } else {
    lines.join("\n")
  })
}

/// The copies set right with their sources once (docs/role-agents.md, 「A seat copied into a place」), and how many it
/// removed: a copy whose source is gone, or is another owner's now, is marked ending and kept off; a copy that does
/// not stand as its source says is written again so; an ending copy that carries no work, by a slot request or a
/// seated run, is removed.
pub async fn settle_copies(ground: &crate::places::Ground) -> Result<usize, Fault> {
  let db = &ground.db;
  let transaction = db.begin().await?;

  run(&transaction, r#"SELECT pg_advisory_xact_lock(hashtext('role_agents'))"#, vec![]).await?;
  run(
    &transaction,
    r#"UPDATE "role_agents" SET "ending" = 1, "enabled" = 0
       WHERE "copied_from" IS NOT NULL AND "ending" = 0
         AND NOT EXISTS (
           SELECT 1 FROM "role_agents" "source"
           WHERE "source"."name" = "role_agents"."copied_from"
             AND "source"."owner_account" IS NOT DISTINCT FROM "role_agents"."owner_account"
             AND "source"."owner_unit" IS NOT DISTINCT FROM "role_agents"."owner_unit")"#,
    vec![],
  )
  .await?;

  let copies = all(&transaction, r#"SELECT * FROM "role_agents" WHERE "copied_from" IS NOT NULL"#, vec![])
    .await?
    .iter()
    .map(RoleAgent::of)
    .collect::<Result<Vec<_>, Fault>>()?;

  for copy in copies.into_iter().filter(|copy| !copy.ending) {
    let Some(source) = named(&transaction, copy.copied_from.as_deref().unwrap_or_default()).await? else {
      continue;
    };
    let mut followed = copy.clone();

    followed.follow(&source);
    label_fitted(&transaction, &mut followed).await?;

    if followed != copy {
      store_row(&transaction, &followed).await?;
    }
  }

  let mut working = carrying_any(&transaction).await?;

  working.extend(ground.sessions.seated_runs().into_iter().map(|run| run.seat));

  let mut removed = 0;

  for ending in all(&transaction, r#"SELECT "name" FROM "role_agents" WHERE "ending" = 1"#, vec![]).await? {
    let name = ending.try_get::<String>("", "name")?;

    if !working.contains(&name) && remove(&transaction, &name).await? {
      removed += 1;
    }
  }

  transaction.commit().await?;

  Ok(removed)
}

/// The agent removed; whether the store held it.
pub async fn remove<C: ConnectionTrait>(db: &C, name: &str) -> Result<bool, Fault> {
  Ok(run(db, r#"DELETE FROM "role_agents" WHERE "name" = $1"#, vec![name.into()]).await? > 0)
}

/// Every agent, of any role, a slot request stands let in on now.
pub async fn carrying_any<C: ConnectionTrait>(db: &C) -> Result<Vec<String>, Fault> {
  all(
    db,
    r#"SELECT "seat" FROM "role_slot_requests" WHERE "state" = 'active' AND "seat" IS NOT NULL"#,
    vec![],
  )
  .await?
  .iter()
  .map(|row| row.try_get::<String>("", "seat").map_err(Fault::from))
  .collect()
}

/// The agents busy now, by name (docs/role-agents.md, 「When an agent is busy」): the seats a slot request let in
/// on carries a run at work on, a job standing resting leaving its seat free.
pub async fn busy<C: ConnectionTrait>(db: &C, role: &str) -> Result<Vec<String>, Fault> {
  all(
    db,
    &format!(
      r#"SELECT DISTINCT "seat" FROM "role_slot_requests"
         WHERE "role" = $1 AND "state" = 'active' AND "seat" IS NOT NULL AND {}"#,
      crate::job_facts::AT_WORK
    ),
    vec![role.into()],
  )
  .await?
  .iter()
  .map(|row| row.try_get::<String>("", "seat").map_err(Fault::from))
  .collect()
}

/// The agents a slot request stands let in on now, by name: the seats that carry a run.
pub async fn carrying<C: ConnectionTrait>(db: &C, role: &str) -> Result<Vec<String>, Fault> {
  all(
    db,
    r#"SELECT "seat" FROM "role_slot_requests"
       WHERE "role" = $1 AND "state" = 'active' AND "seat" IS NOT NULL"#,
    vec![role.into()],
  )
  .await?
  .iter()
  .map(|row| row.try_get::<String>("", "seat").map_err(Fault::from))
  .collect()
}

/// The agent a run is let in on (docs/role-agents.md, 「What a run reads off its agent」): the seat of the newest
/// slot request that stands active at the path the run works at, of the role named where one is; and, for a
/// run that names no path, the seat of its role's only active request. A path no request names as it stands may
/// be the shadow this machine keeps of a work node's checkout, whose job's seat `node_seats` tells, none where
/// two checkouts of the node share the shadow's name. None where nothing tells one, and the run then stands on
/// its role's preset alone.
pub async fn seated_at<C: ConnectionTrait>(
  db: &C,
  role: Option<&str>,
  path: Option<&str>,
) -> Result<Option<RoleAgent>, Fault> {
  // A composition made as an agent outside any run of it reads that agent, where it is of the role named.
  if let Ok(agent) = COMPOSED_AS.try_with(Clone::clone) {
    return Ok(named(db, &agent).await?.filter(|agent| role.is_none_or(|role| agent.role == role)));
  }

  let path = path.map(|path| path.trim().trim_end_matches('/')).filter(|path| !path.is_empty());
  let seat = match (path, role) {
    (Some(path), Some(role)) => one(
      db,
      r#"SELECT "seat" FROM "role_slot_requests"
         WHERE rtrim("path", '/') = $1 AND "role" = $2 AND "state" = 'active' AND "seat" IS NOT NULL
         ORDER BY "sequence" DESC LIMIT 1"#,
      vec![path.into(), role.into()],
    )
    .await?
    .map(|row| row.try_get::<String>("", "seat"))
    .transpose()?,
    (Some(path), None) => one(
      db,
      r#"SELECT "seat" FROM "role_slot_requests"
         WHERE rtrim("path", '/') = $1 AND "state" = 'active' AND "seat" IS NOT NULL
         ORDER BY "sequence" DESC LIMIT 1"#,
      vec![path.into()],
    )
    .await?
    .map(|row| row.try_get::<String>("", "seat"))
    .transpose()?,
    (None, Some(role)) => match carrying(db, role).await?.as_slice() {
      [only] => Some(only.clone()),
      _ => None,
    },
    (None, None) => None,
  };

  match seat {
    Some(seat) => named(db, &seat).await,
    None => crate::node_seats::seated(db, role, path).await,
  }
}

/// The advisor a run let in on the seat consults (docs/provider-order.md, 「The advisor」): the seat's own where it
/// names a road, and for a seat that follows its supervisor the advisor of the supervisor that asked the newest
/// slot request standing on it; none where that road's provider takes no advisor or names none.
pub async fn advisor_of<C: ConnectionTrait>(db: &C, seat: &RoleAgent) -> Result<Option<String>, Fault> {
  let road = match seat.entry() {
    Some(own) => Some(own),
    None => {
      let asker = one(
        db,
        r#"SELECT "asked_by" FROM "role_slot_requests"
           WHERE "seat" = $1 AND "state" = 'active' AND "asked_by" IS NOT NULL
           ORDER BY "sequence" DESC LIMIT 1"#,
        vec![seat.name.clone().into()],
      )
      .await?
      .map(|row| row.try_get::<String>("", "asked_by"))
      .transpose()?;

      match asker {
        Some(asker) => {
          crate::supervisors::named(db, &asker).await?.and_then(|supervisor| supervisor.road())
        }
        None => None,
      }
    }
  };

  Ok(road.and_then(|road| road.advisor_taken()))
}

/// The prompt a run of a role opens with: its agent's own where it lays one over its role's, else the one its
/// owner lays over the role, else its role's; none where none carries one.
pub async fn prompt_at<C: ConnectionTrait>(
  db: &C,
  role: &str,
  path: Option<&str>,
) -> Result<Option<String>, Fault> {
  let seat = seated_at(db, Some(role), path).await?;
  let owner = seat.as_ref().and_then(|agent| agent.owner_account);
  let own = seat.and_then(|agent| agent.prompt).filter(|prompt| !prompt.trim().is_empty());

  match own {
    Some(own) => Ok(Some(own)),
    None => crate::agent_roles::prompt_of(db, role, owner).await,
  }
}

/// The text a run on `provider` carries beside its prompt: its agent's own where it names that provider, none
/// where that text is empty, else its role's (docs/agent-roles.md, 「A role's provider prompts」).
pub async fn provider_prompt_at<C: ConnectionTrait>(
  db: &C,
  role: &str,
  seat: Option<&RoleAgent>,
  provider: &str,
) -> Result<Option<String>, Fault> {
  match seat.and_then(|agent| agent.provider_prompts.get(provider)) {
    Some(own) => Ok(Some(own.clone()).filter(|own| !own.trim().is_empty())),
    None => crate::agent_roles::provider_prompt(db, role, provider).await,
  }
}

/// The bundles a run of a role is given: its agent's own where it lays them over its role's, else the ones its
/// owner lays over the role, else its role's.
pub async fn bundles_at<C: ConnectionTrait>(
  db: &C,
  role: &str,
  path: Option<&str>,
) -> Result<Vec<String>, Fault> {
  let seat = seated_at(db, Some(role), path).await?;
  let owner = seat.as_ref().and_then(|agent| agent.owner_account);

  match seat.and_then(|agent| agent.bundles) {
    Some(own) => Ok(own),
    None => crate::agent_roles::bundles_of(db, role, owner).await,
  }
}

tokio::task_local! {
  // The agent a composition is made as, where the work names it outright rather than by its folder.
  static COMPOSED_AS: String;
}

/// A piece of work done as an agent named outright — the warm ping of its kept session, which holds no slot
/// while it goes (docs/keepalive-schedule.md, 「An agent's kept session」), or a send of a role's session, which
/// runs as the seat of the slot its session was started on (docs/role-agents.md, 「What a run reads off its
/// agent」): whatever it composes and wherever it is placed reads that agent as its seat.
pub async fn composed_as<F: Future>(agent: String, work: F) -> F::Output {
  COMPOSED_AS.scope(agent, work).await
}

/// The agent the work in hand is composed as, where it names one outright (`composed_as`).
pub fn composed_seat() -> Option<String> {
  COMPOSED_AS.try_with(Clone::clone).ok()
}

/// The seat of the slot a role's session was started on, where the slot still stands active; none otherwise.
pub async fn session_seat<C: ConnectionTrait>(db: &C, session: &str) -> Result<Option<String>, Fault> {
  one(
    db,
    r#"SELECT "seat" FROM "role_slot_requests"
       WHERE "session" = $1 AND "state" = 'active' AND "seat" IS NOT NULL
       ORDER BY "sequence" DESC LIMIT 1"#,
    vec![session.into()],
  )
  .await?
  .map(|row| row.try_get::<String>("", "seat"))
  .transpose()
  .map_err(Into::into)
}

/// Whether a run works in a folder now: a slot request stands active at it.
pub async fn worked_in<C: ConnectionTrait>(db: &C, path: &str) -> Result<bool, Fault> {
  let path = path.trim().trim_end_matches('/');

  if path.is_empty() {
    return Ok(false);
  }

  Ok(
    one(
      db,
      r#"SELECT 1 AS "works" FROM "role_slot_requests"
         WHERE rtrim("path", '/') = $1 AND "state" = 'active' LIMIT 1"#,
      vec![path.into()],
    )
    .await?
    .is_some(),
  )
}

/// Whether a run of a role keeps its session (docs/agent-roles.md, 「A role's sessions」): the setting of the
/// agent it is let in on, by the folder it works in; a run whose agent cannot be told keeps none.
pub async fn sessions_at<C: ConnectionTrait>(
  db: &C,
  role: &str,
  path: Option<&str>,
) -> Result<Sessions, Fault> {
  Ok(seated_at(db, Some(role), path).await?.map_or(Sessions::Fresh, |agent| agent.sessions))
}

/// A role agent's row locked for the rest of the transaction, so two seatings of the same agent go one after the other.
pub async fn lock<C: ConnectionTrait>(db: &C, name: &str) -> Result<(), Fault> {
  one(db, r#"SELECT 1 FROM "role_agents" WHERE "name" = $1 FOR UPDATE"#, vec![name.into()]).await?;

  Ok(())
}
