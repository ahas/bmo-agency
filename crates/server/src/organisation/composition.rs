//! The agents an account is given as it is made ready (docs/role-agents.md, 「The agents an account is given」): one
//! agent of each locked declaration that stands for the person, role by role, each carrying its declaration's
//! settings and naming it; an unlocked declaration is the role's initial setting and makes no agent. And what an
//! agent made of the role starts from.

use serde::{Deserialize, Serialize};

use crate::control::Refused;
use crate::places::Ground;
use crate::role_agents::{self, RoleAgent};

/// One agent's road: a provider and a model together, or neither for none, which follows the asker.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Road {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
}

/// An agent of no road, as an added agent starts.
pub(crate) fn fresh(role: &str, name: Option<String>) -> RoleAgent {
  RoleAgent {
    name: name.unwrap_or_default(),
    label: None,
    role: role.to_owned(),
    provider: None,
    account: None,
    model: None,
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
    enabled: true,
    keeps_cache: false,
    place: None,
    rest: true,
    peak_rest: false,
    peak_work_until: None,
    project_use: true,
    declared: false,
    declared_by: None,
    editable: true,
    fixed: Vec::new(),
    locked: false,
    withdrawn: false,
    mcp_off: Vec::new(),
    declared_from: None,
    copied_from: None,
    sessions: policy::roles::Sessions::default(),
    fold_ratio: None,
    prompt: None,
    provider_prompts: Default::default(),
    bundles: None,
    skills: None,
    added_at: crate::now_ms(),
    owner_account: None,
    owner_unit: None,
    home_node: None,
    follows_asker: None,
    fallbacks: Vec::new(),
    road_in_use: None,
    overrides: Vec::new(),
    ending: false,
  }
}

/// The name of a person's `index`th agent of a role: the role and the person's mark, numbered from the second,
/// at most 32 characters as a seat's name is.
pub(crate) fn seat_name(role: &str, user: i64, index: usize) -> String {
  let name = if index == 0 {
    format!("{role}-u{user}")
  } else {
    format!("{role}-u{user}-{}", index + 1)
  };

  name.chars().take(32).collect()
}

/// The person's agents made as the locked declarations standing for them give: for each role the person holds no
/// agent of and that does not stand off, one agent of each locked declaration that stands, carrying its settings
/// and naming it. An unlocked declaration is the role's initial setting and makes no agent. An agent whose road its
/// role's line refuses is said to the log and left out. Answers the agents made.
pub async fn compose(ground: &Ground, user: i64) -> Result<Vec<RoleAgent>, Refused> {
  let supply = super::own_agents::supply(ground, user).await?;
  let held = role_agents::every(&ground.db).await?;
  let mut made = Vec::new();

  for role in &supply {
    if role.is_off()
      || held.iter().any(|agent| {
        agent.role == role.role.name
          && agent.owner_account == Some(user)
          && agent.declared_by.is_none()
          && agent.counted_place() == crate::queue::GLOBAL_PLACE
      })
    {
      continue;
    }

    for supplied in &role.supplied {
      if role_agents::named(&ground.db, &supplied.name).await?.is_some() {
        continue;
      }

      match super::own_agents::seat_of(ground, supplied, user, supplied.road.as_ref()).await {
        Ok(agent) => {
          role_agents::write(&ground.db, &agent).await?;
          made.push(agent);
        }
        Err(refused) => {
          eprintln!("account {user}: the agent {} was not made: {}", supplied.name, refused.error)
        }
      }
    }
  }

  Ok(made)
}
