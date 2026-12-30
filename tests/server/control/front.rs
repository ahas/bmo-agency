//! The front's routes: each answered once, the session contract's and the boundary's own among them, and the
//! document made from what each says of itself.

use std::collections::BTreeSet;

use agency_server::control::{
  Call, Moved, Refused, Route, linked_routes, moved_routes, route_faults, route_name,
};
use agency_server::described;
use agency_server::openapi::{document, openapi};
use axum::http::{Method, StatusCode};
use axum::response::Response;
use serde_json::{Value, json};

// Routes no front registers: each is only handed to `document`.
struct Probe;
struct Retold;

impl Route for Probe {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/probe/{roomId}";

  async fn answer(&self, _call: Call) -> Result<Response, Refused> {
    Err(Refused::new(StatusCode::NOT_IMPLEMENTED, "a probe"))
  }
}

impl Route for Retold {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/gate-kinds";

  async fn answer(&self, _call: Call) -> Result<Response, Refused> {
    Err(Refused::new(StatusCode::NOT_IMPLEMENTED, "a probe"))
  }
}

static PROBE: Moved = Moved(
  &Probe,
  module_path!(),
  Some(described!(
    id: "probeRoom",
    summary: "A probe.",
    params: [ROOM_ID_IN_PATH, Param { name: "since", place: "query", required: false, kind: "integer", description: "" }],
    body: RoomMoveAsk,
    answers: [200: EventPage + stream, 204],
    codes: ["not-found"],
  )),
);

static RETOLD: Moved = Moved(
  &Retold,
  module_path!(),
  Some(
    described!(id: "listGateKinds", tag: "retold", summary: "Said again.", answers: [200: GateKindPage]),
  ),
);

fn committed() -> Value {
  let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/openapi.json"))
    .expect("the document is committed");

  serde_json::from_str(&text).expect("the document is JSON")
}

#[test]
fn every_route_is_answered_once() {
  assert_eq!(route_faults(), Vec::<String>::new());
}

#[test]
fn every_route_of_the_service_says_what_it_is() {
  let table: Vec<String> = agency_server::openapi::operations()
    .map(|operation| format!("{} {}", operation.method, operation.path))
    .collect();
  let unsaid: Vec<String> = linked_routes()
    .filter(|Moved(_, _, described)| described.is_none())
    .map(|Moved(route, ..)| route_name(&route.method(), route.path()))
    .filter(|route| !table.contains(route))
    .collect();

  assert_eq!(unsaid, Vec::<String>::new());
  assert!(moved_routes().next().is_some());
}

#[test]
fn a_route_s_own_description_is_written_over_the_table_s() {
  let made = document(&committed(), &[&PROBE, &RETOLD]);
  let probe = &made["paths"]["/probe/{roomId}"]["put"];

  assert_eq!(
    (&probe["operationId"], &probe["tags"], &probe["x-codes"]),
    (&json!("probeRoom"), &json!(["probe"]), &json!(["unauthorized", "not-found"]))
  );
  assert_eq!(probe["parameters"][0]["name"], "roomId");
  assert_eq!(
    probe["requestBody"]["content"]["application/json"]["schema"]["$ref"],
    "#/components/schemas/RoomMoveAsk"
  );
  assert_eq!(probe["responses"]["200"]["content"].as_object().map(|content| content.len()), Some(2));
  assert_eq!(probe["responses"]["204"], json!({ "description": "Answered." }));
  assert_eq!(made["paths"]["/gate-kinds"]["get"]["summary"], "Said again.");
  assert_eq!(made["tags"].as_array().unwrap().last(), Some(&json!({ "name": "retold" })));
}

#[test]
fn the_order_routes_were_linked_in_changes_nothing() {
  let one = document(&committed(), &[&PROBE, &RETOLD]);
  let other = document(&committed(), &[&RETOLD, &PROBE]);

  assert_eq!(one.to_string(), other.to_string());
}

#[test]
fn a_route_only_the_committed_document_holds_stays_with_what_it_refers_to() {
  let mut held = committed();

  held["paths"]["/elsewhere"] = json!({ "get": {
    "tags": ["elsewhere"],
    "responses": {
      "200": { "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Elsewhere" } } } },
      "404": { "$ref": "#/components/responses/NotElsewhere" },
    },
  } });
  held["components"]["schemas"]["Elsewhere"] =
    json!({ "items": { "$ref": "#/components/schemas/Nested" } });
  held["components"]["schemas"]["Nested"] = json!({ "type": "string" });
  held["components"]["schemas"]["Unreferred"] = json!({ "type": "string" });
  held["components"]["responses"]["NotElsewhere"] = json!({ "description": "not-elsewhere" });

  let made = document(&held, &[]);

  assert_eq!(made["paths"]["/elsewhere"], held["paths"]["/elsewhere"]);
  for at in [
    "/components/schemas/Elsewhere",
    "/components/schemas/Nested",
    "/components/responses/NotElsewhere",
  ] {
    assert_eq!(made.pointer(at), held.pointer(at), "{at}");
  }
  assert_eq!(made.pointer("/components/schemas/Unreferred"), None);
}

#[test]
fn each_path_s_names_are_its_path_parameters() {
  let made = openapi();

  for (path, methods) in made["paths"].as_object().unwrap() {
    let named: BTreeSet<&str> = path
      .split('{')
      .skip(1)
      .filter_map(|part| part.split_once('}'))
      .map(|(name, _)| name.trim_start_matches('*'))
      .collect();

    for (method, stated) in methods.as_object().unwrap() {
      let taken: BTreeSet<&str> = stated["parameters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|parameter| parameter["in"] == "path")
        .filter_map(|parameter| parameter["name"].as_str())
        .collect();

      assert_eq!(taken, named, "{method} {path}");
    }
  }
}

#[test]
fn the_committed_document_is_what_the_code_generates() {
  let committed = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/openapi.json"))
    .expect("the document is committed");

  assert_eq!(committed, agency_server::openapi::openapi_json());
}

#[test]
fn the_harness_plugin_lists_exactly_the_document_s_tools() {
  let listed: Vec<&str> =
    agency_server::mcp::tools(Some("chat-agent")).iter().map(|tool| tool.name).collect();
  let document = agency_server::openapi::openapi();
  let stated: Vec<&str> = document["x-tools"]
    .as_array()
    .expect("the document states its tools")
    .iter()
    .map(|tool| tool["name"].as_str().expect("a tool has a name"))
    .collect();

  assert_eq!(
    listed,
    [
      "file_item",
      "rewrite_item",
      "stop_job",
      "move_job",
      "review_job",
      "close_overrun",
      "agent_road_add",
      "agent_road_set",
      "agent_road_remove",
      "agent_road_move",
      "supervisor_account_list",
      "supervisor_account_add",
      "supervisor_account_set",
      "supervisor_account_remove",
      "assign_worker",
      "release_worker",
      "run_job"
    ]
  );
  assert_eq!(listed, stated);
}
