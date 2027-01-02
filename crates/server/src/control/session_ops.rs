#![allow(
  dead_code,
  unused_imports,
  unused_variables,
  clippy::needless_lifetimes,
  clippy::let_and_return,
  clippy::unnecessary_to_owned
)]
//! The session contract's ten operations as routes (docs/api.md, 「Sessions」): start, send into it, push
//! words into it, read state, answer its question, read its output, interrupt, fold, end and list, each
//! answered by the backend the server stands its places on. A fault is answered with its outcome code and
//! an English sentence saying why.

use std::sync::Arc;
use std::time::Duration;

use agent_session::{
  Answer, Apart, Aside, Conversation, Fault, FaultKind, GateAsk, JobMark, RoomBlock, Scope, Send,
  SendContext, Session, SessionId, Sessions, Start, State, WorkParts,
};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use bmo_agency_client::{FirstWords, FirstWordsAsk};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, Refused, Route, answer, bad, demand, ok, text};
use crate::herdr_backend::{Shared, scope_of};
use crate::lines::Trees;
use crate::lines::runner;
use crate::lines::standing::session_ttl_ms;
use crate::lines::worker::worker_run;
use crate::places::{AgentRow, Ground};
use crate::queue::stops::Stops;
use crate::send_keys::{Claim, KeptEnd, Settled, Waiting};
use crate::supervisor_run::own_rooms::Lane;
use crate::worker_session::held as held_session;
use crate::worker_session::held::SessionRun;
use crate::worker_session::records;

pub fn backend(call: &Call) -> Result<Shared, Refused> {
  call.sessions().ok_or_else(|| {
    Refused::new(StatusCode::SERVICE_UNAVAILABLE, "agency stands no places to carry sessions on")
  })
}

// A fault as its route answers it: the status its kind stands for, its outcome code and why.
fn faulted(fault: Fault) -> Response {
  let status = match fault.kind {
    FaultKind::Unknown => StatusCode::NOT_FOUND,
    FaultKind::NoRun | FaultKind::Busy => StatusCode::CONFLICT,
    FaultKind::RunEnded => StatusCode::GONE,
    FaultKind::Unreachable => StatusCode::SERVICE_UNAVAILABLE,
    FaultKind::Refused => StatusCode::UNPROCESSABLE_ENTITY,
  };

  answer(status, json!({ "code": fault.kind.code(), "error": fault.message }))
}

// A send's context as a body names it, every part optional (docs/api.md, 「Sessions」).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContextRead {
  #[serde(default)]
  key: Option<String>,
  #[serde(default)]
  room: Option<RoomRead>,
  #[serde(default)]
  via: Option<String>,
  #[serde(default)]
  base_persona: Option<String>,
  #[serde(default)]
  answers: Vec<i64>,
  #[serde(default)]
  began: Option<i64>,
  #[serde(default)]
  round: Option<String>,
  #[serde(default)]
  job: Option<i64>,
  #[serde(default)]
  item: Option<i64>,
  #[serde(default)]
  gate: Option<GateRead>,
  #[serde(default)]
  files: Vec<String>,
  #[serde(default)]
  handoff: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GateRead {
  #[serde(default)]
  system: Option<String>,
  #[serde(default)]
  thinking: Option<bool>,
  #[serde(default)]
  model: Option<String>,
  #[serde(default)]
  effort: Option<String>,
  #[serde(default)]
  answer_tokens: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoomRead {
  chat_id: i64,
  #[serde(default)]
  text: String,
  #[serde(default)]
  mark: String,
}

/// What a role's session's send names of its own (docs/api.md, 「sessions」), every part optional: the run's
/// name and title, the room its lines stand under, its unit and user, which session it goes on, whether words
/// pushed into it reach it, and its variables. The road, the effort and the folder are the session's, and a
/// body naming a road field is refused (`work_asked`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkAsk {
  #[serde(default)]
  pub name: Option<String>,
  #[serde(default)]
  pub title: Option<String>,
  #[serde(default)]
  pub chat: Option<i64>,
  #[serde(default)]
  pub unit: Option<String>,
  #[serde(default)]
  pub user: Option<String>,
  #[serde(default)]
  pub resume: Option<agent_session::Resume>,
  #[serde(default, alias = "hears_words")]
  pub hears_words: Option<bool>,
  #[serde(default)]
  pub variables: Option<std::collections::BTreeMap<String, String>>,
  /// The supervisor the run works for, whose own variables its program holds beside the data root's, so it acts
  /// as that supervisor's account (docs/agent-ownership.md, 「What the supervisor's row carries」). Named by a
  /// caller holding the control token alone (`SessionSend`).
  #[serde(default)]
  pub orderer: Option<String>,
  /// Whether the session ends once the send has.
  #[serde(default)]
  pub ends_session: Option<bool>,
}

/// The road fields a send's body may not name: a send's road is its session's (docs/api.md, 「sessions」).
pub const ROAD_FIELDS: [&str; 5] = ["provider", "model", "mapping", "workKey", "tier"];

/// The parts of its own a send's body names, or why they do not read: a body naming a road field is refused.
pub fn work_asked(body: &Value) -> Result<WorkAsk, Refused> {
  if let Some(field) = ROAD_FIELDS.iter().find(|field| body.get(**field).is_some()) {
    return Err(bad(format!("a send's road is its session's: a send names no {field}")));
  }

  let asked: WorkAsk = serde_json::from_value(body.clone()).map_err(|why| {
    Refused::new(StatusCode::BAD_REQUEST, format!("the send's own parts do not read: {why}"))
  })?;

  // The session a send names is named outright, as the start's `continues` is: one naming nothing is refused.
  if let Some(agent_session::Resume::Session { id }) = &asked.resume
    && id.trim().is_empty()
  {
    return Err(bad("resume.id, when named, is a text that is not empty"));
  }

  Ok(asked)
}

// The accounts a role's session's send walks: those of its agent's roads on the session's provider and model, or
// of the asking supervisor's where the agent holds no road there and a supervisor asked its slot.
async fn walked_for(db: &sea_orm::DatabaseConnection, agent: &str, apart: &Apart) -> Vec<String> {
  if let Ok(Some(held)) = crate::role_agents::named(db, agent).await {
    let walked = crate::order::walked_on(&held.walk(), &apart.provider, &apart.model);

    if !walked.is_empty() {
      return walked;
    }
  }

  match apart.asked_by.as_deref() {
    Some(name) => match crate::supervisors::named(db, name).await {
      Ok(Some(supervisor)) => crate::order::walked_on(&supervisor.roads(), &apart.provider, &apart.model),
      _ => Vec::new(),
    },
    None => Vec::new(),
  }
}

// The road of the seat a send goes out as on the provider and model it takes. A value of the seat's own road is read
// here, since the entry the role's order holds for a provider is its first seat's.
async fn seat_road(
  db: &sea_orm::DatabaseConnection,
  role: &str,
  apart: &Apart,
) -> Option<crate::order::Entry> {
  let seat = apart.seat.as_deref()?;
  let held = crate::agent_roles::named(db, role).await.ok()??;

  held
    .agent(seat)?
    .roads()
    .into_iter()
    .find(|road| road.provider == apart.provider && road.model == apart.model)
}

/// The work parts a role's session's send goes out with: the session's provider, model, effort and folder, the
/// answer ceiling its role's entry for that provider names — the asking supervisor's where the role follows
/// it — and what the send names of its own, a run name and a title given where it names none.
pub async fn work_of(
  db: &sea_orm::DatabaseConnection,
  data_root: &std::path::Path,
  agent: &str,
  apart: &Apart,
  asked: WorkAsk,
) -> Result<WorkParts, crate::Refusal> {
  let role = apart.role.clone().unwrap_or_else(|| crate::agent_roles::job_role().to_owned());
  // The road's parts its caller resolved, or what the role's order holds for the session's provider and model.
  let road = match (&apart.road, apart.provider.as_str()) {
    (Some(road), _) => Some(road.clone()),
    (None, "") => None,
    (None, provider) => {
      let seated = seat_road(db, &role, apart).await;

      crate::order::road_entry(db, &role, provider, &apart.model, apart.asked_by.as_deref())
        .await
        .ok()
        .map(|entry| agent_session::RoadParts {
          answer_tokens: entry.answer_tokens.and_then(|tokens| u64::try_from(tokens).ok()),
          thinking: entry.thinks(),
          thinking_budget: entry.thinking_budget,
          subagent_model: match seated {
            Some(own) => own.subagent_model,
            None => entry.subagent_model,
          },
          accounts: Vec::new(),
        })
    }
  };
  let subagent_model = road.as_ref().and_then(|road| road.subagent_model.clone()).filter(|_| {
    harness_providers::provider(&apart.provider).is_some_and(|found| found.takes_subagent_model())
  });
  let accounts = match &apart.road {
    Some(road) => road.accounts.clone(),
    None => walked_for(db, agent, apart).await,
  };
  let mut variables = std::collections::BTreeMap::new();

  if let Some(orderer) = &asked.orderer {
    variables.insert("BMO_DATA_DIR".to_owned(), data_root.to_string_lossy().into_owned());
    variables.extend(crate::supervisors::own_variables(db, orderer).await?);
  }

  variables.extend(asked.variables.unwrap_or_default());

  Ok(WorkParts {
    provider: apart.provider.clone(),
    model: apart.model.clone(),
    mapping: agent_session::Mapping {
      model: apart.model.clone(),
      effort: apart.effort.clone(),
      tier: None,
      answer_tokens: road.as_ref().and_then(|road| road.answer_tokens),
      thinking: road.as_ref().and_then(|road| road.thinking),
      thinking_budget: road.as_ref().and_then(|road| road.thinking_budget),
      subagent_model,
    },
    resume: asked.resume.unwrap_or(agent_session::Resume::Auto),
    cwd: apart.cwd.clone(),
    name: asked
      .name
      .filter(|name| !name.trim().is_empty())
      .unwrap_or_else(|| format!("{agent}-{}", crate::now_ms())),
    title: asked.title.filter(|title| !title.trim().is_empty()).unwrap_or_else(|| role.clone()),
    chat: asked.chat.unwrap_or_default(),
    unit: asked.unit,
    user: asked.user,
    work_key: role,
    // A run stands to be spoken to: its send hears words pushed into it where its provider takes them,
    // and a caller that wants none says so (docs/agent-control.md, 「Words that arrive while a send is
    // working」).
    hears_words: asked.hears_words.unwrap_or(true),
    variables,
    accounts,
  })
}

/// The send's context a body names, or why it does not read as one. A role's session's work parts are no part
/// of it: they are the session's, laid on the send as it is sent (`work_of`).
pub fn context_read(body: &Value) -> Result<SendContext, Refused> {
  let read: ContextRead = serde_json::from_value(body.clone()).map_err(|why| {
    Refused::new(StatusCode::BAD_REQUEST, format!("the send's context does not read: {why}"))
  })?;
  let work = None;
  let named =
    |value: Option<String>| value.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty());

  // A key names its send for a caller to re-attach by, so one that names nothing is refused (docs/api.md,
  // 「sessions」).
  if read.key.as_deref().is_some_and(|key| key.trim().is_empty()) {
    return Err(bad("key, when named, is a text that is not empty").with_field("key"));
  }

  Ok(SendContext {
    key: named(read.key),
    files: read.files,
    handoff: read.handoff,
    room: read.room.map(|room| RoomBlock {
      chat_id: room.chat_id,
      text: room.text,
      mark: room.mark,
    }),
    via: named(read.via),
    base_persona: named(read.base_persona),
    answers: read.answers,
    began: read.began,
    round: named(read.round),
    job: read.job.map(|job| JobMark {
      job,
      item: read.item,
    }),
    work,
    gate: read.gate.map(|gate| GateAsk {
      system: named(gate.system),
      thinking: gate.thinking,
      model: named(gate.model),
      effort: named(gate.effort),
      answer_tokens: gate.answer_tokens,
    }),
  })
}

/// The scope a start's body names, or why it does not read as one.
pub fn scope_read(body: &Value) -> Result<Scope, Refused> {
  let scope = body.get("scope").ok_or_else(|| bad("scope is required"))?;

  match scope.get("kind").and_then(Value::as_str) {
    Some("agent") => Ok(Scope::Agent),
    Some("worker") => Err(bad(WORKER_RETIRED)),
    Some("room") => match scope.get("room") {
      Some(Value::String(room)) if !room.is_empty() => Ok(Scope::Room(room.clone())),
      Some(Value::Number(room)) => Ok(Scope::Room(room.to_string())),
      _ => Err(bad("a room's scope names its room")),
    },
    Some("own-room") => match scope.get("room") {
      Some(Value::String(room)) if !room.is_empty() => Ok(Scope::OwnRoom(room.clone())),
      Some(Value::Number(room)) => Ok(Scope::OwnRoom(room.to_string())),
      _ => Err(bad("a room's scope names its room")),
    },
    Some("live-talk") => match scope.get("room") {
      Some(Value::String(room)) if !room.is_empty() => Ok(Scope::LiveTalk(room.clone())),
      Some(Value::Number(room)) => Ok(Scope::LiveTalk(room.to_string())),
      _ => Err(bad("a room's scope names its room")),
    },
    Some("role" | "apart") => {
      let named = |field: &str| text(scope, field).map(|value| value.trim().to_owned());
      let todo = match scope.get("todo") {
        None | Some(Value::Null) => None,
        Some(todo) => Some(todo.as_i64().ok_or_else(|| bad("a thrown-away scope's todo is a number"))?),
      };
      let role = match scope.get("role") {
        None | Some(Value::Null) => None,
        Some(Value::String(role)) => Some(role.trim().to_owned()).filter(|role| !role.is_empty()),
        Some(_) => return Err(bad("a thrown-away scope's role is a string")),
      };

      let optional = |field: &str| {
        scope.get(field).and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned()
      };

      Ok(Scope::Apart(Apart {
        provider: optional("provider"),
        model: optional("model"),
        cwd: optional("cwd"),
        todo,
        role,
        ..Apart::default()
      }))
    }
    Some("conversation") => {
      let named = |field: &str| text(scope, field).map(|value| value.trim().to_owned());
      let provider = scope.get("provider").and_then(Value::as_str).map(str::trim).unwrap_or_default();

      Ok(Scope::Conversation(Conversation {
        provider: (if provider.is_empty() { CONVERSATION_PROVIDER } else { provider }).to_owned(),
        model: named("model")?,
        cwd: scope.get("cwd").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned(),
      }))
    }
    _ => Err(bad("scope.kind is agent, room, own-room, live-talk, role or conversation")),
  }
}

/// The word a session's scope goes by across the boundary.
fn scope_word(scope: &Scope) -> &'static str {
  match scope {
    Scope::Agent => "agent",
    Scope::Room(_) => "room",
    Scope::OwnRoom(_) => "own-room",
    Scope::LiveTalk(_) => "live-talk",
    Scope::Worker => "worker",
    Scope::Apart(_) => "role",
    Scope::Conversation(_) => "conversation",
  }
}

fn room_id(scope: &Scope) -> Option<i64> {
  match scope {
    Scope::Room(room) | Scope::OwnRoom(room) | Scope::LiveTalk(room) => room.parse().ok(),
    _ => None,
  }
}

// A field a scope names in its options or else in its body; an empty one counts as none.
fn scope_field<'a>(body: &'a Value, options: &'a Value, name: &str) -> Option<&'a str> {
  options
    .get(name)
    .or_else(|| body.get(name))
    .and_then(Value::as_str)
    .filter(|value| !value.is_empty())
}

/// The scope a start's body names: the scope's word and a room's id, or the older object. A thrown-away
/// session handed a runner line's instructions and naming no folder is left to go out in that line's own.
pub fn scope_asked(body: &Value) -> Result<Scope, Refused> {
  if let Some(scope) = body.get("scope").and_then(Value::as_str) {
    return match scope {
      "agent" => Ok(Scope::Agent),
      "worker" => Err(bad(WORKER_RETIRED)),
      "room" => {
        let room = body
          .get("roomId")
          .and_then(super::whole)
          .ok_or_else(|| bad("a room's scope names its roomId"))?;
        Ok(Scope::Room(room.to_string()))
      }
      "own-room" => {
        let room = body
          .get("roomId")
          .and_then(super::whole)
          .ok_or_else(|| bad("a room's scope names its roomId"))?;
        Ok(Scope::OwnRoom(room.to_string()))
      }
      "live-talk" => {
        let room = body
          .get("roomId")
          .and_then(super::whole)
          .ok_or_else(|| bad("a room's scope names its roomId"))?;
        Ok(Scope::LiveTalk(room.to_string()))
      }
      "apart" | "role" => {
        let options = body.get("options").cloned().unwrap_or(Value::Null);
        let runner = runner_asked(body)?;

        let cwd = scope_field(body, &options, "cwd").unwrap_or_default().to_owned();

        // The road is the slot's, read as the start is answered; a start naming no slot names it whole.
        Ok(Scope::Apart(Apart {
          provider: scope_field(body, &options, "provider").unwrap_or_default().to_owned(),
          model: scope_field(body, &options, "model").unwrap_or_default().to_owned(),
          cwd,
          todo: number(&options, "todo").or_else(|| number(body, "todo")),
          role: scope_field(body, &options, "role").map(str::to_owned),
          ..runner
        }))
      }
      "conversation" => {
        let options = body.get("options").cloned().unwrap_or(Value::Null);
        Ok(Scope::Conversation(Conversation {
          provider: scope_field(body, &options, "provider").unwrap_or(CONVERSATION_PROVIDER).to_owned(),
          model: scope_field(body, &options, "model")
            .ok_or_else(|| bad("a conversation's scope names its model"))?
            .to_owned(),
          cwd: scope_field(body, &options, "cwd").map(str::to_owned).unwrap_or_default(),
        }))
      }
      other => Err(bad(format!(
        "scope is agent, room, own-room, live-talk, role or conversation, not {other}"
      ))),
    };
  }

  scope_read(body)
}

/// Why a start naming the `worker` scope is refused (docs/api.md, 「sessions」).
pub const WORKER_RETIRED: &str = "There is no worker scope: a run in a repository is a role's run at its checkout, started with the role scope \
   and the slot it was let in on";

/// The fault a route answers for a session of the retired worker scope.
fn retired(id: &str) -> Fault {
  Fault::new(FaultKind::Unknown, format!("{id} is no session: {WORKER_RETIRED}"))
}

/// The provider a conversation's sends go out on where its start names none.
const CONVERSATION_PROVIDER: &str = "claude-code";

/// The labels keys agency writes into a record itself, which a start's labels may not name.
const OWN_LABELS: [&str; 9] =
  ["line", "checkout", "archive", "role", "place", "reads", "unit", "company", "secrets"];

// What a thrown-away session's start names of a runner line whose instructions its caller hands in whole:
// the line, the instructions, the labels its record carries and the capabilities that record keeps; and the
// program's own session its sends continue, with the words a send goes out with where that one cannot be
// resumed. Instructions with no line, a line that is no runner's, labels that are no object or name a key
// agency writes itself, capabilities that are no list of names, a session or words that are no text, and words
// with no session to stand in for are refused.
fn runner_asked(body: &Value) -> Result<Apart, Refused> {
  let line = match body.get("line") {
    None | Some(Value::Null) => None,
    Some(Value::String(line)) if runner::is_runner_line(line.trim()) => Some(line.trim().to_owned()),
    Some(other) => {
      return Err(bad(format!(
        "line names a runner line, one of {}, not {other}",
        runner::LINES.join(", ")
      )));
    }
  };
  let system_prompt = match body.get("systemPrompt") {
    None | Some(Value::Null) => None,
    Some(Value::String(text)) if !text.trim().is_empty() => Some(text.clone()),
    Some(_) => return Err(bad("systemPrompt is the line's instructions, a text that is not empty")),
  };

  if system_prompt.is_some() && line.is_none() {
    return Err(bad("a start handing systemPrompt names the line it goes out on"));
  }

  let labels = match body.get("labels") {
    None | Some(Value::Null) => None,
    Some(Value::Object(labels)) => {
      if let Some(own) = labels.keys().find(|key| OWN_LABELS.contains(&key.as_str())) {
        return Err(bad(format!("labels may not name {own}, which agency writes itself")));
      }

      Some(Value::Object(labels.clone()).to_string())
    }
    Some(_) => return Err(bad("labels is an object")),
  };
  let tools_allowed = match body.get("toolsAllowed") {
    None | Some(Value::Null) => None,
    Some(Value::Array(names)) => Some(
      names
        .iter()
        .map(|name| name.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| bad("toolsAllowed is a list of capability names"))?,
    ),
    Some(_) => return Err(bad("toolsAllowed is a list of capability names")),
  };

  // The session the caller names for its sends to continue (docs/sessions.md, 「A role's session」).
  let named = |field: &str| match body.get(field) {
    None | Some(Value::Null) => Ok(None),
    Some(Value::String(text)) if !text.trim().is_empty() => Ok(Some(text.clone())),
    Some(_) => Err(bad(format!("{field} is a text that is not empty"))),
  };
  let continues = named("continues")?;
  let continues_else = named("continuesElse")?;
  let continues_prefix = named("continuesPrefix")?;

  if continues_else.is_some() && continues.is_none() {
    return Err(bad("continuesElse stands in for the session continues names, and the start names none"));
  }

  if continues_prefix.is_some() && continues.is_none() {
    return Err(bad(
      "continuesPrefix is the key the session continues names went out under, and the start names none",
    ));
  }

  // Whether a start naming no session opens a new one rather than the one its agent kept (docs/sessions.md, 「A
  // role's session」).
  let fresh = match body.get("fresh") {
    None | Some(Value::Null) => false,
    Some(Value::Bool(fresh)) => *fresh,
    Some(_) => return Err(bad("fresh is true or false")),
  };

  Ok(Apart {
    line,
    system_prompt,
    labels,
    tools_allowed,
    // The demands of the caller's own a registration whose engine the card master stands runs on: one granted to
    // stand on, or the run's demand each send's own is asked within (docs/own-llm.md, 「An engine the card
    // master stands」).
    demand: demand(body, "demandId")?,
    within: demand(body, "within")?,
    card_rank: card_rank(body)?,
    card_pool: card_pool(body)?,
    resume: continues,
    resume_else: continues_else,
    resume_prefix: continues_prefix,
    fresh,
    road: road_asked(body)?,
    ..Apart::default()
  })
}

// The parts of its road a role's start resolved for its sends, where it names them: `answerTokens`, `thinking`,
// `thinkingBudget`, `subagentModel` and `accounts`, each optional within (docs/api.md, 「sessions」).
fn road_asked(body: &Value) -> Result<Option<agent_session::RoadParts>, Refused> {
  #[derive(Deserialize)]
  #[serde(rename_all = "camelCase", deny_unknown_fields)]
  struct RoadRead {
    #[serde(default)]
    answer_tokens: Option<u64>,
    #[serde(default)]
    thinking: Option<bool>,
    #[serde(default)]
    thinking_budget: Option<i64>,
    #[serde(default)]
    subagent_model: Option<String>,
    #[serde(default)]
    accounts: Vec<String>,
  }

  match body.get("road") {
    None | Some(Value::Null) => Ok(None),
    Some(road) => {
      let read: RoadRead = serde_json::from_value(road.clone()).map_err(|why| {
        bad(format!(
          "road names answerTokens, thinking, thinkingBudget, subagentModel and accounts: {why}"
        ))
      })?;

      Ok(Some(agent_session::RoadParts {
        answer_tokens: read.answer_tokens,
        thinking: read.thinking,
        thinking_budget: read.thinking_budget,
        subagent_model: read.subagent_model,
        accounts: read.accounts,
      }))
    }
  }
}

/// The rank a body names for the demands of its work (docs/api.md, 「sessions」).
pub fn card_rank(body: &Value) -> Result<Option<u32>, Refused> {
  match body.get("cardRank") {
    None | Some(Value::Null) => Ok(None),
    Some(rank) => rank
      .as_u64()
      .and_then(|rank| u32::try_from(rank).ok())
      .map(Some)
      .ok_or_else(|| bad("cardRank is a whole number of zero or more")),
  }
}

/// The pool a body names for the demands of its work, its key and its limit (docs/api.md, 「sessions」).
pub fn card_pool(body: &Value) -> Result<Option<(String, u32)>, Refused> {
  match body.get("cardPool") {
    None | Some(Value::Null) => Ok(None),
    Some(pool) => {
      let key = pool.get("key").and_then(Value::as_str).map(str::trim).filter(|key| !key.is_empty());
      let cards = pool.get("cards").and_then(Value::as_u64).and_then(|cards| u32::try_from(cards).ok());
      match (key, cards.filter(|cards| *cards > 0)) {
        (Some(key), Some(cards)) => Ok(Some((key.to_owned(), cards))),
        _ => Err(bad("cardPool names a key and a limit of one card or more")),
      }
    }
  }
}

fn number(body: &Value, field: &str) -> Option<i64> {
  body
    .get(field)
    .and_then(Value::as_i64)
    .or_else(|| body.get(field).and_then(super::whole))
}

fn agent_named<'a>(body: &'a Value) -> Result<&'a str, Refused> {
  body
    .get("agentName")
    .or_else(|| body.get("agent"))
    .and_then(Value::as_str)
    .filter(|agent| !agent.is_empty())
    .ok_or_else(|| bad("agentName (a string) is required"))
}

/// A session as the boundary answers it: the state its backend holds, the send it carries and what its start named.
fn member(backend: &Shared, session: &Session, state: Option<&State>, body: &Value) -> Value {
  let scope = &session.scope;
  let going = backend.run_going(&session.id);
  json!({
    "id": session.id.0,
    "agentName": session.agent,
    "scope": scope_word(scope),
    "roomId": room_id(scope),
    "provider": state.map(|state| state.provider.clone()).unwrap_or_default(),
    "model": state.map(|state| state.model.clone()).unwrap_or_default(),
    "place": state.map(|state| state.place.clone()),
    "generation": state.map(|state| state.generation).unwrap_or(0),
    "holder": Value::Null,
    "prefixChangeReason": Value::Null,
    "options": body.get("options").cloned().unwrap_or_else(|| json!({})),
    "context": state
      .and_then(|state| state.context)
      .map(|context| json!({ "carried": context.carried, "window": context.window })),
    "runGoing": going,
  })
}

// The member with the share of its model's window its session is folded at, its supervisor's or its role's
// compaction threshold read afresh (docs/sessions.md, 「Session compaction」), the row it runs for, whether it was
// opened without the handoff it was owed, and the replacement it owes.
async fn folded(db: &sea_orm::DatabaseConnection, mut member: Value) -> Result<Value, Refused> {
  let provider = member["provider"].as_str().unwrap_or_default().to_owned();
  let agent = member["agentName"].as_str().unwrap_or_default().to_owned();
  let supervisor = crate::supervisors::named(db, &agent).await?;
  let role = match &supervisor {
    Some(_) => None,
    None => crate::agent_roles::named(db, &agent).await?,
  };
  let ratio = supervisor
    .as_ref()
    .map(|held| held.fold_ratio)
    .or(role.as_ref().map(|held| held.fold_ratio));

  member["foldRatio"] = json!(ratio);
  member["supervisor"] = json!(supervisor.map(|held| held.name));
  member["role"] = json!(role.map(|held| held.name));
  let conversational = matches!(member["scope"].as_str(), Some("agent" | "room"));

  // A room's or an agent's session on a program that carries its own sends compacts itself at that share.
  let inbox = crate::chat_stand_in::inbox_declared(&provider);
  member["foldsItself"] = json!(conversational && inbox);
  // A session of a supervisor or a room, one in a program of its own too, opened without the handoff it was owed
  // says so until a send has answered on it (docs/sessions.md, 「A restart hands the session over」).
  // One its next send will skip says both already, so the caller composes that send on its record.
  let id = member["id"].as_str().unwrap_or_default().to_owned();
  let handed_over = conversational || member["scope"] == "own-room";
  let lost = handed_over && crate::supervisor_run::replacement::lost(db, &id).await?;
  let coming = handed_over && !lost && skips_next(db, &id).await?;
  member["handoffLost"] = json!(lost || coming);
  member["handoffSkipped"] =
    json!(coming || (lost && crate::supervisor_run::replacement::skipped(db, &id).await?));
  // A program carrying its own sends holds no session id, so it is never told as unopened.
  member["unopened"] = json!(handed_over && !inbox && !opened(db, &id).await?);
  // The replacement agency owes on the session and has yet to make, named by why.
  member["replacementOwed"] = json!(if handed_over {
    crate::supervisor_run::replacement::owed(db, member["id"].as_str().unwrap_or_default()).await?
  } else {
    None
  });

  Ok(member)
}

// Whether a send has opened a harness session under a supervisor's session id that it still holds.
async fn opened(db: &sea_orm::DatabaseConnection, id: &str) -> Result<bool, Refused> {
  let (agent, scope) = scope_of(&SessionId(id.to_owned()));
  let room = match &scope {
    Scope::Agent => return Ok(crate::herdr_backend::agent_session(db, &agent).await?.is_some()),
    Scope::Room(room) | Scope::OwnRoom(room) => room,
    _ => return Ok(false),
  };
  let Ok(chat_id) = room.parse() else { return Ok(false) };
  // A room's own program keeps its session on the agent scope's row or the room's, by its supervisor's scope.
  let lane = Lane::Own {
    agent: &agent,
    chat_id,
  };

  if matches!(scope, Scope::OwnRoom(_)) && lane.held(db).await?.is_some() {
    return Ok(true);
  }

  Ok(
    crate::supervisor_run::sessions::session(db, &agent, chat_id)
      .await?
      .is_some_and(|session| session.harness.is_some()),
  )
}

// Whether the next send of a session across rooms replaces it without asking for its handoff.
async fn skips_next(db: &sea_orm::DatabaseConnection, id: &str) -> Result<bool, Refused> {
  let (agent, scope) = scope_of(&SessionId(id.to_owned()));
  let lane = match &scope {
    Scope::Agent => Lane::Main(&agent),
    Scope::OwnRoom(room) => match room.parse() {
      Ok(chat_id) => Lane::Own {
        agent: &agent,
        chat_id,
      },
      Err(_) => return Ok(false),
    },
    _ => return Ok(false),
  };

  Ok(crate::supervisor_run::replacement::skips_next(db, lane).await?)
}

/// A session started for an agent at a scope, or the one kept for that scope.
pub struct SessionStart;

impl Route for SessionStart {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/sessions";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let mut scope = scope_asked(&body)?;
    let composed = composed_asked(&body)?;
    let settings_room = settings_room_asked(&body, &scope)?;

    // A composed start lays the road, the folder and the agent itself, past what a slot or a seat would give:
    // only the control token's holder starts one.
    if composed && !matches!(call.bearer(), super::Bearer::Control) {
      return Err(Refused::new(
        StatusCode::FORBIDDEN,
        "a composed start is made by the control token's holder alone",
      ));
    }

    if let Scope::Apart(apart) = &mut scope {
      // A role's run goes out on the slot its caller was let in on, or, holding no slot, on the seat and the
      // road its role's configuration gives it (docs/role-slots.md, 「Who takes a slot」). A composed start goes
      // out as its body says.
      if composed {
        apart.effort = effort_asked(&body)?;
      } else if slot_named(&body).is_some() {
        on_slot(call.store(), &body, apart).await?;
      } else {
        on_seat(call.store(), call.ground(), &body, apart).await?;
      }
    }

    // A role's run goes under its role's name where its start names no other, and a start holding no slot
    // names its role's agent for the seat its run goes out on, not for the agent its session goes by.
    let agent = match (&scope, agent_named(&body)) {
      (
        Scope::Apart(Apart {
          role: Some(role),
          seat: Some(_),
          ..
        }),
        Ok(_),
      ) => role.clone(),
      (_, Ok(agent)) => agent.to_owned(),
      (
        Scope::Apart(Apart {
          role: Some(role), ..
        }),
        Err(_),
      ) => role.clone(),
      (_, Err(refused)) => return Err(refused),
    };

    if let Scope::Apart(Apart {
      role: Some(role), ..
    }) = &scope
      && !crate::agent_roles::holds(call.store(), role).await?
    {
      return Err(
        Refused::new(StatusCode::UNPROCESSABLE_ENTITY, crate::agent_roles::unknown(role))
          .with_code("unknown-role"),
      );
    }

    let mut start = Start { agent, scope };

    if let Scope::Conversation(conversation) = &mut start.scope
      && conversation.cwd.trim().is_empty()
    {
      conversation.cwd = call.ground().source.to_string_lossy().into_owned();
    }

    if let Scope::Apart(apart) = &start.scope
      && let Some(why) = line_not_carried(call.ground(), apart).await?
    {
      return Err(Refused::new(StatusCode::SERVICE_UNAVAILABLE, why).with_code("line-not-carried"));
    }

    let backend = backend(&call)?;

    match backend.start_told(start, settings_room).await {
      Ok((session, resumed)) => {
        // The slot the start names is bound to the session it opened, where it is bound to nothing yet, so
        // the lease ends with the session (docs/role-slots.md, 「The line」).
        if let Some(token) = slot_named(&body)
          && body.get("bindSlot").and_then(Value::as_bool) != Some(false)
        {
          crate::order_run::dispatch::bind_session(call.store(), call.events(), &token, &session.id.0)
            .await
            .map_err(Refused::failed)?;
        }

        let state = backend.read_state(&session.id, None).await.ok();
        let mut answered = folded(call.store(), member(&backend, &session, state.as_ref(), &body)).await?;

        if let Some(resumed) = resumed {
          answered["resumed"] = json!(resumed);
        }

        Ok(answer(StatusCode::CREATED, answered))
      }
      Err(fault) => Ok(faulted(fault)),
    }
  }
}

crate::moved!(SessionStart {
  id: "createSessions",
  summary: "Start a session for an agent at a scope, readable at once before its first send; a throwaway one is scope apart with its own options. A run on a runner line (search, browse, plain) is such a session naming the line and handing its instructions in whole as systemPrompt; on search and browse it calls the upstreams it needs through their own MCP servers, and on plain it is told the notices piece and those instructions and reaches nothing. A start may name continues, the session an earlier send's end named, and continuesElse, the words a send goes out with where that session cannot be resumed.",
  body: SessionStart,
  answers: [201: Session],
});

/// The room whose settings a live talk's start names to read in place of its own; no other scope names one.
pub fn settings_room_asked(body: &Value, scope: &Scope) -> Result<Option<i64>, Refused> {
  match body.get("settingsRoomId") {
    None | Some(Value::Null) => Ok(None),
    Some(_) if !matches!(scope, Scope::LiveTalk(_)) => {
      Err(bad("settingsRoomId is a live talk's start's alone"))
    }
    Some(value) => super::whole(value).map(Some).ok_or_else(|| bad("settingsRoomId is a room's number")),
  }
}

// Whether a role's start is composed by its caller: its road, folder and agent are the body's own (docs/api.md,
// 「sessions」).
fn composed_asked(body: &Value) -> Result<bool, Refused> {
  match body.get("composed") {
    None | Some(Value::Null) => Ok(false),
    Some(Value::Bool(composed)) => Ok(*composed),
    Some(_) => Err(bad("composed is true or false")),
  }
}

// The effort a composed start names for its sends.
fn effort_asked(body: &Value) -> Result<Option<String>, Refused> {
  match body.get("effort") {
    None | Some(Value::Null) => Ok(None),
    Some(Value::String(effort)) if !effort.trim().is_empty() => Ok(Some(effort.clone())),
    Some(_) => Err(bad("effort is a text that is not empty")),
  }
}

// The token of the slot a role's start names: at the top of the body, among its options, or in its scope.
fn slot_named(body: &Value) -> Option<String> {
  [body.get("slot"), body.pointer("/options/slot"), body.pointer("/scope/slot")]
    .into_iter()
    .flatten()
    .find_map(Value::as_str)
    .map(str::trim)
    .filter(|token| !token.is_empty())
    .map(str::to_owned)
}

fn contradicts(why: String) -> Refused {
  Refused::new(StatusCode::UNPROCESSABLE_ENTITY, why).with_code("contradicts-slot")
}

/// A role's start laid on the slot its caller was let in on (docs/api.md, 「sessions」): the slot's role, provider,
/// model and effort, and its path where the start names no folder. The slot must be active; a role, provider or
/// model the start names must be the slot's own. A start naming no slot goes out on a seat of its role, which
/// is settled by `on_seat`.
pub async fn on_slot(
  db: &sea_orm::DatabaseConnection,
  body: &Value,
  apart: &mut Apart,
) -> Result<(), Refused> {
  let Some(token) = slot_named(body) else {
    return Err(bad("a role's run names the slot it was let in on"));
  };
  let held = crate::order_run::dispatch::request(db, &token)
    .await
    .map_err(Refused::failed)?
    .filter(|held| held.state == "active")
    .ok_or_else(|| {
      Refused::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        format!("No active slot request holds the token {token}"),
      )
      .with_code("slot-not-active")
    })?;

  if let Some(role) = &apart.role
    && *role != held.role
  {
    return Err(contradicts(format!("The slot is the {} role's, not {role}'s", held.role)));
  }

  for (field, named, own) in
    [("provider", &apart.provider, &held.provider), ("model", &apart.model, &held.model)]
  {
    if !named.is_empty() && named != own {
      return Err(contradicts(format!("The slot was let in on the {field} {own}, not {named}")));
    }
  }

  // The sends stand on the demand the slot's lease holds, so a run holds one card however many sends it takes.
  if apart.demand.is_none()
    && let Some((demand, _)) = crate::cards::of_lease(db, &token).await.map_err(Refused::from)?
  {
    apart.demand = Some(demand);
  }

  // Named by no caller, its rank is that of the supervisor that asked its slot.
  if apart.card_rank.is_none()
    && let Some(supervisor) = held.asked_by.as_deref()
  {
    apart.card_rank = crate::cards::supervisor_rank(db, supervisor).await;
  }

  apart.role = Some(held.role.clone());
  apart.asked_by.clone_from(&held.asked_by);
  apart.provider.clone_from(&held.provider);
  apart.model.clone_from(&held.model);
  apart.effort.clone_from(&held.effort);

  // A slot naming no path leaves the folder to the start, which puts it in the line's own.
  if apart.cwd.is_empty()
    && let Some(path) = &held.path
  {
    apart.cwd.clone_from(path);
  }

  Ok(())
}

/// A role's run started on its role's configuration with no slot (docs/role-slots.md, 「Who takes a slot」):
/// the seat it goes out as — the agent its start names, else the one its role's order took its road from —
/// with that seat's road, effort and home node read off its own row. It asks no place in the role's line,
/// holds no seat against any other run and counts against no cap: what it waits on is the road it goes out on,
/// which the one road resolution answers for it now, and the card the card master grants where the engine watch
/// stands one. `role` is required, `agent` and a road named outright are not; a seat named by the start is
/// that seat alone, and its roads are walked in their order, from the one the start names where it names one.
pub async fn on_seat(
  db: &sea_orm::DatabaseConnection,
  ground: &crate::places::Ground,
  body: &Value,
  apart: &mut Apart,
) -> Result<(), Refused> {
  let role = apart.role.as_deref().ok_or_else(|| {
    bad("a role's run names the slot it was let in on, or its role and the agent of it it goes out as")
  })?;
  let held = crate::agent_roles::named(db, role)
    .await
    .map_err(Refused::failed)?
    .ok_or_else(|| unknown(role))?;
  let asker = asker_named(db, body).await?;
  let seat = seat_named(&held, role, agent_named(body).ok())?;
  let seating = Seating {
    role,
    held: &held,
    asker: asker.as_ref(),
    seat,
    // The roads of the asking supervisor a run goes out on before its seat's own: where the seat follows its
    // asker, or where no seat is named and the role's runs follow theirs (docs/role-agents.md, 「An agent that
    // follows its asker」).
    asker_roads: match (&asker, seat) {
      (Some(asker), Some(seat)) => asker.roads_for(&held, seat),
      (Some(asker), None) if held.order.follows_supervisor() || held.runs_follow() => &asker.roads,
      _ => &[],
    },
    seat_roads: seat.map(crate::role_agents::RoleAgent::roads),
  };

  seating.admits(apart)?;
  seating.has_a_road(apart)?;

  let (resolution, on_research) = seating.resolved(db, ground, body, apart).await?;
  let Some((road, entry)) = resolution.going() else {
    return Err(Refused::new(StatusCode::CONFLICT, resolution.sentence()).with_code("road-closed"));
  };
  let seat = seat.or_else(|| seating.seat_of(road));
  let on_asker_road = on_research || seating.asker_roads.iter().any(|asked| same_road(asked, entry));

  // Named by no caller, its demand's rank is that of the supervisor that asks it.
  if apart.card_rank.is_none()
    && let Some(asker) = &asker
  {
    apart.card_rank = crate::cards::supervisor_rank(db, &asker.name).await;
  }

  apart.asked_by = asker.as_ref().map(|asker| asker.name.clone());
  apart.provider = road.provider.clone();
  apart.model = road.model.clone();
  // A run on its asker's road takes that road's effort; any other the road's, else the seat's.
  apart.effort = match on_asker_road {
    true => entry.effort.clone(),
    false => entry.effort.clone().or_else(|| seat.and_then(|agent| agent.effort.clone())),
  };
  apart.seat = seat.map(|agent| agent.name.to_owned());

  Ok(())
}

// The seat a start names, none where it names none.
fn seat_named<'a>(
  held: &'a crate::agent_roles::AgentRole,
  role: &str,
  named: Option<&str>,
) -> Result<Option<&'a crate::role_agents::RoleAgent>, Refused> {
  let Some(wanted) = named else { return Ok(None) };
  let seat = held.agent(wanted).ok_or_else(|| {
    Refused::new(
      StatusCode::UNPROCESSABLE_ENTITY,
      format!(
        "{wanted} is no agent of the {role} role, which holds {}",
        held.agents.iter().map(|agent| agent.name.as_str()).collect::<Vec<_>>().join(", ")
      ),
    )
    .with_code("unknown-agent")
  })?;

  Ok(Some(seat))
}

// Another login of an asker's model is a road of its own, so only the asker's very road is passed.
fn same_road(one: &crate::order::Entry, other: &crate::order::Entry) -> bool {
  (&one.provider, &one.model, &one.account) == (&other.provider, &other.model, &other.account)
}

// Whether a road is on every part of one the start names.
fn carries(apart: &Apart, road: &crate::order::Entry) -> bool {
  (apart.provider.is_empty() || road.provider == apart.provider)
    && (apart.model.is_empty() || road.model == apart.model)
}

// A role's run holding no slot, as its start names it over its role.
struct Seating<'a> {
  role: &'a str,
  held: &'a crate::agent_roles::AgentRole,
  asker: Option<&'a crate::asker::Asker>,
  seat: Option<&'a crate::role_agents::RoleAgent>,
  asker_roads: &'a [crate::order::Entry],
  seat_roads: Option<Vec<crate::order::Entry>>,
}

impl<'a> Seating<'a> {
  // The refusals of the seat named, and of the role its owner switched off.
  fn admits(&self, apart: &Apart) -> Result<(), Refused> {
    if let Some(seat) = self.seat {
      self.seat_takes(seat, apart)?;
    }

    // A role its owner switched off takes no run of theirs, with a slot or without one.
    let owner = match self.seat {
      Some(seat) => seat.owner_account,
      None => self.asker.and_then(|asker| asker.account.as_deref()?.parse().ok()),
    };

    if self.held.layer(owner).is_some_and(|layer| layer.off) {
      return Err(
        Refused::new(StatusCode::FORBIDDEN, format!("The role {} is off for the person", self.role))
          .with_code("role-off"),
      );
    }

    Ok(())
  }

  fn seat_takes(&self, seat: &crate::role_agents::RoleAgent, apart: &Apart) -> Result<(), Refused> {
    if !seat.enabled {
      return Err(
        Refused::new(StatusCode::UNPROCESSABLE_ENTITY, format!("{} is switched off", seat.shown()))
          .with_code("agent-off"),
      );
    }

    if let Some(asker) = self.asker
      && !asker.may_take(seat)
    {
      return Err(
        Refused::new(
          StatusCode::UNPROCESSABLE_ENTITY,
          format!("The seat {} is not one the supervisor {} may take", seat.name, asker.name),
        )
        .with_code("other-account"),
      );
    }

    if (!apart.provider.is_empty() || !apart.model.is_empty())
      && !self
        .asker_roads
        .iter()
        .chain(self.seat_roads.iter().flatten())
        .any(|road| carries(apart, road))
    {
      let named = [apart.provider.as_str(), apart.model.as_str()].join(" ");

      return Err(contradicts_seat(format!("The seat {} holds no road on {}", seat.name, named.trim())));
    }

    Ok(())
  }

  // A seat that names no road, and a role whose order is a supervisor's, go out on the road of the supervisor
  // that asks the run (docs/role-slots.md, 「A role that follows its supervisor」) — and a run that holds no
  // slot asks no supervisor unless its start names one, so where it names none and no road either it has no
  // road to go out on.
  fn has_a_road(&self, apart: &Apart) -> Result<(), Refused> {
    if !apart.provider.is_empty()
      || !self.asker_roads.is_empty()
      || !self
        .seat_roads
        .as_ref()
        .map_or_else(|| self.held.order.follows_supervisor(), Vec::is_empty)
    {
      return Ok(());
    }

    let why = match self.asker {
      Some(asker) => format!("the supervisor {} that asks it names no road", asker.name),
      None => "this run asks no supervisor and names no road".to_owned(),
    };

    Err(Refused::new(
      StatusCode::UNPROCESSABLE_ENTITY,
      format!("The {} role goes out on the road of the supervisor that asks it, and {why}", self.role),
    ))
  }

  // The road the run goes out on, answered now by the one road resolution, and whether the start named the
  // asking supervisor's research road. A run of a seat walks the asking supervisor's roads it follows and then
  // the seat's own, from the road the start names where it names one. A run naming no seat goes out on the road
  // it names alone, else walks the supervisor's roads it follows and then the role's order.
  async fn resolved(
    &self,
    db: &sea_orm::DatabaseConnection,
    ground: &crate::places::Ground,
    body: &Value,
    apart: &Apart,
  ) -> Result<(crate::road::Resolution, bool), Refused> {
    let on_research = match (self.asker, self.seat) {
      // A start naming no seat on a road the asking supervisor's research setting names goes out on that road as
      // the setting holds it (docs/supervisors.md, 「The road its researches take」).
      (Some(asker), None) => asker.research_road_on(&apart.provider, &apart.model).cloned(),
      _ => None,
    };
    let fixed = self.fixed_road(apart, on_research.clone());
    // A run naming no seat walks the roads of the seats its asker's account may take alone, the deployment's own
    // where no supervisor asks it, so it goes out on no other owner's login (docs/role-agents.md, 「Which agent a
    // run takes」).
    let taker = self.taker();
    let own_order = self.held.order_for(&taker);
    let followed = crate::order::Order {
      entries: self.walked(apart, &own_order.entries),
      forced: None,
    };
    let order = if self.seat.is_none() && self.asker_roads.is_empty() { &own_order } else { &followed };
    // The run is its seat's owner's where it names a seat, else its asking supervisor's owner's, and walks their
    // logins.
    let user = match (self.seat, self.asker) {
      (Some(seat), _) => crate::supply::seat_logins(ground, seat).await,
      (None, Some(asker)) => {
        crate::control::claude_accounts::Carrying::of_account(asker.account.as_deref())
      }
      (None, None) => crate::control::claude_accounts::Carrying::Nobody,
    };
    let left = self.left_at_peak(db, body, fixed.as_ref(), order).await?;
    let asked = crate::road::Ask {
      left: &left,
      fixed: fixed.as_ref(),
      ..crate::road::Ask::of(crate::road::Row::Role(self.role), &self.held.line, order).carrying(user)
    };
    let resolution = crate::road::resolve(ground, &asked).await.map_err(Refused::failed)?;

    Ok((resolution, on_research.is_some()))
  }

  // The one road a run naming no seat goes out on, none where it walks an order.
  fn fixed_road(
    &self,
    apart: &Apart,
    on_research: Option<crate::order::Entry>,
  ) -> Option<crate::order::Entry> {
    if self.seat.is_some() {
      return None;
    }

    let on_asker = self
      .asker_roads
      .iter()
      .find(|road| road.provider == apart.provider && road.model == apart.model);
    let named = (!apart.provider.is_empty()).then(|| crate::order::Entry {
      provider: apart.provider.clone(),
      account: None,
      model: apart.model.clone(),
      effort: None,
      thinking: None,
      thinking_budget: None,
      answer_tokens: None,
      advisor: None,
      subagent_model: None,
    });

    on_asker.cloned().or(on_research).or(named)
  }

  // The asker's roads it follows and then the seat's, or the role's where it names no seat.
  fn walked(&self, apart: &Apart, own: &[crate::order::Entry]) -> Vec<crate::order::Entry> {
    let mut entries: Vec<_> = self
      .asker_roads
      .iter()
      .cloned()
      .chain(
        self
          .seat_roads
          .clone()
          .unwrap_or_else(|| own.to_vec())
          .into_iter()
          .filter(|road| !self.asker_roads.iter().any(|asked| same_road(asked, road))),
      )
      .collect();

    if self.seat.is_some() {
      entries.drain(..entries.iter().position(|road| carries(apart, road)).unwrap_or_default());
    }

    entries
  }

  fn taker(&self) -> crate::role_agents::Taker {
    crate::role_agents::Taker::of_account(self.asker.and_then(|asker| asker.account.clone()))
  }

  // The roads the peak hours of the agents resting at them hold off. A start continuing no named session is new
  // work, which alone is held off (docs/peak-hours.md, 「An agent that rests at peak」).
  async fn left_at_peak(
    &self,
    db: &sea_orm::DatabaseConnection,
    body: &Value,
    fixed: Option<&crate::order::Entry>,
    order: &crate::order::Order,
  ) -> Result<Vec<crate::road::Closed>, Refused> {
    if body.get("continues").is_some_and(|continues| !continues.is_null()) {
      return Ok(vec![]);
    }

    let takeable = self.held.seats_for(&self.taker());
    let seats = match self.seat {
      Some(seat) => std::slice::from_ref(seat),
      None => takeable.as_slice(),
    };
    let peaks = crate::peak_hours::Peaks::read(db, seats).await?;
    let now = crate::peak_hours::now();

    Ok(match self.seat {
      Some(seat) => fixed
        .into_iter()
        .chain(&order.entries)
        .filter_map(|road| peaks.closed(seat, road, now))
        .collect(),
      None => peaks.closed_to_all(seats, now),
    })
  }

  // The seat the road was taken from, where the start named none: a start is no item's launch, so it is for the
  // global place, and a seat of another place, or of none, answers no run that names none
  // (docs/role-agents.md, 「Which agent a run takes」); a run a supervisor asks takes only a seat its account may.
  fn seat_of(&self, road: &crate::road::Road) -> Option<&'a crate::role_agents::RoleAgent> {
    let takeable = self.held.seats_for(&self.taker());
    let open = |agent: &&crate::role_agents::RoleAgent| agent.open_to_unnamed(crate::queue::GLOBAL_PLACE);
    let may_take =
      |agent: &&crate::role_agents::RoleAgent| takeable.iter().any(|seat| seat.name == agent.name);
    let held = self.held;

    match self.asker {
      None => held
        .agent_of_road(&road.provider, &road.model, road.account.as_deref())
        .filter(|agent| open(agent) && may_take(agent))
        .or_else(|| {
          held.agents.iter().filter(open).filter(may_take).find(|agent| {
            agent
              .roads()
              .iter()
              .any(|own| (&own.provider, &own.model) == (&road.provider, &road.model))
          })
        }),
      Some(asker) => held
        .agents
        .iter()
        .filter(open)
        .find(|agent| agent.enabled && agent.on(&road.provider, &road.model) && asker.may_take(agent)),
    }
  }
}

/// The supervisor a start holding no slot names as `askedBy`, none where it names none (docs/api.md,
/// 「sessions」).
async fn asker_named(
  db: &sea_orm::DatabaseConnection,
  body: &Value,
) -> Result<Option<crate::asker::Asker>, Refused> {
  match body.get("askedBy") {
    None | Some(Value::Null) => Ok(None),
    Some(Value::String(name)) if !name.trim().is_empty() => {
      crate::asker::Asker::named(db, name.trim()).await.map(Some)
    }
    Some(_) => Err(bad("askedBy names the supervisor whose send asked the run, a text that is not empty")),
  }
}

/// Why a start naming a road beside its seat names one that seat's run does not walk.
fn contradicts_seat(why: String) -> Refused {
  Refused::new(StatusCode::UNPROCESSABLE_ENTITY, why).with_code("contradicts-seat")
}

/// The refusal of a role the store does not hold, as the session's start answers it.
fn unknown(role: &str) -> Refused {
  Refused::new(StatusCode::UNPROCESSABLE_ENTITY, crate::agent_roles::unknown(role))
    .with_code("unknown-role")
}

/// Why a thrown-away session on a runner line cannot go out on the provider its start names, in one sentence:
/// a provider this build does not carry, or one the owner switched off; none where it can, and for a session on
/// the worker line, whose provider the backend judges.
pub async fn line_not_carried(
  ground: &crate::places::Ground,
  apart: &Apart,
) -> Result<Option<String>, Refused> {
  let Some(line) = apart.line.as_deref() else {
    return Ok(None);
  };
  let provider = apart.provider.as_str();
  if harness_providers::provider(provider).is_none() {
    return Ok(Some(format!(
      "{provider} is no provider this build carries, so the {line} line cannot go out on it"
    )));
  }

  if !crate::control::harness::provider_enabled(&ground.db, provider)
    .await
    .map_err(|why| Refused::new(StatusCode::INTERNAL_SERVER_ERROR, why.error))?
  {
    return Ok(Some(format!("{provider} is switched off, so the {line} line cannot go out on it")));
  }

  Ok(None)
}

/// Work a route answers with, carried to its end on a task of its own: a caller that lets go of the
/// request, or goes down while it waits, drops only its wait, never the work (docs/api.md, 「sessions」).
/// A panic in the work is the route's as it would have been.
pub async fn carried<T: std::marker::Send + 'static>(
  work: impl Future<Output = T> + std::marker::Send + 'static,
) -> T {
  match tokio::spawn(work).await {
    Ok(done) => done,
    Err(failed) => std::panic::resume_unwind(failed.into_panic()),
  }
}

/// One send into a session and carried until it ends, whether or not its sender still waits. A send
/// naming a key attaches to the send standing under it, or is answered with its end as kept; one cut by the
/// server's drain is answered so its caller sends again under the same key once the server stands
/// (docs/api.md, 「sessions」).
pub struct SessionSend;

impl Route for SessionSend {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/sessions/{sessionId}/messages";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let session = call.param("sessionId").unwrap_or_default().to_owned();
    let mut send = Send {
      session: SessionId(session.clone()),
      prompt: text(&body, "prompt")?.to_owned(),
      context: context_read(&body)?,
    };
    let asked = work_asked(&body)?;
    let ends_session = asked.ends_session == Some(true);

    // The run's program holds the variables of the supervisor it is run for: only the control token's holder runs
    // one for another supervisor.
    if asked.orderer.is_some() && !matches!(call.bearer(), super::Bearer::Control) {
      return Err(Refused::new(
        StatusCode::FORBIDDEN,
        "a send is run for a supervisor by the control token's holder alone",
      ));
    }

    let sessions = backend(&call)?;
    let ground = call.shared_ground();
    let key = send.context.key.clone();

    // A repeat of a keyed send is answered by the send standing under its key, or its end as kept, before
    // anything of the session is asked: the session of a send picked up at the start ends with that send.
    let fresh = match &key {
      Some(key) => match ground.send_keys.claim(&ground.db, &session, key).await {
        Claim::Kept(end) => return Ok(answer(StatusCode::CREATED, end.answer())),
        Claim::Standing(waiting) => return Ok(waited(&ground, Some(key), waiting).await),
        Claim::New(waiting) => Some(waiting),
      },
      None => None,
    };

    // A role's session lays its own road on the send; there is no worker scope to send one to.
    let scoped = match sessions.held_scope(&send.session).await {
      Ok((_, Scope::Worker)) => Err(retired(&session)),
      Ok((agent, Scope::Apart(mut apart))) if send.context.gate.is_none() => {
        // A slot's session names no seat in its scope; its slot does.
        apart.seat = crate::herdr_backend::send_seat(call.store(), &send.session, &apart)
          .await
          .map_err(Refused::failed)?;
        send.context.work =
          Some(work_of(call.store(), &call.ground().roots.data, &agent, &apart, asked).await?);
        Ok(())
      }
      _ => Ok(()),
    };

    if let Err(fault) = scoped {
      if let Some(key) = &key {
        ground.send_keys.settle(&session, key, Settled::Refused(fault.clone()));
      }

      return Ok(faulted(fault));
    }

    // The send is carried on a task of its own, so a sender that goes away, or the server's drain, drops only
    // the wait; a keyed send's end reaches every caller waiting on its key. The same task ends a session the send
    // asked to have ended.
    let sent = {
      let ground = ground.clone();
      let (session, key) = (session.clone(), key.clone());

      tokio::spawn(async move {
        let unsettled = key.map(|key| Unsettled {
          ground: ground.clone(),
          session: session.clone(),
          key,
          fault: None,
        });
        let target = send.session.clone();
        let sent = sessions.send(send).await;

        if let (Some(mut unsettled), Err(fault)) = (unsettled, &sent) {
          unsettled.fault = Some(fault.clone());
        }

        // A send refused as busy never entered the session, which is another send's.
        if ends_session
          && !matches!(&sent, Err(fault) if fault.kind == FaultKind::Busy)
          && let Err(why) = sessions.end(&target).await
        {
          eprintln!("{target}: the session its send asked to end was not ended: {}", why.message);
        }

        sent
      })
    };

    Ok(match fresh {
      Some(waiting) => waited(&ground, key.as_deref(), waiting).await,
      None => {
        tokio::select! {
          ended = sent => match ended {
            Ok(Ok(end)) => answer(StatusCode::CREATED, KeptEnd::of(&session, "", &end).answer()),
            Ok(Err(fault)) => faulted(fault),
            Err(failed) => std::panic::resume_unwind(failed.into_panic()),
          },
          () = ground.drain.begun() => stopping(None),
        }
      }
    })
  }
}

// A keyed send's key while its send is carried: the send's own end settles it as it is handed back, and what
// is left unsettled once the send is over — a refusal before the send began, or the send's task failing — is
// settled with that, so no caller waits on the key for ever.
struct Unsettled {
  ground: Arc<Ground>,
  session: String,
  key: String,
  fault: Option<Fault>,
}

impl Drop for Unsettled {
  fn drop(&mut self) {
    let fault = self.fault.take().unwrap_or_else(|| Fault {
      kind: FaultKind::Refused,
      message: format!("{}: the send failed before it ended", self.session),
    });

    // A send whose end was handed back holds its key no longer, so this settles nothing there.
    self.ground.send_keys.settle(&self.session, &self.key, Settled::Refused(fault));
  }
}

// A keyed send waited on until it settles, answered as its send is; or the server's drain, answered so the
// caller sends again under the key.
async fn waited(ground: &Ground, key: Option<&str>, waiting: Waiting) -> Response {
  tokio::select! {
    settled = waiting.settled() => match settled {
      Some(Settled::Ended(end)) => answer(StatusCode::CREATED, end.answer()),
      Some(Settled::Refused(fault)) => faulted(fault),
      // Let go of with no end only as the process goes: the send stays kept in flight for the next server.
      None => stopping(key),
    },
    () = ground.drain.begun() => stopping(key),
  }
}

// A send's wait cut by the server's drain: the send goes on, and the caller asks again under its key.
fn stopping(key: Option<&str>) -> Response {
  let retry = crate::drain::retry_after();
  let mut answered = answer(
    StatusCode::SERVICE_UNAVAILABLE,
    json!({
      "code": crate::drain::STOPPING,
      "error": "agency is stopping; the send goes on, and a repeat with the same key attaches to it",
      "key": key,
    }),
  );

  if let Ok(value) = axum::http::HeaderValue::from_str(&retry.to_string()) {
    answered.headers_mut().insert(axum::http::header::RETRY_AFTER, value);
  }

  answered
}

crate::moved!(SessionSend {
  id: "createSessionsMessages",
  summary: "Send a message into a session and be answered with its end.",
  params: [SESSION_ID_IN_PATH],
  body: SendAsk,
  answers: [201: SendEnd],
  codes: ["bad-request", "not-found", "session-busy", "stopping"],
});

/// Words pushed into the run a session is working, answered with what became of them.
pub struct SessionWords;

impl Route for SessionWords {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/sessions/{sessionId}/words";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());
    let words = text(&body, "words")?.to_owned();
    let files = files_named(&body)?;
    let answers = answers_named(&body)?;
    let now = now_named(&body)?;

    Ok(match backend(&call)?.push(&session, &words, &files, &answers, now).await {
      Ok(said) => answer(StatusCode::CREATED, json!({ "words": words, "said": said_word(said) })),
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionWords {
  id: "createSessionsWords",
  summary: "Push words into a session's working run.",
  params: [SESSION_ID_IN_PATH],
  body: SendWords,
  answers: [201: WordsTaken],
  codes: ["bad-request", "not-found", "no-run", "run-ended"],
});

/// The words pushed into a session's run that its program has not read.
pub struct SessionWordsUnread;

impl Route for SessionWordsUnread {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/sessions/{sessionId}/words";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());

    Ok(match backend(&call)?.unread(&session).await {
      Ok(said) => answer(StatusCode::OK, json!({ "run": said.run, "unread": said.messages })),
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionWordsUnread {
  id: "getSessionsWords",
  summary: "Read which words pushed into a session's working run its program has not read.",
  params: [SESSION_ID_IN_PATH],
  answers: [200: WordsUnread],
  codes: ["not-found", "no-run", "run-ended"],
});

/// Where a session's program opens one file of this machine.
pub struct SessionFilePlaced;

impl Route for SessionFilePlaced {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/sessions/{sessionId}/files";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());
    let path = text(&body, "path")?.to_owned();
    let usage = serde_json::from_value(body.get("use").cloned().unwrap_or_default())
      .map_err(|_| bad("use is read or write").with_field("use"))?;

    Ok(match backend(&call)?.place_file(&session, &path, usage).await {
      Ok(placed) => file_answer("path", placed),
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionFilePlaced {
  id: "createSessionsFiles",
  summary: "Say where a session's program opens a file of this machine, placing it on its node.",
  params: [SESSION_ID_IN_PATH],
  body: SessionFileAsk,
  answers: [200: SessionFilePlace],
  codes: ["bad-request", "not-found"],
});

/// What a session's program wrote where it opens one file of this machine.
pub struct SessionFileFetched;

impl Route for SessionFileFetched {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/sessions/{sessionId}/files";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());
    let path = call
      .query("path")
      .filter(|path| !path.is_empty())
      .ok_or_else(|| bad("path is required"))?;

    Ok(match backend(&call)?.fetch_file(&session, &path).await {
      Ok(fetched) => file_answer("text", fetched),
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionFileFetched {
  id: "getSessionsFiles",
  summary: "Read what a session's program wrote where it opens a file of this machine.",
  params: [SESSION_ID_IN_PATH, FILE_PATH_IN_QUERY],
  answers: [200: SessionFileText],
  codes: ["bad-request", "not-found"],
});

// What was asked of a session's file under `field`, null with why where it was not given.
fn file_answer(field: &str, given: Result<String, String>) -> Response {
  let (given, why) = match given {
    Ok(given) => (Some(given), None),
    Err(why) => (None, Some(why)),
  };

  answer(StatusCode::OK, json!({ field: given, "why": why }))
}

// The files pushed words hand over, as a send's context names them (docs/api.md, 「sessions」): none where the body
// names none.
fn files_named(body: &Value) -> Result<Vec<String>, Refused> {
  match body.get("files") {
    None | Some(Value::Null) => Ok(vec![]),
    Some(files) => serde_json::from_value(files.clone())
      .map_err(|_| bad("files, when named, is a list of paths").with_field("files")),
  }
}

// The numbers of the room messages pushed words carry: none where the body names none.
fn answers_named(body: &Value) -> Result<Vec<i64>, Refused> {
  match body.get("answers") {
    None | Some(Value::Null) => Ok(vec![]),
    Some(answers) => serde_json::from_value(answers.clone())
      .map_err(|_| bad("answers, when named, is a list of message numbers").with_field("answers")),
  }
}

// Whether the working program is to read pushed words at once: not where the body says nothing of it.
fn now_named(body: &Value) -> Result<bool, Refused> {
  match body.get("now") {
    None | Some(Value::Null) => Ok(false),
    Some(now) => now.as_bool().ok_or_else(|| bad("now, when named, is true or false").with_field("now")),
  }
}

fn said_word(said: Aside) -> &'static str {
  match said {
    Aside::Delivered => "delivered",
    Aside::Waiting => "waiting",
    Aside::Refused => "refused",
  }
}

/// A session's state, by its id; a worker's names what its next send on the model named would continue.
pub struct SessionState;

impl Route for SessionState {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/sessions/{sessionId}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let id = call.param("sessionId").unwrap_or_default().to_owned();
    let session = SessionId(id.clone());
    let model = call.query("model").filter(|model| !model.trim().is_empty());
    let backend = backend(&call)?;
    let (agent, scope) = match backend.held_scope(&session).await {
      Ok((_, Scope::Worker)) => return Ok(faulted(retired(&id))),
      Ok(held) => held,
      // A thrown-away session carrying a picked-up send stands until that send ends, and its state is read
      // by id meanwhile (docs/sessions.md, 「A restart hands the session over」).
      Err(fault) => match backend.carried_scope(&session) {
        Some((agent, apart)) => (agent, Scope::Apart(apart)),
        None => return Ok(faulted(fault)),
      },
    };

    Ok(match backend.read_state(&session, model.as_deref()).await {
      Ok(state) => {
        let started = agent_session::Session {
          id: SessionId(id.clone()),
          agent,
          scope,
        };
        let (holder, reason) = holder_of(call.store(), &id).await?;

        let read = folded(call.store(), member(&backend, &started, Some(&state), &json!({}))).await?;

        answer(StatusCode::OK, with_holder(read, holder, reason))
      }
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionState {
  id: "getSession",
  summary: "A session's state: provider, model, place, holder, why the prefix changed, its agent's tier and the fold ratio for its provider at that tier, and the send it carries now. A room's answers from its start, before its first send, at generation 0.",
  params: [SESSION_ID_IN_PATH],
  answers: [200: Session],
  codes: ["not-found"],
});

/// The block a session's answer is writing right now, as the model gateway counts it: read for a supervisor's
/// session by the program session it holds, 204 wherever none is to be read.
pub struct SessionStreaming;

impl Route for SessionStreaming {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/sessions/{sessionId}/streaming";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let id = call.param("sessionId").unwrap_or_default().to_owned();
    let none = || StatusCode::NO_CONTENT.into_response();
    let Ok((agent, _)) = backend(&call)?.held_scope(&SessionId(id)).await else {
      return Ok(none());
    };
    let Some(program) =
      crate::supervisors::named(call.store(), &agent).await?.and_then(|held| held.session_id)
    else {
      return Ok(none());
    };

    Ok(match crate::streaming::open_block(call.machine(), &program).await {
      Some(block) => answer(StatusCode::OK, block),
      None => none(),
    })
  }
}

crate::moved!(SessionStreaming {
  id: "getSessionStreaming",
  summary: "The block the session's answer is writing right now, as the model gateway counts it.",
  params: [SESSION_ID_IN_PATH],
  answers: [200: StreamingBlock, 204],
});

// Where a session's holder and the reason its prefix last changed are kept, by the session's id.
const HOLDER: &str = "session_holder:";

crate::room_key!(crate::rooms::RoomKey {
  prefix: HOLDER,
  mark: '@',
});

/// The holder a session's row names, and why its prefix last changed.
pub(crate) async fn holder_of(
  db: &impl sea_orm::ConnectionTrait,
  session: &str,
) -> Result<(Option<String>, Option<String>), Refused> {
  let Some(text) = crate::queue::settings::get(db, &format!("{HOLDER}{session}")).await? else {
    return Ok((None, None));
  };
  let read: Value = serde_json::from_str(&text).unwrap_or(Value::Null);

  Ok((
    read.get("holder").and_then(Value::as_str).map(str::to_owned),
    read.get("prefixChangeReason").and_then(Value::as_str).map(str::to_owned),
  ))
}

// The holder kept as the body gives it: a name written, a name cleared where null, and the field left
// alone where the body does not name it.
async fn keep_holder(
  db: &impl sea_orm::ConnectionTrait,
  session: &str,
  body: &Value,
) -> Result<(Option<String>, Option<String>), Refused> {
  let (mut holder, mut reason) = holder_of(db, session).await?;

  if let Some(given) = body.get("holder") {
    holder = given.as_str().map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned);
  }

  if let Some(given) = body.get("prefixChangeReason") {
    reason = given.as_str().map(str::trim).filter(|why| !why.is_empty()).map(str::to_owned);
  }

  let key = format!("{HOLDER}{session}");

  if holder.is_none() && reason.is_none() {
    crate::queue::settings::forget(db, &key).await?;
  } else {
    let kept = json!({ "holder": holder, "prefixChangeReason": reason });

    crate::queue::settings::set(db, &key, &kept.to_string()).await?;
  }

  Ok((holder, reason))
}

/// A session moved: a conversation's or a role's session's provider and model switched where the body names
/// them, or a role's kept session handed over to the holder the body names, the session kept for its role at
/// its path on its provider and model closed with its record, and the holder kept for the session's state.
pub struct SessionHandover;

impl Route for SessionHandover {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/sessions/{sessionId}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = call.param("sessionId").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let session = SessionId(id.clone());
    let backend = backend(&call)?;
    let (agent, scope) = match backend.held_scope(&session).await {
      Ok(held) => held,
      Err(fault) => return Ok(faulted(fault)),
    };

    // A conversation's and a role's session's provider and model move on the change route; every other
    // scope's stands on its row, and the worker scope is no session's (docs/api.md, 「sessions」).
    if matches!(scope, Scope::Worker) {
      return Ok(faulted(retired(&id)));
    }

    let options = body.get("options").cloned().unwrap_or(Value::Null);
    let given = |name: &str| {
      options
        .get(name)
        .or_else(|| body.get(name))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
    };
    let (provider, model) = (given("provider"), given("model"));

    // A role's kept session handed over: the session kept for its role at its path on its provider and model
    // closed with its record, and the holder the body names kept for the session's state.
    if let Scope::Apart(apart) = &scope
      && provider.is_none()
      && model.is_none()
      && body.get("holder").is_some()
    {
      // The job whose send last answered on it writes its handoff before the session goes (docs/sessions.md,
      // 「The handoff a job's session leaves」).
      if !call.ground().hooks.ask::<crate::job_listener::SessionHandedOver>(id.clone()).await {
        return Err(
          Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            format!("{id} is not handed over: the job pipeline did not answer"),
          )
          .with_code("job-pipeline-unanswered"),
        );
      }

      if let Some(role) = &apart.role {
        crate::apart_sessions::hand_over_key(call.store(), role, &apart.cwd, &apart.provider, &apart.model)
          .await
          .map_err(Refused::failed)?;
      }

      let (holder, reason) = keep_holder(call.store(), &id, &body).await?;
      let state = backend.read_state(&session, None).await.ok();
      let started = Session {
        id: session.clone(),
        agent,
        scope: scope.clone(),
      };
      let read = folded(call.store(), member(&backend, &started, state.as_ref(), &body)).await?;

      return Ok(answer(StatusCode::OK, with_holder(read, holder, reason)));
    }

    if provider.is_none() && model.is_none() {
      return Err(Refused::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        format!("{id} is switched by naming the provider or the model it moves to"),
      ));
    }

    Ok(match backend.switch(&session, provider.as_deref(), model.as_deref()).await {
      Ok(moved) => {
        let state = backend.read_state(&moved.id, None).await.ok();

        answer(
          StatusCode::OK,
          folded(call.store(), member(&backend, &moved, state.as_ref(), &body)).await?,
        )
      }
      Err(fault) => faulted(fault),
    })
  }
}

// A session's member with the holder its row keeps.
fn with_holder(member: Value, holder: Option<String>, reason: Option<String>) -> Value {
  let mut member = member;

  member["holder"] = json!(holder);
  member["prefixChangeReason"] = json!(reason);

  member
}

crate::moved!(SessionHandover {
  id: "changeSession",
  summary: "Hand a session over to another holder.",
  params: [SESSION_ID_IN_PATH],
  body: SessionChange,
  answers: [200: Session],
  codes: ["not-found", "job-pipeline-unanswered"],
});

/// The answer a body gives the question a session's run stands on, or why it does not read as one.
pub fn answer_read(body: &Value) -> Result<Answer, Refused> {
  let given = body.get("answer").ok_or_else(|| bad("answer is required"))?;

  serde_json::from_value(given.clone())
    .map_err(|why| bad(format!("answer.kind is allow, leave or refuse, with words for a refusal: {why}")))
}

/// The caller's answer to the question a session's run stands on.
pub struct SessionAnswer;

impl Route for SessionAnswer {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/sessions/{sessionId}/answers";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());
    let question = body
      .get("questionId")
      .or_else(|| body.get("question"))
      .and_then(Value::as_str)
      .ok_or_else(|| bad("questionId (a string) is required"))?
      .to_owned();
    let given = match body.get("answer") {
      Some(Value::String(word)) => match word.as_str() {
        "allow" => Answer::Allow,
        "leave" => Answer::Leave,
        "refuse" => Answer::Refuse { words: None },
        other => return Err(bad(format!("an answer is allow, leave or refuse, not {other}"))),
      },
      Some(_) => answer_read(&body)?,
      None => return Err(bad("answer is required")),
    };

    Ok(match backend(&call)?.answer(&session, &question, given).await {
      Ok(()) => answer(
        StatusCode::CREATED,
        json!({ "questionId": question, "answer": body.get("answer").cloned().unwrap_or(Value::Null) }),
      ),
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionAnswer {
  id: "createSessionsAnswers",
  summary: "Answer a question a send asked.",
  params: [SESSION_ID_IN_PATH],
  body: AnswerAsk,
  answers: [201: Answer],
  codes: ["not-found"],
});

/// What a session's run going now, or its last one, has written so far.
pub struct SessionOutput;

impl Route for SessionOutput {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/sessions/{sessionId}/output";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());

    Ok(match backend(&call)?.output(&session).await {
      Ok(output) => answer(StatusCode::OK, json!(output)),
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionOutput {
  id: "getSessionsOutput",
  summary: "What the session's current or last run has written so far.",
  params: [SESSION_ID_IN_PATH],
  answers: [200: RunOutput],
  codes: ["not-found"],
});

/// Whether a send has ended, asked with `ended` every `look` until it has or `bound` has passed.
pub async fn ended_within<Look, Looking>(mut ended: Look, bound: Duration, look: Duration) -> bool
where
  Look: FnMut() -> Looking,
  Looking: Future<Output = bool>,
{
  let began = tokio::time::Instant::now();

  loop {
    if ended().await {
      return true;
    }

    let waited = began.elapsed();

    if waited >= bound {
      return false;
    }

    tokio::time::sleep(look.min(bound - waited)).await;
  }
}

/// The interrupt's answer (docs/api.md, 「sessions」): a run that ended answered stopped, one still going
/// answered `202` running, with what it waits for, since the stop stands over it and its end comes as
/// `session.changed`.
pub fn interrupted(
  session: &SessionId,
  run: &str,
  ended: bool,
  waiting: Option<&agent_session::Waiting>,
) -> (StatusCode, Value) {
  let (status, state, outcome, waiting) = if ended {
    (StatusCode::OK, "interrupted", Value::from("stopped"), Value::Null)
  } else {
    (
      StatusCode::ACCEPTED,
      "running",
      Value::Null,
      waiting.and_then(|waiting| serde_json::to_value(waiting).ok()).unwrap_or(Value::Null),
    )
  };

  (
    status,
    json!({
      "run": run,
      "sessionId": session.0,
      "state": state,
      "waiting": waiting,
      "outcome": outcome,
      "ending": outcome,
    }),
  )
}

// The send standing under `key` in the session stopped by its own run, a send picked up across a restart among
// them, and waited on as the interrupt of a session is; the session's other sends are left going.
async fn interrupt_keyed(
  ground: Arc<Ground>,
  stops: Stops,
  session: SessionId,
  key: String,
) -> Result<Response, Refused> {
  let kept = crate::run_pickup::in_flight(&ground.db).await.map_err(Refused::failed)?;
  let named = kept.into_iter().find(|send| {
    send.session == session.0 && send.key.as_deref() == Some(key.as_str()) && send.job.is_none()
  });
  let Some(flight) = named else {
    let why = format!("no send stands under that key in {session}");

    return Ok(faulted(Fault {
      kind: FaultKind::NoRun,
      message: why,
    }));
  };

  stops.cancel(&flight.run).await?;

  let stop = &policy::run_stop::RUN_STOP;
  let ended = ended_within(
    || async { !ground.send_keys.holds(&session.0, &key) },
    Duration::from_millis(stop.interrupt_wait_ms),
    Duration::from_millis(stop.interrupt_look_ms),
  )
  .await;
  let (status, body) = interrupted(&session, &flight.run, ended, None);

  Ok(answer(status, body))
}

/// The run a session is carrying cut short: a stop stood over it, or only a cut where it is a job's still at work,
/// and the run waited on, up to the interrupt's bound, so the answer says whether it ended.
pub struct SessionInterrupt;

impl Route for SessionInterrupt {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/sessions/{sessionId}/interrupt";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());

    let asked = call.optional_body().await?;

    if let Some(key) = asked.get("key").and_then(Value::as_str) {
      return interrupt_keyed(call.ground_arc().clone(), call.stops(), session, key.to_owned()).await;
    }

    let backend = backend(&call)?;
    let run = backend.output(&session).await.ok().map(|output| output.run).unwrap_or_default();

    if let Err(fault) = backend.interrupt(&session).await {
      return Ok(faulted(fault));
    }

    let stop = &policy::run_stop::RUN_STOP;
    let read = || backend.output(&session);
    let ended = ended_within(
      || async { read().await.is_ok_and(|output| !output.running) },
      Duration::from_millis(stop.interrupt_wait_ms),
      Duration::from_millis(stop.interrupt_look_ms),
    )
    .await;
    // A run that ended between the last look and the bound is read once more, so the answer is as of now.
    let now = if ended { None } else { read().await.ok() };
    let ended = ended || now.as_ref().is_some_and(|output| !output.running);
    let waiting = now.as_ref().and_then(|output| output.waiting.as_ref());
    let run = now.as_ref().map_or(run, |output| output.run.clone());
    let (status, body) = interrupted(&session, &run, ended, waiting);

    Ok(answer(status, body))
  }
}

crate::moved!(SessionInterrupt {
  id: "createSessionsInterrupt",
  summary: "Interrupt the run a session is carrying, or the send standing under a key.",
  params: [SESSION_ID_IN_PATH],
  body: InterruptAsk,
  optional: true,
  answers: [200: RunInterrupted, 202: RunInterrupted],
  codes: ["not-found", "no-run", "run-ended"],
});

/// A session carried past its window as its provider declares.
pub struct SessionFold;

impl Route for SessionFold {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/sessions/{sessionId}/folds";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());
    let backend = backend(&call)?;

    if let Ok((_, Scope::Worker)) = backend.held_scope(&session).await {
      return Ok(faulted(retired(&session.0)));
    }

    Ok(match backend.fold(&session).await {
      Ok(()) => answer(StatusCode::CREATED, json!({ "sessionId": session.0, "at": crate::now_ms() })),
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionFold {
  id: "createSessionsFolds",
  summary: "Fold a session, compacting its context.",
  params: [SESSION_ID_IN_PATH],
  body: FoldAsk,
  answers: [201: Fold],
  codes: ["not-found"],
});

/// A live talk's first words, asked of the program beside its session.
pub struct SessionFirstWords;

impl Route for SessionFirstWords {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/sessions/{sessionId}/first-words";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());
    let backend = backend(&call)?;
    let body = call.body().await?;
    let asked: FirstWordsAsk = serde_json::from_value(body).map_err(|why| bad(why.to_string()))?;
    let within = Duration::from_millis(asked.within_ms);

    Ok(match backend.first_words(&session, asked.system, asked.prompt, within).await {
      Ok(said) => answer(
        StatusCode::OK,
        json!(FirstWords {
          text: said.text,
          why: said.why.map(|why| why.word().to_owned()),
          asked_at: said.asked_at,
          at: said.at,
        }),
      ),
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionFirstWords {
  id: "createSessionsFirstWords",
  summary: "Ask a live talk's first words of the program beside its session.",
  params: [SESSION_ID_IN_PATH],
  body: FirstWordsAsk,
  answers: [200: FirstWords],
  codes: ["not-found", "backend-refused"],
});

/// A live talk's session put to rest.
pub struct SessionRestAsk;

impl Route for SessionRestAsk {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/sessions/{sessionId}/rests";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());
    let backend = backend(&call)?;

    Ok(match backend.rest_session(&session).await {
      Ok(()) => answer(StatusCode::CREATED, json!({ "sessionId": session.0, "at": crate::now_ms() })),
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionRestAsk {
  id: "createSessionsRests",
  summary: "Put a live talk's session to rest: its program and workspace are taken down once the rest span has passed with no talk standing in the room again, the session kept.",
  params: [SESSION_ID_IN_PATH],
  answers: [201: SessionRest],
  codes: ["not-found", "session-busy", "backend-refused"],
});

/// A session ended and its program taken down.
pub struct SessionEnd;

impl Route for SessionEnd {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/sessions/{sessionId}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let session = SessionId(call.param("sessionId").unwrap_or_default().to_owned());
    let backend = backend(&call)?;

    if let Ok((_, Scope::Worker)) = backend.held_scope(&session).await {
      return Ok(faulted(retired(&session.0)));
    }

    Ok(match backend.end(&session).await {
      Ok(()) => StatusCode::NO_CONTENT.into_response(),
      Err(fault) => faulted(fault),
    })
  }
}

crate::moved!(SessionEnd {
  id: "deleteSession",
  summary: "End a session, or clear a room's session.",
  params: [SESSION_ID_IN_PATH],
  answers: [204],
  codes: ["not-found"],
});
