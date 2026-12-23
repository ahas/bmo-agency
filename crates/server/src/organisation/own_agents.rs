//! A person's own agents (docs/role-agents.md, 「A person's own agents」): the set the declarations of their path
//! supply, each seat on its declaration's road and carrying its settings, and the person's own changes laid over it: agents of their own added, a road chosen, a supplied agent
//! switched off. Each change a person may make is a setting of the delegation chain, allowed or locked by their
//! organisation; a supplied agent is put back as it was supplied whatever the chain says.

use axum::http::StatusCode;
use bmo_agency_client::{OwnOrigin, OwnOrigins};
use policy::organisation::ORGANISATION;
use serde_json::{Value, json};

use super::composition::{self, Road};
use crate::agent_roles::{self, AgentRole};
use crate::chain::{self, Subject};
use crate::control::{Refused, declarations};
use crate::places::Ground;
use crate::role_agents::{self, Group, RoleAgent};

/// Whether a person may make one kind of change, and the link that said so where one did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permission {
  pub allowed: bool,
  pub from: Option<String>,
}

impl Permission {
  pub fn view(&self) -> Value {
    json!({ "allowed": self.allowed, "from": self.from })
  }

  /// The refusal of a change it withholds, under `code`.
  pub fn required(&self, code: &str, what: &str) -> Result<(), Refused> {
    if self.allowed {
      return Ok(());
    }

    Err(
      Refused::new(StatusCode::FORBIDDEN, format!("The person's organisation does not let them {what}"))
        .with_code(code),
    )
  }
}

/// A flag of the chain resolved for the person, allowed where nothing says otherwise; a chain that does not answer
/// is refused, nothing guessed.
pub async fn permission(ground: &Ground, key: &str, person: i64) -> Result<Permission, Refused> {
  let answer = chain::resolve(&crate::apps::service(ground), key, Subject::Person(person))
    .await
    .map_err(|_| super::unchecked())?;

  Ok(Permission {
    allowed: chain::flag(answer.as_ref(), true),
    from: answer.as_ref().and_then(|answer| answer["from"].as_str()).map(str::to_owned),
  })
}

/// Whether the person may change the set of agents supplied to them.
pub async fn may_add(ground: &Ground, person: i64) -> Result<Permission, Refused> {
  permission(ground, &ORGANISATION.own_agents.add.key, person).await
}

/// Whether the person may choose their agents' roads.
pub async fn may_choose_road(ground: &Ground, person: i64) -> Result<Permission, Refused> {
  permission(ground, &ORGANISATION.own_agents.road.key, person).await
}

/// Whether the person may change the skills and MCP servers their agents are handed.
pub async fn may_change_extensions(ground: &Ground, person: i64) -> Result<Permission, Refused> {
  permission(ground, &ORGANISATION.own_agents.extensions.key, person).await
}

/// The chain's leave for a person's change of an agent of their own, for each thing the body's fields touch
/// (docs/role-agents.md, 「A person's own agents」): its prompts and bundles are a change of a role for themselves,
/// its skills and MCP tools a change of its extensions, its road and whom it follows a choice of road.
pub async fn change_allowed(ground: &Ground, person: i64, body: &Value) -> Result<(), Refused> {
  let named = |fields: &[&str]| fields.iter().any(|field| body.get(field).is_some());

  if named(&["prompt", "providerPrompts", "bundles"]) {
    super::own_roles::may_change(ground, person)
      .await?
      .required("own-roles-withheld", "write their agents' prompts and bundles")?;
  }

  if named(&["skills", "mcpOff"]) {
    may_change_extensions(ground, person)
      .await?
      .required("agent-extensions-withheld", "change the skills and MCP servers their agents are handed")?;
  }

  if super::declared::touched(body).contains(&Group::Roads) {
    may_choose_road(ground, person)
      .await?
      .required("road-choice-withheld", "choose a road")?;
  }

  Ok(())
}

/// One seat of the set supplied to a person.
#[derive(Clone, Debug, PartialEq)]
pub struct Supplied {
  pub role: String,
  pub name: String,
  /// Its road: its declaration's; none where the seat follows its asker.
  pub road: Option<Road>,
  /// The link that declared it.
  pub from: Option<String>,
  /// The declaration it is given of, whose settings a seat made of it carries.
  pub declaration: RoleAgent,
}

impl Supplied {
  /// Whether the person may change the seat: its declaration lets them (docs/role-agents.md, 「The agents an
  /// account is given」).
  pub fn editable(&self) -> bool {
    self.declaration.editable
  }
}

/// The road an agent stands on, none where it names none.
pub fn road_of(agent: &RoleAgent) -> Option<Road> {
  agent.provider.as_ref().map(|provider| Road {
    provider: Some(provider.clone()),
    model: agent.model.clone(),
    effort: agent.effort.clone(),
  })
}

/// What one role stands at for the person: whether it is off and who turned it off, and the seats supplied of it.
pub struct RoleSupply {
  pub role: AgentRole,
  pub off: bool,
  pub off_from: Option<String>,
  /// Whether the person switched the role off themselves, which withdraws no seat the declarations supply.
  pub own_off: bool,
  pub supplied: Vec<Supplied>,
  /// The declaration whose settings an agent the person adds of the role carries: the first that stands for them,
  /// else the platform's.
  pub template: Option<RoleAgent>,
}

impl RoleSupply {
  /// Whether the role stands off for the person, by their organisation or by themselves.
  pub fn is_off(&self) -> bool {
    self.off || self.own_off
  }

  /// The link that turned it off, the person's own where no declaration did.
  pub fn turned_off_by(&self, person: i64) -> Option<String> {
    self.off_from.clone().or_else(|| self.own_off.then(|| format!("person:{person}")))
  }
}

/// The platform's roles and the person's own, each as it stands for them, with the seats supplied of it, as the
/// declarations standing for them give.
pub async fn supply(ground: &Ground, person: i64) -> Result<Vec<RoleSupply>, Refused> {
  let declarations = role_agents::declarations(&ground.db).await?;
  let path = super::declared::path_of(ground, person).await?;
  let standing = super::declared::standing(&declarations, &path);
  let mut out = Vec::new();

  let roles = agent_roles::every(&ground.db).await?;

  for role in roles.into_iter().filter(|role| role.owner_account.is_none_or(|owner| owner == person)) {
    let said = standing.get(&role.name);
    let off = said.is_some_and(super::declared::Declared::off);
    // Only a declaration that locks its role supplies a seat: an unlocked declaration is the role's initial setting,
    // it gives no seat of its own, makes no agent and stands in no list (docs/role-agents.md, 「The agents an
    // account is given」).
    let supplied: Vec<Supplied> = match said {
      Some(said) if !off => said
        .giving()
        .filter(|declaration| declaration.locked)
        .enumerate()
        .map(|(index, declaration)| Supplied {
          role: role.name.clone(),
          name: composition::seat_name(&role.name, person, index),
          road: road_of(declaration),
          from: Some(said.from.clone()),
          declaration: declaration.clone(),
        })
        .collect(),
      _ => Vec::new(),
    };
    // The settings an agent the person adds of the role carries: the first declaration that stands for them — an
    // unlocked one standing as the role's initial setting — else the platform's.
    let template = said
      .and_then(|said| said.giving().next())
      .cloned()
      .or_else(|| role_agents::declaration_of(&declarations, &role.name).cloned());

    out.push(RoleSupply {
      off,
      off_from: said.filter(|_| off).map(|said| said.from.clone()),
      own_off: role.layer(Some(person)).is_some_and(|layer| layer.off),
      supplied,
      template,
      role,
    });
  }

  Ok(out)
}

/// The person's own agents, every role agent filed under their account in the global place or in none: a project's
/// seat is that project's.
pub async fn held(ground: &Ground, person: i64) -> Result<Vec<RoleAgent>, Refused> {
  Ok(
    role_agents::every(&ground.db)
      .await?
      .into_iter()
      .filter(|agent| agent.owner_account == Some(person) && agent.declared_by.is_none())
      .filter(|agent| agent.counted_place() == crate::queue::GLOBAL_PLACE)
      .collect(),
  )
}

/// Whether an agent stands as it was supplied: every group of it as its declaration's.
pub fn as_supplied(agent: &RoleAgent, supplied: &Supplied) -> bool {
  let mut laid = agent.clone();

  declarations::lay(&mut laid, &supplied.declaration, &Group::ALL);
  laid == *agent
}

/// Where each setting of a person's agent comes from, `organisation` the declaration it is compared with: its own
/// where it is given of one, else the role's template. A setting with a role's value follows the role where the
/// agent holds none; one without stands at its default where it is as an added agent starts.
pub fn origins(agent: &RoleAgent, organisation: Option<&RoleAgent>) -> OwnOrigins {
  let start = composition::fresh(&agent.role, None);
  let laid = |empty: bool, supplied: bool| match (empty, supplied) {
    (true, _) => OwnOrigin::Role,
    (false, true) => OwnOrigin::Supplied,
    (false, false) => OwnOrigin::Own,
  };
  let kept = |default: bool, supplied: bool| match (default, supplied) {
    (true, _) => OwnOrigin::Default,
    (false, true) => OwnOrigin::Supplied,
    (false, false) => OwnOrigin::Own,
  };
  let same = |equal: &dyn Fn(&RoleAgent) -> bool| organisation.is_some_and(equal);

  OwnOrigins {
    prompt: laid(agent.prompt.is_none(), same(&|row| row.prompt == agent.prompt)),
    provider_prompts: agent
      .provider_prompts
      .iter()
      .map(|(provider, text)| {
        let supplied = same(&|row| row.provider_prompts.get(provider) == Some(text));

        (provider.clone(), laid(false, supplied))
      })
      .collect(),
    bundles: laid(agent.bundles.is_none(), same(&|row| row.bundles == agent.bundles)),
    skills: laid(agent.skills.is_none(), same(&|row| row.skills == agent.skills)),
    follows_asker: laid(
      agent.follows_asker.is_none(),
      same(&|row| row.follows_asker == agent.follows_asker),
    ),
    mcp_off: kept(agent.mcp_off == start.mcp_off, same(&|row| row.mcp_off == agent.mcp_off)),
    sessions: kept(agent.sessions == start.sessions, same(&|row| row.sessions == agent.sessions)),
    keeps_cache: kept(
      agent.keeps_cache == start.keeps_cache,
      same(&|row| row.keeps_cache == agent.keeps_cache),
    ),
    fold_ratio: kept(agent.fold_ratio == start.fold_ratio, same(&|row| row.fold_ratio == agent.fold_ratio)),
  }
}

/// A seat made for the person: the template's settings where its role has one, on `road` where one is named.
pub async fn seat(
  ground: &Ground,
  role: &RoleSupply,
  name: String,
  person: i64,
  road: Option<&Road>,
) -> Result<RoleAgent, Refused> {
  let mut agent = role.template.clone().unwrap_or_else(|| composition::fresh(&role.role.name, None));

  agent.name = name;
  agent.owner_account = Some(person);
  agent.enabled = true;
  agent.added_at = crate::now_ms();
  agent.declared_from = None;

  laid(ground, given(agent), road).await
}

/// A supplied seat made for the person of its declaration: the declaration's settings, its roads whole, naming the
/// declaration it was given of.
pub async fn seat_of(ground: &Ground, supplied: &Supplied, person: i64) -> Result<RoleAgent, Refused> {
  let mut agent = supplied.declaration.clone();

  agent.name = supplied.name.clone();
  agent.owner_account = Some(person);
  agent.enabled = true;
  agent.added_at = crate::now_ms();
  agent.declared_from = Some(supplied.declaration.name.clone());

  crate::control::role_agents::judged(ground, given(agent), &json!({})).await
}

// A declaration's settings made into a person's seat: no longer a declaration, filed under no unit, holding the
// switch a seat holds.
fn given(mut agent: RoleAgent) -> RoleAgent {
  agent.declared = false;
  agent.owner_unit = None;
  agent.editable = true;
  agent.label = None;
  // A seat supplied to a person stands in the global place, at rest: an unnamed run of its role is let in on it
  // as it was before, and it asks for no item of its own until somebody places it or rests it off
  // (docs/role-agents.md, 「The place a seat belongs to」, 「A seat at rest」).
  agent.place = Some(crate::queue::GLOBAL_PLACE.to_owned());
  agent.rest = true;
  agent.peak_rest = false;
  agent.peak_work_until = None;
  agent
}

/// An agent laid on `road` — none clearing its road so it follows its asker — judged, the effort, thinking, answer
/// ceiling, advisor and subagent model of another road dropped.
pub async fn laid(ground: &Ground, agent: RoleAgent, road: Option<&Road>) -> Result<RoleAgent, Refused> {
  let body = match road {
    Some(road) => json!({
      "provider": road.provider,
      "model": road.model,
      "effort": road.effort,
      "thinking": null,
      "answerTokens": null,
      "advisor": null,
      "subagentModel": null,
    }),
    None => json!({ "provider": null, "model": null, "advisor": null, "subagentModel": null }),
  };

  crate::control::role_agents::judged(ground, agent, &body).await
}

/// The name of the person's next own agent of a role: the role and the person's mark, numbered past every seat
/// supplied and every name taken.
pub async fn next_name(ground: &Ground, role: &RoleSupply, person: i64) -> Result<String, Refused> {
  for index in role.supplied.len().. {
    let name = composition::seat_name(&role.role.name, person, index);

    if role_agents::named(&ground.db, &name).await?.is_none() {
      return Ok(name);
    }
  }

  unreachable!("an unbounded range yields a name no agent holds")
}

/// A road a person names, judged as the body gives it: a provider together with a model, or neither for none.
pub fn road_asked(body: &Value) -> Result<Option<Option<Road>>, Refused> {
  if body.get("provider").is_none() && body.get("model").is_none() {
    return Ok(None);
  }

  let text =
    |field: &str| body.get(field).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());

  match (text("provider"), text("model")) {
    (None, None) => Ok(Some(None)),
    (Some(provider), Some(model)) => Ok(Some(Some(Road {
      provider: Some(provider.to_owned()),
      model: Some(model.to_owned()),
      effort: text("effort").map(str::to_owned),
    }))),
    _ => Err(
      Refused::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "An agent's road names its provider together with its model, or neither: give both, or leave both out to follow the role's order.",
      )
      .with_field("provider"),
    ),
  }
}

/// A road the person may stand an agent on: one their supply carries now. A road naming none follows the asking
/// supervisor and is always open.
pub async fn carried(ground: &Ground, person: i64, road: Option<&Road>) -> Result<(), Refused> {
  let Some((Some(provider), Some(model))) =
    road.map(|road| (road.provider.as_deref(), road.model.as_deref()))
  else {
    return Ok(());
  };

  if crate::supply::carries(ground, person, provider, &[model.to_owned()]).await?.first() == Some(&true) {
    return Ok(());
  }

  Err(
    Refused::new(
      StatusCode::CONFLICT,
      format!("No supply of the person's carries {provider} {model} now"),
    )
    .with_code("road-not-supplied")
    .with_field("model"),
  )
}
