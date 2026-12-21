//! A person's own agents and their own instructions across the boundary (docs/api.md, 「own agents」;
//! docs/role-agents.md, 「A person's own agents」; docs/prompt-layers.md, 「The person's instructions」). A caller
//! naming a person acts on that person's account alone; the deployment's own caller acts on the account the path
//! names. Whether the person may make a change is the delegation chain's word for that person.

use std::collections::BTreeMap;

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use harness_providers::ARCHIVE_PROVIDERS;
use policy::organisation::ORGANISATION;
use policy::prompt_layers::PROMPT_LAYERS;
use serde_json::{Value, json};

use super::claude_accounts::Judging;
use super::custom_providers::{self, Custom};
use super::fault::Fault;
use super::role_agents::{queue_told, seats_changed, view};
use super::{Call, Refused, Route, answer};
use crate::access::Acting;
use crate::chain::{self, Subject};
use crate::organisation::own_agents::{self, RoleSupply, Supplied};
use crate::peak_hours::{self, Own};
use crate::places::Ground;
use crate::role_agents::{self, RoleAgent};

// The account the path names, refused where a caller naming a person names another.
pub(super) fn account_of(
  call: &Call,
) -> impl std::future::Future<Output = Result<i64, Refused>> + Send + 'static {
  let account = call
    .param("ownerAccount")
    .map(str::trim)
    .and_then(|account| account.parse::<i64>().ok())
    .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "an account is a user id"));

  let acting = Acting::of(call);

  async move {
    let account = account?;

    match acting.await?.person() {
      Some(person) if person != account => Err(
        Refused::new(StatusCode::FORBIDDEN, "The signed-in person acts on their own agents alone")
          .with_code("forbidden"),
      ),
      _ => Ok(account),
    }
  }
}

fn not_theirs(name: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, format!("No agent of the person's is named {name}."))
    .with_code("not-found")
}

fn road_view(road: Option<&crate::organisation::composition::Road>) -> Value {
  road.map_or(
    Value::Null,
    |road| json!({ "provider": road.provider, "model": road.model, "effort": road.effort }),
  )
}

// One agent of the person's as the routes answer it: the agent where it stands, the seat supplied where it is one,
// and whether the person's own changes stand over that seat.
fn agent_view(
  agent: Option<&RoleAgent>,
  supplied: Option<&Supplied>,
  follows: bool,
  standing: &super::role_agents::Standing,
) -> Value {
  let name = agent.map(|agent| agent.name.clone()).or_else(|| supplied.map(|seat| seat.name.clone()));

  json!({
    "name": name,
    "agent": agent.map(|agent| view(agent, follows, standing)),
    "supplied": supplied.map(|seat| json!({
      "road": road_view(seat.road.as_ref()),
      "from": seat.from,
      "declaration": seat.declaration.name,
      "editable": seat.editable(),
      "fixed": seat.declaration.fixed_groups().iter().map(|group| group.word()).collect::<Vec<_>>(),
    })),
    "changed": match (agent, supplied) {
      (Some(agent), Some(seat)) => !own_agents::as_supplied(agent, seat),
      _ => false,
    },
  })
}

// Every role as it stands for the person, with the agents they hold: the seats supplied first, in their order, then
// the agents of their own. A supplied seat stands here only where the person holds an agent of it — a seat no
// declaration has made an agent of is no agent of theirs and stands in no list, so a role never shows twice
// (docs/role-agents.md, 「The agents an account is given」).
async fn roles_view(ground: &Ground, person: i64) -> Result<Vec<Value>, Refused> {
  let supply = own_agents::supply(ground, person).await?;
  let held = own_agents::held(ground, person).await?;
  let mut out = Vec::new();

  for role in &supply {
    let standing = super::role_agents::Standing::of_role(ground, &role.role.name).await?;
    let mut agents: Vec<Value> = role
      .supplied
      .iter()
      .filter(|seat| held.iter().any(|agent| agent.name == seat.name))
      .map(|seat| {
        let agent = held.iter().find(|agent| agent.name == seat.name);

        agent_view(agent, Some(seat), role.role.follows_asker, &standing)
      })
      .collect();

    agents.extend(
      held
        .iter()
        .filter(|agent| {
          agent.role == role.role.name && !role.supplied.iter().any(|seat| seat.name == agent.name)
        })
        .map(|agent| agent_view(Some(agent), None, role.role.follows_asker, &standing)),
    );

    out.push(json!({
      "role": role.role.name,
      "label": role.role.label,
      "description": role
        .role
        .layer(Some(person))
        .and_then(|layer| layer.description.as_ref())
        .or(role.role.description.as_ref()),
      "line": role.role.line,
      "off": role.is_off(),
      "offFrom": role.turned_off_by(person),
      "most": ORGANISATION.own_agents.most_agents,
      "agents": agents,
    }));
  }

  Ok(out)
}

// Every provider the build carries for a road's chooser, each with every line, alike on each, and how it
// stands for the person: `off` `owner` where the owner's switch holds it, `chain` where their chain closes it
// with `from`, the link that said so, and null where its sources stand open for them
// (docs/supply.md, 「A closed provider is read as closed, not as absent」).
async fn providers_view(ground: &Ground, person: i64) -> Result<Vec<Value>, Refused> {
  let mut out = Vec::new();

  for name in ARCHIVE_PROVIDERS {
    let off = crate::supply::provider_state(ground, name, person).await?;
    let declared = super::harness::named(name)?.declared();

    out.push(json!({
      "name": name,
      "label": declared.label,
      "lines": policy::run_lines::RUN_LINES.names(),
      "off": off.as_ref().map(|off| off.word()),
      "from": off.as_ref().and_then(|off| off.link()),
    }));
  }

  Ok(out)
}

async fn whole_view(ground: &Ground, person: i64) -> Result<Value, Refused> {
  let (add, road) = futures_util::try_join!(
    own_agents::may_add(ground, person),
    own_agents::may_choose_road(ground, person)
  )?;

  Ok(json!({
    "account": person,
    "add": add.view(),
    "road": road.view(),
    "roles": roles_view(ground, person).await?,
    "providers": providers_view(ground, person).await?,
  }))
}

// The role a person's agent stands in, as the person's supply says it.
async fn role_named(ground: &Ground, person: i64, role: &str) -> Result<RoleSupply, Refused> {
  own_agents::supply(ground, person)
    .await?
    .into_iter()
    .find(|held| held.role.name == role)
    .ok_or_else(|| {
      Refused::new(StatusCode::UNPROCESSABLE_ENTITY, crate::agent_roles::unknown(role))
        .with_code("unknown-role")
    })
}

/// `GET /own-agents/{ownerAccount}`: the agents supplied to the person and their own, every role as it stands for
/// them, whether they may change the set and choose roads, and the providers a road may name.
pub struct OwnAgentList;

impl Route for OwnAgentList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/own-agents/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;

    Ok(answer(StatusCode::OK, whole_view(call.ground(), person).await?))
  }
}

crate::moved!(OwnAgentList);

/// `GET /own-agents/{ownerAccount}/models/{providerName}`: the models of a provider the person may stand an agent
/// on — a model another person owns and a model filed under a unit the person does not stand on left out —
/// each with whether their supply carries it now, which a closed provider leaves none of.
pub struct OwnAgentModels;

impl Route for OwnAgentModels {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/own-agents/{ownerAccount}/models/{providerName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let name = call.param("providerName").unwrap_or_default().to_owned();
    let provider = super::harness::named(&name)?;
    let offered = super::harness::offered(Judging::of(call.ground()), call.machine(), provider)
      .await
      .map_err(|why| Refused::new(StatusCode::SERVICE_UNAVAILABLE, why))?;
    let mut open = Vec::new();
    let mut units = Vec::new();

    for model in &offered.models {
      let owner = crate::supply::owner_of(call.ground(), &name, &model.id).await?;

      if owner.is_some_and(|owner| owner != person) {
        continue;
      }

      match crate::supply::model_unit(call.ground(), &name, &model.id).await? {
        None => open.push(model),
        Some(unit) => units.push((model, unit)),
      }
    }

    // A unit's model stands before the unit's people alone: the same path that takes the unit's supply
    // (docs/supply.md, 「Organisation supply」).
    if !units.is_empty() {
      let path = crate::supply::sources::path_for(call.ground(), person).await;

      open.extend(units.into_iter().filter(|(_, unit)| path.contains(unit)).map(|(model, _)| model));
    }

    let ids: Vec<String> = open.iter().map(|model| model.id.clone()).collect();
    let carried = crate::supply::carries(call.ground(), person, &name, &ids).await?;
    let models: Vec<Value> = open
      .iter()
      .zip(carried)
      .map(|(model, supplied)| {
        json!({ "id": model.id, "efforts": model.efforts, "inService": model.in_service, "supplied": supplied })
      })
      .collect();

    Ok(answer(StatusCode::OK, json!({ "provider": name, "models": models })))
  }
}

crate::moved!(OwnAgentModels);

/// `POST /own-agents/{ownerAccount}`: an agent of the person's own added to a role the organisation leaves on, on
/// the road named or on the road of the role's agent of no account.
pub struct OwnAgentCreate;

impl Route for OwnAgentCreate {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/own-agents/{ownerAccount}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let body = call.body().await?;
    let ground = call.ground();
    let asked_role = body.get("role").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned();
    let role = role_named(ground, person, &asked_role).await?;
    // The name the person shows it by, none to show it by its role (docs/role-agents.md, 「What an agent row holds」).
    let label = match body.get("label") {
      Some(label) => super::role_agents::label_judged(label)?,
      None => None,
    };

    own_agents::may_add(ground, person)
      .await?
      .required("own-agents-withheld", "add agents of their own")?;

    if role.is_off() {
      return Err(
        Refused::new(StatusCode::FORBIDDEN, format!("The role {} is off for the person", role.role.name))
          .with_code("role-off"),
      );
    }

    let held = own_agents::held(ground, person).await?;

    if held.iter().filter(|agent| agent.role == role.role.name).count()
      >= ORGANISATION.own_agents.most_agents
    {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!("A person holds at most {} agents of one role.", ORGANISATION.own_agents.most_agents),
        )
        .with_code("too-many-agents"),
      );
    }

    let road = match own_agents::road_asked(&body)? {
      Some(road) => {
        own_agents::may_choose_road(ground, person)
          .await?
          .required("road-choice-withheld", "choose a road")?;
        own_agents::carried(ground, person, road.as_ref()).await?;
        road
      }
      None => role.template.as_ref().and_then(own_agents::road_of),
    };
    let name = own_agents::next_name(ground, &role, person).await?;
    let mut agent = own_agents::seat(ground, &role, name, person, road.as_ref()).await?;

    agent.label = label;

    // Checked and written alone, so two adds at once never land on one name (docs/role-agents.md, 「Every write
    // of an agent row is checked and written as one step」).
    // A name another of the person's agents is shown by already is theirs to change; a key another add took first
    // is taken again under the next free one.
    match role_agents::write_alone(call.store(), &agent, true).await? {
      Ok(()) => {}
      Err(role_agents::Clash::Shown(twin)) if agent.label.is_some() => {
        return Err(
          Refused::new(
            StatusCode::CONFLICT,
            format!(
              "The agent was not added: the agent {} is shown as {} already.",
              twin.name,
              twin.shown()
            ),
          )
          .with_code("label-taken")
          .with_field("label"),
        );
      }
      Err(clash) => {
        let reason = match clash {
          role_agents::Clash::Named => format!("another add took the name {} first", agent.name),
          role_agents::Clash::Shown(twin) => {
            format!("the agent {} is shown as {} already", twin.name, twin.shown())
          }
        };

        return Err(
          Refused::new(
            StatusCode::CONFLICT,
            format!("The agent was not added: {reason}. Make the same call again to add it under the next free name."),
          )
          .with_code("agent-added-meanwhile"),
        );
      }
    }

    seats_changed(call.store(), call.events(), &agent.role).await?;
    queue_told(&call);

    Ok(answer(
      StatusCode::CREATED,
      agent_view(Some(&agent), None, role.role.follows_asker, &super::role_agents::Standing::default()),
    ))
  }
}

crate::moved!(OwnAgentCreate);

// The person's agent the path names, with its role as the person's supply says it and its seat where it is one.
async fn theirs(
  ground: &Ground,
  name: &str,
  person: i64,
) -> Result<(RoleAgent, RoleSupply, Option<Supplied>), Refused> {
  let agent = role_agents::named(&ground.db, name)
    .await?
    .filter(|agent| agent.owner_account == Some(person))
    .ok_or_else(|| not_theirs(name))?;
  let role = role_named(ground, person, &agent.role).await?;
  let seat = role.supplied.iter().find(|seat| seat.name == name).cloned();

  Ok((agent, role, seat))
}

// A seat as it now stands written, told and answered.
async fn seat_answered(
  call: Call,
  agent: &RoleAgent,
  follows: bool,
  seat: Option<&Supplied>,
) -> Result<Response, Refused> {
  role_agents::write(call.store(), agent).await?;

  seats_changed(call.store(), call.events(), &agent.role).await?;
  queue_told(&call);

  let standing = super::role_agents::Standing::of_role(call.ground(), &agent.role).await?;

  Ok(answer(StatusCode::OK, agent_view(Some(agent), seat, follows, &standing)))
}

/// `PATCH /own-agents/{ownerAccount}/{agentName}`: an agent of the person's laid on another road, or switched on
/// or off.
pub struct OwnAgentChange;

impl Route for OwnAgentChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/own-agents/{ownerAccount}/{agentName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let body = call.body().await?;
    let ground = call.ground();
    let name = call.param("agentName").unwrap_or_default().to_owned();
    let (mut agent, role, seat) = theirs(ground, &name, person).await?;
    let before = agent.clone();

    let touched: Vec<crate::role_agents::Group> = [
      ("road", crate::role_agents::Group::Roads),
      ("enabled", crate::role_agents::Group::Switch),
      ("projectUse", crate::role_agents::Group::Switch),
    ]
    .into_iter()
    .filter(|(field, _)| body.get(field).is_some())
    .map(|(_, group)| group)
    .collect();

    crate::organisation::declared::fixed_guard(ground, &agent, &touched).await?;

    if let Some(road) = own_agents::road_asked(&body)? {
      own_agents::may_choose_road(ground, person)
        .await?
        .required("road-choice-withheld", "choose a road")?;
      own_agents::carried(ground, person, road.as_ref()).await?;
      agent = own_agents::laid(ground, agent, road.as_ref()).await?;
    }

    if let Some(enabled) = body.get("enabled") {
      let enabled = enabled.as_bool().ok_or_else(|| {
        Refused::new(StatusCode::UNPROCESSABLE_ENTITY, "enabled: true or false.").with_field("enabled")
      })?;

      // A supplied agent switched off changes the set the organisation supplies; one switched back on returns to it.
      if !enabled && seat.is_some() {
        own_agents::may_add(ground, person)
          .await?
          .required("own-agents-withheld", "switch a supplied agent off")?;
      }

      agent.enabled = enabled;
      agent.withdrawn = false;

      if enabled
        && let Some(refused) =
          role_agents::project_use_refused(&ground.db, &agent).await.map_err(Refused::failed)?
      {
        return Err(refused);
      }
    }

    if let Some(project_use) = body.get("projectUse") {
      agent.project_use = project_use.as_bool().ok_or_else(|| {
        Refused::new(StatusCode::UNPROCESSABLE_ENTITY, "projectUse: true or false.")
          .with_field("projectUse")
      })?;
    }

    if let Some(peak_rest) = body.get("peakRest") {
      agent.peak_rest = super::role_agents::peak_rest_judged(peak_rest)?;
    }

    super::role_agents::peak_work_judged(ground, &mut agent, &body).await?;
    agent.hold_changes(&before);

    seat_answered(call, &agent, role.role.follows_asker, seat.as_ref()).await
  }
}

crate::moved!(OwnAgentChange);

/// `POST /own-agents/{ownerAccount}/{agentName}/back`: a seat supplied to the person stands again as supplied — on,
/// on the road supplied — made where it no longer stands. Open whatever the chain withholds, since it only takes the
/// person's own change away.
pub struct OwnAgentBack;

impl Route for OwnAgentBack {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/own-agents/{ownerAccount}/{agentName}/back";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let name = call.param("agentName").unwrap_or_default().to_owned();
    let ground = call.ground();
    let supply = own_agents::supply(ground, person).await?;
    let (role, seat) = supply
      .iter()
      .find_map(|role| role.supplied.iter().find(|seat| seat.name == name).map(|seat| (role, seat.clone())))
      .ok_or_else(|| {
        Refused::new(StatusCode::NOT_FOUND, format!("No seat supplied to the person is named {name}."))
          .with_code("not-supplied")
      })?;
    let agent = match role_agents::named(call.store(), &name).await? {
      Some(agent) if agent.owner_account == Some(person) => {
        let mut agent = own_agents::laid(ground, agent, seat.road.as_ref()).await?;

        agent.enabled = true;
        agent.declared_from = Some(seat.declaration.name.clone());
        agent
      }
      Some(_) => return Err(not_theirs(&name)),
      None => own_agents::seat_of(ground, &seat, person, seat.road.as_ref()).await?,
    };

    seat_answered(call, &agent, role.role.follows_asker, Some(&seat)).await
  }
}

crate::moved!(OwnAgentBack);

/// `DELETE /own-agents/{ownerAccount}/{agentName}`: an agent of the person's own removed. A seat supplied to them is
/// switched off, never removed.
pub struct OwnAgentDelete;

impl Route for OwnAgentDelete {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/own-agents/{ownerAccount}/{agentName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let name = call.param("agentName").unwrap_or_default().to_owned();
    let (agent, _, seat) = theirs(call.ground(), &name, person).await?;

    if seat.is_some() {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!("{} is supplied by the organisation; switch it off instead.", agent.name),
        )
        .with_code("supplied-agent"),
      );
    }

    if role_agents::carrying(call.store(), &agent.role).await?.contains(&agent.name) {
      return Err(
        Refused::new(StatusCode::CONFLICT, format!("{} carries a run now.", agent.name))
          .with_code("agent-busy"),
      );
    }

    role_agents::remove(call.store(), &agent.name).await?;
    role_agents::settle_copies(call.ground()).await?;
    queue_told(&call);

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(OwnAgentDelete);

// --- The person's instructions ---

// The person's agents an instruction may name: their supervisors and their role agents, each with its label.
async fn named_agents(ground: &Ground, person: i64) -> Result<Vec<Value>, Refused> {
  let mut out: Vec<Value> = crate::supervisors::every(&ground.db)
    .await?
    .into_iter()
    .filter(|supervisor| supervisor.owner_account == Some(person))
    .map(|supervisor| json!({ "name": supervisor.name, "label": supervisor.label, "kind": "supervisor" }))
    .collect();

  out.extend(
    own_agents::held(ground, person).await?.into_iter().map(
      |agent| json!({ "name": agent.name, "label": agent.label, "role": agent.role, "kind": "agent" }),
    ),
  );

  Ok(out)
}

async fn instructions_view(ground: &Ground, person: i64) -> Result<Value, Refused> {
  let service = crate::apps::service(ground);
  let words = &PROMPT_LAYERS;
  let unchecked = |_| crate::organisation::unchecked();
  let (allowed, text, organisation) = futures_util::join!(
    own_agents::permission(ground, &words.personal.allowed.key, person),
    chain::resolve(&service, &words.personal.text.key, Subject::Person(person)),
    chain::resolve(&service, &words.organisation.kind.key, Subject::Person(person)),
  );
  let allowed = allowed?;
  let kept =
    crate::prompt_layers::personal_of(text.map_err(unchecked)?.as_ref().map(|answer| &answer["value"]));
  let agents = named_agents(ground, person).await?;
  let names: Vec<&str> = agents.iter().filter_map(|agent| agent["name"].as_str()).collect();
  let own: BTreeMap<&String, &String> =
    kept.agents.iter().filter(|(name, _)| names.contains(&name.as_str())).collect();
  let organisation: Vec<Value> = organisation
    .map_err(unchecked)?
    .as_ref()
    .and_then(|answer| answer["layers"].as_array().cloned())
    .into_iter()
    .flatten()
    .filter(|layer| layer["value"].as_str().is_some_and(|text| !text.trim().is_empty()))
    .map(|layer| json!({ "from": layer["link"], "text": layer["value"] }))
    .collect();

  Ok(json!({
    "allowed": allowed.view(),
    "all": kept.all,
    "agents": own,
    "named": agents,
    "organisation": organisation,
    "mostCharacters": ORGANISATION.own_agents.most_characters,
  }))
}

/// `GET /own-instructions/{ownerAccount}`: the person's own instructions, whether they may give any, the agents
/// they may give one to, and the organisation's, which stand before them.
pub struct OwnInstructionsRead;

impl Route for OwnInstructionsRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/own-instructions/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;

    Ok(answer(StatusCode::OK, instructions_view(call.ground(), person).await?))
  }
}

crate::moved!(OwnInstructionsRead);

fn bad_instructions(error: impl Into<String>, field: &str) -> Refused {
  Refused::new(StatusCode::UNPROCESSABLE_ENTITY, error)
    .with_code("bad-instructions")
    .with_field(field)
}

// One instruction as the body gives it: a text of at most the policy's characters, an empty one none.
fn instruction(value: Option<&Value>, field: &str) -> Result<Option<String>, Refused> {
  match value {
    None | Some(Value::Null) => Ok(None),
    Some(Value::String(text)) if text.trim().is_empty() => Ok(None),
    Some(Value::String(text)) if text.chars().count() > ORGANISATION.own_agents.most_characters => {
      Err(bad_instructions(
        format!("An instruction holds at most {} characters.", ORGANISATION.own_agents.most_characters),
        field,
      ))
    }
    Some(Value::String(text)) => Ok(Some(text.trim().to_owned())),
    Some(_) => Err(bad_instructions("An instruction is a text, or null for none.", field)),
  }
}

/// `POST /own-instructions/{ownerAccount}/judge`: the person's own instructions, `all` and `agents` by name, judged
/// as the agency reads them — whether they may give any, each agent one they may give one to — and answered as the
/// value the front writes on its own chain, null for none. The agency writes nothing.
pub struct OwnInstructionsWrite;

impl Route for OwnInstructionsWrite {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/own-instructions/{ownerAccount}/judge";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let body = call.body().await?;
    let words = &PROMPT_LAYERS;

    own_agents::permission(call.ground(), &words.personal.allowed.key, person)
      .await?
      .required("instructions-withheld", "give their agents instructions of their own")?;

    let all = instruction(body.get("all"), "all")?;
    let named = named_agents(call.ground(), person).await?;
    let mut agents = BTreeMap::new();

    match body.get("agents") {
      None | Some(Value::Null) => {}
      Some(Value::Object(given)) => {
        for (name, text) in given {
          if !named.iter().any(|agent| agent["name"] == name.as_str()) {
            return Err(
              Refused::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("{name} is no agent of the person's."),
              )
              .with_code("unknown-agent")
              .with_field("agents"),
            );
          }

          if let Some(text) = instruction(Some(text), "agents")? {
            agents.insert(name.clone(), text);
          }
        }
      }
      Some(_) => {
        return Err(bad_instructions("agents: an object from an agent's name to its text.", "agents"));
      }
    }

    let value = if all.is_none() && agents.is_empty() {
      Value::Null
    } else {
      json!({ "all": all, "agents": agents })
    };
    Ok(answer(StatusCode::OK, json!({ "value": value })))
  }
}

crate::moved!(OwnInstructionsWrite);

// Whether a person may be told of a custom provider: not another person's, nor a unit's they do not stand on.
async fn told_of(ground: &Ground, custom: &Custom, person: i64) -> bool {
  if custom.owner_account.is_some_and(|owner| owner != person) {
    return false;
  }

  match custom.owner_unit {
    Some(unit) => crate::supply::sources::path_for(ground, person).await.contains(&unit),
    None => true,
  }
}

// A provider's rest hours for a person: the list that holds, their own where they set one, and the provider's.
fn rest_hours_entry(
  name: &str,
  label: &str,
  own: Option<&Vec<Own>>,
  defaults: &[peak_hours::Held],
) -> Value {
  let now = peak_hours::now();
  let defaults: Vec<Value> = defaults.iter().map(|held| held.view(now)).collect();
  let windows = match own {
    Some(own) => own.iter().map(|window| window.view(now)).collect(),
    None => defaults.clone(),
  };

  json!({ "name": name, "label": label, "own": own.is_some(), "windows": windows, "defaults": defaults })
}

// Every provider a person has rest hours to read or set at: each built in, each custom one holding peak hours they
// may be told of, and each they set their own for.
async fn rest_hours_view(ground: &Ground, person: i64) -> Result<Vec<Value>, Refused> {
  let defaults = peak_hours::every(&ground.db).await?;
  let own = peak_hours::own_of(&ground.db, person).await?;
  let entry = |name: &str, label: &str| {
    rest_hours_entry(name, label, own.get(name), defaults.get(name).map_or(&[], Vec::as_slice))
  };
  let mut out = Vec::new();

  for name in ARCHIVE_PROVIDERS {
    out.push(entry(name, &super::harness::named(name)?.declared().label));
  }

  for custom in custom_providers::every(&ground.db).await? {
    if own.contains_key(&custom.name)
      || (defaults.contains_key(&custom.name) && told_of(ground, &custom, person).await)
    {
      out.push(entry(&custom.name, &custom.label));
    }
  }

  Ok(out)
}

// The provider a rest-hours write names and its label, 404 for a name that is none the person may set.
async fn rest_provider(ground: &Ground, person: i64, name: &str) -> Result<String, Refused> {
  if ARCHIVE_PROVIDERS.contains(&name) {
    return Ok(super::harness::named(name)?.declared().label.clone());
  }

  let held = peak_hours::own_of(&ground.db, person).await?.contains_key(name);

  match custom_providers::named(&ground.db, name).await? {
    Some(custom) if held || told_of(ground, &custom, person).await => Ok(custom.label),
    _ => Err(peak_hours::unknown_provider(name)),
  }
}

async fn rest_hours_of(ground: &Ground, person: i64, name: &str, label: &str) -> Result<Value, Refused> {
  let own = peak_hours::own_of(&ground.db, person).await?;
  let defaults = peak_hours::of(&ground.db, name).await?;

  Ok(rest_hours_entry(name, label, own.get(name), &defaults))
}

/// `GET /own-agents/{ownerAccount}/rest-hours`: the hours the person's agents rest at each provider, and the
/// provider's own they stand over.
pub struct OwnRestHoursList;

impl Route for OwnRestHoursList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/own-agents/{ownerAccount}/rest-hours";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;

    Ok(answer(
      StatusCode::OK,
      json!({ "providers": rest_hours_view(call.ground(), person).await? }),
    ))
  }
}

crate::moved!(OwnRestHoursList);

/// `PUT /own-agents/{ownerAccount}/rest-hours/{providerName}`: the person's whole list for a provider written.
pub struct OwnRestHoursSet;

impl Route for OwnRestHoursSet {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/own-agents/{ownerAccount}/rest-hours/{providerName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let name = call.param("providerName").unwrap_or_default().to_owned();
    let label = rest_provider(call.ground(), person, &name).await?;
    let body = call.body().await?;

    peak_hours::set_own(call.store(), person, &name, &body)
      .await
      .map_err(|fault| match fault {
        Fault::Field(field, error) => Refused::new(StatusCode::BAD_REQUEST, error).with_field(field),
        Fault::Failed(failed) => failed,
      })?;
    queue_told(&call);

    Ok(answer(StatusCode::OK, rest_hours_of(call.ground(), person, &name, &label).await?))
  }
}

crate::moved!(OwnRestHoursSet);

/// `DELETE /own-agents/{ownerAccount}/rest-hours/{providerName}`: the person's list taken away, the provider's
/// answered as what holds again.
pub struct OwnRestHoursDrop;

impl Route for OwnRestHoursDrop {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/own-agents/{ownerAccount}/rest-hours/{providerName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let name = call.param("providerName").unwrap_or_default().to_owned();
    let label = rest_provider(call.ground(), person, &name).await?;

    peak_hours::drop_own(call.store(), person, &name).await?;
    queue_told(&call);

    Ok(answer(StatusCode::OK, rest_hours_of(call.ground(), person, &name, &label).await?))
  }
}

crate::moved!(OwnRestHoursDrop);
