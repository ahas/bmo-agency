//! A person's own roles and their changes over the platform's across the boundary (docs/api.md, 「own-roles」;
//! docs/agent-roles.md, 「A person's own roles」). A caller naming a person acts on that person's account alone.

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use policy::organisation::ORGANISATION;
use policy::roles::{ROLES, Sessions};
use regex::Regex;
use serde_json::{Map, Value, json};
use store::run;

use super::agent_roles::{self as platform, Added, Fields, bundle_view, role_lines};
use super::own_agent_routes::account_of;
use super::role_agents::{queue_told, seats_changed};
use super::{Call, Refused, Route, answer, unprocessable};
use crate::agent_roles::{self, AgentRole, RoleLayer};
use crate::lines::{Trees, agent_plugin};
use crate::organisation::{declared, own_agents, own_roles};
use crate::places::Ground;
use crate::role_agents::{self, Group, RoleAgent};
use crate::{now_ms, order};

// What a person lays over a role of the platform's, field by field.
const LAID: [&str; 4] = ["prompt", "description", "bundles", "skills"];

// What a person's own role takes no word of: these are the platform's and its units' alone.
const PLATFORMS: [&str; 4] =
  ["providerPrompts", "providerPromptsFollowRelease", "declaredBy", "promptFollowsRelease"];

fn not_found(name: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, format!("No role of the person's to change is named {name}."))
    .with_code("not-found")
}

fn carried(ground: &Ground) -> BTreeSet<String> {
  agent_plugin::carried(&Trees::of(ground))
}

fn body_fields(body: &Value) -> Result<&Map<String, Value>, Refused> {
  body.as_object().ok_or_else(|| unprocessable("body: an object of the role's fields."))
}

async fn required(ground: &Ground, person: i64) -> Result<(), Refused> {
  own_roles::may_change(ground, person)
    .await?
    .required("own-roles-withheld", "make or change roles of their own")
}

// The role a route names: the platform's, or the person's own, never another person's.
async fn role_of(ground: &Ground, person: i64, name: &str) -> Result<AgentRole, Refused> {
  agent_roles::named(&ground.db, name)
    .await?
    .filter(|role| role.owner_account.is_none_or(|owner| owner == person))
    .ok_or_else(|| not_found(name))
}

fn fields_view(role: &AgentRole) -> Value {
  json!({
    "name": role.name,
    "label": role.label,
    "line": role.line,
    "prompt": role.prompt,
    "description": role.description,
    "bundles": role.bundles,
    "skills": role.skills,
  })
}

fn own_view(role: &AgentRole) -> Value {
  let mut shown = fields_view(role);

  shown["followsAsker"] = json!(role.follows_asker);
  shown
}

fn layer_view(layer: &RoleLayer) -> Value {
  json!({
    "prompt": layer.prompt,
    "description": layer.description,
    "bundles": layer.bundles,
    "skills": layer.skills,
  })
}

// What stands over a role for the person: the link above them that locks it, and the groups the declarations
// standing for them hold fixed.
struct Held {
  locked: Option<String>,
  fixed: Vec<Group>,
}

struct Above {
  declarations: Vec<RoleAgent>,
  path: Vec<i64>,
}

impl Above {
  async fn of(ground: &Ground, person: i64) -> Result<Self, Refused> {
    Ok(Self {
      declarations: role_agents::declarations(&ground.db).await?,
      path: declared::path_of(ground, person).await?,
    })
  }

  fn held(&self, role: &str) -> Held {
    Held {
      locked: declared::locked_above(&self.declarations, role, &self.path),
      fixed: declared::standing(&self.declarations, &self.path)
        .get(role)
        .map(declared::Declared::role_fixed)
        .unwrap_or_default(),
    }
  }
}

// A role of the platform's as the person reads it: its own values, what they lay over it, whether it is off for
// them and what keeps them from changing it.
fn platform_view(role: &own_agents::RoleSupply, person: i64, above: &Above) -> Value {
  let held = above.held(&role.role.name);
  let mut shown = fields_view(&role.role);

  shown["layer"] = role.role.layer(Some(person)).map_or(Value::Null, layer_view);
  shown["off"] = json!(role.is_off());
  shown["offFrom"] = json!(role.turned_off_by(person));
  shown["needed"] = json!(own_roles::needed(&role.role.name));
  shown["locked"] = json!(held.locked);
  shown["fixed"] = json!(held.fixed.into_iter().map(Group::word).collect::<Vec<_>>());
  shown
}

async fn one_platform_view(ground: &Ground, person: i64, name: &str) -> Result<Value, Refused> {
  let above = Above::of(ground, person).await?;
  let supply = own_agents::supply(ground, person).await?;
  let role = supply.iter().find(|role| role.role.name == name).ok_or_else(|| not_found(name))?;

  Ok(platform_view(role, person, &above))
}

/// `GET /own-roles/{ownerAccount}`: the platform's roles as the person reads them, their own, whether they may
/// change any, and what an editor may offer.
pub struct OwnRoleList;

impl Route for OwnRoleList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/own-roles/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let ground = call.ground();
    let permission = own_roles::may_change(ground, person).await?;
    let above = Above::of(ground, person).await?;
    let (own, platforms): (Vec<_>, Vec<_>) = own_agents::supply(ground, person)
      .await?
      .into_iter()
      .partition(|role| role.role.owner_account.is_some());

    Ok(answer(
      StatusCode::OK,
      json!({
        "account": person,
        "change": permission.view(),
        "roles": platforms.iter().map(|role| platform_view(role, person, &above)).collect::<Vec<_>>(),
        "own": own.iter().map(|role| own_view(&role.role)).collect::<Vec<_>>(),
        "most": ORGANISATION.own_roles.most_roles,
        "nameMost": own_roles::name_most(person),
        "bundles": ROLES.bundles.iter().map(|bundle| bundle_view(&bundle.name)).collect::<Vec<_>>(),
        "skills": carried(ground),
        "lines": role_lines(),
      }),
    ))
  }
}

crate::moved!(OwnRoleList {
  id: "ownRoles",
  summary: "The platform's roles as a person reads them, their own roles, and what they may change.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON],
  answers: [200: OwnRoleList],
  codes: ["bad-request", "forbidden", "access-unchecked"],
});

fn refuse_platforms(body: &Map<String, Value>) -> Result<(), Refused> {
  match PLATFORMS.iter().find(|field| body.contains_key(**field)) {
    Some(field) => {
      Err(unprocessable(format!("{field}: A person's own role takes none.")).with_field(*field))
    }
    None => Ok(()),
  }
}

// The one agent a person's role comes with, following whoever asks it.
async fn first_agent(ground: &Ground, person: i64, key: &str) -> Result<(), Refused> {
  let supply = own_agents::supply(ground, person).await?;
  let role = supply.iter().find(|role| role.role.name == key).ok_or_else(|| not_found(key))?;
  let name = own_agents::next_name(ground, role, person).await?;
  let agent = own_agents::seat(ground, role, name, person, None).await?;

  if role_agents::write_alone(&ground.db, &agent, true).await?.is_err() {
    return Err(
      Refused::new(
        StatusCode::CONFLICT,
        "Another add took the agent's name first; make the same call again.",
      )
      .with_code("agent-added-meanwhile"),
    );
  }

  Ok(())
}

/// `POST /own-roles/{ownerAccount}`: a role of the person's own, with one agent of it.
pub struct OwnRoleCreate;

impl Route for OwnRoleCreate {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/own-roles/{ownerAccount}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let body = call.body().await?;
    let ground = call.ground();

    required(ground, person).await?;
    refuse_platforms(body_fields(&body)?)?;

    let name = body.get("name").and_then(Value::as_str).unwrap_or_default();
    let most = own_roles::name_most(person);
    let shape = Regex::new(&ROLES.name_pattern).map_err(Refused::failed)?;

    if !shape.is_match(name) || name.len() > most {
      return Err(
        unprocessable(format!(
          "name: lower-case letters, digits and hyphens, starting with a letter, at most {most} characters."
        ))
        .with_field("name"),
      );
    }

    let fields = Fields::of(&body, &carried(ground))?;
    let label = fields.label.ok_or_else(platform::label_required)?;
    let bundles = fields.bundles.ok_or_else(platform::bundles_required)?;
    let line = fields.line.ok_or_else(platform::line_required)?;
    let held = agent_roles::every(&ground.db)
      .await?
      .iter()
      .filter(|role| role.owner_account == Some(person))
      .count();

    if held >= ORGANISATION.own_roles.most_roles {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!("A person holds at most {} roles of their own.", ORGANISATION.own_roles.most_roles),
        )
        .with_code("too-many-roles"),
      );
    }

    let key = own_roles::key(name, person);
    let added = Added {
      name: &key,
      label,
      bundles: &bundles,
      skills: fields.skills.flatten().as_deref(),
      line,
      prompt: fields.prompt.flatten(),
      description: fields.description.flatten(),
      sessions: Sessions::default(),
      fold_ratio: order::general_fold_ratio(),
      follows_asker: fields.follows_asker.unwrap_or(true),
      declared_by: None,
      follows_release: false,
      owner_account: Some(person),
    }
    .write(call.store())
    .await?;

    if !added {
      return Err(
        unprocessable(format!("name: A role of yours is named {name} already.")).with_field("name"),
      );
    }

    if let Err(refused) = first_agent(ground, person, &key).await {
      platform::removed(call.store(), &key).await?;

      return Err(refused);
    }

    seats_changed(call.store(), call.events(), &key).await?;
    queue_told(&call);

    let role = role_of(call.ground(), person, &key).await?;

    Ok(answer(StatusCode::CREATED, own_view(&role)))
  }
}

crate::moved!(OwnRoleCreate {
  id: "createOwnRole",
  summary: "Add a role of the person's own, with one agent of it.",
  params: [OWNER_ACCOUNT_IN_PATH_PERSON],
  body: OwnRoleAsk,
  answers: [201: OwnMadeRole],
  codes: [
    "bad-request",
    "forbidden",
    "own-roles-withheld",
    "too-many-roles",
    "agent-added-meanwhile",
    "access-unchecked",
  ],
});

async fn change_own(ground: &Ground, held: AgentRole, body: &Value) -> Result<(), Refused> {
  let named = body_fields(body)?;

  refuse_platforms(named)?;

  if named.contains_key("off") {
    return Err(unprocessable("off: A person's own role is removed, not switched off.").with_field("off"));
  }

  let fields = Fields::of(body, &carried(ground))?;

  run(
    &ground.db,
    r#"UPDATE "roles" SET "label" = $1, "bundles" = $2, "prompt" = $3, "description" = $4, "line" = $5,
         "skills" = $6, "follows_asker" = $7, "updated_at" = $8
       WHERE "name" = $9"#,
    vec![
      fields.label.unwrap_or(held.label).into(),
      serde_json::to_string(&fields.bundles.unwrap_or(held.bundles))
        .map_err(Refused::failed)?
        .into(),
      fields.prompt.unwrap_or(held.prompt).into(),
      fields.description.unwrap_or(held.description).into(),
      fields.line.unwrap_or(held.line).into(),
      platform::listed(fields.skills.unwrap_or(held.skills).as_deref())?.into(),
      i64::from(fields.follows_asker.unwrap_or(held.follows_asker)).into(),
      now_ms().into(),
      held.name.into(),
    ],
  )
  .await?;

  Ok(())
}

// The person's layer over a role after a change: a field given null follows the role again, one left out stands.
fn layer_after(held: RoleLayer, body: &Map<String, Value>, ground: &Ground) -> Result<RoleLayer, Refused> {
  if let Some(field) = body.keys().find(|field| *field != "off" && !LAID.contains(&field.as_str())) {
    return Err(
      unprocessable(format!(
        "{field}: Of a role of the platform's a person changes its prompt, description, bundles, skills and \
         whether it is off."
      ))
      .with_field(field),
    );
  }

  let given: Map<String, Value> = body
    .iter()
    .filter(|(field, value)| LAID.contains(&field.as_str()) && !value.is_null())
    .map(|(field, value)| (field.clone(), value.clone()))
    .collect();
  let fields = Fields::of(&Value::Object(given), &carried(ground))?;
  let off = match body.get("off") {
    None => held.off,
    Some(off) => off.as_bool().ok_or_else(|| unprocessable("off: true or false.").with_field("off"))?,
  };
  let named = |field: &str| body.contains_key(field);

  Ok(RoleLayer {
    prompt: if named("prompt") { fields.prompt.flatten() } else { held.prompt },
    description: if named("description") { fields.description.flatten() } else { held.description },
    bundles: if named("bundles") { fields.bundles } else { held.bundles },
    skills: if named("skills") { fields.skills.flatten() } else { held.skills },
    off,
  })
}

async fn drop_layer(ground: &Ground, person: i64, role: &str) -> Result<(), Refused> {
  run(
    &ground.db,
    r#"DELETE FROM "role_layers" WHERE "role" = $1 AND "account" = $2"#,
    vec![role.into(), person.into()],
  )
  .await?;

  Ok(())
}

async fn change_layer(ground: &Ground, person: i64, role: &AgentRole, body: &Value) -> Result<(), Refused> {
  let named = body_fields(body)?;
  let held = Above::of(ground, person).await?.held(&role.name);

  if let Some(link) = held.locked {
    return Err(
      Refused::new(StatusCode::FORBIDDEN, format!("The role {} is locked by {link}", role.name))
        .with_code("declaration-locked"),
    );
  }

  if let Some(group) = declared::touched(body).into_iter().find(|group| held.fixed.contains(group)) {
    return Err(
      Refused::new(
        StatusCode::FORBIDDEN,
        format!("A declaration holds the {} of the role {} fixed", group.word(), role.name),
      )
      .with_code("declared-fixed"),
    );
  }

  let layer = layer_after(role.layer(Some(person)).cloned().unwrap_or_default(), named, ground)?;

  if named.get("off") == Some(&Value::Bool(true)) && own_roles::needed(&role.name) {
    return Err(
      Refused::new(
        StatusCode::CONFLICT,
        format!("The person's jobs run on the role {}, which is not switched off", role.name),
      )
      .with_code("role-needed"),
    );
  }

  if layer == RoleLayer::default() {
    return drop_layer(ground, person, &role.name).await;
  }

  run(
    &ground.db,
    r#"INSERT INTO "role_layers" ("role", "account", "prompt", "description", "bundles", "skills", "off",
         "updated_at")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
       ON CONFLICT ("role", "account") DO UPDATE SET "prompt" = excluded."prompt",
         "description" = excluded."description", "bundles" = excluded."bundles", "skills" = excluded."skills",
         "off" = excluded."off", "updated_at" = excluded."updated_at""#,
    vec![
      role.name.as_str().into(),
      person.into(),
      layer.prompt.into(),
      layer.description.into(),
      platform::listed(layer.bundles.as_deref())?.into(),
      platform::listed(layer.skills.as_deref())?.into(),
      i64::from(layer.off).into(),
      now_ms().into(),
    ],
  )
  .await?;

  Ok(())
}

/// `PATCH /own-roles/{ownerAccount}/{roleName}`: the person's own role changed, or what they lay over one of the
/// platform's.
pub struct OwnRoleChange;

impl Route for OwnRoleChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/own-roles/{ownerAccount}/{roleName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let body = call.body().await?;
    let name = call.param("roleName").unwrap_or_default().to_owned();
    let ground = call.ground();

    required(ground, person).await?;

    let role = role_of(ground, person, &name).await?;
    let own = role.owner_account.is_some();

    if own {
      change_own(ground, role, &body).await?;
    } else {
      change_layer(ground, person, &role, &body).await?;
    }

    seats_changed(call.store(), call.events(), &name).await?;
    queue_told(&call);

    let shown = if own {
      own_view(&role_of(call.ground(), person, &name).await?)
    } else {
      one_platform_view(call.ground(), person, &name).await?
    };

    Ok(answer(StatusCode::OK, shown))
  }
}

crate::moved!(OwnRoleChange {
  id: "changeOwnRole",
  summary: "Change a role of the person's own, or what they lay over one of the platform's.",
  params: [
    OWNER_ACCOUNT_IN_PATH_PERSON,
    Param {
      name: "roleName",
      place: "path",
      required: true,
      kind: "string",
      description: "the role",
    },
  ],
  body: OwnRoleChange,
  answers: [200: OwnRoleShown],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "own-roles-withheld",
    "declaration-locked",
    "declared-fixed",
    "role-needed",
    "access-unchecked",
  ],
});

/// `DELETE /own-roles/{ownerAccount}/{roleName}`: the person's own role removed with its agents, or a role of the
/// platform's put back as it stands there. Open whatever the chain withholds, since it only takes the person's own
/// change away.
pub struct OwnRoleDelete;

impl Route for OwnRoleDelete {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/own-roles/{ownerAccount}/{roleName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = account_of(&call).await?;
    let name = call.param("roleName").unwrap_or_default().to_owned();
    let role = role_of(call.ground(), person, &name).await?;

    if role.owner_account.is_some() {
      if platform::holding(call.store(), &name).await? > 0 {
        return Err(
          Refused::new(StatusCode::CONFLICT, format!("A run of the role {name} goes or waits now."))
            .with_code("conflict"),
        );
      }

      platform::removed(call.store(), &name).await?;
      role_agents::settle_copies(call.ground()).await?;
    } else {
      drop_layer(call.ground(), person, &name).await?;
      seats_changed(call.store(), call.events(), &name).await?;
    }

    queue_told(&call);

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(OwnRoleDelete {
  id: "removeOwnRole",
  summary: "Remove a role of the person's own, or put a role of the platform's back as it stands there.",
  params: [
    OWNER_ACCOUNT_IN_PATH_PERSON,
    Param {
      name: "roleName",
      place: "path",
      required: true,
      kind: "string",
      description: "the role",
    },
  ],
  answers: [204],
  codes: ["bad-request", "forbidden", "not-found", "conflict", "access-unchecked"],
});
