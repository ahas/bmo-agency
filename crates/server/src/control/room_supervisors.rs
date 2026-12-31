//! A supervisor of one room, chosen for, made, read, changed and rested (docs/api.md, 「room-supervisors」;
//! docs/supervisors.md, 「A supervisor of one room」). Who manages the room is its owner's to judge; what is judged
//! here is what that person and the supervisor's owner may use.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{
  AttachmentBuiltIns, BrainBirth, OwnRoomProvider, RoomSupervisor, RoomSupervisorChoices,
  RoomSupervisorCreated, RoomSupervisorItem,
};
use harness_providers::{ARCHIVE_PROVIDERS, Machine};
use policy::control_words::CONTROL_WORDS;
use policy::supervisors::SUPERVISORS;
use sea_orm::{DatabaseTransaction, TransactionTrait};
use serde::Serialize;
use serde_json::{Map, Value, json};
use store::run;

use super::own_room_settings::{attached, effort_taken, model_judged, of_account, offered_of};
use super::supervisor_routes::{Added, icon_of, insert, road_of};
use super::supervisor_settings::{Settings, written_in};
use super::{Call, Refused, Route, answer, forbidden};
use crate::access::Acting;
use crate::attachments::SUPERVISOR;
use crate::lines::plugged;
use crate::order::Entry;
use crate::organisation::own_agents;
use crate::peers::brain::Made;
use crate::places::Ground;
use crate::supervisor_limits::{held_in_a_room, keeps_a_limit, offered, operating};
use crate::supervisors::{self, Supervisor};

const SKILL: &str = "skill";
const MCP: &str = "mcp";
/// What a new supervisor's body may name.
const MADE_OF: [&str; 10] = [
  "room",
  "label",
  "icon",
  "persona",
  "provider",
  "model",
  "effort",
  "toolsAllowed",
  "skills",
  "mcp",
];
/// What a change's body may name.
const CHANGED: [&str; 10] = [
  "label",
  "icon",
  "persona",
  "provider",
  "model",
  "effort",
  "toolsAllowed",
  "skills",
  "mcp",
  "liveOn",
];

fn bad(field: &str, error: impl Into<String>) -> Refused {
  Refused::new(StatusCode::BAD_REQUEST, error).with_field(field)
}

fn said(status: StatusCode, body: impl Serialize) -> Result<Response, Refused> {
  Ok(answer(status, serde_json::to_value(body).map_err(Refused::failed)?))
}

fn person(acting: Acting) -> Result<i64, Refused> {
  acting
    .person()
    .ok_or_else(|| forbidden("A supervisor of one room is kept in a person's name (Owner-Key)".to_owned()))
}

fn fields<'a>(body: &'a Value, named: &[&str]) -> Result<&'a Map<String, Value>, Refused> {
  let fields = body.as_object().ok_or_else(|| bad("body", "the body is an object of fields"))?;

  match fields.keys().find(|field| !named.contains(&field.as_str())) {
    Some(unknown) => Err(bad(unknown, format!("{unknown} is no field of a supervisor of one room."))),
    None => Ok(fields),
  }
}

// The supervisor of one room the path names; any other supervisor is none of this route's.
async fn bound(ground: &Ground, name: &str) -> Result<(Supervisor, i64), Refused> {
  supervisors::named(&ground.db, name)
    .await?
    .and_then(|row| row.bound_room.map(|room| (row, room)))
    .ok_or_else(|| {
      Refused::new(StatusCode::NOT_FOUND, format!("no supervisor of one room is named {name}"))
        .with_code("not-found")
    })
}

// The capabilities `person` may name in a tool limit: those a supervisor of one room can hold, the ones that
// operate the platform for a platform administrator alone.
async fn nameable(ground: &Ground, person: i64) -> Result<Vec<String>, Refused> {
  let operates = crate::relations::is_admin(ground, person).await?;
  let lines = plugged::current(ground).await;
  let mut all = held_in_a_room(&lines, Some(offered(&lines)));
  let operating = operating(&lines);

  all.retain(|capability| operates || !operating.contains(capability));
  Ok(all)
}

fn item(name: &str, built_in: bool) -> RoomSupervisorItem {
  RoomSupervisorItem {
    name: name.to_owned(),
    built_in,
  }
}

fn built_in_of<'a>(handed: &'a AttachmentBuiltIns, kind: &str) -> impl Iterator<Item = (&'a str, bool)> {
  let list = if kind == SKILL { &handed.skills } else { &handed.mcp };

  list.iter().map(|one| (one.name.as_str(), one.on))
}

async fn may_extend(ground: &Ground, person: i64) -> Result<(), Refused> {
  own_agents::may_change_extensions(ground, person)
    .await?
    .required("agent-extensions-withheld", "change the skills and MCP servers their agents are handed")
}

// The models `person` and the owner may both use, of the providers whose sends can be held to a tool limit.
async fn providers(
  ground: &Ground,
  machine: &Machine,
  person: i64,
) -> Result<Vec<OwnRoomProvider>, Refused> {
  let mut providers = Vec::new();

  for name in ARCHIVE_PROVIDERS {
    if keeps_a_limit(name) {
      providers.extend(offered_of(ground, machine, name, person, Some(person), "a supervisor's").await?);
    }
  }

  Ok(providers)
}

/// `GET /room-supervisors/choices`: what the caller may choose for a supervisor of one room.
pub struct Choices;

impl Route for Choices {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/room-supervisors/choices";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = person(Acting::of(&call).await?)?;
    let ground = call.ground();
    let sets = crate::builtins::tool_sets(ground).await;
    let handed = crate::builtins::handed_to_supervisors(ground, &sets, &[], &[]);
    let extends = own_agents::may_change_extensions(ground, person)
      .await?
      .required("agent-extensions-withheld", "change the skills and MCP servers their agents are handed")
      .is_ok();
    let mut kinds = Vec::new();

    for kind in [SKILL, MCP] {
      let mut items: Vec<_> = built_in_of(&handed, kind).map(|(name, _)| item(name, true)).collect();

      if extends {
        items.extend(of_account(ground, Some(person), kind).await?.iter().map(|name| item(name, false)));
      }

      kinds.push(items);
    }

    let mcp = kinds.pop().unwrap_or_default();
    let skills = kinds.pop().unwrap_or_default();

    let capabilities = nameable(ground, person).await?;
    let mut unlimited = held_in_a_room(&*plugged::current(ground).await, None);

    unlimited.retain(|capability| capabilities.contains(capability));

    said(
      StatusCode::OK,
      RoomSupervisorChoices {
        providers: providers(ground, call.machine(), person).await?,
        skills,
        mcp,
        capabilities,
        unlimited,
      },
    )
  }
}

crate::moved!(Choices {
  id: "getRoomSupervisorChoices",
  tag: "supervisors",
  summary: "What the caller may choose for a supervisor of one room. Takes a person's Owner-Key.",
  answers: [200: RoomSupervisorChoices],
  codes: ["forbidden", "app-refused"],
});

// The road a body names, over the one held where there is one: a model both people may use, of a provider whose
// sends can be held to a tool limit, and an effort the model takes.
async fn road_judged(
  ground: &Ground,
  body: &Value,
  held: Option<&Entry>,
  person: i64,
  owner: i64,
) -> Result<Option<Entry>, Refused> {
  let text = |field: &str| match body.get(field) {
    None | Some(Value::Null) => Ok(None),
    Some(Value::String(text)) if !text.trim().is_empty() => Ok(Some(text.trim().to_owned())),
    Some(_) => Err(bad(field, format!("{field}: a text."))),
  };
  let named = match (text("provider")?, text("model")?) {
    (None, None) => None,
    (Some(provider), Some(model)) => {
      if !keeps_a_limit(&provider) {
        return Err(
          Refused::new(
            StatusCode::CONFLICT,
            format!(
              "{provider} takes its tools whole or not at all, so no supervisor of one room runs on it"
            ),
          )
          .with_code("road-not-supplied")
          .with_field("model"),
        );
      }

      Some(model_judged(ground, provider, model, person, Some(owner)).await?)
    }
    _ => return Err(bad("model", "A model is named together with its provider.")),
  };
  let effort = body.get("effort").map(|_| text("effort")).transpose()?;

  if named.is_none() && effort.is_none() {
    return Ok(None);
  }

  let Some((provider, model)) =
    named.or_else(|| held.map(|road| (road.provider.clone(), road.model.clone())))
  else {
    return Err(bad("model", "A supervisor's road names its provider and its model."));
  };
  let mut asked = json!({ "provider": provider, "model": model });

  if let Some(effort) = effort {
    if let Some(effort) = &effort {
      effort_taken(ground, &provider, &model, effort).await?;
    }

    asked["effort"] = json!(effort);
  }

  let road = road_of(ground, &asked, held).await?;

  if let Some(road) = &road {
    super::role_agents::account_judged(ground, road, Some(owner), None).await?;
  }

  Ok(road)
}

// The items a body names whole of one kind, none where it names no such field.
fn items_of(body: &Value, field: &str) -> Result<Option<Vec<RoomSupervisorItem>>, Refused> {
  body
    .get(field)
    .map(|list| {
      serde_json::from_value(list.clone())
        .map_err(|why| bad(field, format!("{field}: a list of name and builtIn: {why}")))
    })
    .transpose()
}

// The tool limit a body names: a list of capabilities, or null.
fn limit_of(named: &Value) -> Result<Option<Vec<String>>, Refused> {
  serde_json::from_value(named.clone())
    .map_err(|why| bad("toolsAllowed", format!("toolsAllowed: a list of capabilities, or null: {why}")))
}

// What a supervisor is handed: the built-ins it is not held off and what is attached to it.
struct Handed {
  built_in: AttachmentBuiltIns,
  skills: Vec<String>,
  mcp: Vec<String>,
  /// The built-ins it is held off as its row keeps them, some of which may not be listed now.
  skills_off: Vec<String>,
  mcp_off: Vec<String>,
}

impl Handed {
  async fn of(ground: &Ground, name: &str) -> Result<Self, Refused> {
    let sets = crate::builtins::tool_sets(ground).await;

    let (skills_off, mcp_off) = crate::builtins::supervisor_off(ground, name).await?;

    Ok(Self {
      built_in: crate::builtins::of_supervisor(ground, name, &sets).await?,
      skills: attached(ground, name, SKILL).await?,
      mcp: attached(ground, name, MCP).await?,
      skills_off,
      mcp_off,
    })
  }

  // What a new supervisor is handed where its body names nothing: every built-in and nothing attached.
  async fn new_one(ground: &Ground) -> Self {
    let sets = crate::builtins::tool_sets(ground).await;

    Self {
      built_in: crate::builtins::handed_to_supervisors(ground, &sets, &[], &[]),
      skills: Vec::new(),
      mcp: Vec::new(),
      skills_off: Vec::new(),
      mcp_off: Vec::new(),
    }
  }

  fn attached(&self, kind: &str) -> &[String] {
    if kind == SKILL { &self.skills } else { &self.mcp }
  }

  fn off(&self, kind: &str) -> &[String] {
    if kind == SKILL { &self.skills_off } else { &self.mcp_off }
  }

  // The kind as it stands, for a change that names only the other one.
  fn unchanged(&self, kind: &str) -> Kept {
    Kept {
      off: self.off(kind).to_vec(),
      attached: self.attached(kind).to_vec(),
      adds: false,
      changes: false,
    }
  }

  fn items(&self, kind: &str) -> Vec<RoomSupervisorItem> {
    built_in_of(&self.built_in, kind)
      .filter(|(_, on)| *on)
      .map(|(name, _)| item(name, true))
      .chain(self.attached(kind).iter().map(|name| item(name, false)))
      .collect()
  }
}

// One kind's change from what is handed to what is `wanted`, as the names it is held off and attached after it.
struct Kept {
  off: Vec<String>,
  attached: Vec<String>,
  /// Whether it hands anything not handed before.
  adds: bool,
  /// Whether what is handed differs at all.
  changes: bool,
}

fn kept(handed: &Handed, kind: &str, wanted: &[RoomSupervisorItem]) -> Kept {
  let held = handed.items(kind);
  let listed = if kind == SKILL { &handed.built_in.skills } else { &handed.built_in.mcp };
  let built_in: Vec<String> =
    wanted.iter().filter(|one| one.built_in).map(|one| one.name.clone()).collect();
  let mut attached: Vec<String> =
    wanted.iter().filter(|one| !one.built_in).map(|one| one.name.clone()).collect();

  attached.sort();
  attached.dedup();

  let adds = wanted.iter().any(|one| !held.contains(one));

  Kept {
    off: crate::builtins::held_off(listed, &built_in, handed.off(kind)),
    attached,
    adds,
    changes: adds || held.iter().any(|one| !wanted.contains(one)),
  }
}

// A change of MCP servers is judged against the tool sets the tool host lists, so none is made where they cannot
// be read: unlisted sets would be taken for none held off.
async fn sets_readable(ground: &Ground, body: &Value) -> Result<(), Refused> {
  if body.get("mcp").is_none() {
    return Ok(());
  }

  crate::builtins::extensions(ground).await.map(|_| ()).map_err(|why| {
    eprintln!("agency: {why}");
    Refused::new(
      StatusCode::BAD_GATEWAY,
      "The tool sets there are could not be read, so nothing was changed.",
    )
    .with_code("tool-host-unreached")
  })
}

// Refused where a name wanted is no built-in there is, and no item of the owner's account or one attached already.
async fn names_judged(
  ground: &Ground,
  handed: &Handed,
  kind: &str,
  wanted: &[RoomSupervisorItem],
  owner: i64,
) -> Result<(), Refused> {
  let account = match wanted.iter().any(|one| !one.built_in && !handed.attached(kind).contains(&one.name)) {
    true => of_account(ground, Some(owner), kind).await?,
    false => Vec::new(),
  };
  let missing = wanted.iter().find(|one| match one.built_in {
    true => !built_in_of(&handed.built_in, kind).any(|(name, _)| name == one.name),
    false => !handed.attached(kind).contains(&one.name) && !account.contains(&one.name),
  });

  match missing {
    Some(one) => Err(
      Refused::new(StatusCode::NOT_FOUND, format!("There is no {kind} {} to hand it.", one.name))
        .with_code("not-found")
        .with_field(if kind == SKILL { "skills" } else { "mcp" }),
    ),
    None => Ok(()),
  }
}

async fn view(ground: &Ground, name: &str, person: Option<i64>) -> Result<RoomSupervisor, Refused> {
  let row = supervisors::named(&ground.db, name)
    .await?
    .ok_or_else(|| Refused::failed(format!("the supervisor {name} is gone")))?;
  let settings = Settings::of(&ground.db, name).await?;
  let handed = Handed::of(ground, name).await?;
  let sleep = crate::sleep::setting(&ground.db, name).await.map_err(Refused::from)?;
  let road = row.roads().into_iter().next();

  Ok(RoomSupervisor {
    bound_room: row.bound_room.unwrap_or_default(),
    name: name.to_owned(),
    label: row.label.clone(),
    icon: row.icon.clone(),
    persona: settings.persona.clone(),
    provider: road.as_ref().map(|road| road.provider.clone()),
    model: road.as_ref().map(|road| road.model.clone()),
    effort: road.and_then(|road| road.effort),
    tools_allowed: settings.tools_allowed.clone(),
    skills: handed.items(SKILL),
    mcp: handed.items(MCP),
    live_on: settings.live_on,
    resting: !sleep.on,
    may_add: person.is_some() && person == row.owner_account,
  })
}

// The names held off and attached, written for a supervisor of `owner`.
async fn extensions_written(
  db: &sea_orm::DatabaseTransaction,
  name: &str,
  owner: i64,
  skills: &Kept,
  mcp: &Kept,
) -> Result<(), Refused> {
  crate::builtins::write_off(db, name, skills.off.clone(), mcp.off.clone()).await?;
  crate::attachments::replace(db, &owner.to_string(), (SUPERVISOR, name), &skills.attached, &mcp.attached)
    .await
}

/// `POST /room-supervisors`: a supervisor of one room made whole, its maker its owner, or not at all.
pub struct Create;

impl Route for Create {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/room-supervisors";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let owner = person(Acting::of(&call).await?)?;
    let ground = call.ground();

    fields(&body, &MADE_OF)?;

    let room = body
      .get("room")
      .and_then(Value::as_i64)
      .filter(|room| *room != 0)
      .ok_or_else(|| bad("room", "room: the number of the one room it is of."))?;
    let label = body
      .get("label")
      .and_then(Value::as_str)
      .map(str::trim)
      .filter(|label| !label.is_empty())
      .ok_or_else(|| bad("label", "A supervisor has a name."))?
      .to_owned();
    let icon = icon_of(body.get("icon").unwrap_or(&Value::Null))?;
    let road = road_judged(ground, &body, None, owner, owner)
      .await?
      .ok_or_else(|| bad("model", "A supervisor's road names its provider and its model."))?;
    let tools = limit_of(body.get("toolsAllowed").unwrap_or(&Value::Null))?;

    if let Some(tools) = &tools {
      let may = nameable(ground, owner).await?;

      if let Some(tool) = tools.iter().find(|tool| !may.contains(tool)) {
        return Err(
          forbidden(format!("The capability {tool} is none you may give a supervisor of one room"))
            .with_field("toolsAllowed"),
        );
      }
    }

    sets_readable(ground, &body).await?;

    let handed = Handed::new_one(ground).await;
    let mut kinds = Vec::new();

    for (kind, field) in [(SKILL, "skills"), (MCP, "mcp")] {
      let wanted = items_of(&body, field)?.unwrap_or_else(|| handed.items(kind));

      if wanted.iter().any(|one| !one.built_in) {
        may_extend(ground, owner).await?;
      }

      names_judged(ground, &handed, kind, &wanted, owner).await?;
      kinds.push(kept(&handed, kind, &wanted));
    }

    let mut bytes = [0; 4];

    getrandom::fill(&mut bytes).map_err(Refused::failed)?;

    let name = format!("room-{}", hex::encode(bytes));
    let written = ground.db.begin().await?;

    insert(
      &written,
      Added {
        name: &name,
        label: &label,
        owner: Some(owner),
        icon: icon.as_deref().unwrap_or(&SUPERVISORS.added_icon),
        repository: None,
        road: &road,
        fold_ratio: None,
        bound_room: Some(room),
        serves_platform: false,
      },
    )
    .await?;

    let mut settings = json!({ "agent": name, "toolsAllowed": tools });

    if let Some(persona) = body.get("persona") {
      settings["persona"] = persona.clone();
    }

    if let Err(fault) =
      written_in(&written, &*plugged::current(ground).await, &settings, &owner.to_string()).await
    {
      return fault.answer();
    }

    extensions_written(&written, &name, owner, &kinds[0], &kinds[1]).await?;

    // Made before the rows are committed, so a brain that is not made leaves no row. A key that already keeps a
    // brain is someone's memory, never taken over.
    let brain = match ground.peers.brain.make_unlisted(&name, &label, Some(owner)).await {
      Ok(Made::Made) => BrainBirth::Made,
      Ok(Made::Undeployed) => BrainBirth::None,
      unmade => {
        let why = match unmade {
          Err(fault) => fault.to_string(),
          _ => "a brain already stands under its key".to_owned(),
        };

        eprintln!("agency: the supervisor {name} was not made: {why}");

        return Err(
          Refused::new(StatusCode::BAD_GATEWAY, "Its brain was not made, so no supervisor was made.")
            .with_code("upstream-failed"),
        );
      }
    };

    if let Err(why) = written.commit().await {
      if brain == BrainBirth::Made
        && let Err(fault) = ground.peers.brain.forget(&name).await
      {
        eprintln!("agency: the brain of {name}, which was not made, was not let go: {fault}");
      }

      return Err(why.into());
    }

    super::role_agents::queue_told(&call);

    if let Some(account) = crate::pocket_catalogue::kept_on_birth(brain, Some(owner)) {
      crate::pocket_catalogue::spawn_keep(&call.shared_ground(), vec![account]);
    }

    eprintln!("agency: the supervisor {name} was registered for one room");

    said(
      StatusCode::CREATED,
      RoomSupervisorCreated {
        supervisor: view(ground, &name, Some(owner)).await?,
        brain,
      },
    )
  }
}

crate::moved!(Create {
  id: "createRoomSupervisor",
  tag: "supervisors",
  summary: "Make a supervisor of one room, its maker its owner. Takes a person's Owner-Key.",
  body: RoomSupervisorCreate,
  answers: [201: RoomSupervisorCreated],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "road-not-supplied",
    "bad-effort",
    "agent-extensions-withheld",
    "app-refused",
    "upstream-failed",
  ],
});

/// `GET /room-supervisors/{supervisorName}`: one supervisor of one room.
pub struct Read;

impl Route for Read {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/room-supervisors/{supervisorName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let person = Acting::of(&call).await?.person();
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let (row, _) = bound(call.ground(), &name).await?;

    said(StatusCode::OK, view(call.ground(), &row.name, person).await?)
  }
}

crate::moved!(Read {
  id: "getRoomSupervisor",
  tag: "supervisors",
  summary: "One supervisor of one room.",
  params: [SUPERVISOR_NAME_IN_PATH],
  answers: [200: RoomSupervisor],
  codes: ["not-found", "app-refused"],
});

type Kinds = Vec<(&'static str, Option<Vec<RoomSupervisorItem>>, Option<Kept>)>;

// The label and icon a change names.
fn shown_as(body: &Value) -> Result<(Option<String>, Option<String>), Refused> {
  let label = match body.get("label") {
    None => None,
    Some(Value::String(label)) if !label.trim().is_empty() => Some(label.trim().to_owned()),
    Some(_) => return Err(bad("label", "A supervisor has a name.")),
  };
  let icon = match body.get("icon") {
    None => None,
    Some(named) => Some(icon_of(named)?.unwrap_or_else(|| SUPERVISORS.added_icon.clone())),
  };

  Ok((label, icon))
}

// The capabilities a change adds to what the supervisor holds, those it asks for judged.
fn tools_added(body: &Value, lines: &plugged::Lines, settings: &Settings) -> Result<Vec<String>, Refused> {
  let tools = body.get("toolsAllowed").map(limit_of).transpose()?;
  if let Some(Some(next)) = &tools {
    let may = held_in_a_room(lines, Some(next.clone()));

    if let Some(tool) = next.iter().find(|tool| !may.contains(tool)) {
      return Err(
        forbidden(format!("The capability {tool} is none a supervisor of one room holds"))
          .with_field("toolsAllowed"),
      );
    }
  }

  let added: Vec<String> = match &tools {
    Some(next) => {
      let before = held_in_a_room(lines, settings.tools_allowed.clone());

      held_in_a_room(lines, next.clone())
        .into_iter()
        .filter(|tool| !before.contains(tool))
        .collect()
    }
    None => Vec::new(),
  };

  Ok(added)
}

// The skills and MCP servers a change asks for, beside what each would come to.
fn kinds_asked(body: &Value, handed: &Handed) -> Result<Kinds, Refused> {
  let mut kinds = Vec::new();

  for (kind, field) in [(SKILL, "skills"), (MCP, "mcp")] {
    let wanted = items_of(body, field)?;
    let next = wanted.as_deref().map(|wanted| kept(handed, kind, wanted));

    kinds.push((kind, wanted, next));
  }

  Ok(kinds)
}

// What a change would add to what a supervisor is handed, and who asks it.
struct Adding<'a> {
  name: &'a str,
  person: i64,
  owner: i64,
  added: &'a [String],
}

impl Adding<'_> {
  async fn judged(&self, ground: &Ground, handed: &Handed, kinds: &Kinds) -> Result<(), Refused> {
    let Adding {
      name,
      person,
      owner,
      added,
    } = *self;
    // Judged before any name is looked for, so a refusal says nothing of what the account holds.
    let extends = kinds.iter().any(|(_, _, next)| next.as_ref().is_some_and(|next| next.adds));

    if (extends || !added.is_empty()) && person != owner {
      return Err(forbidden(format!("Only the owner of {name} adds to what it is handed")));
    }

    if !added.is_empty() {
      let may = nameable(ground, person).await?;

      if let Some(tool) = added.iter().find(|tool| !may.contains(tool)) {
        return Err(
          forbidden(format!("The capability {tool} is none you may give a supervisor of one room"))
            .with_field("toolsAllowed"),
        );
      }
    }

    if extends {
      may_extend(ground, person).await?;
    }

    for (kind, wanted, _) in kinds {
      if let Some(wanted) = wanted {
        names_judged(ground, handed, kind, wanted, owner).await?;
      }
    }

    Ok(())
  }
}

async fn row_written(
  written: &DatabaseTransaction,
  name: &str,
  label: Option<String>,
  icon: Option<String>,
  road: Option<&Entry>,
) -> Result<(), Refused> {
  run(
    written,
    r#"UPDATE "supervisors" SET "label" = COALESCE($2, "label"), "icon" = COALESCE($3, "icon"), "updated_at" = $4
       WHERE "name" = $1"#,
    vec![name.to_owned().into(), label.into(), icon.into(), crate::now_ms().into()],
  )
  .await?;

  if let Some(road) = road {
    run(
      written,
      r#"UPDATE "supervisors" SET "provider" = $2, "model" = $3, "effort" = $4, "thinking" = $5,
           "answer_tokens" = $6, "advisor" = $7, "thinking_budget" = $8, "account" = $9
         WHERE "name" = $1"#,
      vec![
        name.to_owned().into(),
        road.provider.clone().into(),
        road.model.clone().into(),
        road.effort.clone().into(),
        road.thinking.clone().into(),
        road.answer_tokens.into(),
        road.advisor.clone().into(),
        road.thinking_budget.into(),
        road.account.clone().into(),
      ],
    )
    .await?;
  }

  Ok(())
}

// The skills and servers written where they changed; whether the sessions holding the old ones are reset.
async fn extensions_changed(
  written: &DatabaseTransaction,
  name: &str,
  owner: i64,
  person: i64,
  handed: &Handed,
  kinds: Kinds,
) -> Result<bool, Refused> {
  let mut resets = false;
  let changes = kinds.iter().any(|(_, _, next)| next.as_ref().is_some_and(|next| next.changes));

  if changes {
    let mut next = kinds.into_iter().map(|(kind, _, next)| next.unwrap_or_else(|| handed.unchanged(kind)));

    if let (Some(skills), Some(mcp)) = (next.next(), next.next()) {
      extensions_written(written, name, owner, &skills, &mcp).await?;
    }

    // A session reads its skills as it starts and its record names its entries as it is issued, so every one it
    // holds is started afresh.
    let reason = &CONTROL_WORDS.supervisors.reset_reason;

    resets |= super::sessions::ask_agent_resets(written, name, &person.to_string(), reason).await?;
  }

  Ok(resets)
}

/// `PATCH /room-supervisors/{supervisorName}`: the fields the body names changed; only its owner adds to what it
/// is handed.
pub struct Change;

impl Route for Change {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/room-supervisors/{supervisorName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let person = person(Acting::of(&call).await?)?;
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let ground = call.ground();
    let (row, _) = bound(ground, &name).await?;
    let owner = row
      .owner_account
      .ok_or_else(|| forbidden(format!("{name} has no owner, so nothing of it is changed")))?;

    fields(&body, &CHANGED)?;

    let (label, icon) = shown_as(&body)?;
    let held = row.roads().into_iter().next();
    let road = road_judged(ground, &body, held.as_ref(), person, owner).await?;

    let settings = Settings::of(&ground.db, &name).await?;
    let lines = plugged::current(ground).await;
    let added = tools_added(&body, &lines, &settings)?;

    sets_readable(ground, &body).await?;

    let handed = Handed::of(ground, &name).await?;
    let kinds = kinds_asked(&body, &handed)?;

    let adding = Adding {
      name: &name,
      person,
      owner,
      added: &added,
    };

    adding.judged(ground, &handed, &kinds).await?;

    let moved = match (&held, &road) {
      (Some(held), Some(road)) => road.moved_from(held),
      (_, road) => road.is_some(),
    };
    let written = ground.db.begin().await?;

    row_written(&written, &name, label, icon, road.as_ref()).await?;

    let mut saved = json!({ "agent": name });

    for (field, value) in [
      ("persona", body.get("persona")),
      ("toolsAllowed", body.get("toolsAllowed")),
      ("liveOn", body.get("liveOn")),
    ] {
      if let Some(value) = value {
        saved[field] = value.clone();
      }
    }

    let made = match written_in(&written, &lines, &saved, &person.to_string()).await {
      Ok(made) => made,
      Err(fault) => return fault.answer(),
    };

    let resets = made.resets | extensions_changed(&written, &name, owner, person, &handed, kinds).await?;

    written.commit().await?;

    if (moved || made.road_moved)
      && let Some(sessions) = call.sessions()
    {
      // Made behind the answer: a handoff takes as long as a session's note does, and the save waits on none.
      let name = name.clone();

      tokio::spawn(async move { sessions.road_moved(&name).await });
    }

    if resets {
      super::sessions::carry_out_waiting(&call).await;
    }

    said(StatusCode::OK, view(call.ground(), &name, Some(person)).await?)
  }
}

crate::moved!(Change {
  id: "changeRoomSupervisor",
  tag: "supervisors",
  summary: "Change a supervisor of one room; only its owner adds to what it is handed. Takes a person's Owner-Key.",
  params: [SUPERVISOR_NAME_IN_PATH],
  body: RoomSupervisorChange,
  answers: [200: RoomSupervisor],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "road-not-supplied",
    "bad-effort",
    "agent-extensions-withheld",
    "app-refused",
  ],
});

/// `PUT /room-supervisors/{supervisorName}/rest`: its nightly sleep turned off while it rests and on again after.
pub struct Rest;

impl Route for Rest {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/room-supervisors/{supervisorName}/rest";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let person = Acting::of(&call).await?.person();
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let ground = call.ground();
    let (row, _) = bound(ground, &name).await?;

    fields(&body, &["resting"])?;

    let resting = body
      .get("resting")
      .and_then(Value::as_bool)
      .ok_or_else(|| bad("resting", "resting: true or false."))?;
    let setting = crate::sleep::setting(&ground.db, &row.name).await.map_err(Refused::from)?;

    crate::sleep::set(&ground.db, &row.name, !resting, setting.hour)
      .await
      .map_err(Refused::from)?;

    said(StatusCode::OK, view(ground, &row.name, person).await?)
  }
}

crate::moved!(Rest {
  id: "restRoomSupervisor",
  tag: "supervisors",
  summary: "Turn a supervisor of one room's nightly sleep off while it rests, and on again.",
  params: [SUPERVISOR_NAME_IN_PATH],
  body: RoomSupervisorRest,
  answers: [200: RoomSupervisor],
  codes: ["bad-request", "not-found"],
});
