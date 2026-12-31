//! Roles, agents' roles and their roads.

use super::*;

/// AgentRoleBundle: a bundle a role may give, by its name and the label a screen writes it by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoleBundle {
  pub name: String,
  pub label: String,
}

/// RoleSessions: whether a role's runs go on in the session an earlier run left while its cache is warm,
/// `keep`, or each open a session of its own, `fresh`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RoleSessions {
  #[default]
  Keep,
  Fresh,
}

/// AgentRole: one role an agent may hold, as the store keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRole {
  pub name: String,
  pub label: String,
  pub bundles: Vec<AgentRoleBundle>,
  /// The most of its agents that run a send at once; null where it is unbounded.
  pub max_concurrent: Option<i64>,
  /// The prompt its agents are given before their own; null where it carries none.
  pub prompt: Option<String>,
  /// The tier its work key `role:<name>` is assigned; null where none is.
  pub tier: Option<String>,
  /// Whether its runs keep their sessions.
  pub sessions: RoleSessions,
  /// How many agent rows hold it.
  pub agents: i64,
  /// Whether a kind's own is it, which keeps it from being removed.
  pub kind_default: bool,
}

/// AgentRoleList: every role an agent may hold, and every bundle a role may give.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoleList {
  pub roles: Vec<AgentRole>,
  pub bundles: Vec<AgentRoleBundle>,
}

/// AgentRoleAsk: the body that adds a role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoleAsk {
  /// kebab-case, held by no role and no co-worker role
  pub name: String,
  pub label: String,
  /// bundle names the policy declares
  pub bundles: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub max_concurrent: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tier: Option<String>,
  /// `keep` where none is named
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sessions: Option<RoleSessions>,
}

/// AgentRoleChange: a change to a role; a field left out keeps what it holds, and a bound, a prompt or a
/// tier given as null is cleared.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoleChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bundles: Option<Vec<String>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub max_concurrent: Option<Option<i64>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub prompt: Option<Option<String>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub tier: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sessions: Option<RoleSessions>,
}

/// RoleBundle: one bundle a role may give, with its kebab-case code and its label.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleBundle {
  pub name: String,
  pub code: String,
  pub label: String,
}

/// Role: one role as its row holds it, and what stands of it now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Role {
  pub name: String,
  pub code: String,
  pub label: String,
  pub prompt: Option<String>,
  pub description: Option<String>,
  pub bundles: Vec<RoleBundle>,
  /// the skills its runs carry, or null where it names none and its runs carry the whole plugin the release
  /// places for it
  #[serde(default)]
  pub skills: Option<Vec<String>>,
  pub line: String,
  /// its agents, in the order a run looks for a free one
  #[serde(default)]
  pub agents: Vec<RoleAgent>,
  /// the most of its runs that go at once: how many of its agents are switched on
  pub max_concurrent: i64,
  /// Whether a run of it a supervisor asks goes out on that supervisor's road: its switched-on agents name no
  /// road, or each follows its asker; a screen shows its road as the supervisor's.
  #[serde(default)]
  pub follows_supervisor: bool,
  /// whether its agents follow the supervisor that asks a run of them, each one's own road standing where no
  /// supervisor's does or that road cannot answer now; an agent's own setting stands over it
  #[serde(default)]
  pub follows_asker: bool,
  /// the unit that declared it, which takes it away as it is removed; null where the policy seeded it or a person
  /// added it (docs/agent-roles.md, 「A role a unit declares」)
  #[serde(default)]
  pub declared_by: Option<String>,
  /// on a read for a supervisor (`askedBy`), that supervisor; its agents are then only the seats its runs may take
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asked_by: Option<String>,
  /// on a read for a supervisor (`askedBy`), the roads that supervisor's research setting names, which a research
  /// it asks goes out on before any its seats follow or hold; empty where it takes the research agents' own
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asker_research_roads: Option<Vec<AgentRoad>>,
  /// on a read of one role that features are told with, how each stands
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub functions: Option<Vec<RoleFunction>>,
  /// the text a run of it is given beside its prompt where its program stands on a provider, by provider
  #[serde(default)]
  pub provider_prompts: std::collections::BTreeMap<String, String>,
  /// whether its prompt is the release's, written again at each start, or a person's own, left alone
  #[serde(default)]
  pub prompt_follows_release: bool,
  /// whether its prompt differs from the text the release gives it now; false where the release gives it none
  #[serde(default)]
  pub prompt_differs_from_release: bool,
  /// the providers whose prompt of this role is the release's
  #[serde(default)]
  pub provider_prompts_following: Vec<String>,
  /// the providers whose prompt of this role differs from the text the release gives it now
  #[serde(default)]
  pub provider_prompts_differing: Vec<String>,
  pub running: i64,
  pub waiting: i64,
  /// the provider its next run goes out on, or null where none of its agents' roads can answer or none
  /// names a road
  pub provider: Option<String>,
  pub waiting_for: Option<String>,
  /// on a change, what the change does to the runs of the role going now: `run-to-end`, each finishing as it was
  /// admitted and the change holding from the next admission (docs/change-branches.md); absent where none goes
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
}

/// RoleList: every role, every bundle a role may give, every skill a role or an agent may name and every line
/// a role may name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleList {
  pub roles: Vec<Role>,
  pub bundles: Vec<RoleBundle>,
  /// the name of every skill a plugin of the release carries or a service offers
  #[serde(default)]
  pub skills: Vec<String>,
  pub lines: Vec<String>,
}

/// DeclaredRolesRemoved: the roles a removed unit had declared, taken away with their agents (docs/agent-roles.md,
/// 「A role a unit declares」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeclaredRolesRemoved {
  pub removed: Vec<String>,
}

/// RoleAsk: the body that adds a role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAsk {
  pub name: String,
  pub label: String,
  pub bundles: Vec<String>,
  pub line: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub description: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub skills: Option<Vec<String>>,
  /// the text a run of it is given beside its prompt where its program stands on a provider, by provider
  #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
  pub provider_prompts: std::collections::BTreeMap<String, String>,
  /// whether the prompt it is given is the release's, written from its file at once, rather than the text the
  /// body holds
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt_follows_release: Option<bool>,
  /// the providers whose prompt of this role is the release's, written from its file at once
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider_prompts_follow_release: Option<Vec<String>>,
  /// whether its agents follow the supervisor that asks a run of them; false where it names none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follows_asker: Option<bool>,
  /// the unit declaring it, 1 to 40 lowercase letters, digits and hyphens
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub declared_by: Option<String>,
}

/// RoleChange: the fields a change of a role names; a prompt, a description or the skills given as null clears
/// it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bundles: Option<Vec<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub line: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub prompt: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub description: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub skills: Option<Option<Vec<String>>>,
  /// each provider's prompt set, or taken away where it is given as null; a provider left out stands as it is
  #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
  pub provider_prompts: std::collections::BTreeMap<String, Option<String>>,
  /// put the role's own prompt back to the release's, written into the row at once, or mark what it holds as
  /// the writer's own
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt_follows_release: Option<bool>,
  /// the providers whose prompt of this role is taken back to the release's
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider_prompts_follow_release: Option<Vec<String>>,
  /// whether its agents follow the supervisor that asks a run of them
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follows_asker: Option<bool>,
  /// the unit taking the role over, where no other unit declared it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub declared_by: Option<String>,
}

/// RoleAgent: one agent of a role as its row holds it (docs/role-agents.md): one seat of the role, on the one
/// road its runs go out on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgent {
  /// its key, which every reference names it by and which never changes
  pub name: String,
  /// the name a screen shows it by, unique among its owner's agents; null where its key stands for it
  #[serde(default)]
  pub label: Option<String>,
  pub role: String,
  /// the login account whose seat it is; null for the deployment's own
  #[serde(default)]
  pub owner_account: Option<i64>,
  /// the organisation unit whose seat it is; null where it is no unit's
  #[serde(default)]
  pub owner_unit: Option<i64>,
  /// its first road's provider, or null where it holds no road and follows the supervisor that asks it
  pub provider: Option<String>,
  /// its first road's account, where the provider holds logins
  #[serde(default)]
  pub account: Option<String>,
  pub model: Option<String>,
  pub effort: Option<String>,
  /// `on`, `off`, or null for the provider's own
  pub thinking: Option<String>,
  /// the most tokens its runs' thinking may spend, where the provider's program reads a cap; null for the
  /// program's own
  #[serde(default)]
  pub thinking_budget: Option<i64>,
  pub answer_tokens: Option<i64>,
  /// the model its program may consult, or null for none
  #[serde(default)]
  pub advisor: Option<String>,
  /// the model its subagents run on, or null for its own
  #[serde(default)]
  pub subagent_model: Option<String>,
  /// an agent switched off takes no run
  pub enabled: bool,
  /// whether the session its last answered run kept is pinged before its cache cools
  pub keeps_cache: bool,
  /// the queue it takes work of its own from, by its name; null for a seat of no place, which asks for nothing and takes only the runs that name it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub place: Option<String>,
  /// whether it rests: a resting seat asks for no item of its own, and still takes a run that names it
  #[serde(default)]
  pub rest: bool,
  /// whether it rests while the provider of its road is at its peak hours (docs/peak-hours.md)
  #[serde(default)]
  pub peak_rest: bool,
  /// until when, in epoch seconds, it was told to work through the peak; null where it was not
  #[serde(default)]
  pub peak_work_until: Option<i64>,
  /// when it is free of the peak hours it rests for now, in epoch seconds; null where it does not
  #[serde(default)]
  pub peak_rest_until: Option<i64>,
  /// whether it is used in projects: off, it is copied into no project and its copies take no work
  #[serde(default = "place_use_by_default")]
  pub place_use: bool,
  /// a declaration the agents people are given are made from: it names no owner, takes no run and is taken by no launch
  #[serde(default)]
  pub declared: bool,
  /// for a declaration, whether the people given an agent of it may change that agent
  #[serde(default = "editable_by_default")]
  pub editable: bool,
  /// for a declaration, the groups of its settings held fixed on the agents given of it: `roads`, `switch`,
  /// `instructions` and `settings`; empty where it is editable
  #[serde(default)]
  pub fixed: Vec<String>,
  /// for a declaration, whether it locks its role: no link below declares the role, and its link's declarations
  /// stand for every person under it
  #[serde(default)]
  pub locked: bool,
  /// the declaration an agent was given of, null for one given of none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub declared_from: Option<String>,
  /// the service that brought a declaration, or a seat given of one, and removes it; null for a row of a link or of
  /// a person
  #[serde(default)]
  pub declared_by: Option<String>,
  /// the seat it was copied of into its place, or null where it is no copy
  #[serde(default)]
  pub copied_from: Option<String>,
  /// whether its runs keep their sessions
  pub sessions: RoleSessions,
  /// its compaction threshold, or null where the ratio its provider declares stands
  pub fold_ratio: Option<f64>,
  /// what it lays over its role's preset, each null where the role's own stands
  pub prompt: Option<String>,
  /// by provider, the text in place of its role's provider prompt, an empty one giving none; a provider it does
  /// not name follows its role
  #[serde(default)]
  pub provider_prompts: BTreeMap<String, String>,
  pub bundles: Option<Vec<String>>,
  pub skills: Option<Vec<String>>,
  /// the built-in extensions whose MCP tools it is held off, by name
  #[serde(default)]
  pub mcp_off: Vec<String>,
  /// epoch milliseconds
  pub added_at: i64,
  /// whether it follows its asker, its own road standing where no supervisor's does or that road cannot answer
  /// now, or null where its role's setting stands
  #[serde(default)]
  pub follows_asker: Option<bool>,
  /// whether a run of it a supervisor asks goes out on that supervisor's road: it names no road, or it follows
  /// its asker by its own setting or its role's
  #[serde(default)]
  pub follows_supervisor: bool,
  /// whether a run stands let in on it now
  #[serde(default)]
  pub carries: bool,
  /// its roads in order, a later one asked only where those above it cannot answer for a clear reason
  /// (docs/role-agents.md, 「An agent's roads」)
  #[serde(default)]
  pub roads: Vec<AgentRoad>,
  /// the position in `roads` of the road its runs go out on now, which a run tries first and passes to the next
  /// where it cannot answer for a clear reason (docs/role-agents.md, 「An agent's roads」)
  #[serde(default)]
  pub road_in_use: i64,
  /// on a role read for a supervisor (`askedBy`), that supervisor's roads a run it asks goes out on before this
  /// agent's own: all of them where the agent follows its asker, none where it does not
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asker_roads: Option<Vec<AgentRoad>>,
  /// for a copy, the settings its project set for itself, which its source's changes do not reach
  #[serde(default)]
  pub overrides: Vec<String>,
  /// for a copy, whether its source is gone: it stays off until its work ends and is then removed
  #[serde(default)]
  pub ending: bool,
  /// on a change, what the change does to the run it carries: `run-to-end`, the run finishing as it was admitted
  /// and the change holding from the next admission (docs/change-branches.md); absent where it carries none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
}

/// RoleAgentPage: the agents, by role and name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentPage {
  pub items: Vec<RoleAgent>,
}

/// RoleAgentAsk: the body that adds an agent to a role; every field but the role is optional.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentAsk {
  pub role: String,
  /// kebab-case; the role and a number where none is named
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(flatten)]
  pub fields: RoleAgentChange,
}

/// RoleAgentCopyAsk: the body that copies a seat into a place.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentCopyAsk {
  /// the queue the copy takes work of its own from
  pub place: String,
}

/// RoleFunction: a feature a service runs itself, as the role it is told with is read (docs/agent-roles.md,
/// 「A feature's agent」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleFunction {
  pub name: String,
  pub on: bool,
  /// why it rests and where its agent is picked, null while it is on
  #[serde(default)]
  pub why: Option<String>,
  /// the roads it goes out on, in order; empty where the service goes on with the agents it already runs
  pub roads: Vec<AgentRoad>,
}

/// AgentFunction: one feature an agent is picked for, and how it stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentFunction {
  pub name: String,
  /// the role whose agent takes it where none is picked
  pub role: String,
  /// an agent's name, `off`, or null for the default
  pub agent: Option<String>,
  /// what would take it now; both null while it rests, or where the service goes on with its own agents
  pub provider: Option<String>,
  pub model: Option<String>,
  /// why it rests, as a kebab-case code and a sentence; null while it is on
  pub code: Option<String>,
  pub why: Option<String>,
  /// the roads ahead of the one answering that were passed over, in their order
  #[serde(default)]
  pub passed: Vec<AgentPassedRoad>,
}

/// AgentPassedRoad: a road passed over on the way to the one that answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentPassedRoad {
  pub provider: String,
  pub model: String,
  /// `not-owner`, `closed`, `refused` or `failed`
  pub code: String,
  pub why: String,
  /// when the failure was met, in epoch milliseconds; null for a road that was not tried
  pub at: Option<i64>,
}

/// AgentWantingModel: a model looked at for a role and why it was not given it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentWantingModel {
  pub provider: String,
  pub model: String,
  /// `wrong-answer`, `no-pictures`, `no-answer`, `not-owner` or `closed`
  pub code: String,
}

/// AgentWantingRole: a role that waits for a model that can do its work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentWantingRole {
  pub role: String,
  pub label: String,
  /// the models looked at; empty where none is registered
  pub models: Vec<AgentWantingModel>,
}

/// AgentFunctionList: every feature an agent is picked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentFunctionList {
  pub functions: Vec<AgentFunction>,
  /// the roles with no model that can do their work
  #[serde(default)]
  pub wanting: Vec<AgentWantingRole>,
}

/// AgentFunctionChange: the body that picks a feature's agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentFunctionChange {
  /// an agent's name, `off`, or null for the default
  pub agent: Option<String>,
}

/// AgentRoad: one road of a supervisor's or an agent's list (docs/role-agents.md, 「An agent's roads」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoad {
  pub provider: String,
  /// the account it goes out on, where the provider holds logins; null on a provider that holds none, and on a
  /// person's or a unit's road whose supply chooses it
  #[serde(default)]
  pub account: Option<String>,
  pub model: String,
  #[serde(default)]
  pub effort: Option<String>,
  #[serde(default)]
  pub thinking: Option<String>,
  /// the most tokens a run's thinking may spend, where its provider's program reads a cap; null for the
  /// program's own
  #[serde(default)]
  pub thinking_budget: Option<i64>,
  #[serde(default)]
  pub answer_tokens: Option<i64>,
  #[serde(default)]
  pub advisor: Option<String>,
  /// the model an agent's road names for its subagents, or null for the road's own; no supervisor's road names one
  #[serde(default)]
  pub subagent_model: Option<String>,
}

/// RoadAdd: one road added to a supervisor's or an agent's list, at `position` counted from 0, or last where none is
/// named.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadAdd {
  #[serde(flatten)]
  pub road: AgentRoad,
  #[serde(default)]
  pub position: Option<i64>,
}

/// RoadChange: the fields a change of one road of a list names; a field given as null is cleared.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub account: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub effort: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub thinking: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub thinking_budget: Option<Option<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub answer_tokens: Option<Option<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub advisor: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub subagent_model: Option<Option<String>>,
}

/// FallbackMove: the position a road of a list, or a role in the roles' order, moves to, counted from 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FallbackMove {
  pub to: i64,
}

/// RoleAgentChange: the fields a change of an agent names; a field given as null is cleared, which for an
/// override gives the role's own back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentChange {
  /// the name a screen shows it by, unique among its owner's agents, at most 64 characters; null shows it by its
  /// key. Renaming an agent is changing this; its key never changes.
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub label: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub provider: Option<Option<String>>,
  /// the first road's account, where its provider holds logins
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub account: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub model: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub effort: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub thinking: Option<Option<String>>,
  /// the most tokens its runs' thinking may spend; null for the program's own
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub thinking_budget: Option<Option<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub answer_tokens: Option<Option<i64>>,
  /// the model its program may consult, a model of the provider or a family word; null for none
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub advisor: Option<Option<String>>,
  /// the model its subagents run on, a model of the provider or a family word; null for its own
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub subagent_model: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub keeps_cache: Option<bool>,
  /// the queue the seat takes work of its own from; null for a seat of no place
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub place: Option<Option<String>>,
  /// whether the seat rests: it asks for no item of its own while it does
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub rest: Option<bool>,
  /// whether it rests while the provider of its road is at its peak hours
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub peak_rest: Option<bool>,
  /// true works through the peak it rests for now, false rests again; 409 `not-peak-resting` where it rests for
  /// none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub peak_work: Option<bool>,
  /// whether the seat is used in projects: off, it is copied into no project and its copies take no work
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub place_use: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub declared: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub editable: Option<bool>,
  /// for a declaration, the groups held fixed on the agents given of it; the editable switch is set with it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub fixed: Option<Vec<String>>,
  /// for a declaration, whether it locks its role against the links below
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub locked: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sessions: Option<RoleSessions>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub fold_ratio: Option<Option<f64>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub prompt: Option<Option<String>>,
  /// by provider: a text in place of its role's provider prompt, an empty one for none, or null to give the
  /// role's back; a provider not named stands as it is
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider_prompts: Option<BTreeMap<String, Option<String>>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub bundles: Option<Option<Vec<String>>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub skills: Option<Option<Vec<String>>>,
  /// the built-in extensions whose MCP tools it is held off, by name; null or empty holds none off
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub mcp_off: Option<Option<Vec<String>>>,
  /// whether it follows its asker, its own road standing where no supervisor's does or that road cannot answer
  /// now; null gives its role's setting back
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub follows_asker: Option<Option<bool>>,
  /// for a copy, the settings handed back to its source's value, by name (`label`, `homeNode`, `roads`,
  /// `followsAsker`, `enabled`, `peakRest`, `prompt`, `providerPrompts`, `bundles`, `skills`, `mcpOff`, `keepsCache`, `sessions`, `foldRatio`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follow: Option<Vec<String>>,
  /// for a copy, the settings marked as the copy's own at the value they have once the request's other fields
  /// are laid, by the same names; none is named in `follow` too
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub own: Option<Vec<String>>,
}

/// RoleSession: one session a role's runs opened, and whether the next run of its key would resume it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleSession {
  pub id: i64,
  pub session_id: String,
  pub path: String,
  pub provider: String,
  pub model: String,
  pub effort: Option<String>,
  pub account: Option<String>,
  /// epoch milliseconds
  pub opened_at: i64,
  /// epoch milliseconds
  pub last_answered_at: Option<i64>,
  pub runs: i64,
  pub context: RoleSessionContext,
  pub valid: bool,
}

/// RoleSessionContext: what a session's last answered send carried.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleSessionContext {
  /// The tokens it carried, or null where none was read.
  pub tokens: Option<i64>,
  /// The share of the window they filled, from 0 to 1, or null.
  pub share: Option<f64>,
}

/// RoleSessionPage: the sessions a role's runs opened, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleSessionPage {
  pub items: Vec<RoleSession>,
  pub more: bool,
}

/// RoleSessionsQuery: the page of a role's sessions asked for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleSessionsQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// One road added to an agent's list (docs/role-agents.md, 「An agent's roads」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddRoad {
  /// the agent's name
  pub agent: String,
  #[serde(flatten)]
  pub road: AgentRoad,
  /// where it stands, counted from 0; last where none is named
  #[serde(default)]
  pub position: Option<i64>,
}

/// One road of an agent's list changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetRoad {
  /// the agent's name
  pub agent: String,
  /// the road's position, counted from 0
  pub position: i64,
  #[serde(flatten)]
  pub change: RoadChange,
}

/// One road of an agent's list removed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RemoveRoad {
  /// the agent's name
  pub agent: String,
  /// the road's position, counted from 0
  pub position: i64,
}

/// One road of an agent's list moved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MoveRoad {
  /// the agent's name
  pub agent: String,
  /// the road's position, counted from 0
  pub position: i64,
  /// the position it moves to, counted from 0
  pub to: i64,
}

// A declaration lets its people change the agents given of it unless it says otherwise.
fn editable_by_default() -> bool {
  true
}

// An agent is used in projects unless it says otherwise.
fn place_use_by_default() -> bool {
  true
}
