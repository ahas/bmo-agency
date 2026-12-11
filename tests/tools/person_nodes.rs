//! The person-node tools (docs/tools.md, 「The person-node tools」): a session that is none of the owner's supervisors
//! is refused before agency is asked; each entry asks the `/person-nodes` routes with the control token, an add
//! refused where the record stands and a change where none does, a change carrying every mark with the unnamed ones
//! kept; a refusal is answered with agency's status, code and sentence and the step past it. The manifest is held to
//! the tool, and each input schema to the type the tool reads.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::extract::RawQuery;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::{Json, Router};
use person_nodes_tool::{
  AddRecord, CAPABILITY, ENTRIES, ListRecords, NAMESPACE, NamedRecord, SetRecord, call_with, full_name,
};
use schemars::JsonSchema;
use serde_json::{Value, json};
use tool_call::{Control, Session};

/// One request the stand-in was asked: its method, its path, its query, its body and its `Authorization`.
type Asked = Arc<Mutex<Vec<(Method, String, String, Value, String)>>>;

// The records the stand-in lists: account 7 co-owns pc-7, and account 8 stands on its own machine.
fn records() -> Value {
  json!({ "items": [
    { "ownerAccount": "7", "node": "pc-7", "own": false, "coOwned": true, "default": false, "setAt": 1, "linked": true },
    { "ownerAccount": "8", "node": "u8", "own": true, "coOwned": false, "default": true, "setAt": 2, "linked": false },
  ], "more": false })
}

async fn agency(asked: Asked) -> Control {
  let app = Router::new().fallback(
    move |method: Method,
          uri: axum::http::Uri,
          RawQuery(query): RawQuery,
          headers: HeaderMap,
          body: String| {
      let asked = asked.clone();

      async move {
        let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let authorization = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok());
        let query = query.unwrap_or_default();

        asked.lock().unwrap().push((
          method.clone(),
          uri.path().to_owned(),
          query.clone(),
          body.clone(),
          authorization.unwrap_or_default().to_owned(),
        ));

        match (method.as_str(), uri.path(), query.as_str()) {
          ("GET", "/person-nodes", _) => (StatusCode::OK, Json(records())),
          ("PUT", "/person-nodes/7", _) if body["node"] == "taken" => (
            StatusCode::CONFLICT,
            Json(json!({ "code": "node-taken", "error": "taken is account 8's node" })),
          ),
          ("PUT", "/person-nodes/7", _) => {
            let mut answered = body.clone();

            answered["ownerAccount"] = json!("7");
            (StatusCode::OK, Json(answered))
          }
          ("DELETE", "/person-nodes/7", "node=pc-7") => (StatusCode::NO_CONTENT, Json(Value::Null)),
          _ => (
            StatusCode::NOT_FOUND,
            Json(json!({ "code": "not-found", "error": "account 7 has no node" })),
          ),
        }
      }
    },
  );
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  Control {
    port,
    token: Some("control".to_owned()),
    old_token: None,
  }
}

fn text(answer: &tool_call::Answer) -> String {
  serde_json::to_string(answer).unwrap()
}

fn owners(capabilities: &[&str]) -> Session {
  Session {
    holder_name: "keeper".to_owned(),
    capabilities: capabilities.iter().map(|capability| (*capability).to_owned()).collect(),
    ..Session::default()
  }
}

// "only the owner's supervisors call them; every other session is refused before agency is asked, told to ask the
// owner or use the console's node screen"
#[tokio::test]
async fn a_session_that_is_none_of_the_owner_s_supervisors_is_refused_before_agency_is_asked() {
  let asked = Asked::default();
  let control = agency(asked.clone()).await;
  let unheld = Session {
    capabilities: [CAPABILITY.to_owned()].into(),
    ..Session::default()
  };

  for session in [owners(&["agents.manage"]), unheld] {
    let refused = text(&call_with(&control, &session, &full_name("person_node_list"), json!({})).await);

    assert!(refused.contains("\"isError\":true"), "{refused}");
    assert!(
      refused.contains("ask the owner") && refused.contains("console's node screen"),
      "{refused}"
    );
  }

  assert!(asked.lock().unwrap().is_empty(), "agency was not asked");
}

// "the listing keeps the account named; the show picks one record; an add asks the PUT with every mark, false where
// left out, and is refused where the record stands; a change is refused where none stands or where it names no mark,
// and carries the unnamed marks as they stand; a removal names its one node; a refusal names the step past it"
#[tokio::test]
async fn each_entry_asks_its_route_and_a_refusal_names_the_step_past_it() {
  let asked = Asked::default();
  let control = agency(asked.clone()).await;
  let owner = owners(&[CAPABILITY]);
  let call = |entry: &'static str, arguments: Value| {
    let (control, owner) = (&control, &owner);

    async move { text(&call_with(control, owner, &full_name(entry), arguments).await) }
  };

  let listed = call("person_node_list", json!({ "account": "7" })).await;

  assert!(listed.contains("pc-7") && !listed.contains("u8"), "{listed}");

  let shown = call("person_node_show", json!({ "account": "8", "node": "u8" })).await;

  assert!(shown.contains("u8") && !shown.contains("items"), "{shown}");

  let missing = call("person_node_show", json!({ "account": "7", "node": "u8" })).await;

  assert!(missing.contains("404") && missing.contains("not-found"), "{missing}");
  assert!(missing.contains("person_node_list"), "the step past it: {missing}");

  let standing = call("person_node_add", json!({ "account": "7", "node": "pc-7", "own": true })).await;

  assert!(standing.contains("record-stands") && standing.contains("person_node_set"), "{standing}");

  let added = call("person_node_add", json!({ "account": "7", "node": "pc-9", "default": true })).await;

  assert!(added.contains("pc-9") && !added.contains("isError\":true"), "{added}");

  let taken = call("person_node_add", json!({ "account": "7", "node": "taken" })).await;

  assert!(
    taken.contains("409") && taken.contains("node-taken") && taken.contains("co-owned"),
    "{taken}"
  );

  let unset = call("person_node_set", json!({ "account": "7", "node": "pc-9", "own": true })).await;

  assert!(unset.contains("not-found") && unset.contains("person_node_add"), "{unset}");

  let set = call("person_node_set", json!({ "account": "7", "node": "pc-7", "default": true })).await;

  assert!(set.contains("pc-7") && !set.contains("isError\":true"), "{set}");

  let unnamed = call("person_node_set", json!({ "account": "7", "node": "pc-7" })).await;

  assert!(unnamed.contains("at least one of"), "{unnamed}");

  let removed = call("person_node_remove", json!({ "account": "7", "node": "pc-7" })).await;

  assert!(removed.contains("removed") && !removed.contains("isError\":true"), "{removed}");

  let gone = call("person_node_remove", json!({ "account": "7", "node": "pc-9" })).await;

  assert!(gone.contains("404") && gone.contains("person_node_list"), "{gone}");

  for (entry, arguments) in [
    ("person_node_remove", json!({ "account": "7", "node": " " })),
    ("person_node_show", json!({ "account": "u7", "node": "pc-7" })),
  ] {
    let refused = call(entry, arguments).await;

    assert!(refused.contains("isError\":true") && refused.contains("person_node_list"), "{refused}");
  }

  let asked = asked.lock().unwrap();
  let routes: Vec<(String, &str, &str)> = asked
    .iter()
    .map(|(method, path, query, ..)| (method.to_string(), path.as_str(), query.as_str()))
    .collect();
  let get = ("GET".to_owned(), "/person-nodes", "");
  let put = ("PUT".to_owned(), "/person-nodes/7", "");

  assert_eq!(
    routes,
    [
      get.clone(),
      get.clone(),
      get.clone(),
      get.clone(),
      get.clone(),
      put.clone(),
      get.clone(),
      put.clone(),
      get.clone(),
      get.clone(),
      put,
      ("DELETE".to_owned(), "/person-nodes/7", "node=pc-7"),
      ("DELETE".to_owned(), "/person-nodes/7", "node=pc-9"),
    ],
    "an add on a standing record, a change on a missing one and a call out of shape ask no change"
  );
  assert!(asked.iter().all(|asked| asked.4 == "Bearer control"), "{asked:?}");
  assert_eq!(asked[5].3, json!({ "node": "pc-9", "own": false, "coOwned": false, "default": true }));
  assert_eq!(
    asked[10].3,
    json!({ "node": "pc-7", "own": false, "coOwned": true, "default": true }),
    "a change carries the marks it does not name as the record holds them"
  );
}

// The property names a schema declares, and those it requires.
fn shape(schema: &Value) -> (BTreeSet<String>, BTreeSet<String>) {
  let names = |value: &Value| -> BTreeSet<String> {
    value.as_object().map(|object| object.keys().cloned().collect()).unwrap_or_default()
  };
  let required = schema["required"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|name| name.as_str().map(str::to_owned))
    .collect();

  (names(&schema["properties"]), required)
}

fn generated<T: JsonSchema>() -> Value {
  schemars::SchemaGenerator::default().into_root_schema_for::<T>().to_value()
}

#[test]
fn the_manifest_declares_each_entry_as_the_tool_answers_it_and_each_schema_is_its_type_s() {
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools").join("person-nodes");
  let manifest: toml::Value =
    toml::from_str(&std::fs::read_to_string(folder.join("tool.toml")).unwrap()).unwrap();
  let entries = manifest["entry"].as_array().unwrap();

  assert_eq!(entries.len(), ENTRIES.len());
  assert!(
    policy::person_nodes::PERSON_NODES
      .administrator_capabilities
      .iter()
      .any(|held| held == CAPABILITY),
    "the owner's supervisors' records hold the capability the entries declare"
  );

  for (declared, entry) in entries.iter().zip(ENTRIES) {
    assert_eq!(declared["namespace"].as_str(), Some(NAMESPACE));
    assert_eq!(declared["name"].as_str(), Some(entry.name));
    assert_eq!(declared["title"].as_str(), Some(entry.title));
    assert_eq!(declared["description"].as_str(), Some(entry.description));
    assert_eq!(declared["input"].as_str(), Some(entry.input));
    assert_eq!(
      declared["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one.as_str().unwrap())
        .collect::<Vec<_>>(),
      [CAPABILITY]
    );
    assert_eq!(
      declared.get("hints").and_then(|hints| hints["destructive"].as_bool()),
      (entry.name == "person_node_remove").then_some(true),
      "{}",
      entry.name
    );
  }

  let file = |name: &str| -> Value {
    serde_json::from_str(&std::fs::read_to_string(folder.join(name)).unwrap()).unwrap()
  };

  for (name, schema) in [
    ("person_node_list.json", generated::<ListRecords>()),
    ("person_node_show.json", generated::<NamedRecord>()),
    ("person_node_add.json", generated::<AddRecord>()),
    ("person_node_set.json", generated::<SetRecord>()),
    ("person_node_remove.json", generated::<NamedRecord>()),
  ] {
    let (properties, required) = shape(&file(name));
    let (typed, typed_required) = shape(&schema);

    assert_eq!(properties, typed, "{name} declares the properties its type reads");
    assert!(required.is_subset(&typed_required), "{name} requires only what its type requires");
    assert_eq!(file(name)["additionalProperties"], json!(false), "{name}");
  }
}
