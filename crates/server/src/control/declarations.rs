//! The declarations, as the routes keep them (docs/api.md, 「declarations」; docs/role-agents.md, 「The agents an
//! account is given」): the agents the platform and each unit declare for their people, read, made, changed and
//! removed by those who speak for the link, a fixed declaration's change laid on every agent given of it.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use serde_json::{Value, json};

use super::role_agents::{NAME, Standing, judged, view, written_alone};
use super::{Call, Refused, Route, answer, forbidden};

use crate::access::Acting;
use crate::agent_roles;
use crate::organisation::declared::{PLATFORM, locked_above, unit_link};
use crate::places::Ground;
use crate::role_agents::{self, Group, RoleAgent};

fn not_found(name: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, format!("No declaration is named {name}.")).with_code("not-found")
}

// Whether the caller speaks for the link: the platform's own call and a person the relations answer `admin` on the
// platform for every link, a head of a unit for that unit's.
async fn speaks_for(ground: &Ground, acting: Acting, unit: Option<i64>) -> Result<bool, Refused> {
  if acting.with_platform(ground).await? {
    return Ok(true);
  }

  match unit {
    Some(unit) => crate::organisation::resources::heads(ground, acting, unit).await,
    None => Ok(false),
  }
}

// The unit a call names, none for the platform's.
fn unit_named(value: Option<&Value>) -> Result<Option<i64>, Refused> {
  match value {
    None | Some(Value::Null) => Ok(None),
    Some(value) => value
      .as_i64()
      .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
      .map(Some)
      .ok_or_else(|| {
        Refused::new(StatusCode::BAD_REQUEST, "unit: a unit's number.").with_code("bad-request")
      }),
  }
}

// The name a new declaration takes: `<role>-p` for the platform's and `<role>-n<unit>` for a unit's, then numbered.
async fn fresh_name(ground: &Ground, role: &str, unit: Option<i64>) -> Result<String, Refused> {
  let base = match unit {
    Some(unit) => format!("{role}-n{unit}"),
    None => format!("{role}-p"),
  };

  for index in 1.. {
    let name = if index == 1 { base.clone() } else { format!("{base}-{index}") };

    if role_agents::named(&ground.db, &name).await?.is_none() {
      return Ok(name.chars().take(64).collect());
    }
  }

  unreachable!("an unbounded range yields a name no agent holds")
}

// Whether a body sets a declaration's people free to change the agents given of it, none where it names nothing.
fn editable_asked(body: &Value) -> Result<Option<bool>, Refused> {
  match body.get("editable") {
    None | Some(Value::Null) => Ok(None),
    Some(Value::Bool(editable)) => Ok(Some(*editable)),
    Some(_) => Err(
      Refused::new(StatusCode::UNPROCESSABLE_ENTITY, "editable: true or false.")
        .with_code("unprocessable-entity")
        .with_field("editable"),
    ),
  }
}

fn unprocessable(field: &str, error: &str) -> Refused {
  Refused::new(StatusCode::UNPROCESSABLE_ENTITY, error)
    .with_code("unprocessable-entity")
    .with_field(field)
}

// The groups a body holds fixed, none where it names none; `fixed` wins over `editable` where both are named.
fn fixed_asked(body: &Value) -> Result<Option<Vec<Group>>, Refused> {
  const WORDS: &str = "fixed: a list of the groups roads, switch, instructions, extensions and settings.";

  match body.get("fixed") {
    None | Some(Value::Null) => {
      Ok(editable_asked(body)?.map(|editable| if editable { Vec::new() } else { Group::ALL.to_vec() }))
    }
    Some(Value::Array(words)) => words
      .iter()
      .map(|word| word.as_str().and_then(Group::named).ok_or_else(|| unprocessable("fixed", WORDS)))
      .collect::<Result<Vec<_>, _>>()
      .map(Some),
    Some(_) => Err(unprocessable("fixed", WORDS)),
  }
}

// Whether a body locks the declaration's role, none where it names nothing.
fn locked_asked(body: &Value) -> Result<Option<bool>, Refused> {
  match body.get("locked") {
    None | Some(Value::Null) => Ok(None),
    Some(Value::Bool(locked)) => Ok(Some(*locked)),
    Some(_) => Err(unprocessable("locked", "locked: true or false.")),
  }
}

// The refusal of a unit's declaration of a role a link above it locks.
async fn lock_guard(ground: &Ground, role: &str, unit: Option<i64>) -> Result<(), Refused> {
  let Some(unit) = unit else { return Ok(()) };
  let above: Vec<i64> = crate::supply::sources::unit_path(ground, unit).await.into_iter().skip(1).collect();
  let declarations = role_agents::declarations(&ground.db).await?;

  match locked_above(&declarations, role, &above) {
    Some(link) => Err(
      Refused::new(
        StatusCode::FORBIDDEN,
        format!(
          "The role {role} is locked by the declarations of {link}, which stand for every unit below it"
        ),
      )
      .with_code("declaration-locked"),
    ),
    None => Ok(()),
  }
}

// A body with the fields the declaration's routes read themselves taken out, for the agent judge.
fn agent_fields(body: &Value) -> Value {
  let mut fields = body.clone();

  if let Some(object) = fields.as_object_mut() {
    for key in [
      "unit",
      "role",
      "name",
      "ownerAccount",
      "ownerUnit",
      "declared",
      "editable",
      "fixed",
      "locked",
      "declaredFrom",
      "declaredBy",
    ] {
      object.remove(key);
    }
  }

  fields
}

// The declaration the path names.
async fn declaration_named(ground: &Ground, name: &str) -> Result<RoleAgent, Refused> {
  role_agents::named(&ground.db, name)
    .await?
    .filter(|row| row.declared)
    .ok_or_else(|| not_found(name))
}

/// Every agent given of a declaration laid on it in the groups it holds fixed: its roads, its switch, its
/// instructions, its extensions and its settings, each agent keeping its name, its owner, its home and every group left free.
pub async fn laid_on_given(ground: &Ground, declaration: &RoleAgent) -> Result<Vec<String>, Refused> {
  let groups = declaration.fixed_groups();

  if groups.is_empty() {
    return Ok(Vec::new());
  }

  let mut laid = Vec::new();

  for mut agent in role_agents::every(&ground.db).await? {
    if agent.declared_from.as_deref() != Some(declaration.name.as_str()) {
      continue;
    }

    lay(&mut agent, declaration, &groups);
    if declaration.declared_by.is_some() {
      agent.label = declaration.label.clone();
    }
    role_agents::write(&ground.db, &agent).await?;
    laid.push(agent.name);
  }

  Ok(laid)
}

// An agent's fields of `groups` laid from its declaration's.
pub(crate) fn lay(agent: &mut RoleAgent, declaration: &RoleAgent, groups: &[Group]) {
  for group in groups {
    match group {
      Group::Roads => {
        agent.provider = declaration.provider.clone();
        agent.account = declaration.account.clone();
        agent.model = declaration.model.clone();
        agent.effort = declaration.effort.clone();
        agent.thinking = declaration.thinking.clone();
        agent.thinking_budget = declaration.thinking_budget;
        agent.answer_tokens = declaration.answer_tokens;
        agent.advisor = declaration.advisor.clone();
        agent.subagent_model = declaration.subagent_model.clone();
        agent.fallbacks = declaration.fallbacks.clone();
        agent.follows_asker = declaration.follows_asker;
      }
      Group::Switch => {
        agent.enabled = declaration.enabled;
        agent.place_use = declaration.place_use;
      }
      Group::Instructions => {
        agent.prompt = declaration.prompt.clone();
        agent.provider_prompts = declaration.provider_prompts.clone();
      }
      Group::Extensions => {
        agent.bundles = declaration.bundles.clone();
        agent.skills = declaration.skills.clone();
        agent.mcp_off = declaration.mcp_off.clone();
      }
      Group::Settings => {
        agent.keeps_cache = declaration.keeps_cache;
        agent.sessions = declaration.sessions;
        agent.fold_ratio = declaration.fold_ratio;
      }
    }
  }
}

/// The locked declarations reach every person who holds agents at once (docs/role-agents.md, 「The agents an
/// account is given」): a seat that stands for them and is missing is made, a seat given of a declaration that no
/// longer stands for its role is laid on the one that does, and one whose seat no declaration stands for any more
/// is switched off. An unlocked declaration is an initial setting: it reaches no one and makes no agent, and the
/// agents an account holds of it are its own, left as they are. Answers the agents written.
pub async fn reach(ground: &Ground) -> Result<Vec<String>, Refused> {
  let every = role_agents::every(&ground.db).await?;
  // Only a locked declaration supplies a seat that stands for its people, so only its name marks an agent as given
  // of a declaration whose seat may be withdrawn: an agent of an unlocked declaration is its person's own whatever
  // the declaration does.
  let declared: Vec<String> = role_agents::declarations(&ground.db)
    .await?
    .into_iter()
    .filter(|declaration| declaration.locked)
    .map(|declaration| declaration.name)
    .collect();
  let mut people: Vec<i64> = every.iter().filter_map(|agent| agent.owner_account).collect();
  let mut written = Vec::new();

  people.sort_unstable();
  people.dedup();

  for person in people {
    let supply = crate::organisation::own_agents::supply(ground, person).await?;
    let seats: Vec<&crate::organisation::own_agents::Supplied> =
      supply.iter().flat_map(|role| role.supplied.iter()).collect();

    for seat in &seats {
      let held = every.iter().find(|agent| agent.name == seat.name);

      match held {
        Some(agent) if agent.owner_account != Some(person) || agent.declared_from.is_none() => continue,
        // A seat this reach switched off and its declaration gives again is switched on as it stands, the
        // person's changes kept.
        Some(agent) if agent.declared_from.as_deref() == Some(seat.declaration.name.as_str()) => {
          if agent.withdrawn {
            let mut on = agent.clone();

            on.enabled = true;
            on.withdrawn = false;
            role_agents::write(&ground.db, &on).await?;
            written.push(on.name);
          }

          continue;
        }
        _ => {}
      }

      match crate::organisation::own_agents::seat_of(ground, seat, person).await {
        Ok(mut made) => {
          if let Some(agent) = held {
            made.place = agent.place.clone();
            made.rest = agent.rest;
            made.home_node = agent.home_node.clone();
            made.added_at = agent.added_at;
          }

          role_agents::write(&ground.db, &made).await?;
          written.push(made.name);
        }
        Err(refused) => {
          eprintln!("account {person}: the agent {} was not made: {}", seat.name, refused.error)
        }
      }
    }

    for agent in every.iter().filter(|agent| agent.owner_account == Some(person) && agent.enabled) {
      // A seat given of a declaration no longer held is its person's once its removal settles, never switched off.
      let given = agent
        .declared_from
        .as_deref()
        .is_some_and(|from| declared.iter().any(|name| name == from));
      let stands = seats.iter().any(|seat| seat.name == agent.name);

      if given && !stands {
        let mut off = agent.clone();

        off.enabled = false;
        off.withdrawn = true;
        role_agents::write(&ground.db, &off).await?;
        written.push(off.name);
      }
    }
  }

  Ok(written)
}

// What a declaration a service brings may not carry: it is no unit's and locks no role.
fn service_body_judged(body: &Value) -> Result<(), Refused> {
  for field in ["unit", "locked"] {
    if body.get(field).is_some_and(|held| !held.is_null()) {
      return Err(unprocessable(field, &format!("{field}: a declaration a service brings holds none.")));
    }
  }

  Ok(())
}

/// A declaration the service `declared_by` brings, named by the body's `name` and made of its `role` and the agent
/// fields it names: every group of it fixed, no unit's and locking nothing, so it supplies no seat by itself
/// (docs/role-agents.md, 「What an agent row holds」).
pub async fn declare_service(
  ground: &Ground,
  declared_by: &Value,
  body: &Value,
) -> Result<RoleAgent, Refused> {
  const WORDS: &str = "declaredBy: lower-case letters, digits and hyphens, as a role's name is.";

  let service = declared_by.as_str().map(str::trim).filter(|name| NAME.is_match(name));
  let Some(service) = service else { return Err(unprocessable("declaredBy", WORDS)) };
  let name = body.get("name").and_then(Value::as_str).map(str::trim).unwrap_or_default();

  if !NAME.is_match(name) {
    return Err(unprocessable(
      "name",
      "name: lower-case letters, digits and hyphens, as a role's name is.",
    ));
  }

  service_body_judged(body)?;

  let role = body.get("role").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned();

  if agent_roles::named(&ground.db, &role)
    .await?
    .is_none_or(|role| role.owner_account.is_some())
  {
    return Err(
      Refused::new(StatusCode::UNPROCESSABLE_ENTITY, agent_roles::unknown(&role)).with_code("unknown-role"),
    );
  }

  let mut fresh = crate::organisation::composition::fresh(&role, Some(name.to_owned()));

  fresh.declared = true;
  fresh.declared_by = Some(service.to_owned());

  let mut declaration = judged(ground, fresh, &agent_fields(body)).await?;

  declaration.declared = true;
  declaration.declared_by = Some(service.to_owned());
  declaration.owner_account = None;
  declaration.owner_unit = None;
  declaration.set_fixed(&Group::ALL);
  declaration.locked = false;
  written_alone(ground, &declaration, true).await?;

  Ok(role_agents::named(&ground.db, name).await?.unwrap_or(declaration))
}

/// A declaration a service brought removed with every seat given of it, refused 409 while any of them carries a run.
pub async fn remove_service(ground: &Ground, name: &str) -> Result<(), Refused> {
  let held = declaration_named(ground, name).await?;

  if held.declared_by.is_none() {
    return Err(unprocessable("declarationName", "A declaration of a link is removed by its heads."));
  }

  let seats: Vec<RoleAgent> = role_agents::given_of(&ground.db, name)
    .await?
    .into_iter()
    .filter(|seat| seat.declared_by.is_some())
    .collect();
  let carrying = role_agents::carrying(&ground.db, &held.role).await?;

  if let Some(seat) = seats.iter().find(|seat| carrying.contains(&seat.name)) {
    return Err(Refused::new(StatusCode::CONFLICT, format!("{} carries a run now.", seat.name)));
  }

  for seat in &seats {
    role_agents::remove(&ground.db, &seat.name).await?;
  }

  role_agents::remove(&ground.db, name).await?;

  Ok(())
}

/// The seat of a declaration a service brought, for the account `owner_account` or for none, and whether it was made
/// now: the seat already there, else one of the declaration's settings that takes no run but one naming it by its
/// key, named `<declaration>-u<account>`, or `<declaration>-p` for none.
pub async fn service_seat(
  ground: &Ground,
  declaration: &str,
  owner_account: Option<i64>,
) -> Result<(RoleAgent, bool), Refused> {
  let held = declaration_named(ground, declaration).await?;

  if held.declared_by.is_none() {
    return Err(unprocessable(
      "declarationName",
      "A seat is given of a declaration a service brought, never of a link's.",
    ));
  }

  let name = match owner_account {
    Some(account) => format!("{declaration}-u{account}"),
    None => format!("{declaration}-p"),
  };

  if let Some(seat) = role_agents::named(&ground.db, &name).await? {
    return Ok((seat, false));
  }

  let mut seat = held.clone();

  seat.name = name.clone();
  seat.owner_account = owner_account;
  seat.owner_unit = None;
  seat.declared = false;
  seat.editable = true;
  seat.fixed = Vec::new();
  seat.locked = false;
  seat.withdrawn = false;
  seat.place = None;
  seat.rest = true;
  seat.declared_from = Some(held.name.clone());
  seat.added_at = crate::now_ms();
  written_alone(ground, &seat, true).await?;

  Ok((role_agents::named(&ground.db, &name).await?.unwrap_or(seat), true))
}

fn shown(row: &RoleAgent) -> Value {
  view(row, false, &Standing::default())
}

/// `GET /declarations?unit=`: the declarations of a unit, or of the platform where none is named.
pub struct DeclarationList;

impl Route for DeclarationList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/declarations";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let ground = call.ground();

    if let Some(service) = call.query("declaredBy") {
      if acting != Acting::Service {
        return Err(forbidden("The declarations of a service are read by the platform's own call alone"));
      }

      let items: Vec<Value> = role_agents::service_declarations(&ground.db, &service)
        .await?
        .iter()
        .map(shown)
        .collect();

      return Ok(answer(StatusCode::OK, json!({ "link": service, "writable": true, "items": items })));
    }

    let unit = unit_named(call.query("unit").map(|unit| Value::String(unit.to_owned())).as_ref())?;
    let writable = speaks_for(ground, acting, unit).await?;

    if unit.is_some() && !writable {
      return Err(forbidden("A unit's declarations are read by its heads and the platform's own"));
    }

    let items: Vec<Value> = declarations_of(ground, unit).await?.iter().map(shown).collect();
    let link = unit.map_or_else(|| PLATFORM.to_owned(), unit_link);

    Ok(answer(StatusCode::OK, json!({ "link": link, "writable": writable, "items": items })))
  }
}

crate::moved!(DeclarationList {
  id: "declarations",
  tag: "roles",
  summary: "The declarations of a unit, of the platform where none is named, or of a service.",
  params: [
    Param {
      name: "unit",
      place: "query",
      required: false,
      kind: "integer",
      description: "the unit whose declarations are read; none for the platform's",
    },
    Param {
      name: "declaredBy",
      place: "query",
      required: false,
      kind: "string",
      description: "the service whose declarations are read, by the platform's own call alone",
    },
  ],
  answers: [200: Declarations],
  codes: ["bad-request", "forbidden", "access-unchecked"],
});

// The link's declarations, the oldest first, as people's seats are numbered by.
async fn declarations_of(ground: &Ground, unit: Option<i64>) -> Result<Vec<RoleAgent>, Refused> {
  let mut rows: Vec<RoleAgent> = role_agents::declarations(&ground.db)
    .await?
    .into_iter()
    .filter(|row| row.owner_unit == unit)
    .collect();

  rows.sort_by(|one, other| one.added_at.cmp(&other.added_at).then_with(|| one.name.cmp(&other.name)));

  Ok(rows)
}

/// `POST /declarations`: an agent declared for a unit's people, or the platform's where no unit is named.
pub struct DeclarationCreate;

impl Route for DeclarationCreate {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/declarations";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let acting = Acting::of(&call).await?;
    let ground = call.ground();

    if let Some(service) = body.get("declaredBy").filter(|named| !named.is_null()) {
      if acting != Acting::Service {
        return Err(forbidden("A declaration is made for a service by the platform's own call alone"));
      }

      let declaration = declare_service(ground, service, &body).await?;

      super::role_agents::queue_told(&call);

      return Ok(answer(StatusCode::CREATED, shown(&declaration)));
    }

    let unit = unit_named(body.get("unit"))?;

    if !speaks_for(ground, acting, unit).await? {
      return Err(forbidden(
        "A declaration is written by the platform's own and by the heads of the unit declaring it",
      ));
    }

    let role = body.get("role").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned();

    if agent_roles::named(&ground.db, &role)
      .await?
      .is_none_or(|role| role.owner_account.is_some())
    {
      return Err(
        Refused::new(StatusCode::UNPROCESSABLE_ENTITY, agent_roles::unknown(&role))
          .with_code("unknown-role"),
      );
    }

    lock_guard(ground, &role, unit).await?;

    let mut fresh =
      crate::organisation::composition::fresh(&role, Some(fresh_name(ground, &role, unit).await?));

    fresh.declared = true;
    fresh.owner_unit = unit;

    let fixed = fixed_asked(&body)?;
    let locked = locked_asked(&body)?;
    let mut declaration = judged(ground, fresh, &agent_fields(&body)).await?;

    declaration.declared = true;
    declaration.owner_account = None;
    declaration.owner_unit = unit;
    declaration.set_fixed(&fixed.unwrap_or_default());
    declaration.locked = locked.unwrap_or(false);
    role_agents::write(&ground.db, &declaration).await?;
    if !reach(ground).await?.is_empty() {
      super::role_agents::queue_told(&call);
    }

    Ok(answer(StatusCode::CREATED, shown(&declaration)))
  }
}

crate::moved!(DeclarationCreate {
  id: "createDeclaration",
  tag: "roles",
  summary: "Declare an agent for a unit's people or the platform's, or for a service that brings it.",
  body: DeclarationAsk,
  answers: [201: RoleAgent],
  codes: ["unprocessable-entity", "unknown-role", "forbidden", "declaration-locked", "access-unchecked"],
});

/// A declaration changed by a body's fields, laid on the agents given of it where it is fixed after the change.
pub async fn change_declaration(
  ground: &Ground,
  held: RoleAgent,
  body: &Value,
) -> Result<RoleAgent, Refused> {
  lock_guard(ground, &held.role, held.owner_unit).await?;

  if held.declared_by.is_some() {
    service_body_judged(body)?;
  }

  let fixed = fixed_asked(body)?;
  let locked = locked_asked(body)?;
  let unit = held.owner_unit;
  let kept = (held.fixed_groups(), held.locked);
  let mut declaration = judged(ground, held, &agent_fields(body)).await?;

  declaration.declared = true;
  declaration.owner_account = None;
  declaration.owner_unit = unit;
  declaration.set_fixed(&fixed.unwrap_or(kept.0));
  declaration.locked = locked.unwrap_or(kept.1);
  role_agents::write(&ground.db, &declaration).await?;
  laid_on_given(ground, &declaration).await?;

  Ok(declaration)
}

/// `PATCH /declarations/{declarationName}`: any field of a declaration but its name, its role and its link, laid on
/// the agents given of it where it is fixed after the change.
pub struct DeclarationChange;

impl Route for DeclarationChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/declarations/{declarationName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let acting = Acting::of(&call).await?;
    let ground = call.ground();
    let name = call.param("declarationName").unwrap_or_default().to_owned();
    let held = declaration_named(ground, &name).await?;

    if !speaks_for(ground, acting, held.owner_unit).await? {
      return Err(forbidden(
        "A declaration is changed by the platform's own and by the heads of the unit declaring it",
      ));
    }

    let service = held.declared_by.is_some();

    if service && acting != Acting::Service {
      return Err(forbidden("A declaration a service brought is changed by the platform's own call alone"));
    }

    let declaration = change_declaration(ground, held, &body).await?;

    if !service && !reach(ground).await?.is_empty() {
      super::role_agents::queue_told(&call);
    }

    Ok(answer(StatusCode::OK, shown(&declaration)))
  }
}

crate::moved!(DeclarationChange {
  id: "changeDeclaration",
  tag: "roles",
  summary: "Change any field of a declaration, laid on the agents given of it where it is fixed.",
  params: [DECLARATION_NAME_IN_PATH],
  body: RoleAgentChange,
  answers: [200: RoleAgent],
  codes: ["not-found", "unprocessable-entity", "forbidden", "declaration-locked", "access-unchecked"],
});

/// `DELETE /declarations/{declarationName}`: a declaration removed; the agents given of it stay their people's,
/// naming it no more, and the declarations that stand for its role now reach its people.
pub struct DeclarationRemove;

impl Route for DeclarationRemove {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/declarations/{declarationName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let ground = call.ground();
    let name = call.param("declarationName").unwrap_or_default().to_owned();
    let held = declaration_named(ground, &name).await?;

    if held.declared_by.is_some() {
      if acting != Acting::Service {
        return Err(forbidden(
          "A declaration a service brought is removed by the platform's own call alone",
        ));
      }

      remove_service(ground, &name).await?;
      super::role_agents::queue_told(&call);

      return Ok(answer(StatusCode::NO_CONTENT, Value::Null));
    }

    if !speaks_for(ground, acting, held.owner_unit).await? {
      return Err(forbidden(
        "A declaration is removed by the platform's own and by the heads of the unit declaring it",
      ));
    }

    // The seats given of it are laid on the declarations that stand for its role once it is gone; those none
    // gives stay their people's, as they stand.
    role_agents::remove(&ground.db, &name).await?;
    if !reach(ground).await?.is_empty() {
      super::role_agents::queue_told(&call);
    }

    for mut agent in role_agents::every(&ground.db).await? {
      if agent.declared_from.as_deref() == Some(name.as_str()) {
        agent.declared_from = None;
        role_agents::write(&ground.db, &agent).await?;
      }
    }

    Ok(answer(StatusCode::NO_CONTENT, Value::Null))
  }
}

crate::moved!(DeclarationRemove {
  id: "deleteDeclaration",
  tag: "roles",
  summary: "Remove a declaration; the agents given of it stand on as their people's own, or go with it where a service brought it.",
  params: [DECLARATION_NAME_IN_PATH],
  answers: [204],
  codes: ["not-found", "forbidden", "conflict", "access-unchecked"],
});

/// `POST /declarations/{declarationName}/seats`: the seat of a declaration a service brought, made for the account
/// named or for none, the platform's own call alone; answers the seat, 201 where it was made and 200 where it stood.
pub struct DeclarationSeat;

impl Route for DeclarationSeat {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/declarations/{declarationName}/seats";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;

    if Acting::of(&call).await? != Acting::Service {
      return Err(forbidden("A declaration's seat is made by the platform's own call alone"));
    }

    let ground = call.ground();
    let name = call.param("declarationName").unwrap_or_default().to_owned();
    let account = match body.get("ownerAccount") {
      None | Some(Value::Null) => None,
      Some(value) => Some(
        value
          .as_i64()
          .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
          .ok_or_else(|| unprocessable("ownerAccount", "ownerAccount: a login account's id, or null."))?,
      ),
    };
    let (seat, made) = service_seat(ground, &name, account).await?;

    if made {
      super::role_agents::queue_told(&call);
    }

    Ok(answer(if made { StatusCode::CREATED } else { StatusCode::OK }, shown(&seat)))
  }
}

crate::moved!(DeclarationSeat {
  id: "createDeclarationSeat",
  tag: "roles",
  summary: "Give a service's declaration a seat for an account, answering the seat already there where one stands.",
  params: [DECLARATION_NAME_IN_PATH],
  body: DeclarationSeatAsk,
  answers: [200: RoleAgent, 201: RoleAgent],
  codes: ["not-found", "unprocessable-entity", "forbidden"],
});

/// `POST /composed-agents/{ownerAccount}`: the person's agents made as the declarations standing for them give, the
/// deployment's own call alone; answers the agents made, none where the person holds one of every role already.
pub struct ComposedAgents;

impl Route for ComposedAgents {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/composed-agents/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    if call.header("owner-key").is_some_and(|key| !key.trim().is_empty()) {
      return Err(forbidden("An account's agents are made by the deployment's own call alone"));
    }

    let Some(user) = call.param("ownerAccount").and_then(|account| account.trim().parse::<i64>().ok())
    else {
      return Err(Refused::new(StatusCode::NOT_FOUND, "No account of that number"));
    };
    let ground = call.shared_ground();
    let made = crate::organisation::composition::compose(&ground, user).await?;
    let mut roles: Vec<&str> = made.iter().map(|agent| agent.role.as_str()).collect();

    roles.dedup();
    for role in roles {
      for request in &crate::order_run::dispatch::promote_role(&ground.db, role, crate::now_ms())
        .await
        .map_err(Refused::failed)?
      {
        crate::order_run::dispatch::announce(call.events(), request);
      }
    }

    super::role_agents::queue_told(&call);

    let items: Vec<Value> = made.iter().map(shown).collect();

    Ok(answer(StatusCode::OK, json!({ "items": items })))
  }
}

crate::moved!(ComposedAgents {
  id: "composeAgents",
  tag: "roles",
  summary: "Make a person's agents as the declarations standing for them give.",
  params: [Param { name: "ownerAccount", place: "path", required: true, kind: "integer", description: "" }],
  answers: [200: ComposedAgents],
  codes: ["forbidden", "not-found", "access-unchecked"],
});
