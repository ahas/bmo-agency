//! The roles as the owner lists, adds, changes and removes them (docs/agent-roles.md, 「Changing the roles」;
//! docs/api.md, 「roles」): each a row of the store with its own provider order, cap, sessions setting,
//! compaction threshold and bundles. A field is judged before anything is written.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use policy::control_words::CONTROL_WORDS;
use policy::fill_marks;
use policy::roles::{ROLES, Sessions};
use policy::run_lines::RUN_LINES;
use regex::Regex;
use sea_orm::ConnectionTrait;
use serde_json::{Value, json};

use super::{Call, Refused, Route, answer, unprocessable};
use crate::access::Acting;
use crate::agent_roles::{self, AgentRole};
use crate::lines::{Trees, agent_plugin};
use crate::now_ms;
use crate::order;
use crate::order_run::dispatch;
use crate::organisation::resources::Reach;
use crate::places::Ground;
use crate::seeds::released_prompts;
use crate::text::length;
use store::prompt_source::Slot;
use store::{all, one, run};

static NAME: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(&ROLES.name_pattern).expect("the policy's role name pattern reads"));

// The lines a role may name: every line agency carries but the supervisors' and the gate's.
const NOT_A_ROLES_LINE: [&str; 2] = ["chat", "gate"];

fn unknown(name: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, fill_marks(&CONTROL_WORDS.agent_roles.unknown, &[("name", name)]))
}

fn label_refusal() -> String {
  fill_marks(&CONTROL_WORDS.agent_roles.label, &[("most", &ROLES.label_most.to_string())])
}

fn bundles_refusal() -> String {
  let declared = ROLES.bundles.iter().map(|bundle| bundle.name.as_str()).collect::<Vec<_>>();

  fill_marks(&CONTROL_WORDS.agent_roles.bundles, &[("bundles", &declared.join(", "))])
}

/// Every line a role may name.
pub fn role_lines() -> Vec<String> {
  RUN_LINES
    .0
    .keys()
    .filter(|line| !NOT_A_ROLES_LINE.contains(&line.as_str()))
    .cloned()
    .collect()
}

fn line_refusal() -> String {
  fill_marks(&CONTROL_WORDS.agent_roles.line, &[("lines", &role_lines().join(", "))])
}

/// A bundle as a screen is handed it: its name, its kebab-case code and its label.
pub fn bundle_view(name: &str) -> Value {
  json!({ "name": name, "code": name.replace('.', "-"), "label": ROLES.bundle_label(name) })
}

/// What stands of a role now, whoever reads it: how many of its runs go and wait, its active provider and why its
/// runs wait, the roads judged with the logins of each seat's owner.
async fn standing(ground: &Ground, role: &AgentRole) -> Result<Value, Refused> {
  let count = |state: &'static str| {
    let db = &ground.db;
    let name = role.name.clone();

    async move {
      one(
        db,
        r#"SELECT COUNT(*) AS "count" FROM "role_slot_requests" WHERE "role" = $1 AND "state" = $2"#,
        vec![name.into(), state.into()],
      )
      .await
      .map(|row| row.and_then(|row| row.try_get::<i64>("", "count").ok()).unwrap_or(0))
    }
  };
  let seated = ground.sessions.seated_runs().iter().filter(|run| run.role == role.name).count();
  let running = count("active").await? + i64::try_from(seated).unwrap_or(i64::MAX);
  let waiting = count("waiting").await?;

  // A role whose switched-on agents name no road has none of its own: its runs go out on the asking supervisor's.
  let (provider, waiting_for) = if role.order.follows_supervisor() {
    (None, None)
  } else {
    match dispatch::seat_answers(ground, role).await.map_err(Refused::failed)? {
      Ok(road) => (Some(road.provider), None),
      Err(why) => (None, Some(why)),
    }
  };

  Ok(json!({
    "running": running,
    "waiting": waiting,
    "provider": provider,
    "waitingFor": waiting_for,
  }))
}

// Whether a row's text is not the one the release gives it, told as the store tells one text from another.
// Where the release gives the slot no text there is nothing to differ from.
fn differs(given: Option<&String>, held: Option<&str>) -> bool {
  given.is_some_and(|given| {
    store::prompt_source::shape(held.unwrap_or("")) != store::prompt_source::shape(given)
  })
}

/// One role as the routes answer it: every field of its row, what stands of it now, and how each of its
/// prompts stands against the release (`released`, what this build gives: `crate::seeds::released_prompts`).
pub async fn view(
  ground: &Ground,
  role: &AgentRole,
  released: &BTreeMap<Slot, String>,
) -> Result<Value, Refused> {
  let seats = super::role_agents::Standing::of_role(ground, &role.name).await?;
  let prompts = agent_roles::provider_prompts(&ground.db, &role.name).await?;
  let marks = agent_roles::provider_prompt_marks(&ground.db, &role.name).await?;
  let differing = |provider: &str, text: &str| {
    differs(released.get(&Slot::Provider(role.name.clone(), provider.to_owned())), Some(text))
  };
  let agents: Vec<Value> = role
    .agents
    .iter()
    .map(|agent| super::role_agents::view(agent, role.follows_asker, &seats))
    .collect();
  let mut shown = json!({
    "name": role.name,
    "code": role.name,
    "label": role.label,
    "prompt": role.prompt,
    "description": role.description,
    "bundles": role.bundles.iter().map(|bundle| bundle_view(bundle)).collect::<Vec<_>>(),
    "skills": role.skills,
    "line": role.line,
    "agents": agents,
    "maxConcurrent": role.max_concurrent,
    "followsSupervisor": role.order.follows_supervisor() || role.runs_follow(),
    "followsAsker": role.follows_asker,
    "declaredBy": role.declared_by,
    "providerPrompts": prompts,
    "promptFollowsRelease": role.prompt_follows_release,
    "promptDiffersFromRelease": differs(released.get(&Slot::Role(role.name.clone())), role.prompt.as_deref()),
    "providerPromptsFollowing": marks
      .iter()
      .filter(|(_, follows)| **follows)
      .map(|(provider, _)| provider.clone())
      .collect::<Vec<_>>(),
    "providerPromptsDiffering": prompts
      .iter()
      .filter(|(provider, text)| differing(provider, text))
      .map(|(provider, _)| provider.clone())
      .collect::<Vec<_>>(),
  });

  if let (Some(shown), Value::Object(now)) = (shown.as_object_mut(), standing(ground, role).await?) {
    shown.extend(now);
  }

  Ok(shown)
}

/// What a body asks of a role's fields: each one it names, judged. A field left out is `None`; a prompt or a
/// description given as null is `Some(None)`.
#[derive(Default)]
pub(super) struct Fields {
  pub(super) label: Option<String>,
  pub(super) bundles: Option<Vec<String>>,
  /// The skills named, `Some(None)` where the body clears them.
  pub(super) skills: Option<Option<Vec<String>>>,
  pub(super) line: Option<String>,
  pub(super) prompt: Option<Option<String>>,
  pub(super) description: Option<Option<String>>,
  pub(super) sessions: Option<Sessions>,
  pub(super) fold_ratio: Option<f64>,
  /// The provider prompts named, each by its provider, `None` where the body clears that provider's.
  pub(super) provider_prompts: BTreeMap<String, Option<String>>,
  /// Whether the role's own prompt follows the release, where the body says.
  pub(super) prompt_follows_release: Option<bool>,
  /// The providers whose prompt of the role is put back to the release's.
  pub(super) provider_prompts_follow_release: Vec<String>,
  /// Whether its agents follow the supervisor that asks a run of them.
  pub(super) follows_asker: Option<bool>,
}

// What a role's row does not hold: a body naming one is told where it stands.
const AGENTS_FIELDS: [&str; 6] =
  ["order", "quotaShare", "maxConcurrent", "active", "sessions", "foldRatio"];

const PROVIDER_PROMPTS_REFUSAL: &str =
  "providerPrompts: An object naming providers, each with its prompt's text, or null to clear it.";

// The provider prompts a body names written: each text set under its provider and marked its writer's own,
// each null taken away. A text equal to what the row holds is no change: the row keeps its mark and its
// moment.
async fn write_provider_prompts<C: ConnectionTrait>(
  db: &C,
  role: &str,
  named: &BTreeMap<String, Option<String>>,
  held: &BTreeMap<String, String>,
) -> Result<(), Refused> {
  for (provider, text) in named {
    match text {
      Some(text) if held.get(provider).map(String::as_str) != Some(text.as_str()) => {
        run(
          db,
          r#"INSERT INTO "role_provider_prompts" ("role", "provider", "prompt", "updated_at", "follows_release")
             VALUES ($1, $2, $3, $4, 0)
             ON CONFLICT ("role", "provider") DO UPDATE SET "prompt" = excluded."prompt",
               "updated_at" = excluded."updated_at", "follows_release" = 0"#,
          vec![role.into(), provider.as_str().into(), text.as_str().into(), now_ms().into()],
        )
        .await?;
      }
      Some(_) => {}
      None => {
        run(
          db,
          r#"DELETE FROM "role_provider_prompts" WHERE "role" = $1 AND "provider" = $2"#,
          vec![role.into(), provider.as_str().into()],
        )
        .await?;
      }
    }
  }

  Ok(())
}

// The prompt a role is left with and whose it is then: a body that puts the row back to the release takes
// this build's text, a body that writes another text makes the row its writer's own, and a body that says
// nothing of prompts leaves what stands (docs/agent-roles.md, 「The roles the policy seeds」).
fn prompt_after(
  name: &str,
  held: Option<&String>,
  stands: bool,
  asked: Option<Option<String>>,
  follows: Option<bool>,
  released: &BTreeMap<Slot, String>,
) -> Result<(Option<String>, bool), Refused> {
  let given = released.get(&Slot::Role(name.to_owned()));

  if follows == Some(true) && given.is_none() {
    return Err(unprocessable(format!(
      "promptFollowsRelease: the release gives no prompt for {name}; its file is named by the roles' policy."
    )));
  }

  let text = match (follows, given) {
    (Some(true), Some(given)) => Some(given.clone()),
    // A body naming no prompt leaves what stands; one giving null clears it.
    _ => match asked {
      Some(asked) => asked,
      None => held.cloned(),
    },
  };

  // A text written by the body is the writer's own; a body that says nothing of prompts leaves whose it was.
  let follows = match follows {
    Some(follows) => follows,
    None if text.as_ref() != held => false,
    None => stands,
  };

  Ok((text, follows))
}

// Each named provider's prompt taken back to the release's text, marked as the release's from then on. Where
// the release gives a provider no prompt for this role there is nothing to take.
async fn follow_release<C: ConnectionTrait>(
  db: &C,
  role: &str,
  named: &[String],
  released: &BTreeMap<Slot, String>,
) -> Result<(), Refused> {
  for provider in named {
    let Some(given) = released.get(&Slot::Provider(role.to_owned(), provider.clone())) else {
      return Err(unprocessable(format!(
        "providerPromptsFollowRelease: the release gives no {provider} prompt for {role}; its file is named by          the roles' policy."
      )));
    };

    run(
      db,
      r#"INSERT INTO "role_provider_prompts" ("role", "provider", "prompt", "updated_at", "follows_release")
         VALUES ($1, $2, $3, $4, 1)
         ON CONFLICT ("role", "provider") DO UPDATE SET "prompt" = excluded."prompt",
           "updated_at" = excluded."updated_at", "follows_release" = 1"#,
      vec![role.into(), provider.as_str().into(), given.clone().into(), now_ms().into()],
    )
    .await?;
  }

  Ok(())
}

fn optional_text(value: &Value, refusal: &str) -> Result<Option<String>, Refused> {
  match value {
    Value::Null => Ok(None),
    Value::String(text) if text.trim().is_empty() => Ok(None),
    Value::String(text) => Ok(Some(text.clone())),
    _ => Err(unprocessable(refusal)),
  }
}

impl Fields {
  // The fields a body names, judged; `carried` names every skill an agent may name.
  pub(super) fn of(body: &Value, carried: &BTreeSet<String>) -> Result<Self, Refused> {
    let words = &CONTROL_WORDS.agent_roles;
    let mut fields = Self::default();

    if let Some(label) = body.get("label") {
      match label.as_str().map(str::trim) {
        Some(label) if !label.is_empty() && length(label) <= ROLES.label_most => {
          fields.label = Some(label.to_owned());
        }
        _ => return Err(unprocessable(label_refusal())),
      }
    }

    // Whether its agents follow the supervisor that asks a run of them, each agent's own setting standing over
    // it (docs/role-agents.md, 「An agent that follows its asker」).
    if let Some(follows) = body.get("followsAsker") {
      fields.follows_asker =
        Some(follows.as_bool().ok_or_else(|| unprocessable("followsAsker: true or false."))?);
    }

    if let Some(bundles) = body.get("bundles") {
      fields.bundles = Some(bundles_of(bundles)?);
    }

    if let Some(skills) = body.get("skills") {
      fields.skills = Some(skills_of(skills, carried)?);
    }

    if let Some(line) = body.get("line") {
      match line.as_str().filter(|line| role_lines().iter().any(|one| one == line)) {
        Some(line) => fields.line = Some(line.to_owned()),
        None => return Err(unprocessable(line_refusal())),
      }
    }

    // A role holds no road, no cap, no sessions setting and no threshold: its agents do (docs/role-agents.md).
    if let Some(named) = AGENTS_FIELDS.iter().find(|field| body.get(**field).is_some()) {
      return Err(unprocessable(format!(
        "{named}: A role holds no order, cap, forced provider, sessions setting or compaction threshold. Each \
         is its agent's: add or change the agents at /role-agents."
      )));
    }

    if let Some(prompt) = body.get("prompt") {
      fields.prompt = Some(optional_text(prompt, &words.prompt)?);
    }

    if let Some(description) = body.get("description") {
      fields.description = Some(optional_text(description, &words.description)?);
    }

    // Whose text each prompt is to be (docs/agent-roles.md, 「The roles the policy seeds」).
    if let Some(follows) = body.get("promptFollowsRelease") {
      fields.prompt_follows_release =
        Some(follows.as_bool().ok_or_else(|| unprocessable("promptFollowsRelease: true or false."))?);
    }

    if let Some(named) = body.get("providerPromptsFollowRelease") {
      fields.provider_prompts_follow_release = providers_following(named)?;
    }

    // A provider prompt is named by a provider of this build, and is text or null (docs/agent-roles.md,
    // 「A role's provider prompts」).
    if let Some(named) = body.get("providerPrompts") {
      fields.provider_prompts_lay(named)?;
    }

    Ok(fields)
  }

  fn provider_prompts_lay(&mut self, named: &Value) -> Result<(), Refused> {
    let Some(named) = named.as_object() else {
      return Err(unprocessable(PROVIDER_PROMPTS_REFUSAL));
    };

    for (provider, text) in named {
      if super::harness::named(provider).is_err() {
        return Err(unprocessable(format!("providerPrompts: {provider} is no provider of this build.")));
      }

      let text = match text {
        Value::Null => None,
        Value::String(text) if !text.trim().is_empty() => Some(text.clone()),
        Value::String(_) => None,
        _ => return Err(unprocessable(PROVIDER_PROMPTS_REFUSAL)),
      };

      self.provider_prompts.insert(provider.clone(), text);
    }

    Ok(())
  }
}

fn bundles_of(bundles: &Value) -> Result<Vec<String>, Refused> {
  let named: Option<Vec<&str>> =
    bundles.as_array().and_then(|list| list.iter().map(Value::as_str).collect());
  let Some(named) = named.filter(|named| named.iter().all(|bundle| ROLES.declares_bundle(bundle))) else {
    return Err(unprocessable(bundles_refusal()));
  };
  let mut given: Vec<String> = Vec::with_capacity(named.len());

  for bundle in named {
    if !given.iter().any(|one| one == bundle) {
      given.push(bundle.to_owned());
    }
  }

  Ok(given)
}

fn skills_of(skills: &Value, carried: &BTreeSet<String>) -> Result<Option<Vec<String>>, Refused> {
  Ok(match skills {
    Value::Null => None,
    Value::Array(list) => {
      let mut named: Vec<String> = Vec::with_capacity(list.len());

      for one in list {
        let Some(name) = one.as_str().map(str::trim).filter(|name| !name.is_empty()) else {
          return Err(unprocessable(
            "skills: A role's skills are a list of skill names, or null for none set.",
          ));
        };

        if !carried.contains(name) {
          return Err(unprocessable(format!(
            "skills: {name} is no skill this release carries or a service offers."
          )));
        }

        if !named.iter().any(|held| held == name) {
          named.push(name.to_owned());
        }
      }

      Some(named)
    }
    _ => {
      return Err(unprocessable(
        "skills: A role's skills are a list of skill names, or null for none set.",
      ));
    }
  })
}

// The providers whose prompt is to follow the release, each once.
fn providers_following(named: &Value) -> Result<Vec<String>, Refused> {
  let mut following: Vec<String> = Vec::new();

  let Some(list) = named.as_array() else {
    return Err(unprocessable(
      "providerPromptsFollowRelease: a list of providers whose prompt is to follow the release.",
    ));
  };

  for provider in list {
    let Some(provider) = provider.as_str() else {
      return Err(unprocessable(
        "providerPromptsFollowRelease: a list of providers whose prompt is to follow the release.",
      ));
    };

    if super::harness::named(provider).is_err() {
      return Err(unprocessable(format!(
        "providerPromptsFollowRelease: {provider} is no provider of this build."
      )));
    }

    if !following.iter().any(|one| one == provider) {
      following.push(provider.to_owned());
    }
  }
  Ok(following)
}

// A list of names as its column keeps it: a JSON list, or none.
pub(super) fn listed(names: Option<&[String]>) -> Result<Option<String>, Refused> {
  names.map(|names| serde_json::to_string(names).map_err(Refused::failed)).transpose()
}

/// How many runs of a role go or wait now.
pub(super) async fn holding<C: ConnectionTrait>(db: &C, role: &str) -> Result<i64, Refused> {
  Ok(
    one(
      db,
      r#"SELECT COUNT(*) AS "count" FROM "role_slot_requests"
         WHERE "role" = $1 AND "state" IN ('waiting', 'reserved', 'active')"#,
      vec![role.into()],
    )
    .await?
    .map(|row| row.try_get::<i64>("", "count"))
    .transpose()?
    .unwrap_or(0),
  )
}

// The role of this name where it is no person's: a person's own role is changed at their own routes alone.
async fn platform_role<C: ConnectionTrait>(db: &C, name: &str) -> Result<AgentRole, Refused> {
  agent_roles::named(db, name)
    .await?
    .filter(|role| role.owner_account.is_none())
    .ok_or_else(|| unknown(name))
}

// Whether a read by name answers the role to this caller: a person's own role is read by its owner and by the
// deployment's own call, which names nobody.
fn reads(role: &AgentRole, acting: Acting) -> bool {
  role
    .owner_account
    .is_none_or(|owner| acting == Acting::Service || acting.person() == Some(owner))
}

/// A role being added: what its row is written with.
pub(super) struct Added<'a> {
  pub name: &'a str,
  pub label: String,
  pub bundles: &'a [String],
  pub skills: Option<&'a [String]>,
  pub line: String,
  pub prompt: Option<String>,
  pub description: Option<String>,
  pub sessions: Sessions,
  pub fold_ratio: f64,
  pub follows_asker: bool,
  pub declared_by: Option<String>,
  pub follows_release: bool,
  pub owner_account: Option<i64>,
}

impl Added<'_> {
  /// Writes the row at the end of the listing; false where a role of its name stands already, nothing written.
  pub(super) async fn write<C: ConnectionTrait>(self, db: &C) -> Result<bool, Refused> {
    let written = run(
      db,
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "prompt", "position", "created_at",
           "updated_at", "sessions", "description", "line", "provider_order", "fold_ratio", "skills",
           "follows_asker", "declared_by", "follows_release", "owner_account")
         VALUES ($1, $2, $3, $4, $5, (SELECT COALESCE(MAX("position"), -1) + 1 FROM "roles"), $6, $6, $7, $8, $9, $10,
           $11, $12, $13, $14, $15, $16)
         ON CONFLICT ("name") DO NOTHING"#,
      vec![
        self.name.into(),
        self.label.into(),
        serde_json::to_string(self.bundles).map_err(Refused::failed)?.into(),
        0_i64.into(),
        self.prompt.into(),
        now_ms().into(),
        self.sessions.word().into(),
        self.description.into(),
        self.line.into(),
        "[]".into(),
        self.fold_ratio.into(),
        listed(self.skills)?.into(),
        i64::from(self.follows_asker).into(),
        self.declared_by.into(),
        i64::from(self.follows_release).into(),
        self.owner_account.into(),
      ],
    )
    .await?;

    Ok(written > 0)
  }
}

/// A role's row removed with its agents and provider prompts; what accounts laid over it goes with the row.
pub(super) async fn removed<C: ConnectionTrait>(db: &C, name: &str) -> Result<(), Refused> {
  for statement in [
    r#"DELETE FROM "role_agents" WHERE "role" = $1"#,
    r#"DELETE FROM "role_provider_prompts" WHERE "role" = $1"#,
    r#"DELETE FROM "roles" WHERE "name" = $1"#,
  ] {
    run(db, statement, vec![name.into()]).await?;
  }

  Ok(())
}

/// The refusal of a role's label left out.
pub(super) fn label_required() -> Refused {
  unprocessable(label_refusal())
}

/// The refusal of a role's bundles left out.
pub(super) fn bundles_required() -> Refused {
  unprocessable(bundles_refusal())
}

/// The refusal of a role's line left out.
pub(super) fn line_required() -> Refused {
  unprocessable(line_refusal())
}

/// `GET /roles`: every role of no person the store holds, every bundle a role may give and every line a role may name.
pub struct RoleList;

impl Route for RoleList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/roles";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let mut roles = vec![];
    let released = released_prompts(&Trees::of(call.ground()).code);

    let held = agent_roles::every(call.store()).await?;

    for role in held.into_iter().filter(|role| role.owner_account.is_none()) {
      let mut shown = view(call.ground(), &role, &released).await?;

      if !call.bearer().is_service() {
        keep_reached(call.ground(), acting, &role, &mut shown).await?;
      }

      roles.push(shown);
    }

    let bundles: Vec<Value> = ROLES.bundles.iter().map(|bundle| bundle_view(&bundle.name)).collect();

    let skills = agent_plugin::carried(&Trees::of(call.ground()));

    Ok(answer(
      StatusCode::OK,
      json!({ "roles": roles, "bundles": bundles, "skills": skills, "lines": role_lines() }),
    ))
  }
}

crate::moved!(RoleList {
  id: "listRoles",
  summary: "Every role, every bundle a role may give and every line a role may name. A run's session token takes it.",
  answers: [200: RoleList],
});

/// `GET /roles/{roleName}`: one role, with how many of its runs go and wait.
pub struct RoleRead;

impl Route for RoleRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/roles/{roleName}";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let name = call.param("roleName").unwrap_or_default().to_owned();
    let role = agent_roles::named(call.store(), &name)
      .await?
      .filter(|role| reads(role, acting))
      .ok_or_else(|| unknown(&name))?;
    let released = released_prompts(&Trees::of(call.ground()).code);
    let mut shown = view(call.ground(), &role, &released).await?;

    if let Some(asked_by) = call.query("askedBy").filter(|name| !name.trim().is_empty()) {
      let asker = crate::asker::Asker::named(call.store(), asked_by.trim()).await?;

      // A run reads no other account's supervisor's roads.
      if !call.bearer().is_service() {
        let account = asker.account.as_deref().and_then(|account| account.parse().ok());
        let chain = crate::organisation::resources::chain(call.ground());

        if !Reach::new(call.ground(), &chain, acting).reaches_row(account, None).await? {
          return Err(crate::asker::Asker::unknown(&asker.name));
        }
      }

      as_asked(&mut shown, &role, &asker);
    }

    if !call.bearer().is_service() {
      keep_reached(call.ground(), acting, &role, &mut shown).await?;
    }

    tell_functions(call.ground(), &role.name, &mut shown).await?;

    Ok(answer(StatusCode::OK, shown))
  }
}

crate::moved!(RoleRead {
  id: "getRole",
  summary: "One role, with how many of its runs go and wait. A run's session token takes it.",
  params: [
    ROLE_NAME_IN_PATH,
    Param {
      name: "askedBy",
      place: "query",
      required: false,
      kind: "string",
      description: "a supervisor: the role read as that supervisor's runs see it",
    },
  ],
  answers: [200: Role],
  codes: ["not-found", "unprocessable-entity"],
});

// The features told with the role, each with whether it is on, why it rests and the roads it goes out on.
async fn tell_functions(ground: &Ground, role: &str, shown: &mut Value) -> Result<(), Refused> {
  let mut told = Vec::new();

  for function in ROLES.functions.iter().filter(|function| function.told_with.as_deref() == Some(role)) {
    let (roads, why) = match crate::agent_answers::listed(ground, function, role).await {
      Ok(roads) => (roads, None),
      Err(refused) => (Vec::new(), Some(refused.detail)),
    };

    told.push(json!({ "name": function.name, "on": why.is_none(), "why": why, "roads": roads }));
  }

  if !told.is_empty() {
    shown["functions"] = json!(told);
  }

  Ok(())
}

// A role's seats stand under every account, so a run's read keeps those its account reaches alone.
async fn keep_reached(
  ground: &Ground,
  acting: Acting,
  role: &AgentRole,
  shown: &mut Value,
) -> Result<(), Refused> {
  let chain = crate::organisation::resources::chain(ground);
  let mut reach = Reach::new(ground, &chain, acting);
  let mut reached = vec![];

  for agent in &role.agents {
    if reach.reaches_row(agent.owner_account, agent.owner_unit).await? {
      reached.push(agent.name.as_str());
    }
  }

  if let Some(agents) = shown["agents"].as_array_mut() {
    agents.retain(|agent| agent["name"].as_str().is_some_and(|name| reached.contains(&name)));
  }

  // The reasons a role waits for name its seats, so they are told of the reached ones alone.
  if reached.len() < role.agents.len() && !shown["waitingFor"].is_null() {
    let mut narrowed = role.clone();

    narrowed.agents.retain(|agent| reached.contains(&agent.name.as_str()));

    let answers = dispatch::seat_answers(ground, &narrowed).await.map_err(Refused::failed)?;

    shown["waitingFor"] = json!(answers.err().filter(|why| !why.is_empty()));
  }

  Ok(())
}

/// A role's answer as a run `asker` asks reads it (docs/api.md, 「roles」): only the seats its account may take,
/// each with the asker's roads it goes out on before its own.
fn as_asked(shown: &mut Value, role: &AgentRole, asker: &crate::asker::Asker) {
  let agents: Vec<Value> = role
    .agents
    .iter()
    .zip(shown["agents"].as_array().cloned().unwrap_or_default())
    .filter(|(agent, _)| asker.may_take(agent))
    .map(|(agent, mut shown)| {
      shown["askerRoads"] = json!(asker.roads_for(role, agent));
      shown
    })
    .collect();

  shown["agents"] = json!(agents);
  shown["askedBy"] = json!(asker.name);
  shown["askerResearchRoads"] = json!(asker.research_roads);
}

/// `POST /roles`: a role added.
pub struct RoleCreate;

impl Route for RoleCreate {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/roles";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let words = &CONTROL_WORDS.agent_roles;
    let name = body.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();

    if !NAME.is_match(&name) || length(&name) > ROLES.name_most {
      return Err(unprocessable(fill_marks(&words.name, &[("most", &ROLES.name_most.to_string())])));
    }

    if PERSONS_NAME.is_match(&name) {
      return Err(unprocessable(format!(
        "name: {name} ends as a person's own role does, -u and digits; name it another way."
      )));
    }

    if agent_roles::holds(call.store(), &name).await? {
      return Err(unprocessable(fill_marks(&words.taken, &[("name", &name)])));
    }

    let fields = Fields::of(&body, &agent_plugin::carried(&Trees::of(call.ground())))?;
    let released = released_prompts(&Trees::of(call.ground()).code);
    let (prompt, follows) =
      prompt_after(&name, None, false, fields.prompt.clone(), fields.prompt_follows_release, &released)?;
    let declared_by = declarer(&body)?.flatten();
    let label = fields.label.clone().ok_or_else(|| unprocessable(label_refusal()))?;
    let bundles = fields.bundles.clone().ok_or_else(|| unprocessable(bundles_refusal()))?;
    let line = fields.line.clone().ok_or_else(|| unprocessable(line_refusal()))?;
    Added {
      name: &name,
      label,
      bundles: &bundles,
      skills: fields.skills.clone().flatten().as_deref(),
      line,
      prompt,
      description: fields.description.clone().flatten(),
      sessions: fields.sessions.unwrap_or_default(),
      fold_ratio: fields.fold_ratio.unwrap_or_else(order::general_fold_ratio),
      follows_asker: fields.follows_asker.unwrap_or(false),
      declared_by,
      follows_release: follows,
      owner_account: None,
    }
    .write(call.store())
    .await?;
    write_provider_prompts(call.store(), &name, &fields.provider_prompts, &BTreeMap::new()).await?;
    follow_release(call.store(), &name, &fields.provider_prompts_follow_release, &released).await?;

    let role = agent_roles::named(call.store(), &name).await?.ok_or_else(|| unknown(&name))?;

    Ok(answer(StatusCode::CREATED, view(call.ground(), &role, &released).await?))
  }
}

crate::moved!(RoleCreate {
  id: "createRole",
  summary: "Add a role.",
  body: RoleAsk,
  answers: [201: Role],
  codes: ["unprocessable-entity"],
});

/// `PATCH /roles/{roleName}`: any field of a role changed; a raised cap lets in at once the reserved slots it
/// frees.
pub struct RoleChange;

impl Route for RoleChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/roles/{roleName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let name = call.param("roleName").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let held = platform_role(call.store(), &name).await?;
    let fields = Fields::of(&body, &agent_plugin::carried(&Trees::of(call.ground())))?;
    let released = released_prompts(&Trees::of(call.ground()).code);
    let (prompt, follows) = prompt_after(
      &name,
      held.prompt.as_ref(),
      held.prompt_follows_release,
      fields.prompt.clone(),
      fields.prompt_follows_release,
      &released,
    )?;
    // A unit takes over a role no unit declared, or keeps its own; another unit's is refused.
    let declared_by = match declarer(&body)? {
      None => held.declared_by.clone(),
      Some(asked) => {
        if held.declared_by.is_some() && asked.is_some() && held.declared_by != asked {
          return Err(Refused::new(
            StatusCode::CONFLICT,
            format!("The role {name} is declared by another unit."),
          ));
        }

        asked
      }
    };

    run(
      call.store(),
      r#"UPDATE "roles" SET "label" = $1, "bundles" = $2, "prompt" = $3, "updated_at" = $4, "sessions" = $6,
           "description" = $7, "line" = $8, "fold_ratio" = $9, "skills" = $10, "follows_asker" = $11,
           "declared_by" = $12, "follows_release" = $13
         WHERE "name" = $5"#,
      vec![
        fields.label.unwrap_or(held.label).into(),
        serde_json::to_string(&fields.bundles.unwrap_or(held.bundles))
          .map_err(Refused::failed)?
          .into(),
        prompt.into(),
        now_ms().into(),
        name.clone().into(),
        fields.sessions.unwrap_or(held.sessions).word().into(),
        fields.description.unwrap_or(held.description).into(),
        fields.line.unwrap_or(held.line).into(),
        fields.fold_ratio.unwrap_or(held.fold_ratio).into(),
        listed(fields.skills.unwrap_or(held.skills).as_deref())?.into(),
        i64::from(fields.follows_asker.unwrap_or(held.follows_asker)).into(),
        declared_by.into(),
        i64::from(follows).into(),
      ],
    )
    .await?;
    write_provider_prompts(
      call.store(),
      &name,
      &fields.provider_prompts,
      &agent_roles::provider_prompts(call.store(), &name).await?,
    )
    .await?;
    follow_release(call.store(), &name, &fields.provider_prompts_follow_release, &released).await?;

    let promoted = dispatch::promote_role(call.store(), &name, now_ms()).await.map_err(Refused::failed)?;

    for request in &promoted {
      dispatch::announce(call.events(), request);
    }

    let role = agent_roles::named(call.store(), &name).await?.ok_or_else(|| unknown(&name))?;
    let mut shown = view(call.ground(), &role, &released).await?;

    // The branch the change takes for the role's runs going now (docs/change-branches.md).
    if !crate::role_agents::carrying(call.store(), &name).await?.is_empty() {
      shown["runningWork"] = serde_json::json!(super::role_agents::RUN_TO_END);
    }

    Ok(answer(StatusCode::OK, shown))
  }
}

crate::moved!(RoleChange {
  id: "changeRole",
  summary: "Change any field of a role.",
  params: [ROLE_NAME_IN_PATH],
  body: RoleChange,
  answers: [200: Role],
  codes: ["not-found", "unprocessable-entity"],
});

/// `POST /roles/{roleName}/move`: one role moved to `to` in the order the roles are listed in, counted from 0, the
/// others keeping their order around it (docs/agent-roles.md, 「Changing the roles」).
pub struct RoleMove;

impl Route for RoleMove {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/roles/{roleName}/move";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let name = call.param("roleName").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let mut names: Vec<String> = agent_roles::every(call.store())
      .await?
      .into_iter()
      .filter(|role| role.owner_account.is_none())
      .map(|role| role.name)
      .collect();
    let Some(from) = names.iter().position(|held| *held == name) else {
      return Err(unknown(&name));
    };
    let last = names.len() - 1;
    let to = body
      .get("to")
      .and_then(Value::as_u64)
      .and_then(|to| usize::try_from(to).ok())
      .filter(|to| *to <= last)
      .ok_or_else(|| {
        Refused::new(
          StatusCode::UNPROCESSABLE_ENTITY,
          format!("to: a position from 0 to {last}; `bmo role list` lists the roles in their order."),
        )
      })?;

    let moved = names.remove(from);

    names.insert(to, moved);

    for (position, held) in names.iter().enumerate() {
      run(
        call.store(),
        r#"UPDATE "roles" SET "position" = $1 WHERE "name" = $2"#,
        vec![i64::try_from(position).unwrap_or(i64::MAX).into(), held.clone().into()],
      )
      .await?;
    }

    let role = agent_roles::named(call.store(), &name).await?.ok_or_else(|| unknown(&name))?;
    let released = released_prompts(&Trees::of(call.ground()).code);

    Ok(answer(StatusCode::OK, view(call.ground(), &role, &released).await?))
  }
}

crate::moved!(RoleMove {
  id: "moveRole",
  summary: "Move one role to another position in the roles' order.",
  params: [ROLE_NAME_IN_PATH],
  body: FallbackMove,
  answers: [200: Role],
  codes: ["not-found", "unprocessable-entity"],
});

/// `DELETE /roles/{roleName}`: a role no run holds or waits for and no default names, removed.
pub struct RoleDelete;

impl Route for RoleDelete {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/roles/{roleName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let words = &CONTROL_WORDS.agent_roles;
    let name = call.param("roleName").unwrap_or_default().to_owned();

    platform_role(call.store(), &name).await?;

    if ROLES.default_role(&name) {
      return Err(Refused::new(StatusCode::CONFLICT, fill_marks(&words.default_role, &[("name", &name)])));
    }

    if holding(call.store(), &name).await? > 0 {
      return Err(Refused::new(StatusCode::CONFLICT, fill_marks(&words.held, &[("name", &name)])));
    }

    removed(call.store(), &name).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(RoleDelete {
  id: "deleteRole",
  summary: "Remove a role no run holds or waits for and no default names.",
  params: [ROLE_NAME_IN_PATH],
  answers: [204],
  codes: ["not-found", "conflict"],
});

// The unit a body names as a role's declarer: none where the body names none, null where it names null, and refused
// where it is no unit's name (docs/agent-roles.md, 「A role a unit declares」).
fn declarer(body: &Value) -> Result<Option<Option<String>>, Refused> {
  match body.get("declaredBy") {
    None => Ok(None),
    Some(Value::Null) => Ok(Some(None)),
    Some(Value::String(unit)) if UNIT_NAME.is_match(unit) => Ok(Some(Some(unit.clone()))),
    Some(_) => Err(unprocessable(
      "declaredBy: a unit's name, 1 to 40 lowercase letters, digits and hyphens.",
    )),
  }
}

static PERSONS_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-u[0-9]+$").expect("a fixed pattern"));

static UNIT_NAME: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^[a-z0-9-]{1,40}$").expect("a fixed pattern"));

/// `DELETE /roles?declaredBy=<unit>`: every role the unit declared removed with its agents, as the unit is removed;
/// refused while a run of any of them goes or waits, nothing removed.
pub struct DeclaredRolesDelete;

impl Route for DeclaredRolesDelete {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/roles";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let words = &CONTROL_WORDS.agent_roles;
    let unit = call.query("declaredBy").unwrap_or_default();

    if !UNIT_NAME.is_match(&unit) {
      return Err(unprocessable(
        "declaredBy: the unit whose roles go, 1 to 40 lowercase letters, digits and hyphens.",
      ));
    }

    let declared: Vec<String> = agent_roles::every(call.store())
      .await?
      .into_iter()
      .filter(|role| role.declared_by.as_deref() == Some(unit.as_str()))
      .map(|role| role.name)
      .collect();

    for name in &declared {
      if holding(call.store(), name).await? > 0 {
        return Err(Refused::new(StatusCode::CONFLICT, fill_marks(&words.held, &[("name", name)])));
      }
    }

    for name in &declared {
      removed(call.store(), name).await?;
    }

    Ok(answer(StatusCode::OK, json!({ "removed": declared })))
  }
}

crate::moved!(DeclaredRolesDelete {
  id: "removeDeclaredRoles",
  summary: "Remove every role a unit declared, with its agents, as the unit is removed.",
  params: [
    Param {
      name: "declaredBy",
      place: "query",
      required: true,
      kind: "string",
      description: "the unit whose roles go",
    },
  ],
  answers: [200: DeclaredRolesRemoved],
  codes: ["unprocessable-entity", "conflict"],
});

// The most sessions a history page holds.
const HISTORY_PAGE: i64 = 50;

/// `GET /roles/{roleName}/sessions`: the sessions the role's runs opened, newest first (docs/sessions.md,
/// 「The session history of a role」).
pub struct RoleSessions;

impl Route for RoleSessions {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/roles/{roleName}/sessions";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("roleName").unwrap_or_default().to_owned();

    let acting = Acting::of(&call).await?;

    if !agent_roles::named(call.store(), &name).await?.is_some_and(|role| reads(&role, acting)) {
      return Err(unknown(&name));
    }

    let before = call.query("before").and_then(|before| before.parse::<i64>().ok()).unwrap_or(i64::MAX);
    let limit = call
      .query("limit")
      .and_then(|limit| limit.parse::<i64>().ok())
      .filter(|limit| *limit > 0)
      .unwrap_or(HISTORY_PAGE);
    let rows = all(
      call.store(),
      r#"SELECT * FROM "role_sessions" WHERE "role" = $1 AND "id" < $2 ORDER BY "id" DESC LIMIT $3"#,
      vec![name.into(), before.into(), (limit + 1).into()],
    )
    .await?;
    let more = i64::try_from(rows.len()).unwrap_or(i64::MAX) > limit;
    let mut items = vec![];

    for row in rows.iter().take(usize::try_from(limit).unwrap_or(usize::MAX)) {
      let held = crate::apart_sessions::Kept::of(row).map_err(Refused::failed)?;

      items.push(json!({
        "id": held.id,
        "sessionId": held.session,
        "path": held.path,
        "provider": held.provider,
        "model": held.model,
        "effort": (!held.effort.is_empty()).then_some(held.effort.clone()),
        "account": held.account,
        "openedAt": held.opened_at,
        "lastAnsweredAt": held.answered_at,
        "runs": held.runs,
        "context": { "tokens": held.context_tokens, "share": held.context_share },
        "valid": crate::apart_sessions::valid(&held, now_ms()),
      }));
    }

    Ok(answer(StatusCode::OK, json!({ "items": items, "more": more })))
  }
}

crate::moved!(RoleSessions {
  id: "listRoleSessions",
  summary: "The sessions the role's runs opened, newest first.",
  params: [
    ROLE_NAME_IN_PATH,
    Param {
      name: "before",
      place: "query",
      required: false,
      kind: "integer",
      description: "",
    },
    LIMIT_IN_QUERY,
  ],
  answers: [200: RoleSessionPage],
  codes: ["not-found"],
});
