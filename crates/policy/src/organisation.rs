//! What agency reads off the account service's delegation chain for the person an agent serves, beside its
//! prompt layers: where a person's organisation supply goes out, the agents an account is given as it is made
//! ready, who may add and change repositories, and who may make personal apps and what one may ask for
//! (docs/supply.md, docs/role-agents.md, docs/repositories.md, docs/person-nodes.md).

use serde::Deserialize;

use crate::prompt_layers::Kind;

/// Organisation supply's words, and the account service's setting agency reads it by.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sources {
  /// The source word a run on its organisation's own credential carries.
  pub organisation_word: String,
  /// With `{provider}`.
  pub no_organisation: String,
  /// The key of the account service's kind saying whether organisation supply stands open.
  pub organisation_kind: String,
}

/// The personal apps' settings: who may put one, and the ceiling of what one may ask for.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonalApps {
  pub make: Kind,
  pub network: Kind,
  pub secrets: Kind,
  pub share_scope: Kind,
  pub share_review: Kind,
  pub install: Kind,
}

/// A person's own changes over the agents their organisation supplies: whether they may change the set, whether they
/// may choose their agents' roads, and the most one of their instructions holds.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnAgents {
  pub most_characters: usize,
  /// The most agents of one role a person holds.
  pub most_agents: usize,
  pub add: Kind,
  pub road: Kind,
  /// Whether a person may change the skills and MCP servers their agents are handed.
  pub extensions: Kind,
}

/// The settings that stood in agency's own settings table, held on the chain (docs/api.md, 「settings」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
  pub research_supervisor: Kind,
  pub deploy_flush_minutes: Kind,
  pub deepseek_card_secret: Kind,
  pub deepseek_login_secret: Kind,
}

/// How often the owner relations agency writes are set right again.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relations {
  pub reconcile_seconds: u64,
  /// The seconds between two passes that set the open runs' rights to act for their owners right.
  pub run_seconds: u64,
}

/// A person's own roles and changes over a role: the most they hold, and whether they may.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnRoles {
  pub most_roles: usize,
  pub change: Kind,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Organisation {
  pub sources: Sources,
  pub repositories: Kind,
  pub personal_apps: PersonalApps,
  /// Whether a person may add a local AI of their own (docs/supply.md, 「A person's local AI」).
  pub personal_local_ai: Kind,
  pub own_agents: OwnAgents,
  pub own_roles: OwnRoles,
  /// The head check for the resources filed under a unit (docs/api.md, 「Who a caller acts for」).
  pub resources: Kind,
  pub relations: Relations,
  pub settings: Settings,
}

crate::part!(pub ORGANISATION: Organisation = "organisation.toml");
