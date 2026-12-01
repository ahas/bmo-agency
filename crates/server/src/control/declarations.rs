//! The declarations, as the routes keep them (docs/api.md, 「declarations」; docs/role-agents.md, 「The agents an
//! account is given」): the agents the platform and each unit declare for their people, read, made, changed and
//! removed by those who speak for the link, a fixed declaration's change laid on every agent given of it.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use serde_json::{Value, json};

use super::role_agents::{Standing, judged, view};
use super::{Call, Refused, Route, answer};

use crate::access::Acting;
use crate::agent_roles;
use crate::organisation::declared::{PLATFORM, unit_link};
use crate::places::Ground;
use crate::role_agents::{self, RoleAgent};

fn forbidden(error: impl Into<String>) -> Refused {
  Refused::new(StatusCode::FORBIDDEN, error).with_code("forbidden")
}

fn not_found(name: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, format!("No declaration is named {name}.")).with_code("not-found")
}

// Whether the caller speaks for the link: the platform's own call and the administrator's for every link, a head of
// a unit for that unit's.
async fn speaks_for(ground: &Ground, acting: Acting, unit: Option<i64>) -> Result<bool, Refused> {
  if matches!(acting, Acting::Platform | Acting::Administrator(_)) {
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
      "declaredFrom",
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

/// Every agent given of a fixed declaration laid on it: its road, its switch and its settings, each agent keeping its
/// name, its owner and its home.
pub async fn laid_on_given(ground: &Ground, declaration: &RoleAgent) -> Result<Vec<String>, Refused> {
  if declaration.editable {
    return Ok(Vec::new());
  }

  let mut laid = Vec::new();

  for mut agent in role_agents::every(&ground.db).await? {
    if agent.declared_from.as_deref() != Some(declaration.name.as_str()) {
      continue;
    }

    agent.provider = declaration.provider.clone();
    agent.account = declaration.account.clone();
    agent.model = declaration.model.clone();
    agent.effort = declaration.effort.clone();
    agent.thinking = declaration.thinking.clone();
    agent.answer_tokens = declaration.answer_tokens;
    agent.advisor = declaration.advisor.clone();
    agent.enabled = declaration.enabled;
    agent.keeps_cache = declaration.keeps_cache;
    agent.sessions = declaration.sessions;
    agent.fold_ratio = declaration.fold_ratio;
    agent.prompt = declaration.prompt.clone();
    agent.bundles = declaration.bundles.clone();
    agent.skills = declaration.skills.clone();
    agent.fallbacks = declaration.fallbacks.clone();
    agent.follows_asker = declaration.follows_asker;
    role_agents::write(&ground.db, &agent).await?;
    laid.push(agent.name);
  }

  Ok(laid)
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

crate::moved!(DeclarationList);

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
    let unit = unit_named(body.get("unit"))?;

    if !speaks_for(ground, acting, unit).await? {
      return Err(forbidden(
        "A declaration is written by the platform's own and by the heads of the unit declaring it",
      ));
    }

    let role = body.get("role").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned();

    if agent_roles::named(&ground.db, &role).await?.is_none() {
      return Err(
        Refused::new(StatusCode::UNPROCESSABLE_ENTITY, agent_roles::unknown(&role))
          .with_code("unknown-role"),
      );
    }

    let mut fresh =
      crate::organisation::composition::fresh(&role, Some(fresh_name(ground, &role, unit).await?));

    fresh.declared = true;
    fresh.owner_unit = unit;

    let editable = editable_asked(&body)?;
    let mut declaration = judged(ground, fresh, &agent_fields(&body)).await?;

    declaration.declared = true;
    declaration.owner_account = None;
    declaration.owner_unit = unit;
    declaration.editable = editable.unwrap_or(true);
    role_agents::write(&ground.db, &declaration).await?;

    Ok(answer(StatusCode::CREATED, shown(&declaration)))
  }
}

crate::moved!(DeclarationCreate);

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

    let editable = editable_asked(&body)?;
    let unit = held.owner_unit;
    let kept = held.editable;
    let mut declaration = judged(ground, held, &agent_fields(&body)).await?;

    declaration.declared = true;
    declaration.owner_account = None;
    declaration.owner_unit = unit;
    declaration.editable = editable.unwrap_or(kept);
    role_agents::write(&ground.db, &declaration).await?;
    laid_on_given(ground, &declaration).await?;

    Ok(answer(StatusCode::OK, shown(&declaration)))
  }
}

crate::moved!(DeclarationChange);

/// `DELETE /declarations/{declarationName}`: a declaration removed; the agents given of it stay their people's,
/// naming it no more.
pub struct DeclarationRemove;

impl Route for DeclarationRemove {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/declarations/{declarationName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let ground = call.ground();
    let name = call.param("declarationName").unwrap_or_default().to_owned();
    let held = declaration_named(ground, &name).await?;

    if !speaks_for(ground, acting, held.owner_unit).await? {
      return Err(forbidden(
        "A declaration is removed by the platform's own and by the heads of the unit declaring it",
      ));
    }

    for mut agent in role_agents::every(&ground.db).await? {
      if agent.declared_from.as_deref() == Some(name.as_str()) {
        agent.declared_from = None;
        role_agents::write(&ground.db, &agent).await?;
      }
    }

    role_agents::remove(&ground.db, &name).await?;

    Ok(answer(StatusCode::NO_CONTENT, Value::Null))
  }
}

crate::moved!(DeclarationRemove);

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

crate::moved!(ComposedAgents);
