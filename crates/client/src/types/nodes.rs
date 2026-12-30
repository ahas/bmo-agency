//! Repositories, workers, nodes, grounds and workspaces.

use super::*;

/// Worker:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Worker {
  pub name: String,
  pub label: String,
  pub cwd: String,
  pub icon: Option<String>,
  pub builtin: bool,
  pub node_name: Option<String>,
  pub role: Option<String>,
  /// working while a job of its is starting or running, or idle
  pub state: String,
  /// The job it is working on, where it is working.
  #[serde(default)]
  pub job_id: Option<i64>,
  /// That job's item.
  #[serde(default)]
  pub item_id: Option<i64>,
  pub sampling: Value,
  pub session_id: Option<String>,
  pub run_count: i64,
  /// epoch milliseconds
  pub last_run_at: Option<i64>,
  /// The documents its session's prefix carries, in order: a relative path from its checkout, an absolute
  /// one where it stands.
  #[serde(default)]
  pub prefix_documents: Vec<String>,
}

/// WorkerDefinition:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerDefinition {
  pub trailer: String,
  pub handoff: Option<String>,
}

/// Workbench:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Workbench {
  pub root: String,
  pub scratches: Vec<Value>,
}

/// WorkerPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerPage {
  pub items: Vec<Worker>,
  pub more: bool,
}

/// The body that adds a worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerAdd {
  pub name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cwd: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub icon: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node_name: Option<String>,
  /// The documents its session's prefix carries, in order.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prefix_documents: Option<Vec<String>>,
}

/// The body that changes a worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sampling: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cwd: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub icon: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub stand: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bench: Option<bool>,
  /// The documents its session's prefix carries, in order, the list whole; an empty list clears it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prefix_documents: Option<Vec<String>>,
}

/// RepositoryPin: a repository's pinned provider and model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryPin {
  pub provider: String,
  pub model: String,
}

/// CheckoutJob: the job holding a checkout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutJob {
  pub job_id: Option<i64>,
  pub item_id: Option<i64>,
  /// the role the job runs as
  pub role: Option<String>,
}

/// RepositoryCheckout: one checkout of a repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryCheckout {
  pub name: String,
  pub path: String,
  /// The work node it stands on, or null for this machine.
  pub node_name: Option<String>,
  /// `base`, `support` or `node`
  pub kind: String,
  /// The job holding it, or null where it is free.
  pub job: Option<CheckoutJob>,
}

/// RepositoryRemoval: what a repository removal's first call answers, 428 `confirmation-required`: what the
/// removal would take and the token its second call names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryRemoval {
  /// `confirmation-required`
  pub code: String,
  pub error: String,
  /// the step that removes it
  pub next: String,
  pub repository_name: String,
  /// every checkout the removal takes, base, support and node
  pub checkouts: Vec<RepositoryCheckout>,
  /// the token the second call names as its `confirmation`
  pub confirmation: String,
  /// when the token lapses, in epoch milliseconds
  pub expires_at: i64,
}

/// SamplingSetting: one setting a sampling may hold, with its bounds; a switch has none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SamplingSetting {
  pub name: String,
  /// Whether it takes on or off rather than a number.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub switch: Option<bool>,
  /// Whether the chat template reads it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub template: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub min: Option<f64>,
  /// the most it takes, or null where it is held below the registration's window
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub max: Option<f64>,
  /// Whether the least value itself is refused.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub above_min: Option<bool>,
  /// Whether only whole numbers are taken.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub whole: Option<bool>,
}

/// NodeCheckoutAsk: one checkout on a work node a repository's change names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NodeCheckoutAsk {
  pub node_name: String,
  /// written from the node's home or absolute; null for the default beside the base's folder
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub path: Option<String>,
}

/// WorkNode: one node the node service keeps, with whether it takes jobs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkNode {
  pub name: String,
  pub label: String,
  /// `ssh`, or `hub` for a node reached through a hub
  pub kind: String,
  /// the services the node service reserves it for, or null
  pub role: Option<String>,
  pub state: String,
  /// epoch seconds
  pub checked_at: Option<i64>,
  pub takes_jobs: bool,
  /// why it takes no jobs, or null where it takes them
  pub jobs_refusal: Option<String>,
}

/// WorkNodeList: the nodes the node service keeps, in its list's order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkNodeList {
  pub items: Vec<WorkNode>,
  pub more: bool,
}

/// PersonNode: one owned node an account is an owner of.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonNode {
  pub owner_account: String,
  pub node: String,
  /// Whether the node is co-owned with other accounts for the account.
  pub co_owned: bool,
  /// Whether this is the account's own machine.
  #[serde(default)]
  pub own: bool,
  /// Whether this is the account's default node, the one its runs are placed on; one an account at most.
  #[serde(default, rename = "default")]
  pub is_default: bool,
  /// epoch milliseconds
  pub set_at: i64,
  /// Whether the node's link is up now: connected and heard from in the last twenty seconds.
  #[serde(default)]
  pub linked: bool,
}

/// PersonNodeList: every account's node, by account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonNodeList {
  pub items: Vec<PersonNode>,
  pub more: bool,
}

/// PersonGround: the folders of an account's own ground that agency keeps: the home its isolation node
/// runs as, and the work folder kept for every agent whose owner account it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonGround {
  pub account: i64,
  pub folders: Vec<String>,
}

/// RunGround: the ground the job running now on a worker stands on: the ground of the account its run acts
/// for, then the worker's own work folder and its workbench folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunGround {
  pub worker: String,
  pub job: i64,
  /// The item the job works.
  pub item: i64,
  pub account: i64,
  pub folders: Vec<String>,
}

/// UnitGround: the folders of an organisation unit's own ground that agency keeps: the work folder kept for
/// every agent filed under the unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitGround {
  pub unit: i64,
  pub folders: Vec<String>,
}

/// The body that sets one node of an account: a node the node service keeps that it reserves for no
/// service, a hub node or one reached over SSH alike, and the record's marks, each false where left out.
/// The `own` and `default` marks place a run, so they stand where a hub link can carry it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonNodeAsk {
  pub node: String,
  /// Whether the node is co-owned with other accounts for the account.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub co_owned: Option<bool>,
  /// The co-owned mark under its older name, read the same.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub shared: Option<bool>,
  /// Whether the node is the account's own machine.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub own: Option<bool>,
  /// Whether the node is the account's default node, clearing the mark on its others.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub default: Option<bool>,
}

/// UnitNode: one node an organisation unit holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitNode {
  pub unit: i64,
  pub node: String,
  /// epoch milliseconds
  pub set_at: i64,
}

/// UnitNodeList: every unit's nodes, by unit and node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitNodeList {
  pub items: Vec<UnitNode>,
  pub more: bool,
}

/// The body that gives a unit a node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitNodeAsk {
  pub node: String,
}

/// NodeReach: the nodes one account reaches, which a service above reads in one call instead of restating
/// the rule: the nodes its records name, and the platform's shared nodes besides where the account is the
/// administrator's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NodeReach {
  pub account: String,
  /// The node names the account reaches, in the node service's own order.
  pub nodes: Vec<String>,
}

/// NodeAccess: whether a caller reaches a node, as the node service's tool asks it before it runs a command there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NodeAccess {
  pub node: String,
  /// The accounts whose record names the node, or whose isolation node it is.
  pub owners: Vec<String>,
  /// The account the machine belongs to, which answers for what is changed on it: the one whose record marks the
  /// node its own machine, else the one owner where a single account owns it; null otherwise.
  #[serde(default)]
  pub machine_owner: Option<String>,
  /// Whether the node is shared: no account's record and no unit's names it.
  #[serde(default)]
  pub shared: bool,
  /// The units holding the node, by id.
  #[serde(default)]
  pub units: Vec<i64>,
  pub agent: String,
  /// The account the caller acts for; null for the deployment's own.
  pub account: Option<String>,
  /// Whether the caller holds the administrator's grant, which a supervisor of the administrator's own account
  /// holds: where it is true, `account` names that account.
  pub administrator: bool,
  pub reaches: bool,
  /// The node path of the caller's account's workplace root where its record names the node co-owned; null
  /// otherwise.
  pub root: Option<String>,
}

/// Repository: one repository as its row holds it, with its checkouts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
  pub name: String,
  pub label: Option<String>,
  pub icon: Option<String>,
  pub owner_account: Option<i64>,
  /// The organisation unit it belongs to in place of an account, whose people's agents alone work on it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner_unit: Option<i64>,
  pub path: String,
  pub node_name: Option<String>,
  pub prefix_documents: Vec<String>,
  pub preamble: Option<String>,
  pub rules: Option<String>,
  pub dev_command: Option<String>,
  pub pin: Option<RepositoryPin>,
  /// a folder holding other repositories' checkouts below it, whose own tree its jobs never write
  #[serde(default)]
  pub umbrella: bool,
  /// the one repository host work goes to, an item naming no repository
  #[serde(default)]
  pub host: bool,
  pub downgrade_heal: bool,
  /// each setting it holds by name: a number or a switch; a setting left out is the engine's own default
  pub sampling: Option<BTreeMap<String, Value>>,
  /// every setting its sampling may hold, with its bounds
  pub sampling_settings: Vec<SamplingSetting>,
  pub checkouts: Vec<RepositoryCheckout>,
}

/// RepositoryList: every repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryList {
  pub items: Vec<Repository>,
  pub more: bool,
}

/// RepositoryAsk: the body that adds a repository, or the fields a change names.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner_account: Option<i64>,
  /// The organisation unit an added repository is filed under in place of an account, by a head of the unit.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner_unit: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub path: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prefix_documents: Option<Vec<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub preamble: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub rules: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub dev_command: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub pin: Option<Option<RepositoryPin>>,
  /// an umbrella, which takes no support checkouts and no node checkouts
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub umbrella: Option<bool>,
  /// the one repository host work goes to; marking it takes the mark off the row that held it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub host: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub downgrade_heal: Option<bool>,
  /// each setting by name, a number, a switch, or null to leave it to the engine
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sampling: Option<BTreeMap<String, Value>>,
  /// the checkouts on the work nodes, the list whole; a change only
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node_checkouts: Option<Vec<NodeCheckoutAsk>>,
  /// ready the repository's bench; a change only
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bench: Option<bool>,
}

/// WorkspaceFile: one file an item's branch changes against the main it was cut from, the lines added and removed
/// (none for a binary or untracked file), and whether the change stands open in the checkout rather than committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFile {
  pub path: String,
  pub added: Option<i64>,
  pub removed: Option<i64>,
  pub open: bool,
}

/// WorkspaceDevServer: the dev server of the checkout standing on an item's branch: the checkout whose server it
/// is, whether it runs, the addresses its processes listen on and its log file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDevServer {
  pub checkout: String,
  pub running: bool,
  pub addresses: Vec<String>,
  pub log: String,
  /// The last lines of its log.
  pub log_tail: Vec<String>,
}

/// WorkspaceBranch: an item's branch in one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceBranch {
  pub repository: String,
  pub branch: String,
  /// The checkout standing on the branch, by its name where agency holds it.
  pub checkout: Option<String>,
  /// The folder standing on the branch, none where no worktree has it checked out.
  pub path: Option<String>,
  /// The main it is read against: the remote's where git here knows it, else the base's own.
  pub main: String,
  /// Commits on the branch that main lacks.
  pub ahead: i64,
  /// Commits on main that the branch lacks.
  pub behind: i64,
  /// Whether main holds the whole branch and nothing stands open on it.
  pub landed: bool,
  pub files: Vec<WorkspaceFile>,
  /// The branch's diff against main with what stands open in its checkout, cut where `patchCut` says.
  pub patch: String,
  pub patch_cut: bool,
  pub dev_server: Option<WorkspaceDevServer>,
}

/// WorkspaceOverlap: files two live items both change in one repository, `clash` those git cannot merge and
/// `later` the item of the two that merges after the other, where that is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceOverlap {
  pub repository: String,
  pub items: Vec<i64>,
  pub files: Vec<String>,
  pub clash: Vec<String>,
  pub later: Option<i64>,
}

/// WorkspaceMainClash: the files a live item's branch clashes with main on in one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceMainClash {
  pub repository: String,
  pub item: i64,
  pub files: Vec<String>,
}

/// Workspace: an item's job branch in every repository it stands in, its jobs, its clashes with main and the
/// overlaps with other live items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
  pub item_id: i64,
  pub branch: String,
  /// Whether a job of the item is at work, which holds a clean.
  pub at_work: bool,
  pub jobs: Vec<WorkspaceJob>,
  pub branches: Vec<WorkspaceBranch>,
  pub overlaps: Vec<WorkspaceOverlap>,
  pub main_clashes: Vec<WorkspaceMainClash>,
}

/// WorkspaceOverlaps: every overlap between live items, and every clash of one with main.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceOverlaps {
  pub overlaps: Vec<WorkspaceOverlap>,
  pub main_clashes: Vec<WorkspaceMainClash>,
}

/// WorkspaceCleaned: what a clean of an item's workspace did, one line each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCleaned {
  pub lines: Vec<String>,
}
