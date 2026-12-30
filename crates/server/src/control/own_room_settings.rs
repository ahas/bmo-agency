//! What a room keeps over one supervisor's settings, read and changed (docs/api.md, 「own-room-settings」;
//! docs/supervisors.md, 「A room's own settings」). Whether a person manages the room is its owner's to judge;
//! what is judged here is what that person and the supervisor's owner may use.

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{
  AttachmentBuiltIns, OwnRoomChange, OwnRoomEffort, OwnRoomExtension, OwnRoomList, OwnRoomModel,
  OwnRoomModelChoice, OwnRoomModelValue, OwnRoomModels, OwnRoomOrigin, OwnRoomOrigins, OwnRoomProvider,
  OwnRoomSettings, OwnRoomSummary,
};
use harness_providers::{ARCHIVE_PROVIDERS, Machine, OfferedModel, Provider};
use policy::prompt_layers::PROMPT_LAYERS;
use policy::run_lines::RUN_LINES;
use serde::Serialize;
use serde_json::{Value, json};

use super::claude_accounts::Judging;
use super::{Call, Refused, Route, answer, forbidden};
use crate::access::Acting;
use crate::attachments::{Holder, SUPERVISOR_LINE};
use crate::herdr_backend::Shared;
use crate::order::Entry;
use crate::organisation::own_agents;
use crate::places::Ground;
use crate::relations::Kind;
use crate::supervisor_run::handoff::Why;
use crate::supervisor_run::own_rooms::place_key;
use crate::supervisor_run::room_settings::{self, Changes, Extensions, Item, RoomSettings};
use crate::supervisors::{Supervisor, named};

const SKILL: &str = "skill";
const MCP: &str = "mcp";
const FIELDS: [&str; 6] = ["instructions", "provider", "model", "effort", "skills", "mcp"];

fn bad(field: &str, error: impl Into<String>) -> Refused {
  Refused::new(StatusCode::BAD_REQUEST, error).with_field(field)
}

fn unprocessable(field: &str, code: &str, error: impl Into<String>) -> Refused {
  Refused::new(StatusCode::UNPROCESSABLE_ENTITY, error).with_code(code).with_field(field)
}

fn room_of(call: &Call) -> Result<i64, Refused> {
  call
    .param("roomId")
    .and_then(|room| room.parse().ok())
    .ok_or_else(|| bad("roomId", "a room is a number"))
}

fn named_in(call: &Call) -> String {
  call.param("supervisorName").unwrap_or_default().to_owned()
}

async fn held_supervisor(ground: &Ground, name: &str) -> Result<Supervisor, Refused> {
  named(&ground.db, name).await?.ok_or_else(|| {
    Refused::new(StatusCode::NOT_FOUND, format!("No supervisor named {name} is held."))
      .with_code("not-found")
  })
}

async fn may_edit(ground: &Ground, person: Option<i64>, supervisor: &str) -> Result<bool, Refused> {
  match person {
    Some(person) => {
      Ok(crate::relations::may_edit(ground, person, &Kind::Supervisor.object(supervisor)).await?)
    }
    None => Ok(false),
  }
}

// The first road of a supervisor's list, as a room's place reads it where one is given.
async fn first_road(ground: &Ground, agent: &str, place: &str) -> Result<Option<Entry>, Refused> {
  Ok(
    room_settings::supervisor_at(ground, agent, place)
      .await?
      .and_then(|supervisor| supervisor.roads().into_iter().next()),
  )
}

fn choice(road: Option<&Entry>) -> Option<OwnRoomModelChoice> {
  road.map(|road| OwnRoomModelChoice {
    provider: road.provider.clone(),
    model: road.model.clone(),
  })
}

fn set(own: bool) -> OwnRoomOrigin {
  if own { OwnRoomOrigin::Own } else { OwnRoomOrigin::Supervisor }
}

fn apart(own: &RoomSettings) -> Vec<String> {
  [
    ("instructions", own.instructions.is_some()),
    ("model", own.model.is_some()),
    ("effort", own.effort.is_some()),
    ("skills", !own.extensions.skills.is_empty()),
    ("mcp", !own.extensions.mcp.is_empty()),
  ]
  .into_iter()
  .filter(|(_, set)| *set)
  .map(|(name, _)| name.to_owned())
  .collect()
}

// What a supervisor is handed of one kind, and what its owner's account could be added from.
struct Held {
  built_in: Vec<(String, bool)>,
  attached: Vec<String>,
  account: Vec<String>,
}

async fn built_ins(ground: &Ground, supervisor: &str) -> Result<AttachmentBuiltIns, Refused> {
  let sets = crate::builtins::tool_sets(ground).await;

  crate::builtins::of_supervisor(ground, supervisor, &sets).await
}

pub(super) async fn attached(
  ground: &Ground,
  supervisor: &str,
  kind: &str,
) -> Result<Vec<String>, Refused> {
  Ok(
    crate::attachments::attached_to(&ground.db, &Holder::supervisor(supervisor))
      .await?
      .into_iter()
      .filter(|(_, of, _)| of == kind)
      .map(|(_, _, name)| name)
      .collect(),
  )
}

// The items of `kind` the owner's account holds, none where the supervisor has no owner or its line takes none.
pub(super) async fn of_account(
  ground: &Ground,
  owner: Option<i64>,
  kind: &str,
) -> Result<Vec<String>, Refused> {
  let carries = RUN_LINES.carries(SUPERVISOR_LINE);
  let takes = if kind == SKILL {
    carries.takes_attached_skills()
  } else {
    carries.takes_attached_mcp()
  };
  let Some(account) = owner.filter(|_| takes).map(|owner| owner.to_string()) else {
    return Ok(Vec::new());
  };

  if kind == SKILL {
    return Ok(
      crate::skills::held(&ground.roots.data, &account)
        .into_iter()
        .map(|held| held.name)
        .collect(),
    );
  }

  Ok(
    crate::attachments::mcp_items(ground, &account, false)
      .await
      .map_err(|why| Refused::new(StatusCode::UNPROCESSABLE_ENTITY, why).with_code("app-refused"))?
      .into_iter()
      .map(|item| item.name)
      .collect(),
  )
}

// Every item a room's sessions could be handed, the supervisor's first: the account's others only for a caller
// who may add them.
fn listed(held: Held, changes: &Changes) -> Vec<OwnRoomExtension> {
  let mut seen = BTreeSet::new();
  let added = changes.added.iter().map(|item| (item.name.clone(), item.built_in, false));

  held
    .built_in
    .into_iter()
    .map(|(name, on)| (name, true, on))
    .chain(held.attached.into_iter().map(|name| (name, false, true)))
    .chain(added)
    .chain(held.account.into_iter().map(|name| (name, false, false)))
    .filter(|(name, built_in, _)| seen.insert((name.clone(), *built_in)))
    .map(|(name, built_in, supervisor)| {
      let item = Item {
        name: name.clone(),
        built_in,
      };
      let change = if changes.added.contains(&item) {
        Some(OwnRoomChange::Added)
      } else if changes.removed.contains(&item) {
        Some(OwnRoomChange::Removed)
      } else {
        None
      };

      OwnRoomExtension {
        name,
        built_in,
        supervisor,
        change,
      }
    })
    .collect()
}

async fn view(
  ground: &Ground,
  chat_id: i64,
  supervisor: &Supervisor,
  person: Option<i64>,
) -> Result<OwnRoomSettings, Refused> {
  let name = &supervisor.name;
  let own = room_settings::kept(&ground.db, name, chat_id).await?.unwrap_or_default();
  let theirs = supervisor.roads().into_iter().next();
  let used = first_road(ground, name, &place_key(name, &chat_id.to_string())).await?;
  let may_add = may_edit(ground, person, name).await?;
  let handed = built_ins(ground, name).await?;
  let mut kinds = Vec::new();

  for (kind, built_in, changes) in
    [(SKILL, handed.skills, &own.extensions.skills), (MCP, handed.mcp, &own.extensions.mcp)]
  {
    let account = match may_add {
      true => of_account(ground, supervisor.owner_account, kind).await?,
      false => Vec::new(),
    };
    let held = Held {
      built_in: built_in.into_iter().map(|item| (item.name, item.on)).collect(),
      attached: attached(ground, name, kind).await?,
      account,
    };

    kinds.push(listed(held, changes));
  }

  let mcp = kinds.pop().unwrap_or_default();
  let skills = kinds.pop().unwrap_or_default();

  Ok(OwnRoomSettings {
    supervisor: name.clone(),
    room_id: chat_id,
    origins: OwnRoomOrigins {
      instructions: set(own.instructions.is_some()),
      model: set(own.model.is_some()),
      effort: set(own.effort.is_some()),
      skills: set(!own.extensions.skills.is_empty()),
      mcp: set(!own.extensions.mcp.is_empty()),
    },
    instructions: own.instructions,
    model: OwnRoomModelValue {
      supervisor: choice(theirs.as_ref()),
      value: choice(used.as_ref()),
    },
    effort: OwnRoomEffort {
      supervisor: theirs.and_then(|road| road.effort),
      value: used.and_then(|road| road.effort),
    },
    skills,
    mcp,
    may_add,
  })
}

async fn room_list(ground: &Ground, chat_id: i64) -> Result<OwnRoomList, Refused> {
  let mut supervisors = Vec::new();

  for name in room_settings::supervisors_of(&ground.db, chat_id).await? {
    let own = room_settings::kept(&ground.db, &name, chat_id).await?.unwrap_or_default();

    supervisors.push(OwnRoomSummary {
      apart: apart(&own),
      supervisor: name,
    });
  }

  Ok(OwnRoomList { supervisors })
}

fn said(body: impl Serialize) -> Result<Response, Refused> {
  Ok(answer(StatusCode::OK, serde_json::to_value(body).map_err(Refused::failed)?))
}

// One provider's models as a room's manager is offered them, none where it has none; `asker` says in the log
// whose models were asked.
pub(super) async fn offered_of(
  ground: &Ground,
  machine: &Machine,
  name: &str,
  person: i64,
  owner: Option<i64>,
  asker: &str,
) -> Result<Option<OwnRoomProvider>, Refused> {
  let provider = super::harness::named(name)?;
  let (models, unread) = match usable(ground, machine, provider, person, owner).await? {
    Ok(models) => (models, None),
    // The reason names a path of this machine, which is no business of a room's manager.
    Err(why) => {
      eprintln!("the catalogue of {name} was not read for {asker} models: {why}");
      (Vec::new(), Some("catalogue-unread".to_owned()))
    }
  };

  if models.is_empty() && unread.is_none() {
    return Ok(None);
  }

  Ok(Some(OwnRoomProvider {
    provider: name.to_owned(),
    models: models
      .into_iter()
      .map(|model| OwnRoomModel {
        id: model.id,
        efforts: model.efforts,
        in_service: model.in_service,
      })
      .collect(),
    unread,
  }))
}

// The models of a provider that `person` and the supervisor's owner both may stand a road on and are supplied,
// none of a provider the owner switched off. A supervisor of no owner is given no model a person owns.
pub(super) async fn usable(
  ground: &Ground,
  machine: &Machine,
  provider: &dyn Provider,
  person: i64,
  owner: Option<i64>,
) -> Result<Result<Vec<OfferedModel>, String>, Refused> {
  let name = provider.name();

  if !super::harness::provider_enabled(&ground.db, name).await? {
    return Ok(Ok(Vec::new()));
  }

  let mut models = match super::own_agent_routes::open_models(ground, machine, provider, person).await? {
    Ok(models) => models,
    Err(why) => return Ok(Err(why)),
  };

  match owner {
    Some(owner) => {
      let theirs = match super::own_agent_routes::open_models(ground, machine, provider, owner).await? {
        Ok(theirs) => theirs,
        Err(why) => return Ok(Err(why)),
      };
      let theirs: BTreeSet<String> = theirs.into_iter().map(|model| model.id).collect();

      models.retain(|model| theirs.contains(&model.id));
    }
    None => {
      let mut unowned = Vec::new();

      for model in models {
        if crate::supply::owner_of(ground, name, &model.id).await?.is_none() {
          unowned.push(model);
        }
      }

      models = unowned;
    }
  }

  for account in [Some(person), owner].into_iter().flatten() {
    let ids: Vec<String> = models.iter().map(|model| model.id.clone()).collect();
    let mut carried = crate::supply::carries(ground, account, name, &ids).await?.into_iter();

    models.retain(|_| carried.next() == Some(true));
  }

  Ok(Ok(models))
}

/// `GET /own-room-settings/{roomId}`: the supervisors the room keeps settings of, and what each sets.
pub struct RoomList;

impl Route for RoomList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/own-room-settings/{roomId}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    said(room_list(call.ground(), room_of(&call)?).await?)
  }
}

crate::moved!(RoomList {
  id: "listOwnRoomSettings",
  tag: "supervisors",
  summary: "The supervisors a room keeps settings of, and what each sets.",
  params: [ROOM_ID_IN_PATH],
  answers: [200: OwnRoomList],
  codes: ["bad-request"],
});

/// `GET /own-room-settings/{roomId}/{supervisorName}`: the room's settings of one supervisor.
pub struct RoomRead;

impl Route for RoomRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/own-room-settings/{roomId}/{supervisorName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let chat_id = room_of(&call)?;
    let name = named_in(&call);
    let person = Acting::of(&call).await?.person();
    let supervisor = held_supervisor(call.ground(), &name).await?;

    said(view(call.ground(), chat_id, &supervisor, person).await?)
  }
}

crate::moved!(RoomRead {
  id: "getOwnRoomSettings",
  tag: "supervisors",
  summary: "A room's settings of one supervisor, each beside the supervisor's.",
  params: [ROOM_ID_IN_PATH, SUPERVISOR_NAME_IN_PATH],
  answers: [200: OwnRoomSettings],
  codes: ["bad-request", "not-found", "app-refused"],
});

/// `GET /own-room-settings/{roomId}/{supervisorName}/models`: the models the room may be given.
pub struct RoomModels;

impl Route for RoomModels {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/own-room-settings/{roomId}/{supervisorName}/models";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    room_of(&call)?;

    let name = named_in(&call);
    let person = Acting::of(&call).await?.person();
    let supervisor = held_supervisor(call.ground(), &name).await?;
    // A call naming no person is answered what the supervisor's owner may use.
    let Some(person) = person.or(supervisor.owner_account) else {
      return said(OwnRoomModels {
        providers: Vec::new(),
      });
    };
    let mut providers = Vec::new();

    for name in ARCHIVE_PROVIDERS {
      let (ground, owner) = (call.ground(), supervisor.owner_account);

      providers.extend(offered_of(ground, call.machine(), name, person, owner, "a room's").await?);
    }

    said(OwnRoomModels { providers })
  }
}

crate::moved!(RoomModels {
  id: "listOwnRoomModels",
  tag: "supervisors",
  summary: "The models a room may be given.",
  params: [ROOM_ID_IN_PATH, SUPERVISOR_NAME_IN_PATH],
  answers: [200: OwnRoomModels],
  codes: ["bad-request", "not-found"],
});

// A text field of a change: none where the body does not name it, the text or null where it does.
pub(super) fn text(body: &Value, field: &str) -> Result<Option<Option<String>>, Refused> {
  match body.get(field) {
    None => Ok(None),
    Some(Value::Null) => Ok(Some(None)),
    Some(Value::String(text)) if !text.trim().is_empty() => Ok(Some(Some(text.trim().to_owned()))),
    Some(_) => Err(bad(field, format!("{field}: a text, or null to follow the supervisor."))),
  }
}

async fn instructions_allowed(ground: &Ground, person: i64, owner: Option<i64>) -> Result<(), Refused> {
  for account in [Some(person), owner].into_iter().flatten() {
    own_agents::permission(ground, &PROMPT_LAYERS.personal.allowed.key, account)
      .await?
      .required("instructions-withheld", "give their agents instructions of their own")?;
  }

  Ok(())
}

// The model a change names, judged as a supervisor's road is and as one both people may use.
pub(super) async fn model_judged(
  ground: &Ground,
  provider: String,
  model: String,
  person: i64,
  owner: Option<i64>,
) -> Result<(String, String), Refused> {
  let road =
    super::supervisor_routes::road_of(ground, &json!({ "provider": provider, "model": model }), None)
      .await?
      .ok_or_else(|| bad("model", "a model is named with its provider"))?;
  let held = super::harness::named(&road.provider)?;
  let open = usable(ground, &ground.machine(), held, person, owner)
    .await?
    .map_err(|why| Refused::new(StatusCode::SERVICE_UNAVAILABLE, why))?;

  if !open.iter().any(|offered| offered.id == road.model) {
    return Err(
      Refused::new(
        StatusCode::CONFLICT,
        format!(
          "{} {} is not one both you and the supervisor's owner may use now",
          road.provider, road.model
        ),
      )
      .with_code("road-not-supplied")
      .with_field("model"),
    );
  }

  Ok((road.provider, road.model))
}

// An effort a change names, against the model the room goes out on once the change stands.
async fn effort_judged(
  ground: &Ground,
  supervisor: &Supervisor,
  model: Option<&(String, String)>,
  effort: &str,
) -> Result<(), Refused> {
  let first = supervisor.roads().into_iter().next();
  let Some((provider, model)) = model.cloned().or_else(|| first.map(|road| (road.provider, road.model)))
  else {
    return Err(unprocessable("effort", "bad-effort", "The supervisor names no road."));
  };

  effort_taken(ground, &provider, &model, effort).await
}

/// Refused where the model takes no such effort.
pub(super) async fn effort_taken(
  ground: &Ground,
  provider: &str,
  model: &str,
  effort: &str,
) -> Result<(), Refused> {
  let levels =
    super::harness::levels(Judging::of(ground), &ground.machine(), super::harness::named(provider)?, model)
      .await;

  if !levels.iter().any(|level| level == effort) {
    return Err(unprocessable("effort", "bad-effort", format!("{model} takes no effort {effort}")));
  }

  Ok(())
}

fn changes_of(body: &Value, field: &str) -> Result<Option<Changes>, Refused> {
  let mut changes: Changes = match body.get(field) {
    None => return Ok(None),
    Some(Value::Null) => Changes::default(),
    Some(value) => serde_json::from_value(value.clone()).map_err(|why| {
      bad(field, format!("{field}: added and removed, each a list of name and builtIn: {why}"))
    })?,
  };

  for list in [&mut changes.added, &mut changes.removed] {
    let mut seen = BTreeSet::new();

    list.retain(|item| seen.insert((item.name.clone(), item.built_in)));
  }

  if changes.added.iter().any(|item| changes.removed.contains(item)) {
    return Err(bad(field, format!("{field}: nothing is both added and removed.")));
  }

  Ok(Some(changes))
}

// What a change adds to a kind or takes from it beyond what the room already does, judged: adding takes a person
// who may change the supervisor and whose organisation lets them, and each name is one there is to add or take.
async fn changes_judged(
  ground: &Ground,
  supervisor: &Supervisor,
  person: i64,
  kind: &str,
  held: &Changes,
  next: &Changes,
) -> Result<(), Refused> {
  let field = if kind == SKILL { "skills" } else { "mcp" };
  let added: Vec<&Item> = next.added.iter().filter(|item| !held.added.contains(item)).collect();
  let removed: Vec<&Item> = next.removed.iter().filter(|item| !held.removed.contains(item)).collect();

  // Judged before any name is looked for, so a refusal says nothing of what the account holds.
  if !added.is_empty() {
    if !may_edit(ground, Some(person), &supervisor.name).await? {
      return Err(forbidden(format!(
        "Only who may change the supervisor {} adds to what it is handed",
        supervisor.name
      )));
    }

    own_agents::may_change_extensions(ground, person)
      .await?
      .required("agent-extensions-withheld", "change the skills and MCP servers their agents are handed")?;
  }

  if added.is_empty() && removed.is_empty() {
    return Ok(());
  }

  let handed = built_ins(ground, &supervisor.name).await?;
  let handed = if kind == SKILL { handed.skills } else { handed.mcp };
  let is_built_in = |name: &str| handed.iter().any(|item| item.name == name);
  let account = match added.iter().any(|item| !item.built_in) {
    true => of_account(ground, supervisor.owner_account, kind).await?,
    false => Vec::new(),
  };
  let attached = attached(ground, &supervisor.name, kind).await?;
  let missing = added
    .iter()
    .find(|item| match item.built_in {
      true => !is_built_in(&item.name),
      false => !account.contains(&item.name),
    })
    .or_else(|| {
      removed.iter().find(|item| match item.built_in {
        true => !is_built_in(&item.name),
        false => !attached.contains(&item.name),
      })
    });

  match missing {
    Some(item) => Err(
      Refused::new(StatusCode::NOT_FOUND, format!("There is no {kind} {} to change.", item.name))
        .with_code("not-found")
        .with_field(field),
    ),
    None => Ok(()),
  }
}

// The room's session told of a change of what it reads only as it is opened: its road, else its instructions.
async fn applied(
  ground: &Ground,
  sessions: Option<Shared>,
  agent: &str,
  chat_id: i64,
  before: (Option<Entry>, Option<String>),
) -> Result<(), Refused> {
  let after = standing(ground, agent, chat_id).await?;
  let road = |road: &Option<Entry>| {
    road
      .as_ref()
      .map(|road| (road.provider.clone(), road.model.clone(), road.effort.clone()))
  };
  let why = if road(&before.0) != road(&after.0) {
    Why::Road
  } else if before.1 != after.1 {
    Why::Documents
  } else {
    return Ok(());
  };

  if let Some(sessions) = sessions {
    sessions.room_changed(agent, chat_id, why).await;
  }

  Ok(())
}

// The road and the instructions the room's sessions stand on now.
async fn standing(
  ground: &Ground,
  agent: &str,
  chat_id: i64,
) -> Result<(Option<Entry>, Option<String>), Refused> {
  let road = first_road(ground, agent, &place_key(agent, &chat_id.to_string())).await?;
  let own = room_settings::kept(&ground.db, agent, chat_id).await?;

  Ok((road, own.and_then(|own| own.instructions)))
}

/// `PATCH /own-room-settings/{roomId}/{supervisorName}`: the fields named set for the room, null giving one back
/// to the supervisor.
pub struct RoomChange;

impl Route for RoomChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/own-room-settings/{roomId}/{supervisorName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let chat_id = room_of(&call)?;
    let name = named_in(&call);
    let acting = Acting::of(&call).await?;
    let body = call.body().await?;
    let Some(person) = acting.person() else {
      return Err(forbidden("A room's settings are changed in a person's name (Owner-Key)".to_owned()));
    };
    let ground = call.ground();
    let supervisor = held_supervisor(ground, &name).await?;
    let fields = body.as_object().ok_or_else(|| bad("body", "a change is an object of fields"))?;

    if let Some(unknown) = fields.keys().find(|field| !FIELDS.contains(&field.as_str())) {
      return Err(bad(unknown, format!("{unknown} is no setting of a room.")));
    }

    let held = room_settings::kept(&ground.db, &name, chat_id).await?.unwrap_or_default();
    let mut next = held.clone();
    let owner = supervisor.owner_account;

    if body.get("instructions").is_some() {
      next.instructions = super::own_agent_routes::instruction(body.get("instructions"), "instructions")?;

      if next.instructions.is_some() {
        instructions_allowed(ground, person, owner).await?;
      }
    }

    match (text(&body, "provider")?, text(&body, "model")?) {
      (None, None) => {}
      (Some(None), Some(None)) => next.model = None,
      (Some(Some(provider)), Some(Some(model))) => {
        next.model = Some(model_judged(ground, provider, model, person, owner).await?);
      }
      _ => return Err(bad("model", "A model is named, and given back, together with its provider.")),
    }

    if let Some(effort) = text(&body, "effort")? {
      if let Some(effort) = &effort {
        effort_judged(ground, &supervisor, next.model.as_ref(), effort).await?;
      }

      next.effort = effort;
    }

    let mut extensions = Extensions::default();

    for (kind, field, held, next) in [
      (SKILL, "skills", &held.extensions.skills, &mut extensions.skills),
      (MCP, "mcp", &held.extensions.mcp, &mut extensions.mcp),
    ] {
      *next = match changes_of(&body, field)? {
        Some(changes) => {
          changes_judged(ground, &supervisor, person, kind, held, &changes).await?;
          changes
        }
        None => held.clone(),
      };
    }

    next.extensions = extensions;

    let before = standing(ground, &name, chat_id).await?;

    if !room_settings::replace(&ground.db, &name, chat_id, &held, &next).await? {
      return Err(
        Refused::new(StatusCode::CONFLICT, "The room's settings were changed meanwhile; read them again.")
          .with_code("changed-meanwhile"),
      );
    }

    applied(ground, call.sessions(), &name, chat_id, before).await?;

    said(view(ground, chat_id, &supervisor, Some(person)).await?)
  }
}

crate::moved!(RoomChange {
  id: "changeOwnRoomSettings",
  tag: "supervisors",
  summary: "Set what a room keeps over one supervisor's settings, null giving a field back. Takes a person's Owner-Key.",
  params: [ROOM_ID_IN_PATH, SUPERVISOR_NAME_IN_PATH],
  body: OwnRoomSettingsChange,
  answers: [200: OwnRoomSettings],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "road-not-supplied",
    "bad-effort",
    "bad-instructions",
    "instructions-withheld",
    "agent-extensions-withheld",
    "changed-meanwhile",
    "app-refused",
  ],
});

// What the room keeps of one supervisor taken away and its session told.
async fn forgotten(
  ground: &Ground,
  sessions: Option<Shared>,
  agent: &str,
  chat_id: i64,
) -> Result<(), Refused> {
  let before = standing(ground, agent, chat_id).await?;

  room_settings::forget(&ground.db, agent, chat_id).await?;

  applied(ground, sessions, agent, chat_id, before).await
}

/// `DELETE /own-room-settings/{roomId}/{supervisorName}`: the room follows the supervisor in everything again.
pub struct RoomForget;

impl Route for RoomForget {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/own-room-settings/{roomId}/{supervisorName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let chat_id = room_of(&call)?;
    let name = named_in(&call);

    Acting::of(&call).await?;
    forgotten(call.ground(), call.sessions(), &name, chat_id).await?;

    said(room_list(call.ground(), chat_id).await?)
  }
}

crate::moved!(RoomForget {
  id: "forgetOwnRoomSettings",
  tag: "supervisors",
  summary: "A room follows one supervisor in everything again.",
  params: [ROOM_ID_IN_PATH, SUPERVISOR_NAME_IN_PATH],
  answers: [200: OwnRoomList],
  codes: ["bad-request"],
});

/// `DELETE /own-room-settings/{roomId}`: every supervisor's settings of the room taken away.
pub struct RoomForgetAll;

impl Route for RoomForgetAll {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/own-room-settings/{roomId}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let chat_id = room_of(&call)?;

    Acting::of(&call).await?;

    for name in room_settings::supervisors_of(&call.ground().db, chat_id).await? {
      forgotten(call.ground(), call.sessions(), &name, chat_id).await?;
    }

    said(room_list(call.ground(), chat_id).await?)
  }
}

crate::moved!(RoomForgetAll {
  id: "forgetAllOwnRoomSettings",
  tag: "supervisors",
  summary: "A room follows every supervisor in everything again.",
  params: [ROOM_ID_IN_PATH],
  answers: [200: OwnRoomList],
  codes: ["bad-request"],
});
