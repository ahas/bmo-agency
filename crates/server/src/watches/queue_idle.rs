//! The queue's minute pass (docs/agent-control.md, 「An item's change is told to its orderer」, 「Every queue
//! notice carries the queue's standing」): what a free seat asks for itself is another pass
//! (「A free seat asks for the top item of its place」); this one owes each item's orderer what calls for its judgement
//! (「An item's change is told to its orderer」), each in agency's outbox and each once: an open item its paused
//! queue holds, one whose assignee no checkout is of, one whose `agent` or `role` label no launch takes, one whose
//! model no agent of its role runs, a draft awaiting approval, and a held item every item it waits on has ended;
//! and it reads the job service's events for the rest. An item whose notices are switched off is told of by none
//! of these (「An item's notices switched off」).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use policy::fill_marks;
use policy::job_notices::JOB_NOTICES;
use policy::queue_idle::QUEUE_IDLE;
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};
use store::all;

use crate::Refusal;
use crate::control::item_filings::ORDERED_BY;
use crate::job_notices;
use crate::outbox::{self, Keep, Notice, Receiver};
use crate::peers::gate::Gate;
use crate::queue::orderer::{JobService, Orderer, ordered_by_of};
use crate::queue::settings;
use crate::repositories::{AGENT_LABEL, MODEL_LABEL, ROLE_LABEL, named_by};
use crate::role_agents::RoleAgent;

pub use crate::queue::orderer::{RAISED_BY, parent_of, room_of};

/// The settings rows, one an item by its number, of the `role` label the orderer was told names no role./// The settings rows, one an item by its number, of the `role` label the orderer was told names no role.
pub const ROLE_TOLD_PREFIX: &str = "queue_role_told:";
/// The settings rows, one an item by its number, of when the orderer was told the item waits on its paused
/// queue.
pub const PAUSED_TOLD_PREFIX: &str = "queue_paused_told:";
/// The settings rows, one an item by its number, of when the orderer was told the item names no checkout.
pub const UNLAUNCHABLE_TOLD_PREFIX: &str = "queue_unlaunchable_told:";
/// The settings rows, one an item by its number, of the `agent` label whose refused launch the orderer was
/// told of.
pub const AGENT_TOLD_PREFIX: &str = "queue_agent_told:";
/// The settings rows, one an item by its number, of the role and the model the orderer was told no agent runs.
pub const NO_CANDIDATE_TOLD_PREFIX: &str = "queue_no_candidate_told:";
/// The settings rows, one an item by its number, of when the orderer was told the draft awaits approval.
pub const DRAFT_TOLD_PREFIX: &str = "queue_draft_told:";
/// The settings rows, one an item by its number, of when the orderer was told the held item's wait has ended.
pub const WAIT_TOLD_PREFIX: &str = "queue_wait_told:";

/// The settings rows, one an agent by its name, of when a free agent that can be used was first seen with nothing
/// to take.
pub const UNUSED_SEEN_PREFIX: &str = "queue_agent_unused:";
/// The key the owner's notice of the agents with nothing to take is owed under.
pub const UNUSED_OWED: &str = "agents-unused";
/// The key the owner's notice of a take that cannot work its items is owed under.
pub const TAKE_FAILED_OWED: &str = "queue-take-failed";
/// The settings rows, one an item by its number, of the kind of reason its orderer was last told of under.
pub const ROOM_TOLD_PREFIX: &str = "queue_room_told:";

/// The label an item carries why its orderer lets it wait (the job service's `todo_wait`).
pub const WAITING_WHY_LABEL: &str = "waiting-why";

/// An open item as the alarm reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Open {
  pub id: i64,
  pub title: String,
  /// The checkout it is to go to, where it names one.
  pub assignee: Option<String>,
  /// The agent its `agent` label names, where it names one: its job waits for that agent alone.
  pub agent: Option<String>,
  /// The model its `model` label names, where it names one: with no agent named, its job waits for a free agent
  /// of its role on that model.
  pub model: Option<String>,
  /// The role its `role` label names, where it names one.
  pub role: Option<String>,
  /// Its priority in its queue, the higher first.
  pub priority: i64,
  /// Its place in its queue among items of one priority, the lower first.
  pub position: i64,
  /// The room it was asked in, where it names one: its `roomId`, else the room its `scope` names.
  pub room: Option<i64>,
  /// The item it was raised from, where it names one.
  pub parent: Option<i64>,
  /// The supervisor its `ordered-by` label names, where it names one: the voice a notice of the item takes.
  pub ordered_by: Option<String>,
  /// The account it is for: the one its `account` label names, else its ordering supervisor's owner, filled in as
  /// the standing is read; its job runs on that account's seats alone.
  pub account: Option<i64>,
  /// The queue it waits in.
  pub queue: String,
  /// Whether its queue is paused or under a hold, and so gives no lease.
  pub paused: bool,
  /// Why its orderer lets it wait, its `waiting-why` label, where it names one.
  pub waiting_why: Option<String>,
  /// What the wait named, its `waiting-for` label; none where the wait names nothing.
  pub waiting_for: Vec<crate::queue::take::Wait>,
  /// The moment the item last changed, what a wait that names nothing is counted from.
  pub changed_at: i64,
}

impl Open {
  /// The item as the orderer's resolver reads it, its ordering supervisor kept under the label it reads.
  pub fn as_item(&self) -> Value {
    json!({
      "id": self.id,
      "title": self.title,
      "roomId": self.room,
      "raisedBy": self.parent,
      "labels": { (ORDERED_BY): self.ordered_by },
    })
  }

  /// The role its job runs as: its `role` label's, else the role a job runs as.
  pub fn role(&self) -> &str {
    self.role.as_deref().unwrap_or_else(|| crate::agent_roles::job_role())
  }

  /// The model its job is to take an agent for: its `model` label's where no `agent` label names one
  /// (docs/repositories.md, 「An agent an item names」).
  pub fn asked_model(&self) -> Option<&str> {
    self.model.as_deref().filter(|_| self.agent.is_none())
  }

  /// Its place in the queue's order: the highest priority, then the earliest place, then the lowest number. This
  /// is the order the seats ask in (docs/agent-control.md, 「The queue's order is its priority」).
  pub fn ordered(&self) -> (std::cmp::Reverse<i64>, i64, i64) {
    (std::cmp::Reverse(self.priority), self.position, self.id)
  }
}

/// What the queue stands at as one pass reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Standing {
  /// The open items in the queues that take leases.
  pub open: Vec<Open>,
  /// The open items in the queues that give no lease.
  pub paused: Vec<Open>,
  /// The checkouts nothing holds now, as `POST /assignments` reads them (docs/api.md, 「assignments and jobs」).
  pub free: Vec<String>,
  /// The repositories that make a job checkout for every launch, each on this machine, by name: no launch of
  /// theirs ever waits for a checkout (docs/worker-slots.md, 「A checkout for every launch」).
  pub growing: Vec<String>,
  /// The repository each checkout is of, by the checkout's name; a checkout it does not name is a base, its
  /// repository its own name.
  pub repositories: BTreeMap<String, String>,
  /// Every checkout agency holds, free or not.
  pub known: Vec<String>,
  /// The repository host work goes to, an item naming no repository, where one is marked (docs/worker-slots.md,
  /// 「Host work」).
  pub host: Option<String>,
  /// The agents that take no more now, as a launch reads them: they carry as many runs at work as an agent
  /// carries at once (docs/role-agents.md, 「When an agent is busy」).
  pub carrying: Vec<String>,
  /// Every agent the store holds, by role and then by name.
  pub agents: Vec<RoleAgent>,
  /// Every role the store holds, by name.
  pub roles: Vec<String>,
  /// Why each free agent that cannot be used now cannot, by its name (docs/agent-control.md, 「An agent that cannot
  /// be used now」): none of them is idle.
  pub unusable: BTreeMap<String, String>,
  /// The free agents held back because their engine already serves all of its runs at once
  /// (docs/agent-control.md, 「A seat whose engine is full asks for nothing」).
  pub limited: BTreeSet<String>,
  /// The ask standing open on each item, by its number (docs/agent-control.md, 「A free seat asks for the top
  /// item of its place」).
  pub asks: BTreeMap<i64, crate::queue::take::Ask>,
  /// Why the ordered take could not work each item it tried, by the item's number: the look that failed wrote it,
  /// this look reads it back, and it stands on the item's row until a look works the item again
  /// (docs/agent-control.md, 「A take that cannot work an item says so」).
  pub failed: BTreeMap<i64, String>,
  /// What the last look that could not run whole at all said, once it has stood stopped long enough to be told:
  /// the one sentence the owner is told beside the items the take could not work. None where the look has run
  /// (docs/agent-control.md, 「A take that cannot work an item says so」).
  pub stalled: Option<String>,
  /// Why a launch stands held for the machine's room, each reason with its figure; empty where the machine has
  /// room. While it is not, no seat asks for an item and no kept answer is carried out
  /// (docs/agent-control.md, 「A launch waits for room」).
  pub machine_held: Vec<String>,
  /// The agents holding a job of their own that stands in the machine's turn — its program resting on its own
  /// background work, or its turn waiting on shell commands alone — by the agent's name. Such a seat is free for
  /// one more job and is no idle agent: the tellings that name what is idle say what its job waits on instead
  /// (docs/agent-control.md, 「When an agent is idle with a job of its own resting」).
  pub resting: BTreeMap<String, Resting>,
  /// The seats an ask of their own was answered `wait` naming themselves — `@<seat>` carried out on the item
  /// they asked about, which still stands open and carries it — while a job of theirs stands, and which
  /// therefore asks for nothing more until the job it holds ends. The items behind keep their place in the
  /// order with no wait written on them (docs/agent-control.md, 「A seat a wait names itself asks for nothing」).
  pub held_off: Vec<String>,
  /// The accounts the open items are for, each one's seats the queue offers to that account's items alone
  /// (docs/role-agents.md, 「Which agent a run takes」).
  pub accounts: BTreeSet<i64>,
}

impl Standing {
  /// Whether a checkout the assignee names, or a checkout of the repository it names, is free, or the repository
  /// it names makes one for every launch, as each on this machine does; for an item naming none, an empty
  /// workbench of the repository marked to take host work, which its launch adds where none is marked
  /// (docs/worker-slots.md, 「Host work」).
  pub fn free_for(&self, assignee: Option<&str>) -> bool {
    let Some(assignee) = assignee.or(self.host.as_deref()) else {
      return true;
    };

    if self.growing.iter().any(|repository| repository == assignee) {
      return true;
    }

    self.free.iter().any(|checkout| {
      let repository = self.repositories.get(checkout).map_or(checkout.as_str(), String::as_str);

      crate::queue::workers::answers_to(checkout, repository, assignee)
    })
  }

  /// Whether an item's assignee names a checkout agency holds, by its name or by a name its repository stood under
  /// before a rename (docs/policy.md, 「The renames」).
  pub fn knows(&self, assignee: &str) -> bool {
    let held = |name: &str| self.known.iter().any(|known| known == name);

    held(assignee) || crate::repositories::now_named(assignee).is_some_and(|now| held(&now))
  }

  /// The agents of a place, of a role, switched on, whose road runs a model: the candidates of an item naming that
  /// place, that role and that model (docs/role-agents.md, 「The place a seat belongs to」 and 「Which agent a run
  /// takes」). An item naming a role and a model with no candidate in its own place has none anywhere else: work of
  /// one place never reaches another place's seats, whatever model they run.
  pub fn candidates<'a>(
    &'a self,
    place: &'a str,
    role: &'a str,
    model: &'a str,
  ) -> impl Iterator<Item = &'a RoleAgent> {
    self.agents.iter().filter(move |agent| {
      agent.enabled && agent.place.as_deref() == Some(place) && agent.role == role && agent.runs(model)
    })
  }

  /// Whether `agent` could be given `item` now, as an idle agent is read (docs/agent-control.md, 「An idle agent
  /// is told to the orderers of the items it could take」): a checkout the item may go to is free or grows, and its
  /// `agent` label names this agent, whatever its role, since the job runs as its agent's; or, naming none, its role
  /// is the agent's and its `model` label names a model the agent's road runs or none.
  pub fn could_take(&self, agent: &RoleAgent, item: &Open) -> bool {
    let named = match &item.agent {
      Some(name) => name == &agent.name,
      None => {
        agent.place.as_deref() == Some(item.queue.as_str())
          && item.role() == agent.role
          && item.model.as_deref().is_none_or(|model| agent.runs(model))
      }
    };

    named && Self::launches(item, agent) && self.free_for(item.assignee.as_deref())
  }

  /// Whether the item's launch may take the seat: a launch for the account the item is for, which takes that
  /// account's seats alone; an item for no account takes none.
  pub fn launches(item: &Open, agent: &RoleAgent) -> bool {
    item.account.is_some()
      && crate::role_agents::Launcher {
        account: item.account,
        run_place: None,
      }
      .may_seat(agent)
  }

  /// Whether a seat is one the queue offers: one of an account some open item is for, never a declaration.
  pub fn offers(&self, agent: &RoleAgent) -> bool {
    self.accounts.iter().any(|account| {
      crate::role_agents::Launcher {
        account: Some(*account),
        run_place: None,
      }
      .may_seat(agent)
    })
  }

  /// Whether an agent is free: switched on, a seat of an account an open item is for, on a road naming a provider
  /// and a model, and carrying no run.
  pub fn free_now(&self, agent: &RoleAgent) -> bool {
    agent.enabled
      && self.offers(agent)
      && agent.provider.is_some()
      && agent.model.is_some()
      && !self.carrying.contains(&agent.name)
  }

  /// Whether an agent is idle here but for the items it could take: free, able to be used now, and not at rest.
  /// A seat at rest takes no work of its own, so it is never the idle agent an item could start on nor one the
  /// owner is told of as having nothing to take, though a run naming it still goes out on it
  /// (`docs/role-agents.md`, 「A seat at rest」).
  pub fn free_agent(&self, agent: &RoleAgent) -> bool {
    self.free_now(agent) && !self.unusable.contains_key(&agent.name) && !agent.rest
  }
}

/// A job a free agent holds that stands in the machine's turn: its number, the item it works, and which part of
/// the machine's turn holds it, by the code `machine_turn` gives it. The standing tells the oldest such job of a
/// seat, which is the one its rest outlives the others of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resting {
  pub job: i64,
  pub item: i64,
  pub holding: &'static str,
}

// What the machine's turn reads of a job, as the standing's line says it: the words the policy holds for each
// of its codes.
pub fn resting_words(holding: &str) -> &'static str {
  let why = &JOB_NOTICES.catalogue.why;

  match holding {
    crate::watches::machine_turn::HOLDING_WORK => &why.resting_work,
    crate::watches::machine_turn::HOLDING_COMMAND => &why.resting_command,
    _ => &why.resting_marked,
  }
}

/// An idle agent and the open items it could take, in the queue's order.
#[derive(Clone, Debug, PartialEq)]
pub struct Idle<'a> {
  pub agent: &'a RoleAgent,
  pub items: Vec<&'a Open>,
}

/// Every idle agent: free, and able to take one open item at least, by role and then by name — what the
/// standing says of it, which is read for its reason line and for no notice of its own
/// (docs/agent-control.md, 「The queue's standing, and which notices carry it」).
pub fn idle_agents(standing: &Standing) -> Vec<Idle<'_>> {
  standing
    .agents
    .iter()
    .filter(|agent| standing.free_agent(agent))
    .filter_map(|agent| {
      let mut items: Vec<&Open> =
        standing.open.iter().filter(|item| standing.could_take(agent, item)).collect();

      items.sort_by_key(|item| item.ordered());
      (!items.is_empty()).then_some(Idle { agent, items })
    })
    .collect()
}

/// The open items naming a model, and no agent, that no agent of their role switched on runs, so no launch
/// takes them (docs/repositories.md, 「An agent an item names」).
pub fn without_candidate(standing: &Standing) -> Vec<&Open> {
  standing
    .open
    .iter()
    .chain(&standing.paused)
    .filter(|item| {
      item
        .asked_model()
        .is_some_and(|model| standing.candidates(&item.queue, item.role(), model).next().is_none())
    })
    .collect()
}

/// The open items whose assignee is no checkout agency holds, so no launch will ever take them.
pub fn unlaunchable(standing: &Standing) -> Vec<&Open> {
  standing
    .open
    .iter()
    .filter(|item| item.assignee.as_ref().is_some_and(|worker| !standing.knows(worker)))
    .collect()
}

/// Why an open item's `agent` label takes no launch now, where it does not: an agent the agency does not register,
/// one switched off, or one whose road follows its supervisor (docs/repositories.md, 「An agent an item names」).
pub fn agent_refusal(standing: &Standing, item: &Open) -> Option<String> {
  let label = item.agent.as_deref()?;

  match standing.agents.iter().find(|agent| agent.name == label) {
    None => Some(format!(
      "the agency registers no agent {label}. The agents it may name:\n{}",
      crate::role_agents::roads_held(item.role(), &standing.agents)
    )),
    Some(agent) if !agent.enabled => Some(format!("the agent {label} is switched off")),
    Some(agent) if agent.provider.is_none() || agent.model.is_none() => {
      Some(format!("the agent {label} follows its supervisor's road, which no job asks"))
    }
    Some(_) => None,
  }
}

/// The open items whose `role` label names no role the store holds.
pub fn role_unknown(standing: &Standing) -> Vec<&Open> {
  standing
    .open
    .iter()
    .chain(&standing.paused)
    .filter(|item| item.role.as_ref().is_some_and(|role| !standing.roles.contains(role)))
    .collect()
}

/// Whether an item's notices are switched off (docs/agent-control.md, 「An item's notices switched off」): the job
/// service answers its switch-off, with its reason, as `noticesOff`.
pub fn notices_off(item: &Value) -> bool {
  item["noticesOff"].is_object()
}

/// A draft as the pass reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
  pub id: i64,
  pub title: String,
  /// Who raised it: the item it was raised from, else its requester.
  pub raised_by: Option<String>,
  /// The item it was raised from, where it names one: its `raisedBy`, else its `raised-by` label.
  pub parent: Option<i64>,
  /// The repository its work is in, its `assigneeName`.
  pub repository: Option<String>,
  /// What the item says its work is to reach, its goal or the one text of an item raised before a goal was a field.
  pub goal: String,
  /// The room it was asked in, where it names one itself.
  pub room: Option<i64>,
  /// The supervisor its `ordered-by` label names, where it names one: the voice its notice takes.
  pub ordered_by: Option<String>,
}

impl Draft {
  /// The draft as the orderer's resolver reads it, its ordering supervisor kept under the label it reads.
  pub fn as_item(&self) -> Value {
    json!({
      "id": self.id,
      "roomId": self.room,
      "raisedBy": self.parent,
      "labels": { (ORDERED_BY): self.ordered_by },
    })
  }
}

/// A job service item read as a draft; none for a member that carries no number.
pub fn draft_of(item: &Value) -> Option<Draft> {
  let parent = parent_of(item);
  let requester = item["requesterName"].as_str().map(str::trim).filter(|name| !name.is_empty());

  Some(Draft {
    id: item["id"].as_i64()?,
    title: item["title"].as_str().unwrap_or_default().to_owned(),
    raised_by: parent.map(|parent| format!("item #{parent}")).or(requester.map(str::to_owned)),
    parent,
    repository: item["assigneeName"].as_str().map(str::to_owned),
    goal: crate::item_words::goal(item).to_owned(),
    room: room_of(item),
    ordered_by: ordered_by_of(item),
  })
}

/// The drafts the orderer is yet to be told of.
pub fn drafts_due<'a>(drafts: &'a [Draft], told: &BTreeSet<i64>) -> Vec<&'a Draft> {
  drafts.iter().filter(|draft| !told.contains(&draft.id)).collect()
}

/// The first lines of what the item says its work is to reach, blank ones left out, cut at the policy's characters.
pub fn goal_head(goal: &str) -> String {
  let head = goal
    .lines()
    .map(str::trim_end)
    .filter(|line| !line.trim().is_empty())
    .take(QUEUE_IDLE.draft_goal_lines)
    .collect::<Vec<_>>()
    .join("\n");

  if head.chars().count() <= QUEUE_IDLE.draft_goal_chars {
    return head;
  }

  let mut cut: String = head.chars().take(QUEUE_IDLE.draft_goal_chars).collect();

  cut.push('…');
  cut
}

/// The instruction a draft awaiting approval is queued with for its orderer.
pub fn approval_instruction(draft: &Draft, orderer: &Orderer) -> Value {
  let number = draft.id.to_string();
  let goal = goal_head(&draft.goal);
  let order = fill_marks(
    &QUEUE_IDLE.draft_order,
    &[
      ("item", &number),
      ("title", &draft.title),
      ("raised_by", draft.raised_by.as_deref().unwrap_or("no one named")),
      ("repository", draft.repository.as_deref().unwrap_or("none, host work")),
      ("goal", if goal.is_empty() { "(nothing said)" } else { &goal }),
    ],
  );

  job_notices::instruction(
    "item-awaits-approval",
    draft.id,
    orderer,
    format!("Item #{} awaits approval", draft.id),
    order,
  )
}

/// A held item that names the items it waits on, as the pass reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Follower {
  pub id: i64,
  pub title: String,
  /// The labels naming what it waits on, each as `name=value`.
  pub label: String,
  /// The items it waits on, by their number.
  pub waits_on: Vec<i64>,
  /// The room it was asked in, where it names one itself.
  pub room: Option<i64>,
  /// The item it was raised from, where it names one.
  pub parent: Option<i64>,
  /// The supervisor its `ordered-by` label names, where it names one: the voice its notice takes.
  pub ordered_by: Option<String>,
}

impl Follower {
  /// The item as the orderer's resolver reads it, its ordering supervisor kept under the label it reads.
  pub fn as_item(&self) -> Value {
    json!({
      "id": self.id,
      "roomId": self.room,
      "raisedBy": self.parent,
      "labels": { (ORDERED_BY): self.ordered_by },
    })
  }
}

/// A job service item read as one that waits on others: none for a member that carries no number or no wait
/// label, or whose wait label has a part naming no item number. A label is the job service's own
/// comma-separated list of numbers, each with or without its `#`.
pub fn follower_of(item: &Value) -> Option<Follower> {
  let mut label = Vec::new();
  let mut waits_on = Vec::new();

  for name in &JOB_NOTICES.wait_labels {
    let value = match &item["labels"][name.as_str()] {
      Value::String(value) => value.clone(),
      Value::Number(value) => value.to_string(),
      _ => continue,
    };

    for part in value.split(',') {
      waits_on.push(part.trim().trim_start_matches('#').parse::<i64>().ok().filter(|id| *id > 0)?);
    }

    label.push(format!("{name}={value}"));
  }

  if waits_on.is_empty() {
    return None;
  }

  Some(Follower {
    id: item["id"].as_i64()?,
    title: item["title"].as_str().unwrap_or_default().to_owned(),
    label: label.join(" and "),
    waits_on,
    room: room_of(item),
    parent: parent_of(item),
    ordered_by: ordered_by_of(item),
  })
}

/// Whether an item waited on has ended: it stands `done`, or its close merged its commit and it waits only for its
/// repository's batch deployment, its work on main already.
pub fn wait_over(item: &Value) -> bool {
  item["state"] == "done" || merged_awaiting_deploy(item)
}

// The item numbers a family of rows is kept for, each with its moment.
async fn marks(db: &DatabaseConnection, prefix: &str) -> Result<BTreeMap<i64, i64>, Refusal> {
  let mut held = BTreeMap::new();

  for name in settings::named(db, prefix).await? {
    if let (Ok(id), Some(at)) = (name.parse::<i64>(), setting_number(db, &format!("{prefix}{name}")).await?)
    {
      held.insert(id, at);
    }
  }

  Ok(held)
}

// The told rows of a family let go for every item no longer among `standing`; the items still told answered.
async fn kept_marks(
  db: &DatabaseConnection,
  prefix: &str,
  standing: &BTreeSet<i64>,
) -> Result<BTreeSet<i64>, String> {
  let fault = |why: Refusal| why.detail;
  let told = marks(db, prefix).await.map_err(fault)?;

  for id in told.keys().filter(|id| !standing.contains(id)) {
    settings::forget(db, &format!("{prefix}{id}")).await.map_err(fault)?;
  }

  Ok(told.into_keys().filter(|id| standing.contains(id)).collect())
}

// The orderer of an item as the pass finds it: through the job service where the deployment names one, else
// the room the item names itself.
async fn orderer(service: Option<&JobService>, item: &Value) -> Result<Orderer, String> {
  match service {
    Some(service) => service.orderer_of(item).await,
    None => Ok(Orderer {
      room: room_of(item),
      requester: None,
      ordered_by: ordered_by_of(item),
    }),
  }
}

/// The free agents that can be used and could take no open item told to the owner's private room once they have
/// stood so for `unused_seconds`, in one notice kept while any stands so and owed again where the set changes
/// (docs/agent-control.md, 「An idle agent with nothing to take is told to the owner」); the moment each was first
/// seen so marked, and let go once it is not.
pub async fn tell_unused(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  standing: &Standing,
  now: i64,
) -> Result<(), String> {
  if Receiver::of(vars).is_none() {
    return Ok(());
  }

  let fault = |why: Refusal| why.detail;
  let idle: BTreeSet<String> = idle_agents(standing).iter().map(|one| one.agent.name.clone()).collect();
  let unused: Vec<&RoleAgent> = standing
    .agents
    .iter()
    .filter(|agent| standing.free_agent(agent) && !idle.contains(&agent.name))
    .collect();
  let names: BTreeSet<&str> = unused.iter().map(|agent| agent.name.as_str()).collect();
  let mut seen: BTreeMap<String, i64> = BTreeMap::new();

  for name in settings::named(db, UNUSED_SEEN_PREFIX).await.map_err(fault)? {
    let key = format!("{UNUSED_SEEN_PREFIX}{name}");

    if names.contains(name.as_str()) {
      seen.insert(name, setting_number(db, &key).await.map_err(fault)?.unwrap_or(now));
    } else {
      settings::forget(db, &key).await.map_err(fault)?;
    }
  }

  for name in &names {
    if !seen.contains_key(*name) {
      settings::set(db, &format!("{UNUSED_SEEN_PREFIX}{name}"), &now.to_string())
        .await
        .map_err(fault)?;
      seen.insert((*name).to_owned(), now);
    }
  }

  let due: Vec<(&RoleAgent, i64)> = unused
    .into_iter()
    .filter_map(|agent| {
      let since = *seen.get(&agent.name)?;

      (now - since >= QUEUE_IDLE.unused_seconds.saturating_mul(1000)).then_some((agent, since))
    })
    .collect();
  let owed = outbox::owed(db, UNUSED_OWED).await?.remove("");

  if due.is_empty() {
    if let Some(owed) = owed {
      outbox::let_go_as_read(db, vars, UNUSED_OWED, &owed).await?;
    }

    return Ok(());
  }

  let mark: Vec<&str> = due.iter().map(|(agent, _)| agent.name.as_str()).collect();
  let mark = mark.join(",");

  if owed.is_some_and(|owed| owed.mark == mark) {
    return Ok(());
  }

  let listed: Vec<String> = due
    .iter()
    .map(|(agent, since)| {
      fill_marks(
        &QUEUE_IDLE.agents_unused_agent,
        &[
          ("agent", &agent.name),
          ("role", &agent.role),
          ("provider", agent.provider.as_deref().unwrap_or_default()),
          ("model", agent.model.as_deref().unwrap_or_default()),
          ("minutes", &((now - since) / 60_000).to_string()),
        ],
      )
    })
    .collect();
  let order = fill_marks(&QUEUE_IDLE.agents_unused_order, &[("agents", &listed.join("\n"))]);
  let body = crate::watches::availability::owner_instruction(
    UNUSED_OWED,
    UNUSED_OWED,
    format!("{} agents have nothing to take", due.len()),
    order,
    None,
  );

  outbox::owe(db, vars, Notice::instruction(body, Keep::Kept).marked(mark.clone())).await?;
  println!("queue: the agents {mark} have nothing to take, owed to the owner");

  Ok(())
}

/// What the ordered take could not work, told to the owner's private room as one instruction kept while anything
/// stands so and owed again when what it tells changed: each item the look could not work, and beside them the
/// look that has stood stopped whole for `take_stall_seconds` (docs/agent-control.md, 「A take that cannot work an
/// item says so」). A queue that cannot work an item asks nothing about it, never clears the wait written on it and
/// launches nothing of it, and a queue whose look has not run at all works nothing, so this is never only a line
/// in a log.
pub async fn tell_take_failures(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  standing: &Standing,
) -> Result<(), String> {
  if Receiver::of(vars).is_none() {
    return Ok(());
  }

  let owed = outbox::owed(db, TAKE_FAILED_OWED).await?.remove("");
  let failed: Vec<(&i64, &String)> = standing.failed.iter().collect();

  if failed.is_empty() && standing.stalled.is_none() {
    if let Some(owed) = owed {
      outbox::let_go_as_read(db, vars, TAKE_FAILED_OWED, &owed).await?;
    }

    return Ok(());
  }

  // The mark is what is being told: each item's number, and a look that has stood stopped by its cause, so the
  // owner is owed the instruction again when either changed and left alone while the same thing stands.
  let mut mark: Vec<String> = failed.iter().map(|(id, _)| id.to_string()).collect();

  if let Some(said) = &standing.stalled {
    mark.push(stall_mark(said));
  }

  let mark = mark.join(",");

  if owed.is_some_and(|owed| owed.mark == mark) {
    return Ok(());
  }

  let mut listed: Vec<String> = standing
    .stalled
    .as_deref()
    .map(|why| fill_marks(&QUEUE_IDLE.take_failed_look, &[("why", why)]))
    .into_iter()
    .collect();

  listed.extend(
    failed.iter().map(|(id, why)| {
      fill_marks(&QUEUE_IDLE.take_failed_item, &[("item", &id.to_string()), ("why", why)])
    }),
  );

  let order = fill_marks(&QUEUE_IDLE.take_failed_order, &[("items", &listed.join("\n"))]);
  let summary = match (&standing.stalled, failed.len()) {
    (Some(_), 0) => "The queue's ordered take has not looked".to_owned(),
    (Some(_), most) => {
      format!("The queue's ordered take has not looked, with {most} items it could not work")
    }
    (None, most) => format!("{most} items the queue could not work"),
  };
  let body = crate::watches::availability::owner_instruction(
    TAKE_FAILED_OWED,
    TAKE_FAILED_OWED,
    summary,
    order,
    None,
  );

  outbox::owe(db, vars, Notice::instruction(body, Keep::Kept).marked(mark.clone())).await?;
  println!("queue: the take cannot work what it marks {mark}, owed to the owner");

  Ok(())
}

/// The mark one stopped look adds: the digest of its cause, so the owner is told again where the cause changed
/// and once only while the same one stands.
fn stall_mark(said: &str) -> String {
  use sha2::{Digest, Sha256};

  format!("look:{}", &format!("{:x}", Sha256::digest(said.as_bytes()))[..12])
}

/// Each open item standing under a reason someone outside the queue must mend, told to its orderer once for that
/// kind of reason after `room_wait_seconds` under it (docs/agent-control.md, 「A waiting item whose reason someone
/// must mend is told to its orderer」); the mark let go once the item stands under no such reason. A seat at work, a
/// seat at rest, an engine full of runs and an item behind others in the order are not told: the seat asks by itself
/// once it is free. `since` holds since when each subject's reason holds, as the kept reasons answer it.
pub async fn tell_room_waits(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  standing: &Standing,
  since: &BTreeMap<String, i64>,
  now: i64,
) -> Result<(), String> {
  if Receiver::of(vars).is_none() {
    return Ok(());
  }

  let service = JobService::of(vars);
  let fault = |why: Refusal| why.detail;
  let idle: Vec<&RoleAgent> = standing.agents.iter().filter(|agent| standing.free_agent(agent)).collect();
  let wanting: Vec<(&Open, Why)> = standing
    .open
    .iter()
    .map(|item| (item, why_waiting(standing, item, &idle)))
    .filter(|(_, why)| why.must_be_mended())
    .collect();
  let ids: BTreeSet<i64> = wanting.iter().map(|(item, _)| item.id).collect();

  let_go_marks(db, ROOM_TOLD_PREFIX, &ids).await?;

  for (item, why) in wanting {
    let key = format!("{ROOM_TOLD_PREFIX}{}", item.id);
    let Some(from) = since.get(&format!("item:{}", item.id)).copied() else { continue };

    if now - from < QUEUE_IDLE.room_wait_seconds.saturating_mul(1000)
      || settings::get(db, &key).await.map_err(fault)?.as_deref() == Some(why.kind)
    {
      continue;
    }

    let orderer = orderer(service.as_ref(), &item.as_item()).await?;
    let order = fill_marks(
      &QUEUE_IDLE.room_order,
      &[
        ("item", &item.id.to_string()),
        ("title", &item.title),
        ("minutes", &((now - from) / 60_000).to_string()),
        ("why", &why.text),
      ],
    );
    let notice = job_notices::instruction(
      "item-waits-for-room",
      item.id,
      &orderer,
      format!("Item #{} cannot be taken", item.id),
      order,
    );

    outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
    settings::set(db, &key, why.kind).await.map_err(fault)?;
    println!("queue: item #{} cannot be taken ({}), owed to its orderer", item.id, why.kind);
  }

  Ok(())
}

/// The open items that cannot go told to their orderer once each: those its paused queue holds, and those
/// whose assignee no checkout is of; each row let go once its item no longer stands so.
pub async fn tell_stuck(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  standing: &Standing,
  now: i64,
) -> Result<(), String> {
  if Receiver::of(vars).is_none() {
    return Ok(());
  }

  let service = JobService::of(vars);
  let fault = |why: Refusal| why.detail;
  let paused: BTreeSet<i64> = standing.paused.iter().map(|item| item.id).collect();
  let was_paused = marks(db, PAUSED_TOLD_PREFIX).await.map_err(fault)?;
  let told = kept_marks(db, PAUSED_TOLD_PREFIX, &paused).await?;

  // An item told as waiting on its paused queue that now waits in a queue that gives leases is told so once.
  for item in standing.open.iter().filter(|item| was_paused.contains_key(&item.id)) {
    let orderer = orderer(service.as_ref(), &item.as_item()).await?;
    let order = fill_marks(
      &JOB_NOTICES.resumed_order,
      &[("item", &item.id.to_string()), ("title", &item.title), ("queue", &item.queue)],
    );
    let notice = job_notices::instruction(
      "item-queue-resumed",
      item.id,
      &orderer,
      format!("Item #{}'s queue gives leases again", item.id),
      order,
    );

    outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
    println!(
      "queue: item #{}'s queue {} gives leases again, owed to its orderer",
      item.id, item.queue
    );
  }

  for item in standing.paused.iter().filter(|item| !told.contains(&item.id)) {
    let orderer = orderer(service.as_ref(), &item.as_item()).await?;

    let notice = job_notices::paused(item.id, &item.title, &item.queue, &orderer);

    outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
    settings::set(db, &format!("{PAUSED_TOLD_PREFIX}{}", item.id), &now.to_string())
      .await
      .map_err(fault)?;
    println!("queue: item #{} waits on its paused queue {}, owed to its orderer", item.id, item.queue);
  }

  let stuck = unlaunchable(standing);
  let standing_ids: BTreeSet<i64> = stuck.iter().map(|item| item.id).collect();
  let told = kept_marks(db, UNLAUNCHABLE_TOLD_PREFIX, &standing_ids).await?;

  for item in stuck.into_iter().filter(|item| !told.contains(&item.id)) {
    let assignee = item.assignee.as_deref().unwrap_or_default();
    let orderer = orderer(service.as_ref(), &item.as_item()).await?;

    let notice = job_notices::unlaunchable(item.id, &item.title, assignee, &orderer);

    outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
    settings::set(db, &format!("{UNLAUNCHABLE_TOLD_PREFIX}{}", item.id), &now.to_string())
      .await
      .map_err(fault)?;
    println!(
      "queue: item #{} names {assignee}, which no checkout is of, owed to its orderer",
      item.id
    );
  }

  let refused: Vec<(&Open, String)> = standing
    .open
    .iter()
    .chain(&standing.paused)
    .filter_map(|item| Some((item, agent_refusal(standing, item)?)))
    .collect();
  let refused_ids: BTreeSet<i64> = refused.iter().map(|(item, _)| item.id).collect();

  let_go_marks(db, AGENT_TOLD_PREFIX, &refused_ids).await?;

  for (item, why) in refused {
    let label = item.agent.as_deref().unwrap_or_default();

    tell_agent_refused(db, vars, item.id, &item.as_item(), label, &why).await?;
  }

  let unknown = role_unknown(standing);
  let unknown_ids: BTreeSet<i64> = unknown.iter().map(|item| item.id).collect();

  let_go_marks(db, ROLE_TOLD_PREFIX, &unknown_ids).await?;

  for item in unknown {
    let label = item.role.as_deref().unwrap_or_default();

    tell_role_unknown(db, vars, item.id, &item.as_item(), label, &standing.roles).await?;
  }

  let lacking = without_candidate(standing);
  let lacking_ids: BTreeSet<i64> = lacking.iter().map(|item| item.id).collect();

  let_go_marks(db, NO_CANDIDATE_TOLD_PREFIX, &lacking_ids).await?;

  for item in lacking {
    let (role, model) = (item.role(), item.asked_model().unwrap_or_default());
    let agents = crate::role_agents::roads_held(role, &standing.agents);

    tell_no_candidate(db, vars, item.id, &item.as_item(), role, model, &agents, "").await?;
  }

  Ok(())
}

/// An item no launch takes for its model told to its orderer, once for that role and model (docs/agent-control.md,
/// 「An item's change is told to its orderer」): the role and the model told are kept by the item, so the same pair
/// is not told again and another one is. `item` carries its title and what its orderer is found by; `untaken` the
/// agents of the role on the model its launch may not take, a line each with why, empty where none runs it.
/// Answers whether it was told now.
#[allow(clippy::too_many_arguments)]
pub async fn tell_no_candidate(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  id: i64,
  item: &Value,
  role: &str,
  model: &str,
  agents: &str,
  untaken: &str,
) -> Result<bool, String> {
  if Receiver::of(vars).is_none() {
    return Ok(false);
  }

  let fault = |why: Refusal| why.detail;
  let key = format!("{NO_CANDIDATE_TOLD_PREFIX}{id}");
  let pair = format!("{role} {model}");

  if settings::get(db, &key).await.map_err(fault)?.as_deref() == Some(pair.as_str()) {
    return Ok(false);
  }

  let mut item = item.clone();

  item["id"] = json!(id);

  let orderer = orderer(JobService::of(vars).as_ref(), &item).await?;
  let title = item["title"].as_str().unwrap_or_default();

  let notice = job_notices::no_candidate(id, title, role, model, agents, untaken, &orderer);

  outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
  settings::set(db, &key, &pair).await.map_err(fault)?;
  println!(
    "queue: item #{id} names model={model} for the {role} role, which no agent it may take runs, owed to its \
     orderer"
  );

  Ok(true)
}

/// An item whose launch was refused for its `agent` label told to its orderer, once for that label
/// (docs/agent-control.md, 「An item's change is told to its orderer」): the label told is kept by the item, so
/// the same label refused again is not told again and another one is. Answers whether it was told now.
pub async fn tell_agent_refused(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  id: i64,
  item: &Value,
  label: &str,
  why: &str,
) -> Result<bool, String> {
  if Receiver::of(vars).is_none() {
    return Ok(false);
  }

  let fault = |why: Refusal| why.detail;
  let key = format!("{AGENT_TOLD_PREFIX}{id}");

  if settings::get(db, &key).await.map_err(fault)?.as_deref() == Some(label) {
    return Ok(false);
  }

  let mut item = item.clone();

  item["id"] = json!(id);

  let orderer = orderer(JobService::of(vars).as_ref(), &item).await?;
  let title = item["title"].as_str().unwrap_or_default();

  let notice = job_notices::agent_refused(id, title, label, why, &orderer);

  outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
  settings::set(db, &key, label).await.map_err(fault)?;
  println!("queue: item #{id} names agent={label}, which no job can run on, owed to its orderer");

  Ok(true)
}

/// An item whose `role` label names no role agency holds told to its orderer, once for that label, with the roles it
/// holds. Answers whether it was told now.
pub async fn tell_role_unknown(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  id: i64,
  item: &Value,
  label: &str,
  roles: &[String],
) -> Result<bool, String> {
  if Receiver::of(vars).is_none() {
    return Ok(false);
  }

  let fault = |why: Refusal| why.detail;
  let key = format!("{ROLE_TOLD_PREFIX}{id}");

  if settings::get(db, &key).await.map_err(fault)?.as_deref() == Some(label) {
    return Ok(false);
  }

  let mut item = item.clone();

  item["id"] = json!(id);

  let orderer = orderer(JobService::of(vars).as_ref(), &item).await?;
  let title = item["title"].as_str().unwrap_or_default();
  let notice = job_notices::role_unknown(id, title, label, roles, &orderer);

  outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
  settings::set(db, &key, label).await.map_err(fault)?;
  println!("queue: item #{id} names role={label}, which agency does not hold, owed to its orderer");

  Ok(true)
}

// The marks of a family kept by an item's number let go for every item no longer among `standing`, so an item that
// comes to stand so again is told again.
async fn let_go_marks(
  db: &DatabaseConnection,
  prefix: &str,
  standing: &BTreeSet<i64>,
) -> Result<(), String> {
  let fault = |why: Refusal| why.detail;

  for id in settings::named(db, prefix).await.map_err(fault)? {
    if id.parse::<i64>().is_ok_and(|id| !standing.contains(&id)) {
      settings::forget(db, &format!("{prefix}{id}")).await.map_err(fault)?;
    }
  }

  Ok(())
}

/// The mark of an item's refused `agent` label let go, as a job of the item is launched.
pub async fn agent_told_let_go(db: &DatabaseConnection, id: i64) {
  if let Err(why) = settings::forget(db, &format!("{AGENT_TOLD_PREFIX}{id}")).await {
    eprintln!("queue: the told mark of item #{id}'s agent was not let go: {}", why.detail);
  }
}

/// The mark of an item's model told as having no candidate let go, as a job of the item is launched.
pub async fn no_candidate_told_let_go(db: &DatabaseConnection, id: i64) {
  if let Err(why) = settings::forget(db, &format!("{NO_CANDIDATE_TOLD_PREFIX}{id}")).await {
    eprintln!("queue: the told mark of item #{id}'s model was not let go: {}", why.detail);
  }
}

async fn setting_number(db: &DatabaseConnection, key: &str) -> Result<Option<i64>, Refusal> {
  Ok(
    settings::get(db, key)
      .await?
      .and_then(|value| value.trim().parse::<i64>().ok())
      .filter(|value| *value > 0),
  )
}

/// What agency itself holds of the queue's standing: its checkouts, its jobs, the machine's room a launch is
/// judged by and the alarm's own rows, the open items split by whether their queue gives a lease.
pub async fn held(
  db: &DatabaseConnection,
  nodes: &dyn crate::peers::node::NodeService,
  open: Vec<Open>,
) -> Result<Standing, Refusal> {
  // Each item is for the account its label names, else its ordering supervisor's owner; the queue offers each such
  // account's seats to its own items alone.
  let owners: BTreeMap<String, i64> = all(
    db,
    r#"SELECT "name", "owner_account" FROM "supervisors" WHERE "owner_account" IS NOT NULL"#,
    vec![],
  )
  .await?
  .iter()
  .filter_map(|row| {
    Some((row.try_get::<String>("", "name").ok()?, row.try_get::<i64>("", "owner_account").ok()?))
  })
  .collect();
  let open: Vec<Open> = open
    .into_iter()
    .map(|mut item| {
      if item.account.is_none() {
        item.account = item.ordered_by.as_ref().and_then(|name| owners.get(name).copied());
      }

      item
    })
    .collect();
  let accounts: BTreeSet<i64> = open.iter().filter_map(|item| item.account).collect();
  // An item a job of agency's is still at work on waits on nothing, its lease run out or not. The seat a job of
  // its own holds it off by is read from the name the job carries (`item_agent`), which is not the checkout the
  // job runs in (`worker_name`): the two stand under different names on the live machine.
  let standing_jobs: Vec<(i64, Option<String>)> = all(
    db,
    r#"SELECT "item_id", "item_agent" FROM "jobs"
        WHERE "state" IN ('starting', 'running', 'reviewing')"#,
    vec![],
  )
  .await?
  .iter()
  .filter_map(|row| {
    let seat = row.try_get::<Option<String>>("", "item_agent").ok()?.filter(|seat| !seat.is_empty());

    Some((row.try_get::<i64>("", "item_id").ok()?, seat))
  })
  .collect();
  let working: Vec<i64> = standing_jobs.iter().map(|(item, _)| *item).collect();
  // A `wait` the seat was answered with, naming the seat itself, holds that seat off while a job of its own
  // stands: it takes no second job, so it asks for nothing more until the job it holds ends, and the items
  // behind keep their order with no wait written on them. It is read off the rows kept past a restart: the ask
  // carried out with that wait stands on the item the seat asked about, not on the item its own job stands on,
  // and the asked item must still be open and still carry `@<seat>` (docs/agent-control.md, 「A seat a wait
  // names itself asks for nothing」).
  let held_off: Vec<String> = {
    let standing: BTreeSet<&str> = standing_jobs.iter().filter_map(|(_, seat)| seat.as_deref()).collect();
    let waited = all(
      db,
      r#"SELECT DISTINCT "agent", "item_id" FROM "queue_asks" WHERE "outcome" = 'waiting'"#,
      vec![],
    )
    .await?
    .iter()
    .filter_map(|row| {
      Some((row.try_get::<String>("", "agent").ok()?, row.try_get::<i64>("", "item_id").ok()?))
    })
    .filter(|(seat, item)| {
      standing.contains(&seat.as_str())
        && open
          .iter()
          .any(|open| &open.id == item && open.waiting_for.iter().any(|wait| wait.names_seat(seat)))
    })
    .map(|(seat, _)| seat)
    .collect::<BTreeSet<String>>();

    waited.into_iter().collect()
  };
  let (paused, open): (Vec<Open>, Vec<Open>) = open
    .into_iter()
    .filter(|item| !working.contains(&item.id))
    .partition(|item| item.paused);
  // A checkout is free as an assignment reads it: the holds that have ended let go first, then nothing holding
  // it, a hold no job has started on as much as a job at work.
  crate::queue::holds::release_ended(db).await?;

  let busy = crate::queue::holds::held_checkouts(db).await?;
  // Busy as a launch reads it, from the same rows (docs/role-agents.md, 「When an agent is busy」).
  let carrying = crate::agent_capacity::carried(db, None).await?.full();
  // The seats holding a job of their own that stands in the machine's turn. Such a seat is free for one more
  // job — it asks, and an item may start on it — and it is no idle agent: what its own job waits on is told
  // with it instead (docs/agent-control.md, 「When an agent is idle with a job of its own resting」). Which part
  // of the machine's turn holds it is read off this server's own watches, as the mark on its row was written
  // by them; a mark no watch of this process names stands as the machine's turn simply.
  let resting: BTreeMap<String, Resting> = all(
    db,
    r#"SELECT "id", "item_id", "item_agent", "run_name" FROM "jobs"
         WHERE "machine_turn" AND "state" = 'running'
           AND "item_agent" IS NOT NULL AND "item_agent" <> ''
         ORDER BY "id""#,
    vec![],
  )
  .await?
  .iter()
  .filter_map(|row| {
    Some((
      row.try_get::<String>("", "item_agent").ok()?,
      Resting {
        job: row.try_get("", "id").ok()?,
        item: row.try_get("", "item_id").ok()?,
        holding: row
          .try_get::<Option<String>>("", "run_name")
          .ok()
          .flatten()
          .as_deref()
          .and_then(crate::watches::machine_turn::holding)
          .unwrap_or(crate::watches::machine_turn::HOLDING_MARKED),
      },
    ))
  })
  .fold(BTreeMap::new(), |mut held, (agent, one)| {
    held.entry(agent).or_insert(one);

    held
  });

  let agents = crate::role_agents::every(db).await?;
  let roles = crate::agent_roles::names(db).await?;

  let workers = crate::queue::workers::workers(db).await?;
  let known = workers.iter().map(|worker| worker.name.clone()).collect();
  let host = crate::repositories::host(db).await?.map(|repository| repository.name);
  let repositories = workers
    .iter()
    .filter(|worker| worker.is_support())
    .map(|worker| (worker.name.clone(), worker.repository().to_owned()))
    .collect();
  // A base on this machine takes no job, so it is never counted free (docs/worker-slots.md, 「The base checkout
  // and the support checkouts」).
  let free = workers
    .into_iter()
    .filter(|worker| worker.takes_jobs() && !busy.contains(&worker.name))
    .map(|worker| worker.name)
    .collect();
  // The machine's room, read once for the whole standing: the one reading a launch is refused by, and a reason of
  // its own, never a want of checkouts (docs/agent-control.md, 「A launch waits for room」).
  let room = crate::watches::machine::launch_room(db, nodes).await?;
  let growing = crate::repositories::every(db)
    .await?
    .into_iter()
    .filter(crate::repositories::Repository::grows)
    .map(|repository| repository.name)
    .collect();
  Ok(Standing {
    failed: BTreeMap::new(),
    // Both of what the take could not work are read into the standing by the pass that runs the look: the items'
    // sentences from the rows that keep them, and this look's own from the process that ran it.
    stalled: None,
    open,
    paused,
    free,
    growing,
    repositories,
    known,
    host,
    carrying,
    agents,
    roles,
    unusable: BTreeMap::new(),
    limited: BTreeSet::new(),
    asks: BTreeMap::new(),
    machine_held: room.reasons,
    resting,
    held_off,
    accounts,
  })
}

// The job service's open items, each marked by whether its queue gives a lease — open, holding nothing. An item
// stands open only once an approver approved it or it was raised with an unattended label, so its state is the
// whole of whether it may be launched.
/// Whether an open item's record already holds a merged commit waiting for its deployment: its work stands on main
/// and only its repository's batch deployment remains, so it is no work a checkout could take, and it is told only
/// as waiting to go live (the job service's docs/api.md, 「Where its closes stand」).
pub fn merged_awaiting_deploy(item: &Value) -> bool {
  crate::watches::closes::of(item).iter().any(crate::watches::closes::Close::awaits)
}

pub async fn open_items(service: &JobService) -> Result<Vec<Open>, String> {
  let queues = service.read("/queues", &[]).await?;
  let taking: Vec<&str> = queues["items"]
    .as_array()
    .into_iter()
    .flatten()
    .filter(|queue| {
      queue["state"] == "open" && queue["holds"].as_array().is_none_or(|holds| holds.is_empty())
    })
    .filter_map(|queue| queue["name"].as_str())
    .collect();

  Ok(
    service
      .every_page("/items", &[("state", "open")])
      .await?
      .iter()
      .filter(|item| !merged_awaiting_deploy(item) && !notices_off(item))
      .filter_map(|item| open_of(item, !taking.contains(&item["queueName"].as_str().unwrap_or_default())))
      .collect(),
  )
}

/// An item of the job service as the queue reads it; none for a member carrying no number. Whether its queue
/// gives no lease is told in, since only the minute pass reads the queues.
pub fn open_of(item: &Value, paused: bool) -> Option<Open> {
  let queue = item["queueName"].as_str().unwrap_or_default().to_owned();

  Some(Open {
    id: item["id"].as_i64()?,
    title: item["title"].as_str().unwrap_or_default().to_owned(),
    assignee: item["assigneeName"].as_str().filter(|name| !name.is_empty()).map(str::to_owned),
    agent: named_by(&item["labels"], AGENT_LABEL).map(str::to_owned),
    model: named_by(&item["labels"], MODEL_LABEL).map(str::to_owned),
    role: named_by(&item["labels"], ROLE_LABEL).map(str::to_owned),
    priority: item["priority"].as_i64().unwrap_or_default(),
    position: item["position"].as_i64().unwrap_or_default(),
    room: room_of(item),
    parent: parent_of(item),
    ordered_by: ordered_by_of(item),
    account: named_by(&item["labels"], crate::repositories::ACCOUNT_LABEL)
      .and_then(|account| account.trim().parse().ok()),
    paused,
    waiting_why: named_by(&item["labels"], WAITING_WHY_LABEL).map(str::to_owned),
    waiting_for: named_by(&item["labels"], crate::queue::take::WAITING_FOR_LABEL)
      .map(crate::queue::take::waits_of)
      .unwrap_or_default(),
    changed_at: item["changedAt"].as_i64().unwrap_or_default(),
    queue,
  })
}

/// Each draft awaiting approval told to its orderer, once: the told rows of items no longer a draft let go, and
/// a row kept for each told now.
pub async fn tell_drafts(db: &DatabaseConnection, vars: &BTreeMap<String, String>) -> Result<(), String> {
  let (Some(service), Some(_)) = (JobService::of(vars), Receiver::of(vars)) else {
    return Ok(());
  };
  let fault = |why: Refusal| why.detail;
  let drafts: Vec<Draft> = service
    .every_page("/items", &[("state", "draft")])
    .await?
    .iter()
    .filter(|item| !notices_off(item))
    .filter_map(draft_of)
    .collect();
  let standing: BTreeSet<i64> = drafts.iter().map(|draft| draft.id).collect();
  let told = kept_marks(db, DRAFT_TOLD_PREFIX, &standing).await?;

  for draft in drafts_due(&drafts, &told) {
    let orderer = service.orderer_of(&draft.as_item()).await?;

    outbox::owe(db, vars, Notice::instruction(approval_instruction(draft, &orderer), Keep::Once)).await?;
    settings::set(db, &format!("{DRAFT_TOLD_PREFIX}{}", draft.id), &crate::now_ms().to_string())
      .await
      .map_err(fault)?;
    println!("queue: draft #{} awaits approval, owed to its orderer", draft.id);
  }

  Ok(())
}

/// Each held item every item it waits on has ended told to its orderer, once while it stays held: the told rows
/// of items no longer held, or no longer naming what they wait on, let go, and a row kept for each told now. An
/// item waited on that the job service does not answer for ends no wait.
pub async fn tell_waits(db: &DatabaseConnection, vars: &BTreeMap<String, String>) -> Result<(), String> {
  let (Some(service), Some(_)) = (JobService::of(vars), Receiver::of(vars)) else {
    return Ok(());
  };
  let fault = |why: Refusal| why.detail;
  let followers: Vec<Follower> = service
    .every_page("/items", &[("state", "held")])
    .await?
    .iter()
    .filter(|item| !notices_off(item))
    .filter_map(follower_of)
    .collect();
  let standing: BTreeSet<i64> = followers.iter().map(|follower| follower.id).collect();
  let told = kept_marks(db, WAIT_TOLD_PREFIX, &standing).await?;
  let mut read: BTreeMap<i64, Option<Value>> = BTreeMap::new();

  for follower in followers.iter().filter(|follower| !told.contains(&follower.id)) {
    let mut waited = Vec::new();

    for id in &follower.waits_on {
      if !read.contains_key(id) {
        read.insert(*id, service.read(&format!("/items/{id}"), &[]).await.ok());
      }

      waited.push(read[id].clone());
    }

    let Some(waited) = waited.into_iter().collect::<Option<Vec<Value>>>() else { continue };

    if !waited.iter().all(wait_over) {
      continue;
    }

    let orderer = service.orderer_of(&follower.as_item()).await?;

    let notice = job_notices::wait_ended(follower.id, &follower.title, &follower.label, &waited, &orderer);

    outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
    settings::set(db, &format!("{WAIT_TOLD_PREFIX}{}", follower.id), &crate::now_ms().to_string())
      .await
      .map_err(fault)?;
    println!("queue: held item #{} waits on nothing more, owed to its orderer", follower.id);
  }

  Ok(())
}

/// One pass: the label values published where they changed; the queue read; each idle agent, each open item that
/// cannot go, each draft awaiting approval and each held item whose wait has ended told to its orderer; and the job
/// service's events told.
/// The queue's standing as the notices that carry one read it (docs/agent-control.md, 「The queue's standing, and
/// which notices carry it」), read at `at` in epoch milliseconds: the idle agents, each with its role and model, the
/// free agents that cannot be used now, each with its reason, and the waiting items an orderer could move in the
/// queue's order, the paused ones after them, each with why it does not start. An item its own orderer let wait is
/// counted in a line of its own rather than listed.
pub fn catalogue(standing: &Standing, at: i64) -> crate::job_notices::Catalogue {
  let words = &JOB_NOTICES.catalogue;
  let minute = crate::job_notices::minute(at);
  let mut lines = vec![fill_marks(&words.heading, &[("at", &minute)]), words.idle_heading.clone()];
  let idle: Vec<&RoleAgent> = standing.agents.iter().filter(|agent| standing.free_agent(agent)).collect();

  // A seat holding a job of its own that stands in the machine's turn is told under its own heading, with what
  // its job waits on: it is free for one more job, and calling it idle would say a seat has nothing going on
  // when its own job is waiting on a run it left.
  let (resting, idle_now): (Vec<&&RoleAgent>, Vec<&&RoleAgent>) =
    idle.iter().partition(|agent| standing.resting.contains_key(&agent.name));

  if idle_now.is_empty() {
    lines.push(words.idle_none.clone());
  }

  for agent in &idle_now {
    lines.push(fill_marks(
      &words.idle_agent,
      &[
        ("agent", &agent.name),
        ("role", &agent.role),
        ("model", agent.model.as_deref().unwrap_or_default()),
      ],
    ));
  }

  if !resting.is_empty() {
    lines.push(words.resting_heading.clone());
  }

  for agent in &resting {
    let one = &standing.resting[&agent.name];

    lines.push(fill_marks(
      &words.resting_agent,
      &[
        ("agent", &agent.name),
        ("role", &agent.role),
        ("model", agent.model.as_deref().unwrap_or_default()),
        ("job", &one.job.to_string()),
        ("item", &one.item.to_string()),
        ("wait", resting_words(one.holding)),
      ],
    ));
  }

  let unusable: Vec<(&RoleAgent, &String)> = standing
    .agents
    .iter()
    .filter(|agent| standing.free_now(agent))
    .filter_map(|agent| Some((agent, standing.unusable.get(&agent.name)?)))
    .collect();

  if !unusable.is_empty() {
    lines.push(words.unusable_heading.clone());
  }

  for (agent, why) in unusable {
    lines.push(fill_marks(
      &words.unusable_agent,
      &[
        ("agent", &agent.name),
        ("role", &agent.role),
        ("model", agent.model.as_deref().unwrap_or_default()),
        ("why", why),
      ],
    ));
  }

  // An item its own orderer let wait is none of the listing: its reason is that orderer's own word read back to
  // them, so all of them stand counted in one line (docs/agent-control.md, 「The queue's standing, and which
  // notices carry it」).
  let waiting: Vec<(&Open, Why)> = waiting_in_order(standing)
    .into_iter()
    .map(|item| (item, why_waiting(standing, item, &idle)))
    .collect();
  let listed: Vec<&(&Open, Why)> = waiting.iter().filter(|(_, why)| !why.lets_wait()).collect();
  let let_wait = waiting.len() - listed.len();

  lines.push(words.waiting_heading.clone());

  let waiting = listed
    .into_iter()
    .map(|(item, why)| {
      fill_marks(
        &words.waiting_item,
        &[("item", &item.id.to_string()), ("title", &item.title), ("why", &why.text)],
      )
    })
    .collect();

  let counted = (let_wait > 0)
    .then(|| fill_marks(&words.let_wait_count, &[("n", &let_wait.to_string())]))
    .into_iter()
    .collect();

  crate::job_notices::Catalogue {
    lines,
    waiting,
    counted,
  }
}

// The waiting items in the queue's order, the paused ones after them.
fn waiting_in_order(standing: &Standing) -> Vec<&Open> {
  let mut waiting: Vec<&Open> = standing.open.iter().collect();

  waiting.sort_by_key(|item| item.ordered());

  let mut paused: Vec<&Open> = standing.paused.iter().collect();

  paused.sort_by_key(|item| item.ordered());
  waiting.extend(paused);
  waiting
}

/// Why a waiting item does not start: the kind of reason, whose it is, and the reason as the standing says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Why {
  pub kind: &'static str,
  /// `orderer` for its orderer's own reason, `system` for every other.
  pub source: &'static str,
  pub text: String,
}

impl Why {
  fn system(kind: &'static str, text: String) -> Self {
    Self {
      kind,
      source: "system",
      text,
    }
  }

  /// Whether the reason is the orderer's own word on the item — its `waiting-why` label, said with `todo_wait` or
  /// by answering a seat's ask `wait`. The standing counts such an item in one line and gives it no line of its own.
  pub fn lets_wait(&self) -> bool {
    self.source == "orderer"
  }

  /// Whether the reason is one somebody outside the queue must mend and no other notice has told of: no checkout
  /// it may go to can come, or every seat that could take it cannot be used now. Everything else the standing
  /// gives, a seat at work, a seat at rest, an engine serving all of its runs, the machine's room, an item
  /// standing behind others in the order, passes by itself: the seat asks again when it is free, in the queue's
  /// order, and none of it asks anything of a supervisor. An item no seat takes at all, for none of its role
  /// stands in its place, or none runs the model it asks for, or its role is none agency holds, is told of by the
  /// notice that names that label (`docs/agent-control.md`, 「A label agency does not hold is refused as it is
  /// set」), so it is not told twice from here.
  pub fn must_be_mended(&self) -> bool {
    matches!(self.kind, "no_checkout" | "agents_unusable")
  }
}

/// Why one waiting item does not start, the first that holds in the order a launch meets them; an item an idle
/// agent could take now says which.
pub fn why_waiting(standing: &Standing, item: &Open, idle: &[&RoleAgent]) -> Why {
  let why = &JOB_NOTICES.catalogue.why;
  let assignee = item.assignee.clone().unwrap_or_else(|| JOB_NOTICES.any_worker.clone());

  // A look that could not work this item says so before anything else does: the queue's own road for the item is
  // broken, and no other reason on its line is worth reading until that is mended
  // (docs/agent-control.md, 「A take that cannot work an item says so」).
  if let Some(said) = standing.failed.get(&item.id) {
    return Why::system(crate::queue::take::CODE_FAILED, said.clone());
  }

  // What the take holds the item for: the seat's open ask, the answer that could not be carried out, or the
  // `wait` answer its orderer or the supervisor gave it. The wait's own sentence is worded as the catalogue words
  // an orderer's wait; the other two say themselves.
  if let Some((code, said)) = crate::queue::take::held_by(standing, item, standing.asks.get(&item.id)) {
    return match code {
      crate::queue::take::CODE_WAIT => Why {
        kind: code,
        source: "orderer",
        text: fill_marks(&why.let_wait, &[("why", &said)]),
      },
      _ => Why::system(code, said),
    };
  }

  if item.paused {
    return Why::system("paused", fill_marks(&why.paused, &[("queue", &item.queue)]));
  }

  if item.assignee.as_ref().is_some_and(|worker| !standing.knows(worker)) {
    return Why::system("unlaunchable", fill_marks(&why.unlaunchable, &[("assignee", &assignee)]));
  }

  if item.agent.is_none() && !standing.roles.iter().any(|role| role == item.role()) {
    return Why::system("role_unknown", fill_marks(&why.role_unknown, &[("role", item.role())]));
  }

  if let Some(refused) = agent_refusal(standing, item) {
    return Why::system("agent_refused", fill_marks(&why.agent_refused, &[("why", &refused)]));
  }

  if let Some(model) = item.asked_model()
    && item.agent.is_none()
    && standing.candidates(&item.queue, item.role(), model).next().is_none()
  {
    return Why::system(
      crate::queue::take::CODE_NO_SEAT,
      fill_marks(&why.no_candidate, &[("role", item.role()), ("model", model)]),
    );
  }

  // The machine has no room for a launch, so nothing is asked for and nothing carried out until it has. A screen
  // has fixed words of its own for this code; the figure each reason names stands in the sentence (docs/
  // agent-control.md, 「A launch waits for room」).
  if !standing.machine_held.is_empty() {
    return Why::system(
      crate::queue::take::CODE_ROOM,
      format!("the machine has no room for a launch: {}", standing.machine_held.join("; ")),
    );
  }

  if !standing.free_for(item.assignee.as_deref()) {
    return Why::system("no_checkout", fill_marks(&why.no_checkout, &[("assignee", &assignee)]));
  }

  let ready: Vec<&str> = idle
    .iter()
    .filter(|agent| standing.could_take(agent, item))
    .map(|agent| agent.name.as_str())
    .collect();

  if !ready.is_empty() {
    return Why::system("could_start", fill_marks(&why.could_start, &[("agents", &ready.join(", "))]));
  }

  let able: Vec<&RoleAgent> = standing
    .agents
    .iter()
    .filter(|agent| agent.enabled)
    .filter(|agent| match &item.agent {
      Some(name) => &agent.name == name,
      None => {
        agent.place.is_some()
          && Standing::launches(item, agent)
          && agent.role == item.role()
          && item.model.as_deref().is_none_or(|model| agent.runs(model))
      }
    })
    .collect();
  // A seat at rest asks for nothing of its own, so it is none of the seats this item waits on for a run to end or a
  // road to open: those reasons name only the seats that could still ask. An engine serving all of its runs at once
  // is read over every seat that could take it, resting or not, since it is the shared cause a screen has fixed
  // words for (docs/agent-control.md, 「A seat whose engine is full asks for nothing」).
  let asking: Vec<&RoleAgent> = able.iter().copied().filter(|agent| !agent.rest).collect();
  let unusable: Vec<String> = asking
    .iter()
    .filter(|agent| standing.free_now(agent))
    .filter_map(|agent| {
      let said = standing.unusable.get(&agent.name)?;

      Some(fill_marks(&why.unusable_named, &[("agent", &agent.name), ("why", said)]))
    })
    .collect();

  if !unusable.is_empty() {
    return Why::system(
      "agents_unusable",
      fill_marks(&why.agents_unusable, &[("agents", &unusable.join("; "))]),
    );
  }

  let filled: Vec<&str> = able
    .iter()
    .filter(|agent| standing.limited.contains(&agent.name))
    .map(|agent| agent.name.as_str())
    .collect();

  if !filled.is_empty() && filled.len() == able.len() {
    return Why::system(
      crate::queue::take::CODE_LIMIT,
      format!("the seats {} each serve all of their runs at once", filled.join(", ")),
    );
  }

  // Every seat that could take it rests: the item waits on the owner's switch, which moves by a hand and not by
  // room appearing (docs/role-agents.md, 「A seat at rest」).
  if !able.is_empty() && asking.is_empty() {
    let resting: Vec<&str> = able.iter().map(|agent| agent.name.as_str()).collect();

    return Why::system(
      "agents_resting",
      fill_marks(&why.agents_resting, &[("agents", &resting.join(", "))]),
    );
  }

  let names: Vec<&str> = asking.iter().map(|agent| agent.name.as_str()).collect();

  Why::system("agents_busy", fill_marks(&why.agents_busy, &[("agents", &names.join(", "))]))
}

/// Every reason the standing holds, as the store's `queue_reasons` keeps it (docs/agent-control.md, 「Every queue
/// notice carries the queue's standing」): each waiting item's, each idle agent's, each free agent's that cannot be
/// used now, each free agent's that rests and each free agent's that could take no open item.
pub fn reasons(standing: &Standing) -> Vec<crate::queue::reasons::Reason> {
  use crate::queue::reasons::Reason;

  let idle_now: Vec<Idle<'_>> = idle_agents(standing);
  let idle: Vec<&RoleAgent> = standing.agents.iter().filter(|agent| standing.free_agent(agent)).collect();
  let mut held: Vec<Reason> = waiting_in_order(standing)
    .into_iter()
    .map(|item| {
      let why = why_waiting(standing, item, &idle);

      Reason {
        subject: format!("item:{}", item.id),
        kind: "item".to_owned(),
        code: why.kind.to_owned(),
        reason: why.text,
        source: why.source.to_owned(),
      }
    })
    .collect();

  for agent in standing.agents.iter().filter(|agent| standing.free_now(agent)) {
    // An engine serving all of its runs at once is the reason a row gives first, wherever the seat's switch
    // stands, since it is the one a screen names by its fixed words. Beyond it, a seat at rest says it rests:
    // it is neither idle nor unable to be used, only held from asking by its own switch
    // (docs/role-agents.md, 「A seat at rest」).
    let (kind, code, reason) = if standing.limited.contains(agent.name.as_str()) {
      (
        "agent",
        crate::queue::take::CODE_LIMIT,
        standing.unusable.get(&agent.name).cloned().unwrap_or_default(),
      )
    } else if agent.rest {
      ("agent", "at-rest", JOB_NOTICES.catalogue.why.at_rest.clone())
    } else if let Some(why) = standing.unusable.get(&agent.name) {
      ("agent", "unusable", why.clone())
    } else if let Some(one) = standing.resting.get(&agent.name) {
      // A seat whose own job stands in the machine's turn keeps a row of its own before any idle reading: it
      // could take an item, and it is no agent with nothing going on.
      (
        "agent",
        "job-resting",
        fill_marks(
          &JOB_NOTICES.catalogue.why.job_resting,
          &[
            ("job", &one.job.to_string()),
            ("item", &one.item.to_string()),
            ("wait", resting_words(one.holding)),
          ],
        ),
      )
    } else if let Some(one) = idle_now.iter().find(|one| one.agent.name == agent.name) {
      let lines: Vec<String> = one.items.iter().map(|item| format!("#{}", item.id)).collect();

      (
        "idle",
        "idle-for",
        fill_marks(&JOB_NOTICES.catalogue.why.idle_for, &[("items", &lines.join(", "))]),
      )
    } else {
      ("agent", "nothing-to-take", JOB_NOTICES.catalogue.why.nothing_to_take.clone())
    };

    held.push(Reason {
      subject: format!("agent:{}", agent.name),
      kind: kind.to_owned(),
      code: code.to_owned(),
      reason,
      source: "system".to_owned(),
    });
  }

  held
}

/// The queue's look: the standing read, its reasons kept, the ordered take run, and every notice the queue owes
/// told. A deployment naming no job service looks at nothing.
pub async fn pass(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  gate: &Arc<dyn Gate>,
  data: &std::path::Path,
  nodes: &dyn crate::peers::node::NodeService,
  front: &Arc<crate::control::Front>,
) -> Result<(), String> {
  let Some(service) = JobService::of(vars) else { return Ok(()) };

  if let Err(why) = crate::label_values::publish(db, &service).await {
    eprintln!("queue: the label values were not published: {why}");
  }

  let now = crate::now_ms();

  let open = match open_items(&service).await {
    Ok(open) => open,
    Err(why) => return not_looked(db, vars, front, &why, now).await,
  };
  let mut standing = match held(db, nodes, open).await {
    Ok(standing) => standing,
    Err(why) => return not_looked(db, vars, front, &why.detail, now).await,
  };
  // A free agent the system knows cannot be used now is no idle agent (docs/agent-control.md, 「An agent that
  // cannot be used now」).
  let reading = crate::watches::availability::read(db, data, &standing.agents, &standing.carrying).await;

  standing.unusable = reading.unusable.clone();
  standing.limited = reading.limited.clone();

  standing.asks = crate::queue::take::holding(db, now).await.unwrap_or_else(|why| {
    eprintln!("queue: the standing asks were not read: {}", why.detail);
    BTreeMap::new()
  });
  // What the take's own look could not work, kept since then: each such item says that on its row, and none of
  // the queue's other reasons is worth reading over it (docs/agent-control.md, 「A take that cannot work an item
  // says so」).
  standing.failed = crate::queue::take::failures(db).await.unwrap_or_else(|why| {
    eprintln!("queue: what the take could not work was not read: {why}");
    BTreeMap::new()
  });

  crate::job_notices::read_catalogue_settings(db).await;
  crate::job_notices::hold_catalogue(now, catalogue(&standing, now));

  let since = match crate::queue::reasons::keep(db, &reasons(&standing), now).await {
    Ok(since) => since,
    Err(why) => {
      eprintln!("queue: the queue's reasons were not kept: {}", why.detail);
      BTreeMap::new()
    }
  };

  // Whether the look ran is noted where it can be read back: a look that has stood stopped is told to the owner
  // beside the items the take could not work, and let go by the next look that runs.
  let looked = crate::queue::take::pass(db, vars, front, &standing, now).await;

  front.take_stall().noted(&looked, now);

  if let Err(why) = looked {
    eprintln!("queue: the ordered take did not run: {why}");
  }

  standing.stalled = front.take_stall().told(now);

  if let Err(why) = tell_unused(db, vars, &standing, now).await {
    eprintln!("queue: the agents with nothing to take were not told: {why}");
  }

  if let Err(why) = tell_take_failures(db, vars, &standing).await {
    eprintln!("queue: what the take could not work was not told: {why}");
  }

  if let Err(why) = tell_room_waits(db, vars, &standing, &since, now).await {
    eprintln!("queue: an item waiting for room was not told: {why}");
  }

  if let Err(why) = crate::watches::availability::tell_changes(db, vars, &reading, &standing.agents).await {
    eprintln!("queue: a registration's or a node's change was not told: {why}");
  }

  if let Err(why) = tell_stuck(db, vars, &standing, now).await {
    eprintln!("queue: an item that cannot go was not told: {why}");
  }

  if let Err(why) = tell_drafts(db, vars).await {
    eprintln!("queue: a draft awaiting approval was not told: {why}");
  }

  if let Err(why) = tell_waits(db, vars).await {
    eprintln!("queue: a held item whose wait has ended was not told: {why}");
  }

  if let Err(why) = crate::job_notices::long_starts(db, vars).await {
    eprintln!("queue: a job that stays starting was not told: {why}");
  }

  if let Err(why) = crate::job_notices::long_waits(db, vars).await {
    eprintln!("queue: a job that waits long was not told again: {why}");
  }

  if let Err(why) = crate::watches::job_events::pass(db, vars, gate, front).await {
    eprintln!("queue: the job service's events were not told: {why}");
  }

  // Words kept for a running job while its turn could not take them are offered to that turn again.
  crate::job_words::offer_kept(db, gate).await;

  Ok(())
}

/// The minute pass where the queue could not be read at all: the stopped look is noted and told, and the pass
/// stops there. An empty reading is nobody's standing: telling one would take back the notices that still hold and
/// say the queue is clear when nothing was read. So only what the take could not work is told, from the items the
/// store still keeps failed and this look's own sentence
/// (docs/agent-control.md, 「A take that cannot work an item says so」).
async fn not_looked(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  front: &Arc<crate::control::Front>,
  why: &str,
  now: i64,
) -> Result<(), String> {
  let said = why.to_owned();

  front.take_stall().noted(&Err(said.clone()), now);
  eprintln!("queue: the ordered take did not run: {said}");

  let stalled = Standing {
    failed: crate::queue::take::failures(db).await.unwrap_or_default(),
    stalled: front.take_stall().told(now),
    ..Standing::default()
  };

  tell_take_failures(db, vars, &stalled).await
}

/// What cannot go told at once, as the owner adds, changes, switches or removes an agent or a role
/// (docs/agent-control.md, 「A label agency does not hold is refused as it is set」): the label values published
/// and the open items read and told as the minute pass tells them. A deployment naming no job service tells
/// nothing.
pub async fn agents_changed(
  db: &DatabaseConnection,
  nodes: &dyn crate::peers::node::NodeService,
  vars: &BTreeMap<String, String>,
) {
  let Some(service) = JobService::of(vars) else { return };

  if let Err(why) = crate::label_values::publish(db, &service).await {
    eprintln!("queue: the label values were not published: {why}");
  }

  let standing = match open_items(&service).await {
    Ok(open) => held(db, nodes, open).await.map_err(|why| why.detail),
    Err(why) => Err(why),
  };

  match standing {
    Ok(standing) => {
      if let Err(why) = tell_stuck(db, vars, &standing, crate::now_ms()).await {
        eprintln!("queue: an item no launch takes after an agent's change was not told: {why}");
      }
    }
    Err(why) => eprintln!("queue: the queue was not read after an agent's change: {why}"),
  }
}
