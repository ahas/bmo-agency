//! A person's own agents and their own instructions across the boundary (docs/api.md, 「own agents」;
//! docs/role-agents.md, 「A person's own agents」; docs/prompt-layers.md, 「The person's instructions」). A caller
//! naming a person acts on that person's account alone; the deployment's own caller acts on the account the path
//! names. Whether the person may make a change is the delegation chain's word for that person.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use harness_providers::{ARCHIVE_PROVIDERS, Machine, OfferedModel, Provider};
use policy::organisation::ORGANISATION;
use policy::prompt_layers::PROMPT_LAYERS;
use policy::roles::ROLES;
use serde_json::{Value, json};

use super::agent_roles::bundle_view;
use super::claude_accounts::Judging;
use super::custom_providers::{self, Custom};
use super::role_agents::{queue_told, seats_changed, view};
use super::walk_reads::field_refused;
use super::{Call, Refused, Route, answer};
use crate::access::Acting;
use crate::chain::{self, Subject};
use crate::organisation::declared;
use crate::organisation::own_agents::{self, RoleSupply, Supplied};
use crate::peak_hours;
use crate::places::Ground;
use crate::role_agents::{self, Group, RoleAgent};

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
// the groups held fixed on it, where each of its settings comes from, and whether it stands otherwise than supplied.
async fn agent_view(
  ground: &Ground,
  agent: &RoleAgent,
  supplied: Option<&Supplied>,
  role: &RoleSupply,
  standing: &super::role_agents::Standing,
) -> Result<Value, Refused> {
  let fixed = declared::held_fixed(ground, agent, &Group::ALL).await?;
  let organisation = supplied.map(|seat| &seat.declaration).or(role.template.as_ref());

  Ok(json!({
    "name": agent.name,
    "agent": view(agent, role.role.follows_asker, standing),
    "supplied": supplied.map(|seat| json!({
      "road": road_view(seat.road.as_ref()),
      "from": seat.from,
      "declaration": seat.declaration.name,
      "editable": seat.editable(),
      "fixed": seat.declaration.fixed_groups().iter().map(|group| group.word()).collect::<Vec<_>>(),
    })),
    "fixed": fixed.into_iter().map(Group::word).collect::<Vec<_>>(),
    "origins": own_agents::origins(agent, organisation),
    "changed": supplied.is_some_and(|seat| !own_agents::as_supplied(agent, seat)),
  }))
}

// What an agent of the role follows where it lays nothing of its own, for this person.
async fn preset_view(
  ground: &Ground,
  role: &RoleSupply,
  person: i64,
  maintainer: bool,
) -> Result<Value, Refused> {
  let held = &role.role;

  Ok(json!({
    "prompt": held.prompt_for(Some(person)),
    "providerPrompts": crate::agent_roles::provider_prompts(&ground.db, &held.name).await?,
    "bundles": held.bundles_for(Some(person)),
    "skills": crate::builtins::role_skills(ground, &held.name, Some(person), maintainer).await?,
    "followsAsker": held.follows_asker,
  }))
}

// Every role as it stands for the person, with the agents they hold: the seats supplied first, in their order, then
// the agents of their own. A supplied seat stands here only where the person holds an agent of it — a seat no
// declaration has made an agent of is no agent of theirs and stands in no list, so a role never shows twice
// (docs/role-agents.md, 「The agents an account is given」).
async fn roles_view(ground: &Ground, person: i64, maintainer: bool) -> Result<Vec<Value>, Refused> {
  let supply = own_agents::supply(ground, person).await?;
  let held = own_agents::held(ground, person).await?;
  let mut out = Vec::new();

  for role in &supply {
    let standing = super::role_agents::Standing::of_role(ground, &role.role.name).await?;
    let supplied = role.supplied.iter().filter_map(|seat| {
      held.iter().find(|agent| agent.name == seat.name).map(|agent| (agent, Some(seat)))
    });
    let own = held
      .iter()
      .filter(|agent| {
        agent.role == role.role.name && !role.supplied.iter().any(|seat| seat.name == agent.name)
      })
      .map(|agent| (agent, None));
    let mut agents = Vec::new();

    for (agent, seat) in supplied.chain(own) {
      agents.push(agent_view(ground, agent, seat, role, &standing).await?);
    }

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
      "preset": preset_view(ground, role, person, maintainer).await?,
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
  let (add, road, own_roles, extensions) = futures_util::try_join!(
    own_agents::may_add(ground, person),
    own_agents::may_choose_road(ground, person),
    crate::organisation::own_roles::may_change(ground, person),
    own_agents::may_change_extensions(ground, person)
  )?;

  let maintainer = crate::builtins::maintains(ground, Some(person)).await?;
  let trees = crate::lines::Trees::of(ground);
  let carried = crate::lines::agent_plugin::carried(&trees).into_iter().collect();
  let base = crate::lines::worker::role_plugin(&trees, None);

  Ok(json!({
    "account": person,
    "add": add.view(),
    "road": road.view(),
    "ownRoles": own_roles.view(),
    "extensions": extensions.view(),
    "roles": roles_view(ground, person, maintainer).await?,
    "providers": providers_view(ground, person).await?,
    "bundles": ROLES.bundles.iter().map(|bundle| bundle_view(&bundle.name)).collect::<Vec<_>>(),
    "skills": crate::lines::agent_plugin::for_audience(&trees, &base, carried, maintainer),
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

crate::moved!(OwnAgentList {
  id: "ownAgents",
  summary: "The agents supplied to a person, their own changes over them, and what they may change.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON],
  answers: [200: OwnAgents],
  codes: ["bad-request", "forbidden", "access-unchecked"],
});

/// The models of a provider the person may stand a road on: those the provider offers, a model another person
/// owns and a model filed under a unit the person does not stand on left out. The inner error says why the
/// provider's catalogue was not read.
pub(super) async fn open_models(
  ground: &Ground,
  machine: &Machine,
  provider: &dyn Provider,
  person: i64,
) -> Result<Result<Vec<OfferedModel>, String>, Refused> {
  let name = provider.name();
  let offered = match super::harness::choosable(Judging::of(ground), machine, provider).await {
    Ok(offered) => offered,
    Err(why) => return Ok(Err(why)),
  };
  let mut open = Vec::new();
  let mut units = Vec::new();

  for model in offered.models {
    let owner = crate::supply::owner_of(ground, name, &model.id).await?;

    if owner.is_some_and(|owner| owner != person) {
      continue;
    }

    match crate::supply::model_unit(ground, name, &model.id).await? {
      None => open.push(model),
      Some(unit) => units.push((model, unit)),
    }
  }

  // A unit's model stands before the unit's people alone: the same path that takes the unit's supply
  // (docs/supply.md, 「Organisation supply」).
  if !units.is_empty() {
    let path = crate::supply::sources::path_for(ground, person).await;

    open.extend(units.into_iter().filter(|(_, unit)| path.contains(unit)).map(|(model, _)| model));
  }

  Ok(Ok(open))
}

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
    let open = open_models(call.ground(), call.machine(), provider, person)
      .await?
      .map_err(|why| Refused::new(StatusCode::SERVICE_UNAVAILABLE, why))?;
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

crate::moved!(OwnAgentModels {
  id: "ownAgentModels",
  summary: "The models of a provider a person may stand an agent on, each with whether their supply carries it now.",
  params: [
    OWNER_ACCOUNT_IN_PATH_PERSON,
    Param {
      name: "providerName",
      place: "path",
      required: true,
      kind: "string",
      description: "the provider",
    },
  ],
  answers: [200: OwnModels],
  codes: ["bad-request", "forbidden"],
});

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

    let view = agent_view(ground, &agent, None, &role, &super::role_agents::Standing::default()).await?;

    Ok(answer(StatusCode::CREATED, view))
  }
}

crate::moved!(OwnAgentCreate {
  id: "createOwnAgent",
  summary: "Add an agent of the person's own to a role their organisation leaves on.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON],
  body: OwnAgentAsk,
  answers: [201: OwnAgent],
  codes: [
    "bad-request",
    "forbidden",
    "own-agents-withheld",
    "road-choice-withheld",
    "role-off",
    "unknown-role",
    "too-many-agents",
    "agent-added-meanwhile",
    "bad-label",
    "label-taken",
    "road-not-supplied",
    "access-unchecked",
  ],
});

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
  role: &RoleSupply,
  seat: Option<&Supplied>,
) -> Result<Response, Refused> {
  role_agents::write(call.store(), agent).await?;

  seats_changed(call.store(), call.events(), &agent.role).await?;
  queue_told(&call);

  let standing = super::role_agents::Standing::of_role(call.ground(), &agent.role).await?;

  Ok(answer(StatusCode::OK, agent_view(call.ground(), agent, seat, role, &standing).await?))
}

/// `PATCH /own-agents/{ownerAccount}/{agentName}`: an agent of the person's laid on another road, switched on or
/// off, or given settings of its own in place of its role's.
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

    declared::fixed_guard(ground, &agent, &declared::touched(&body)).await?;
    own_agents::change_allowed(ground, person, &body).await?;

    if let Some(road) = own_agents::road_asked(&body)? {
      own_agents::carried(ground, person, road.as_ref()).await?;
      agent = own_agents::laid(ground, agent, road.as_ref()).await?;
    }

    super::role_agents::settings_laid(ground, &mut agent, &body)?;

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
          role_agents::place_use_refused(&ground.db, &agent).await.map_err(Refused::failed)?
      {
        return Err(refused);
      }
    }

    if let Some(place_use) = body.get("placeUse") {
      agent.place_use = place_use.as_bool().ok_or_else(|| {
        Refused::new(StatusCode::UNPROCESSABLE_ENTITY, "placeUse: true or false.").with_field("placeUse")
      })?;
    }

    if let Some(peak_rest) = body.get("peakRest") {
      agent.peak_rest = super::role_agents::peak_rest_judged(peak_rest)?;
    }

    super::role_agents::peak_work_judged(ground, &mut agent, &body).await?;
    agent.hold_changes(&before);

    seat_answered(call, &agent, &role, seat.as_ref()).await
  }
}

crate::moved!(OwnAgentChange {
  id: "changeOwnAgent",
  summary: "Lay a person's agent on another road, switch it on or off, or give it settings of its own.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON, AGENT_NAME_IN_PATH_TOLD],
  body: OwnAgentChange,
  answers: [200: OwnAgent],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "own-agents-withheld",
    "road-choice-withheld",
    "own-roles-withheld",
    "agent-extensions-withheld",
    "unprocessable-entity",
    "road-not-supplied",
    "declared-fixed",
    "place-use-off",
    "access-unchecked",
    "not-peak-resting",
  ],
});

/// `POST /own-agents/{ownerAccount}/{agentName}/back`: a seat supplied to the person stands again as supplied —
/// every group as its declaration's — made where it no longer stands. Open whatever the chain withholds, since it only takes the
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
      Some(mut agent) if agent.owner_account == Some(person) => {
        super::declarations::lay(&mut agent, &seat.declaration, &Group::ALL);
        agent.declared_from = Some(seat.declaration.name.clone());
        super::role_agents::judged(ground, agent, &json!({})).await?
      }
      Some(_) => return Err(not_theirs(&name)),
      None => own_agents::seat_of(ground, &seat, person).await?,
    };

    seat_answered(call, &agent, role, Some(&seat)).await
  }
}

crate::moved!(OwnAgentBack {
  id: "ownAgentBack",
  summary: "Stand a seat supplied to the person again as supplied, made where it no longer stands.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON, AGENT_NAME_IN_PATH_TOLD],
  answers: [200: OwnAgent],
  codes: ["bad-request", "forbidden", "not-found", "not-supplied", "access-unchecked"],
});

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

crate::moved!(OwnAgentDelete {
  id: "removeOwnAgent",
  summary: "Remove an agent of the person's own; a supplied one is switched off instead.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON, AGENT_NAME_IN_PATH_TOLD],
  answers: [204],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "supplied-agent",
    "agent-busy",
    "access-unchecked"
  ],
});

// --- The person's instructions ---

// The person's agents an instruction may name: their supervisors and their role agents, each with its label.
async fn named_agents(ground: &Ground, person: i64) -> Result<Vec<Value>, Refused> {
  let mut out: Vec<Value> = crate::supervisors::unbound(&ground.db)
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

crate::moved!(OwnInstructionsRead {
  id: "ownInstructions",
  tag: "own-agents",
  summary: "A person's own instructions, whether they may give any, and the organisation's, which stand before them.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON],
  answers: [200: OwnInstructions],
  codes: ["bad-request", "forbidden", "access-unchecked"],
});

fn bad_instructions(error: impl Into<String>, field: &str) -> Refused {
  Refused::new(StatusCode::UNPROCESSABLE_ENTITY, error)
    .with_code("bad-instructions")
    .with_field(field)
}

// One instruction as the body gives it: a text of at most the policy's characters, an empty one none.
pub(super) fn instruction(value: Option<&Value>, field: &str) -> Result<Option<String>, Refused> {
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

crate::moved!(OwnInstructionsWrite {
  id: "judgeOwnInstructions",
  tag: "own-agents",
  summary: "Judge a person's own instructions and answer the value the front writes on its chain.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON],
  body: OwnInstructionsAsk,
  answers: [200],
  codes: ["bad-request", "forbidden", "instructions-withheld", "bad-instructions", "unknown-agent"],
});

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

// The providers a person may choose for their rest hours, name and label: each built in, each custom one they may be
// told of and each their hours already name.
async fn rest_providers(ground: &Ground, person: i64) -> Result<Vec<(String, String)>, Refused> {
  let mut used = peak_hours::without_defaults(&ground.db, person).await?;

  for held in peak_hours::list(&ground.db, Some(person)).await? {
    used.extend(held.providers.unwrap_or_default());
  }

  let mut out = Vec::new();

  for name in ARCHIVE_PROVIDERS {
    out.push((name.to_owned(), super::harness::named(name)?.declared().label.clone()));
  }

  for custom in custom_providers::every(&ground.db).await? {
    if used.contains(&custom.name) || told_of(ground, &custom, person).await {
      out.push((custom.name, custom.label));
    }
  }

  Ok(out)
}

async fn rest_names(ground: &Ground, person: i64) -> Result<BTreeSet<String>, Refused> {
  Ok(rest_providers(ground, person).await?.into_iter().map(|(name, _)| name).collect())
}

// A person's rest hours: their own windows, the platform's, naming no provider the person may not be told of, the
// providers they take none of the platform's for, and those they may choose.
async fn rest_hours_view(ground: &Ground, person: i64) -> Result<Value, Refused> {
  let now = peak_hours::now();
  let providers = rest_providers(ground, person).await?;
  let windows = peak_hours::list(&ground.db, Some(person)).await?;
  let windows: Vec<Value> = windows.iter().map(|held| held.view(now)).collect();
  let mut defaults = Vec::new();

  for mut held in peak_hours::list(&ground.db, None).await? {
    if let Some(names) = &mut held.providers {
      names.retain(|name| providers.iter().any(|(told, _)| told == name));

      if names.is_empty() {
        continue;
      }
    }

    defaults.push(held.view(now));
  }

  Ok(json!({
    "windows": windows,
    "defaults": defaults,
    "withoutDefaults": peak_hours::without_defaults(&ground.db, person).await?,
    "providers": providers
      .into_iter()
      .map(|(name, label)| json!({ "name": name, "label": label }))
      .collect::<Vec<_>>(),
  }))
}

/// `GET /own-agents/{ownerAccount}/rest-hours`: the person's rest windows and the platform's they stand beside.
pub struct OwnRestHoursList;

impl Route for OwnRestHoursList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/own-agents/{ownerAccount}/rest-hours";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;

    Ok(answer(StatusCode::OK, rest_hours_view(call.ground(), person).await?))
  }
}

crate::moved!(OwnRestHoursList {
  id: "ownRestHours",
  summary: "A person's own rest windows, the platform's they add to, and the providers that may be chosen.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON],
  answers: [200: OwnRestHours],
  codes: ["bad-request", "forbidden", "access-unchecked"],
});

/// `POST /own-agents/{ownerAccount}/rest-hours`: a window added to the person's own.
pub struct OwnRestHoursAdd;

impl Route for OwnRestHoursAdd {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/own-agents/{ownerAccount}/rest-hours";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let body = call.body().await?;
    let allowed = rest_names(call.ground(), person).await?;
    let added = peak_hours::added(call.store(), Some(person), &body, &allowed)
      .await
      .map_err(field_refused)?;

    queue_told(&call);

    Ok(answer(StatusCode::CREATED, added.view(peak_hours::now())))
  }
}

crate::moved!(OwnRestHoursAdd {
  id: "addOwnRestHours",
  summary: "Add a rest window of a person's own.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON],
  body: PeakHoursWrite,
  answers: [201: PeakHours],
  codes: ["bad-request", "forbidden", "access-unchecked"],
});

/// `PUT /own-agents/{ownerAccount}/rest-hours`: the providers the person takes none of the platform's windows for.
pub struct OwnRestDefaultsSet;

impl Route for OwnRestDefaultsSet {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/own-agents/{ownerAccount}/rest-hours";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let body = call.body().await?;
    let allowed = rest_names(call.ground(), person).await?;

    peak_hours::set_without_defaults(call.store(), person, &body, &allowed)
      .await
      .map_err(field_refused)?;
    queue_told(&call);

    Ok(answer(StatusCode::OK, rest_hours_view(call.ground(), person).await?))
  }
}

crate::moved!(OwnRestDefaultsSet {
  id: "setOwnRestDefaults",
  summary: "Write the providers a person takes none of the platform's windows for.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON],
  body: OwnRestHoursWrite,
  answers: [200: OwnRestHours],
  codes: ["bad-request", "forbidden", "access-unchecked"],
});

/// `PUT /own-agents/{ownerAccount}/rest-hours/{id}`: a window of the person's own written anew.
pub struct OwnRestHoursChange;

impl Route for OwnRestHoursChange {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/own-agents/{ownerAccount}/rest-hours/{id}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let id = call.param("id").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let allowed = rest_names(call.ground(), person).await?;
    let changed = peak_hours::changed(call.store(), Some(person), &id, &body, &allowed)
      .await
      .map_err(field_refused)?;

    queue_told(&call);

    Ok(answer(StatusCode::OK, changed.view(peak_hours::now())))
  }
}

crate::moved!(OwnRestHoursChange {
  id: "changeOwnRestHours",
  summary: "Write a rest window of a person's own anew.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON, PEAK_HOURS_ID_IN_PATH],
  body: PeakHoursWrite,
  answers: [200: PeakHours],
  codes: ["bad-request", "forbidden", "not-found", "access-unchecked"],
});

/// `DELETE /own-agents/{ownerAccount}/rest-hours/{id}`: a window of the person's own taken away.
pub struct OwnRestHoursDrop;

impl Route for OwnRestHoursDrop {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/own-agents/{ownerAccount}/rest-hours/{id}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let id = call.param("id").unwrap_or_default().to_owned();

    peak_hours::removed(call.store(), Some(person), &id).await.map_err(field_refused)?;
    queue_told(&call);

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(OwnRestHoursDrop {
  id: "dropOwnRestHours",
  summary: "Remove a rest window of a person's own.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON, PEAK_HOURS_ID_IN_PATH],
  answers: [204],
  codes: ["bad-request", "forbidden", "not-found", "access-unchecked"],
});
