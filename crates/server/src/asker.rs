//! The supervisor a role's run is asked for where no slot names it: the one a caller that walks a role's seats
//! itself names as `askedBy`, on its reading of the role and on every session it starts (docs/api.md, 「roles」,
//! 「sessions」; docs/role-agents.md, 「An agent that follows its asker」).

use axum::http::StatusCode;
use sea_orm::ConnectionTrait;

use crate::agent_roles::AgentRole;
use crate::control::Refused;
use crate::order::Entry;
use crate::role_agents::RoleAgent;

/// A supervisor asking a run of a role: its name, the account whose seats its runs take, and its roads in order.
#[derive(Clone, Debug)]
pub struct Asker {
  pub name: String,
  /// The account its row names, else the administrator's (docs/role-slots.md, 「Accounts」); none only where the
  /// settings name no administrator.
  pub account: Option<String>,
  pub roads: Vec<Entry>,
  /// The roads its researches go out on before any a seat follows or holds: none where they take the research
  /// agents' own (docs/supervisors.md, 「The road its researches take」).
  pub research_roads: Vec<Entry>,
}

impl Asker {
  /// The supervisor `name` names, or the refusal of one the store does not hold.
  pub async fn named<C: ConnectionTrait>(db: &C, name: &str) -> Result<Asker, Refused> {
    let supervisor = crate::supervisors::named(db, name).await?.ok_or_else(|| {
      Refused::new(StatusCode::UNPROCESSABLE_ENTITY, format!("No supervisor named {name} is held"))
        .with_code("unknown-supervisor")
    })?;
    let account = match supervisor.owner_account {
      Some(account) => Some(account.to_string()),
      None => crate::account_isolation::administrator(db).await?,
    };

    Ok(Asker {
      name: supervisor.name.clone(),
      account,
      roads: supervisor.roads(),
      research_roads: supervisor.research_roads(),
    })
  }

  /// Whether a run it asks may take this seat: one its account may take, never a declaration.
  pub fn may_take(&self, agent: &RoleAgent) -> bool {
    !agent.declared && agent.may_take(self.account.as_deref())
  }

  /// The roads a run it asks of `agent` goes out on before the agent's own: its own roads where the agent follows
  /// its asker, none where it does not.
  pub fn roads_for(&self, role: &AgentRole, agent: &RoleAgent) -> &[Entry] {
    match role.follows(agent) {
      true => &self.roads,
      false => &[],
    }
  }

  /// Its road on this provider and model, where it holds one.
  pub fn road_on(&self, provider: &str, model: &str) -> Option<&Entry> {
    self.roads.iter().find(|road| road.provider == provider && road.model == model)
  }

  /// The road its researches go out on with this provider and model, where its research setting names one.
  pub fn research_road_on(&self, provider: &str, model: &str) -> Option<&Entry> {
    self.research_roads.iter().find(|road| road.provider == provider && road.model == model)
  }
}
