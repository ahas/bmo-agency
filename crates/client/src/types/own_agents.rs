//! A person's own agents, roles, providers and models.

use super::*;

/// Whether a person may make one kind of change over the agents supplied to them, and the link that said so.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnPermission {
  pub allowed: bool,
  /// `platform` or `unit:<id>`, none where the default stands.
  pub from: Option<String>,
}

/// One agent of a person's: the agent where it stands, the seat supplied where it is one, and whether the person's
/// own changes stand over that seat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnAgent {
  pub name: String,
  /// The agent's row as the role agents' routes answer it; none for a seat supplied that no longer stands.
  pub agent: Option<RoleAgent>,
  /// The seat supplied: its `road` (`provider`, `model`, `effort`, or null to follow the asker) and `from`, the link
  /// whose composition supplied it, null for the platform's own rule. None for an agent of the person's own.
  pub supplied: Option<Value>,
  /// the groups a declaration holds fixed on it: `roads`, `switch`, `instructions`, `extensions`, `settings`
  pub fixed: Vec<String>,
  /// where each of its settings comes from
  pub origins: OwnOrigins,
  /// Whether a supplied agent stands otherwise than supplied in any group.
  pub changed: bool,
}

/// Where a setting of a person's agent comes from: `role`, it follows its role; `default`, it stands as an added
/// agent starts, its role holding no value for it; `supplied`, the organisation's value; `own`, set for this agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OwnOrigin {
  Role,
  Default,
  Supplied,
  Own,
}

/// Where each setting of a person's agent comes from, by the setting's name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnOrigins {
  pub prompt: OwnOrigin,
  /// by provider, for the providers the agent names; one it does not name follows its role
  pub provider_prompts: BTreeMap<String, OwnOrigin>,
  pub bundles: OwnOrigin,
  pub skills: OwnOrigin,
  pub follows_asker: OwnOrigin,
  pub mcp_off: OwnOrigin,
  pub sessions: OwnOrigin,
  pub keeps_cache: OwnOrigin,
  pub fold_ratio: OwnOrigin,
}

/// What an agent of a role follows where it lays nothing of its own, as it holds for the person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnPreset {
  pub prompt: Option<String>,
  pub provider_prompts: BTreeMap<String, String>,
  /// The bundles' names.
  pub bundles: Vec<String>,
  pub skills: Vec<String>,
  pub follows_asker: bool,
}

/// One role as it stands for a person, with their agents of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRole {
  pub role: String,
  pub label: String,
  pub description: Option<String>,
  pub line: String,
  pub off: bool,
  /// The link that turned the role off, where one did.
  pub off_from: Option<String>,
  /// The most agents of the role a person holds.
  pub most: i64,
  pub preset: OwnPreset,
  pub agents: Vec<OwnAgent>,
}

/// A provider a person's road may name: every provider the build carries, each standing off for the person
/// where the owner's switch or their chain says so.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnProvider {
  pub name: String,
  pub label: String,
  pub lines: Vec<String>,
  /// null while its sources stand open for the person; `owner` where the owner's switch stands it off,
  /// `chain` where the person's chain holds `provider.<code>.offered` off.
  #[serde(default)]
  pub off: Option<String>,
  /// The link that closed it, where the chain did.
  #[serde(default)]
  pub from: Option<String>,
}

/// The agents supplied to a person and their own changes over them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnAgents {
  pub account: i64,
  /// Whether they may add agents of their own and switch a supplied one off.
  pub add: OwnPermission,
  /// Whether they may choose their agents' roads.
  pub road: OwnPermission,
  /// Whether they may write their agents' prompts, provider prompts and bundles.
  pub own_roles: OwnPermission,
  /// Whether they may change their agents' skills and MCP tools.
  pub extensions: OwnPermission,
  pub roles: Vec<OwnRole>,
  pub providers: Vec<OwnProvider>,
  /// The bundles an agent may be given.
  pub bundles: Vec<RoleBundle>,
  /// The skills an agent may be given.
  pub skills: Vec<String>,
}

/// An agent of a person's own asked for: its role, the name it is shown by and its road where they name them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnAgentAsk {
  pub role: String,
  /// The name a screen shows it by, at most 64 characters; none to show it by its role.
  #[serde(default)]
  pub label: Option<String>,
  #[serde(default)]
  pub provider: Option<String>,
  #[serde(default)]
  pub model: Option<String>,
  #[serde(default)]
  pub effort: Option<String>,
}

/// A change of a person's agent: its road, a provider with a model or both null to follow the asker, its switch,
/// whether it is used in projects, what it does at its provider's peak hours, and the settings it lays over its
/// role's. A field left out stands. `prompt`, `bundles`, `skills` and `followsAsker` given as null follow the role
/// again, and `foldRatio` and `mcpOff` take their default; `sessions` and `keepsCache` take no null.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnAgentChange {
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub provider: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub model: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub effort: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub project_use: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub peak_rest: Option<bool>,
  /// true works through the peak it rests for now, false rests again
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub peak_work: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub follows_asker: Option<Option<bool>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sessions: Option<RoleSessions>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub keeps_cache: Option<bool>,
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
}

/// A model a person may stand an agent on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnModel {
  pub id: String,
  /// The levels it takes, null in the list for the provider's own default.
  pub efforts: Vec<Option<String>>,
  pub in_service: Option<bool>,
  /// Whether the person's supply carries it now.
  pub supplied: bool,
}

/// The models of a provider a person may stand an agent on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnModels {
  pub provider: String,
  pub models: Vec<OwnModel>,
}

/// A person's own instructions, whether they may give any, the agents they may give one to, and the organisation's,
/// which stand before them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnInstructions {
  pub allowed: OwnPermission,
  /// The text every agent of theirs is given.
  pub all: Option<String>,
  /// One agent's own text, by its name.
  pub agents: BTreeMap<String, String>,
  /// The agents an instruction may name, each `name`, `label`, `kind` (`supervisor` or `agent`) and `role`.
  pub named: Vec<Value>,
  /// The organisation's instructions, outermost first, each `from`, its link, and `text`.
  pub organisation: Vec<Value>,
  pub most_characters: i64,
}

/// A person's own instructions written whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnInstructionsAsk {
  #[serde(default)]
  pub all: Option<String>,
  #[serde(default)]
  pub agents: Option<BTreeMap<String, String>>,
}

/// What one person lays over a role of the platform's; a field none keeps the role's value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoleLayer {
  pub prompt: Option<String>,
  pub description: Option<String>,
  pub bundles: Option<Vec<String>>,
  pub skills: Option<Vec<String>>,
}

/// A role of the platform's as a person reads it: its own values, what they lay over it, whether it is off for them
/// and what keeps them from changing it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnPlatformRole {
  pub name: String,
  pub label: String,
  pub line: String,
  pub prompt: Option<String>,
  pub description: Option<String>,
  /// The bundles' names.
  pub bundles: Vec<String>,
  pub skills: Option<Vec<String>>,
  /// None where they lay nothing over it.
  pub layer: Option<OwnRoleLayer>,
  pub off: bool,
  /// The link that turned the role off: `platform`, `unit:<id>` or the person's own `person:<id>`.
  pub off_from: Option<String>,
  /// Whether their jobs run on it, so they may not switch it off.
  pub needed: bool,
  /// The link above them that locks it, so they may change nothing of it.
  pub locked: Option<String>,
  /// The groups, `instructions` and `extensions`, a declaration standing for them holds fixed.
  pub fixed: Vec<String>,
}

/// A role of a person's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnMadeRole {
  /// Its key: the name they gave it with their mark.
  pub name: String,
  pub label: String,
  pub line: String,
  pub prompt: Option<String>,
  pub description: Option<String>,
  /// The bundles' names.
  pub bundles: Vec<String>,
  pub skills: Option<Vec<String>>,
  pub follows_asker: bool,
}

/// The platform's roles as a person reads them, their own, whether they may change any, and what an editor offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoleList {
  pub account: i64,
  /// Whether they may make roles of their own and lay changes over the platform's.
  pub change: OwnPermission,
  pub roles: Vec<OwnPlatformRole>,
  pub own: Vec<OwnMadeRole>,
  /// The most roles of their own they hold.
  pub most: i64,
  /// The most characters the name of a role of their own holds.
  pub name_most: i64,
  pub bundles: Vec<RoleBundle>,
  pub skills: Vec<String>,
  pub lines: Vec<String>,
}

/// A role of a person's own asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoleAsk {
  /// kebab-case, at most the list's `nameMost` characters
  pub name: String,
  pub label: String,
  pub line: String,
  pub bundles: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub description: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub skills: Option<Vec<String>>,
  /// true where none is named
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follows_asker: Option<bool>,
}

/// A change of a role. Of a person's own: any field but `off`. Of one of the platform's: `prompt`, `description`,
/// `bundles`, `skills` and `off`, a field given as null following the role again. A field left out stands.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoleChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub line: Option<String>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub prompt: Option<Option<String>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub description: Option<Option<String>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub bundles: Option<Option<Vec<String>>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub skills: Option<Option<Vec<String>>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follows_asker: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub off: Option<bool>,
}

/// The role a change left: one of the platform's, or one of the person's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum OwnRoleShown {
  Platform(Box<OwnPlatformRole>),
  Own(OwnMadeRole),
}
