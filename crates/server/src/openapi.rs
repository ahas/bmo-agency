//! The agency's OpenAPI document, `docs/openapi.json`: made from what each route says of itself where it
//! registers, with what the committed document holds of the routes not linked into this binary.

use std::collections::{BTreeMap, BTreeSet};

use bmo_agency_client::*;
use schemars::Schema;
use schemars::generate::{SchemaGenerator, SchemaSettings};
use serde_json::{Map, Value, json};

mod committed;
mod described;
mod operations;
pub mod params;
mod schemas;
pub mod wire;

pub use described::{Answered, Described, Typed, schema_of};

use crate::control::{Moved, linked_routes};
use committed::{carry_referred, in_order};
use params::*;
use schemas::schema;

/// The document the repository keeps.
const COMMITTED: &str = include_str!("../../../docs/openapi.json");

/// One parameter of an operation.
pub struct Param {
  pub name: &'static str,
  pub place: &'static str,
  pub required: bool,
  pub kind: &'static str,
  pub description: &'static str,
}

/// One operation of the document.
pub struct Operation {
  pub method: &'static str,
  pub path: &'static str,
  pub id: &'static str,
  pub tag: &'static str,
  pub summary: &'static str,
  pub params: &'static [Param],
  /// The request body's type, where the route takes one.
  pub body: Option<&'static str>,
  /// Each success answer: its status, its JSON type where it gives JSON, and whether it streams.
  pub answers: &'static [(u16, Option<&'static str>, bool)],
  /// The codes beside `unauthorized` the route can answer.
  pub codes: &'static [&'static str],
}

const PREFIX_CHECKS: &[Operation] = &[
  Operation {
    method: "POST",
    path: "/prefix-checks",
    id: "makePrefixChecks",
    tag: "prefix-checks",
    summary: "Which of these files are in a worker's session prefix.",
    params: &[],
    body: Some("PrefixCheckAsk"),
    answers: &[(200, Some("PrefixCheck"), false)],
    codes: &[],
  },
  Operation {
    method: "GET",
    path: "/room-holdings/{roomId}",
    id: "getRoomHolding",
    tag: "room-holdings",
    summary: "What the agency holds of a room.",
    params: &[ROOM_ID_IN_PATH],
    body: None,
    answers: &[(200, Some("RoomHolding"), false)],
    codes: &["not-found"],
  },
  Operation {
    method: "DELETE",
    path: "/room-holdings/{roomId}",
    id: "deleteRoomHolding",
    tag: "room-holdings",
    summary: "Let a room's data go; dryRun says what would go.",
    params: &[
      ROOM_ID_IN_PATH,
      Param {
        name: "dryRun",
        place: "query",
        required: false,
        kind: "boolean",
        description: "",
      },
    ],
    body: None,
    answers: &[(204, None, false)],
    codes: &["not-found"],
  },
  Operation {
    method: "POST",
    path: "/room-moves",
    id: "makeRoomMove",
    tag: "room-holdings",
    summary: "Move what names a room to another room's number, its messages' numbers with it.",
    params: &[],
    body: Some("RoomMoveAsk"),
    answers: &[(200, Some("RoomMoved"), false)],
    codes: &["bad-request", "conflict"],
  },
];

const GATE_KINDS_AND_TRANSLATIONS: &[Operation] = &[
  Operation {
    method: "GET",
    path: "/gate-kinds",
    id: "listGateKinds",
    tag: "gate-kinds",
    summary: "The gate kinds and the order the gate declared them in.",
    params: &[],
    body: None,
    answers: &[(200, Some("GateKindPage"), false)],
    codes: &[],
  },
  Operation {
    method: "PUT",
    path: "/gate-kinds",
    id: "putGateKinds",
    tag: "gate-kinds",
    summary: "The gate declares its kinds and their order, over the declaration standing.",
    params: &[],
    body: Some("GateKindDeclaration"),
    answers: &[(200, Some("GateKindPage"), false)],
    codes: &["bad-request"],
  },
  Operation {
    method: "POST",
    path: "/github/deliveries",
    id: "createGithubDeliveries",
    tag: "pull-request-reviews",
    summary: "One GitHub delivery of a pull request event, checked against the webhook secret and acted on after the answer.",
    params: &[],
    body: Some("GithubEvent"),
    answers: &[(202, Some("GithubDeliveryTaken"), false)],
    codes: &["bad-signature", "no-webhook-secret"],
  },
  Operation {
    method: "GET",
    path: "/agent-functions",
    id: "getAgentFunctions",
    tag: "agent-functions",
    summary: "Every feature an agent is picked for, and how each stands.",
    params: &[],
    body: None,
    answers: &[(200, Some("AgentFunctionList"), false)],
    codes: &["forbidden"],
  },
  Operation {
    method: "PUT",
    path: "/agent-functions/{name}",
    id: "putAgentFunctions",
    tag: "agent-functions",
    summary: "The agent of one feature picked, switched off or left to the default.",
    params: &[FUNCTION_IN_PATH],
    body: Some("AgentFunctionChange"),
    answers: &[(200, Some("AgentFunction"), false)],
    codes: &["forbidden", "not-found", "bad-request", "unknown-agent"],
  },
  Operation {
    method: "POST",
    path: "/agent-answers",
    id: "createAgentAnswers",
    tag: "agent-answers",
    summary: "One OpenAI chat completion answered by the agent its model `agent:<name>` names, on its roads.",
    params: &[],
    body: Some("Value"),
    answers: &[(200, Some("Value"), false)],
    codes: &[
      "bad-request",
      "text-only",
      "function-off",
      "unknown-agent",
      "agent-off",
      "no-road",
      "road-closed",
      "no-answer",
    ],
  },
  Operation {
    method: "GET",
    path: "/agent-answers/{name}",
    id: "getAgentAnswers",
    tag: "agent-answers",
    summary: "The provider and model the agent of a name would answer on now, or why none would.",
    params: &[AGENT_ASKED_IN_PATH],
    body: None,
    answers: &[(200, Some("Value"), false)],
    codes: &["function-off", "unknown-agent", "agent-off", "no-road", "road-closed"],
  },
  Operation {
    method: "POST",
    path: "/translation-runs",
    id: "createTranslationRuns",
    tag: "translations",
    summary: "Translate one text on the translator runner's road, answered whole.",
    params: &[],
    body: Some("TranslationRunAsk"),
    answers: &[(200, Some("TranslationRun"), false)],
    codes: &["bad-request", "no-login-open", "too-large", "no-answer"],
  },
  Operation {
    method: "POST",
    path: "/greeting-runs",
    id: "createGreetingRuns",
    tag: "greetings",
    summary: "One sentence a supervisor about to be registered would greet with, on the road and persona named.",
    params: &[],
    body: Some("GreetingRunAsk"),
    answers: &[(200, Some("GreetingRun"), false)],
    codes: &["bad-request", "forbidden", "not-found", "no-login-open", "no-answer"],
  },
];

/// Every operation in groups, in the order the document lists them.
const OPERATION_GROUPS: &[&[Operation]] = &[
  operations::sessions::SESSIONS,
  operations::executions::EXECUTIONS,
  operations::pool::RESERVATIONS,
  operations::providers::PROVIDERS,
  operations::jobs::ITEM_FILINGS,
  operations::pipelines::PIPELINES,
  operations::jobs::JOB_MOVES,
  operations::accounts::ACCOUNTS,
  operations::nodes::WORKERS_DEFINITION,
  PREFIX_CHECKS,
  operations::jobs::ASSIGNMENTS,
  GATE_KINDS_AND_TRANSLATIONS,
  operations::supervisors::SUPERVISORS,
  operations::roles::ROLES,
  operations::nodes::REPOSITORIES_AND_NODES,
  operations::catalogue::CATALOGUE,
  operations::installed_items::INSTALLED_ITEMS,
  operations::nodes::NODE_REACH,
  operations::pool::SLOTS,
  operations::providers::PROVIDER_MODELS,
];

/// Every operation, in the order the document lists them.
pub fn operations() -> impl Iterator<Item = &'static Operation> {
  OPERATION_GROUPS.iter().flat_map(|group| group.iter())
}

/// The events the agency publishes.
pub const EVENTS: [&str; 37] = [
  "supervisor.changed",
  "role.changed",
  "session.created",
  "session.changed",
  "session.folded",
  "session.deleted",
  "question.created",
  "run.created",
  "run.changed",
  "run.stopped",
  "execution.changed",
  "slot-request.changed",
  "reservation.changed",
  "repository.changed",
  "repository.deleted",
  "worker.changed",
  "prompt-document.changed",
  "document-move.created",
  "overtime-request.created",
  "overtime-request.changed",
  "rest.changed",
  "account.changed",
  "usage.changed",
  "road.changed",
  "launch-room.changed",
  "supervisor-reset.created",
  "place.changed",
  "assignment.created",
  "assignment.changed",
  "job.created",
  "job.changed",
  "job.ended",
  "job.moment",
  "road-walked",
  "supply.changed",
  "background-work.created",
  "background-work.ended",
];

/// The upstreams this service reaches, through what each repository publishes.
const CALLS: [&str; 8] = [
  "brain",
  "agency/machines",
  "agency/cards",
  "receiver/speech",
  "pocket",
  "testbed",
  "gate",
  "chat",
];

const DESCRIPTION: &str = "The agency's agents, their sessions, sends and runs, the executions on the agent host, \
  the co-worker pool and places, providers, models, tiers and roads, accounts and rest, supervisors and workers, \
  worker assignments, and the jobs it runs. A job is an item run on a worker for the harness that holds the \
  item: the harness asks for a worker with POST /assignments, then hands the item's content and its lease over \
  with POST /jobs. The run's progress, questions and outcome are its own events and fields, which the \
  harness reads and carries into the job service, where it reports and closes the item; words appended to the \
  item reach the run as the harness sends them into the job's session. As a job ends, the agency gives its \
  lease back to the job service and queues its report in the room through the receiver's instruction route. Everything it remembers or runs on is an upstream it reaches through what \
  that upstream publishes. It serves only its own nouns: a run with a fixed prompt is an ordinary session \
  started with POST /sessions and the run's prompt document, and that session calls the upstreams it needs \
  through their own MCP servers; no route or tool of the agency forwards to them. It calls no \
  downstream; gate and receiver register at its hook points. It stays one service.";

const ENTRY: &str = "A harness holding an item asks for a worker with agency_assign_worker, hands the item and \
  its lease over with agency_run_job, and reads the job's progress and outcome from the job's events and \
  fields.";

/// What a status and a kebab-case code come to.
fn status_of(code: &str) -> u16 {
  match code {
    "bad-request"
    | "account-or-name"
    | "agent-unknown"
    | "item-ids-unsaid"
    | "item-ids-not-numbers"
    | "too-many-items"
    | "unknown-query"
    | "pipeline-invalid" => 400,
    "unauthorized" => 401,
    "forbidden" => 403,
    "no-route" | "not-found" | "no-job" | "unknown-session" | "unknown-repository" | "unknown-worker"
    | "unknown-account" | "unknown-supply" | "unknown-source" | "unknown-member" | "not-supplied"
    | "unknown-model" | "no-recommendation" | "no-output" | "no-running-job" | "no-pipeline"
    | "no-work-check" | "no-lines" | "no-overrun" => 404,
    "not-the-sender"
    | "personal-apps-withheld"
    | "permission-withheld"
    | "scope-withheld"
    | "other-company"
    | "install-withheld"
    | "not-offered"
    | "own-agents-withheld"
    | "road-choice-withheld"
    | "instructions-withheld"
    | "agent-extensions-withheld"
    | "personal-local-ai-withheld"
    | "removal-withheld"
    | "repository-blocked"
    | "review-refused"
    | "declared-fixed"
    | "declaration-locked"
    | "own-roles-withheld"
    | "role-off" => 403,
    "conflict"
    | "confirmation-mismatch"
    | "built-in"
    | "provider-name-taken"
    | "name-taken"
    | "room-bound"
    | "voice-not-ready"
    | "no-speech"
    | "label-taken"
    | "too-many-roles"
    | "role-needed"
    | "not-peak-resting"
    | "node-taken"
    | "seeded"
    | "running"
    | "not-listening"
    | "stage-passed"
    | "fix-already-filed"
    | "no-seats"
    | "no-run"
    | "session-busy"
    | "run-working"
    | "worker-on-node"
    | "agent-busy"
    | "node-not-attached"
    | "no-runner"
    | "no-older-version"
    | "withdrawn"
    | "awaiting-approval"
    | "locked"
    | "too-many-agents"
    | "too-many-sources"
    | "agent-added-meanwhile"
    | "changed-meanwhile"
    | "road-not-supplied"
    | "supplied-agent"
    | "secret-missing"
    | "installed-copy"
    | "line-takes-none"
    | "node-not-ready"
    | "login-elsewhere"
    | "no-pc"
    | "no-port"
    | "no-cli"
    | "no-tools"
    | "pipeline-exists"
    | "default-pipeline"
    | "pipeline-in-use"
    | "work-check-exists"
    | "checks-failed"
    | "place-use-off"
    | "repository-moved"
    | "recalled" => 409,
    "gone" | "run-ended" => 410,
    "too-large" => 413,
    "failed" | "checkout-not-made" | "members-unwritten" => 500,
    "upstream-failed"
    | "runner-unreached"
    | "pane-unread"
    | "job-service-unreached"
    | "tool-host-unreached"
    | "review-unavailable" => 502,
    "not-ready"
    | "no-login-open"
    | "no-word-road"
    | "stopping"
    | "members-unread"
    | "checks-unread"
    | "job-pipeline-unanswered"
    | "tool-host-unread"
    | "apps-unread" => 503,
    _ => 422,
  }
}

/// What the response of one code is called.
fn response_name(code: &str) -> String {
  code
    .split('-')
    .map(|part| {
      let mut letters = part.chars();
      letters
        .next()
        .map(|first| first.to_uppercase().collect::<String>() + letters.as_str())
        .unwrap_or_default()
    })
    .collect()
}

/// The answer of every failure, in the common error shape, with this code.
fn answered(code: &str) -> Value {
  json!({
    "description": code,
    "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Error" } } },
  })
}

/// One parameter as the document states it.
fn parameter(param: &Param) -> Value {
  json!({
    "name": param.name,
    "in": param.place,
    "required": param.required,
    "schema": { "type": param.kind, "description": param.description },
  })
}

// Where a type's schema comes from: a name of the old table's, or the type a route names.
#[derive(Clone, Copy)]
enum Shape {
  Named(&'static str),
  Made(Typed),
}

impl Shape {
  fn schema(self, generator: &mut SchemaGenerator) -> Schema {
    match self {
      Self::Named(name) => schema(generator, name),
      Self::Made(made) => made(generator),
    }
  }
}

// One operation to be written, from whichever says it.
struct Stated {
  id: &'static str,
  tag: &'static str,
  summary: &'static str,
  params: &'static [Param],
  body: Option<Shape>,
  answers: Vec<(u16, Option<Shape>, bool)>,
  codes: &'static [&'static str],
}

impl From<&'static Operation> for Stated {
  fn from(operation: &'static Operation) -> Self {
    Self {
      id: operation.id,
      tag: operation.tag,
      summary: operation.summary,
      params: operation.params,
      body: operation.body.map(Shape::Named),
      answers: operation
        .answers
        .iter()
        .map(|&(status, body, stream)| (status, body.map(Shape::Named), stream))
        .collect(),
      codes: operation.codes,
    }
  }
}

impl Stated {
  fn of(path: &'static str, said: &'static Described) -> Self {
    Self {
      id: said.id,
      tag: said.tag.unwrap_or_else(|| path.split('/').nth(1).unwrap_or_default()),
      summary: said.summary,
      params: said.params,
      body: said.body.map(Shape::Made),
      answers: said
        .answers
        .iter()
        .map(|one| (one.status, one.body.map(Shape::Made), one.stream))
        .collect(),
      codes: said.codes,
    }
  }

  fn written(&self, generator: &mut SchemaGenerator) -> Value {
    let parameters: Vec<Value> = self.params.iter().map(parameter).collect();
    let mut answers: Map<String, Value> = Map::new();

    for &(status, body, stream) in &self.answers {
      let mut content = Map::new();
      if stream {
        content.insert(
          "text/event-stream".into(),
          json!({ "schema": { "$ref": "#/components/schemas/Event" } }),
        );
      }
      if let Some(shape) = body {
        content.insert("application/json".into(), json!({ "schema": shape.schema(generator) }));
      }
      let mut answer = json!({ "description": "Answered." });
      if !content.is_empty() {
        answer["content"] = Value::Object(content);
      }
      answers.insert(status.to_string(), answer);
    }

    let mut codes = vec!["unauthorized"];
    codes.extend(self.codes.iter().copied());
    for code in &codes {
      answers.entry(status_of(code).to_string()).or_insert_with(|| {
        json!({
          "$ref": format!("#/components/responses/{}", response_name(code)),
        })
      });
    }

    let mut written = json!({
      "operationId": self.id,
      "tags": [self.tag],
      "summary": self.summary,
      "responses": answers,
      "x-codes": codes,
    });
    if !parameters.is_empty() {
      written["parameters"] = Value::Array(parameters);
    }
    if let Some(shape) = self.body {
      written["requestBody"] = json!({
        "required": true,
        "content": { "application/json": { "schema": shape.schema(generator) } },
      });
    }

    written
  }
}

// Every operation said, by path and lowercase method; what a route says of itself stands over the old table.
fn said(routes: &[&'static Moved]) -> BTreeMap<(String, String), Stated> {
  let table = operations().map(|operation| {
    ((operation.path.to_owned(), operation.method.to_lowercase()), Stated::from(operation))
  });
  let own = routes.iter().copied().filter_map(|Moved(route, _, described)| {
    let said = described.as_ref()?;
    let key = (route.path().to_owned(), route.method().as_str().to_lowercase());

    Some((key, Stated::of(route.path(), said)))
  });

  table.chain(own).collect()
}

// The paths, those said written afresh and the others as the committed document has them, and those others.
fn paths(
  committed: &Value,
  mut said: BTreeMap<(String, String), Stated>,
  generator: &mut SchemaGenerator,
) -> (Map<String, Value>, Vec<Value>) {
  let held: Vec<(&String, &String, &Value)> = committed["paths"]
    .as_object()
    .into_iter()
    .flatten()
    .flat_map(|(path, methods)| {
      methods
        .as_object()
        .into_iter()
        .flatten()
        .map(move |(method, stated)| (path, method, stated))
    })
    .collect();
  let mut paths: Map<String, Value> = Map::new();
  let mut kept = Vec::new();

  // Written in the committed document's order, the new ones by name after: two types of one name would
  // otherwise be numbered by the order routes were linked in.
  for (path, method, stated) in held {
    let written = match said.remove(&(path.clone(), method.clone())) {
      Some(said) => said.written(generator),
      None => {
        kept.push(stated.clone());
        stated.clone()
      }
    };
    paths.entry(path.clone()).or_insert_with(|| json!({}))[method] = written;
  }
  for ((path, method), new) in said {
    paths.entry(path).or_insert_with(|| json!({}))[method] = new.written(generator);
  }

  (in_order(&committed["paths"], paths), kept)
}

// The tags the paths are filed under, in the committed document's order, new ones by name after.
fn tags(committed: &Value, paths: &Map<String, Value>) -> Vec<Value> {
  let used: BTreeSet<&str> = paths
    .values()
    .filter_map(Value::as_object)
    .flat_map(Map::values)
    .filter_map(|stated| stated["tags"][0].as_str())
    .collect();
  let mut tags: Vec<&str> = committed["tags"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|tag| tag["name"].as_str())
    .filter(|tag| used.contains(tag))
    .collect();
  let new: Vec<&str> = used.into_iter().filter(|tag| !tags.contains(tag)).collect();

  tags.extend(new);
  tags.iter().map(|tag| json!({ "name": tag })).collect()
}

// The harness plugin's tools as the client lists them, each with the schemas of what the MCP server's tool
// reads and answers.
fn tools(generator: &mut SchemaGenerator) -> Vec<Value> {
  let served = crate::mcp::tools(Some("openapi"));

  TOOLS
    .iter()
    .map(|tool| {
      let served = served
        .iter()
        .find(|served| served.name == tool.name)
        .expect("the MCP server serves every tool");

      json!({
        "name": tool.name,
        "description": tool.description,
        "input": served.input_named(generator),
        "output": served.output(generator),
        "route": tool.route,
      })
    })
    .collect()
}

/// The agency's OpenAPI document.
pub fn openapi() -> Value {
  let committed = serde_json::from_str(COMMITTED).expect("the committed document is JSON");

  document(&committed, &linked_routes().collect::<Vec<_>>())
}

/// The document of `routes`, over what `committed` holds of every other route.
pub fn document(committed: &Value, routes: &[&'static Moved]) -> Value {
  let mut generator = SchemaSettings::draft2020_12()
    .for_serialize()
    .with(|settings| {
      settings.definitions_path = "/components/schemas".into();
      settings.meta_schema = None;
    })
    .into_generator();

  // The error shape every failure is answered in.
  let _ = generator.subschema_for::<ApiError>();

  let said = said(routes);
  let codes: BTreeSet<&str> = said
    .values()
    .flat_map(|said| said.codes.iter().copied())
    .chain(["unauthorized"])
    .collect();
  let mut responses: Map<String, Value> =
    codes.into_iter().map(|code| (response_name(code), answered(code))).collect();
  let (paths, kept) = paths(committed, said, &mut generator);
  let tools = tools(&mut generator);
  let mut schemas = generator.take_definitions(true);

  carry_referred(&kept, "responses", committed, &mut responses);
  carry_referred(&kept, "schemas", committed, &mut schemas);

  json!({
    "openapi": "3.1.0",
    "info": {
      "title": "bmo-agency",
      "version": env!("CARGO_PKG_VERSION"),
      "description": DESCRIPTION,
    },
    "servers": [{ "url": "/", "description": "the agency service" }],
    "security": [{ "bearer": [] }],
    "x-layer": "downstream",
    "x-stage": 5,
    "x-calls": CALLS,
    "x-harness": { "plugin": "bmo-agency", "mcp": "bmo-agency mcp", "entry": ENTRY },
    "x-events": EVENTS.as_slice(),
    "tags": tags(committed, &paths),
    "paths": paths,
    "components": {
      "schemas": in_order(&committed["components"]["schemas"], schemas),
      "responses": in_order(&committed["components"]["responses"], responses),
      "securitySchemes": {
        "bearer": {
          "type": "http",
          "scheme": "bearer",
          "description": "The agency's token, from the caller's own configuration, or a unit's own key on a route the account service's relations give that unit; on a route a run calls for itself, the session token the tool host issued the run's program.",
        },
      },
    },
    "x-tools": tools,
    "webhooks": {
      "send-submitting": {
        "post": {
          "summary": "The send-submitting hook point, called at the URL registered for it.",
          "requestBody": { "content": { "application/json": { "schema": {} } } },
          "responses": { "200": { "description": "the downstream's answer" } },
        },
      },
    },
    "x-removed": REMOVED.iter().map(|(what, why)| json!({ "what": what, "why": why })).collect::<Vec<_>>(),
    "x-moved-out": MOVED_OUT.iter().map(|(what, to)| json!({ "what": what, "to": to })).collect::<Vec<_>>(),
  })
}

/// The document as the repository keeps it: two-space indented JSON with a closing newline.
pub fn openapi_json() -> String {
  let mut text = serde_json::to_string_pretty(&openapi()).expect("a JSON value always renders");
  text.push('\n');
  text
}

/// What the redesign took out of this service.
const REMOVED: &[(&str, &str)] = &[
  (
    "webhook session-folding",
    "the brain no longer registers hooks; the agency calls the brain's client",
  ),
  (
    "webhook agent-resetting",
    "the brain no longer registers hooks; the agency calls the brain's client",
  ),
  (
    "webhook agent-removed",
    "the brain no longer registers hooks; the agency calls the brain's client",
  ),
  (
    "webhook agent-fencing",
    "the brain no longer registers hooks; the agency calls the brain's client",
  ),
  (
    "webhook agent-folder-locating",
    "the brain no longer registers hooks; the agency calls the brain's client",
  ),
  (
    "webhook agent-book-starting",
    "the brain no longer registers hooks; the agency calls the brain's client",
  ),
  (
    "webhook agent-work-restoring",
    "the brain no longer registers hooks; the agency calls the brain's client",
  ),
  (
    "hook registrations open-items and worker-words of the job service",
    "the harness holding an item hears of work by a job subscription and hands the item to the agency",
  ),
  (
    "the agency's job client and its lease taking",
    "a harness takes the lease and hands the item's content to POST /jobs; the job service and the agency never call each other",
  ),
  (
    "the routes GET and POST /digests, GET and POST /searches, GET /searches/{searchId}, GET and PATCH /research-settings, and the tools browse, remote_browser, research_branch, unread_pages, song and news_due",
    "each only wrapped a call into an upstream its caller reaches directly",
  ),
  ("word-chain procedure document", "the word chain is retired"),
  ("word-chain mention among the agent documents", "the word chain is retired"),
  (
    "the chat's procedure documents, the procedures tool that served them as resources, and the platform's operations rulebook",
    "a queue notice says its next step, and a tool's manual and its server's skill are handed with its first call in a session",
  ),
  (
    "the routes GET, PUT and DELETE /session-summaries/{agentName} and GET /session-summaries/{agentName}/task, the webhook session-summarising, and the hand-over's note and thread",
    "no session summary is kept anywhere: a session going away writes its own handoff note, and no summary of it is made",
  ),
  (
    "the address of a repository's worker session, a role's start naming no slot, and the road fields provider, model, mapping, workKey and tier on a send",
    "a run in a repository is a role's session started on the slot its sender was let in on, and a send goes out on its session's road",
  ),
  (
    "the agent kind and role recollector, the session scope editor with a send's run parts (run, parent, agent, chatId, step, steps, workdir, desk, registration), the work keys digest, people-digest and people-standing, the supervisor setting recollectorModel and the agent's recollectorRegistration",
    "no recollector stands: every agent of the chat kind writes its own long-term memory into its brain as it reads",
  ),
];

/// What left this service for the sessions that now do it.
const MOVED_OUT: &[(&str, &str)] = &[
  (
    "digests, searches and research settings",
    "ordinary sessions started with POST /sessions and the instructions their caller hands in, calling the upstreams through their own MCP servers",
  ),
  (
    "browse, remote_browser, research_branch, unread_pages, song and news_due",
    "the tools of the upstreams the session calls, or a seat of the co-worker pool",
  ),
  ("word-chain procedure", "retired with the word chain"),
];
