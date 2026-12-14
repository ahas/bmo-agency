//! The role agent tools (docs/tools.md, 「The role agent tools」): a session that is none of the owner's supervisors
//! is refused before agency is asked; each entry asks its `/role-agents` or `/providers` route with the control
//! token, a change carrying the named fields alone; a refusal is answered with agency's status, code and sentence
//! and the step past it. The manifest is held to the tool, and each input schema to the type the tool reads.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use agents_tool::{
  AddAgent, AddProvider, CAPABILITY, ENTRIES, ListAgents, NAMESPACE, NamedAgent, NamedProvider,
  NoArguments, SetAgent, SetProvider, call_with, full_name,
};
use axum::extract::RawQuery;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::{Json, Router};
use schemars::JsonSchema;
use serde_json::{Value, json};
use tool_call::{Control, Session};

/// One request the stand-in was asked: its method, its path, its query, its body and its `Authorization`.
type Asked = Arc<Mutex<Vec<(Method, String, String, Value, String)>>>;

fn agent(name: &str) -> Value {
  json!({ "name": name, "label": null, "role": "coder", "enabled": true, "carries": false, "fallbacks": [] })
}

fn provider(name: &str) -> Value {
  json!({ "name": name, "builtIn": false, "road": "registered", "protocol": "openai", "enabled": true })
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

        asked.lock().unwrap().push((
          method.clone(),
          uri.path().to_owned(),
          query.unwrap_or_default(),
          body.clone(),
          authorization.unwrap_or_default().to_owned(),
        ));

        match (method.as_str(), uri.path()) {
          ("GET", "/role-agents") => (StatusCode::OK, Json(json!({ "items": [agent("coder-01")] }))),
          ("GET", "/role-agents/coder-01") => (StatusCode::OK, Json(agent("coder-01"))),
          ("POST", "/role-agents") if body["label"] == "taken" => (
            StatusCode::CONFLICT,
            Json(json!({ "code": "label-taken", "error": "coder-01 is shown by that label" })),
          ),
          ("POST", "/role-agents") => (StatusCode::CREATED, Json(agent(body["name"].as_str().unwrap()))),
          ("PATCH", "/role-agents/coder-01") => (StatusCode::OK, Json(agent("coder-01"))),
          ("DELETE", "/role-agents/coder-01") => (StatusCode::NO_CONTENT, Json(Value::Null)),
          ("DELETE", "/role-agents/busy") => (
            StatusCode::CONFLICT,
            Json(json!({ "code": "conflict", "error": "busy carries a run now." })),
          ),
          ("GET", "/providers") => (StatusCode::OK, Json(json!([provider("lab-engine")]))),
          ("POST", "/providers") if body["name"] == "deepseek" => (
            StatusCode::CONFLICT,
            Json(
              json!({ "code": "provider-name-taken", "error": "A provider is already named deepseek." }),
            ),
          ),
          ("POST", "/providers") => (StatusCode::CREATED, Json(provider(body["name"].as_str().unwrap()))),
          ("PATCH", "/providers/lab-engine") => (StatusCode::OK, Json(provider("lab-engine"))),
          ("PATCH", "/providers/deepseek") => (
            StatusCode::CONFLICT,
            Json(json!({ "code": "built-in", "error": "A built-in provider takes enabled alone." })),
          ),
          ("DELETE", "/providers/lab-engine") => (StatusCode::NO_CONTENT, Json(Value::Null)),
          ("DELETE", "/providers/named") => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "code": "bad-request", "field": "models", "error": "coder-01 names m." })),
          ),
          _ => (
            StatusCode::NOT_FOUND,
            Json(json!({ "code": "not-found", "error": "No agent is named so" })),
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
    token: "control".to_owned(),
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
// owner or use the console's roles section"
#[tokio::test]
async fn a_session_that_is_none_of_the_owner_s_supervisors_is_refused_before_agency_is_asked() {
  let asked = Asked::default();
  let control = agency(asked.clone()).await;
  let unheld = Session {
    capabilities: [CAPABILITY.to_owned()].into(),
    ..Session::default()
  };

  for session in [owners(&["jobs.file"]), unheld] {
    let refused = text(&call_with(&control, &session, &full_name("role_agent_list"), json!({})).await);

    assert!(refused.contains("\"isError\":true"), "{refused}");
    assert!(
      refused.contains("ask the owner") && refused.contains("console's roles section"),
      "{refused}"
    );

    let provider = text(&call_with(&control, &session, &full_name("provider_remove"), json!({})).await);

    assert!(provider.contains("\"isError\":true"), "{provider}");
    assert!(
      provider.contains("manage the providers") && provider.contains("ask the owner"),
      "a provider entry is refused in its own words: {provider}"
    );
  }

  assert!(asked.lock().unwrap().is_empty(), "agency was not asked");
}

// "each entry asks its route with the control token; a change carries the named fields alone; a refusal carries
// agency's status, code and sentence and the step past it"
#[tokio::test]
async fn each_entry_asks_its_route_and_a_refusal_names_the_step_past_it() {
  let asked = Asked::default();
  let control = agency(asked.clone()).await;
  let owner = owners(&[CAPABILITY]);
  let call = |entry: &'static str, arguments: Value| {
    let (control, owner) = (&control, &owner);

    async move { text(&call_with(control, owner, &full_name(entry), arguments).await) }
  };

  let listed = call("role_agent_list", json!({ "role": "coder" })).await;

  assert!(listed.contains("coder-01") && !listed.contains("isError\":true"), "{listed}");

  let shown = call("role_agent_show", json!({ "name": "coder-01" })).await;

  assert!(shown.contains("coder-01") && !shown.contains("items"), "{shown}");

  let missing = call("role_agent_show", json!({ "name": "nobody" })).await;

  assert!(missing.contains("404") && missing.contains("not-found"), "{missing}");
  assert!(missing.contains("role_agent_list"), "the step past it: {missing}");

  let fields = json!({ "label": "Coder (fast)", "provider": "codex", "model": "m" });
  let added =
    call("role_agent_add", json!({ "role": "coder", "name": "coder-02", "fields": fields })).await;

  assert!(added.contains("coder-02") && !added.contains("isError\":true"), "{added}");

  let taken = call("role_agent_add", json!({ "role": "coder", "fields": { "label": "taken" } })).await;

  assert!(
    taken.contains("409") && taken.contains("label-taken") && taken.contains("next"),
    "{taken}"
  );

  let set = call("role_agent_set", json!({ "name": "coder-01", "fields": { "enabled": false } })).await;

  assert!(set.contains("coder-01") && !set.contains("isError\":true"), "{set}");

  let renamed = call("role_agent_set", json!({ "name": "coder-01", "fields": { "name": "other" } })).await;

  assert!(renamed.contains("isError\":true") && renamed.contains("label"), "{renamed}");

  let removed = call("role_agent_remove", json!({ "name": "coder-01" })).await;

  assert!(removed.contains("removed") && !removed.contains("isError\":true"), "{removed}");

  let busy = call("role_agent_remove", json!({ "name": "busy" })).await;

  assert!(
    busy.contains("409") && busy.contains("carries a run") && busy.contains("enabled"),
    "{busy}"
  );

  let misfit = call("role_agent_set", json!({ "name": "coder-01" })).await;

  assert!(misfit.contains("not the shape this tool takes"), "{misfit}");

  let other = text(&call_with(&control, &owner, "bmo/role_agent_list", json!({})).await);

  assert!(other.contains("holds no entry bmo/role_agent_list"), "{other}");

  let asked = asked.lock().unwrap();
  let routes: Vec<(String, &str)> =
    asked.iter().map(|(method, path, ..)| (method.to_string(), path.as_str())).collect();

  assert_eq!(
    routes,
    [
      ("GET".to_owned(), "/role-agents"),
      ("GET".to_owned(), "/role-agents/coder-01"),
      ("GET".to_owned(), "/role-agents/nobody"),
      ("POST".to_owned(), "/role-agents"),
      ("POST".to_owned(), "/role-agents"),
      ("PATCH".to_owned(), "/role-agents/coder-01"),
      ("DELETE".to_owned(), "/role-agents/coder-01"),
      ("DELETE".to_owned(), "/role-agents/busy"),
    ]
  );
  assert!(asked.iter().all(|asked| asked.4 == "Bearer control"), "{asked:?}");
  assert_eq!(asked[0].2, "role=coder");
  assert_eq!(
    asked[3].3,
    json!({ "role": "coder", "name": "coder-02", "label": "Coder (fast)", "provider": "codex", "model": "m" })
  );
  assert_eq!(asked[5].3, json!({ "enabled": false }), "a change carries the named fields alone");
}

// "the provider entries ask the `/providers` routes: the add with the whole form as the call gives it, the change
// with the named fields alone; a removal answers the name removed; a refusal carries the field it names"
#[tokio::test]
async fn each_provider_entry_asks_its_route_with_the_form_the_call_gives() {
  let asked = Asked::default();
  let control = agency(asked.clone()).await;
  let owner = owners(&[CAPABILITY]);
  let call = |entry: &'static str, arguments: Value| {
    let (control, owner) = (&control, &owner);

    async move { text(&call_with(control, owner, &full_name(entry), arguments).await) }
  };

  let listed = call("provider_list", Value::Null).await;

  assert!(listed.contains("lab-engine") && !listed.contains("isError\":true"), "{listed}");

  let form = json!({
    "name": "lab-engine",
    "protocol": "openai",
    "keyFile": null,
    "addresses": [{ "node": "a", "url": "https://engine.example/v1/chat/completions", "mostRuns": 4 }],
    "models": ["m", { "key": "n", "model": "n-1", "contextTokens": 131072, "thinking": true }],
  });
  let added = call("provider_add", form.clone()).await;

  assert!(added.contains("lab-engine") && !added.contains("isError\":true"), "{added}");

  let taken = call(
    "provider_add",
    json!({ "name": "deepseek", "protocol": "anthropic", "addresses": [], "models": [] }),
  )
  .await;

  assert!(taken.contains("409") && taken.contains("provider_list"), "the step past it: {taken}");

  let misfit = call(
    "provider_add",
    json!({ "name": "x", "protocol": "grpc", "addresses": [], "models": [] }),
  )
  .await;

  assert!(misfit.contains("not the shape this tool takes"), "{misfit}");

  let fields = json!({ "keyFile": null, "addresses": [{ "node": "b", "url": "https://engine.example/v1/chat/completions", "mostRuns": null }] });
  let set = call("provider_set", json!({ "name": "lab-engine", "fields": fields.clone() })).await;

  assert!(set.contains("lab-engine") && !set.contains("isError\":true"), "{set}");

  let built_in = call("provider_set", json!({ "name": "deepseek", "fields": { "label": "D" } })).await;

  assert!(built_in.contains("built-in") && built_in.contains("`enabled` alone"), "{built_in}");

  let renamed = call("provider_set", json!({ "name": "lab-engine", "fields": { "name": "other" } })).await;

  assert!(renamed.contains("isError\":true") && renamed.contains("label"), "{renamed}");

  let removed = call("provider_remove", json!({ "name": "lab-engine" })).await;

  assert!(removed.contains("removed") && !removed.contains("isError\":true"), "{removed}");

  let named = call("provider_remove", json!({ "name": "named" })).await;

  assert!(named.contains("400") && named.contains("\\\"field\\\":\\\"models\\\""), "{named}");

  let missing = call("provider_remove", json!({ "name": "nobody" })).await;

  assert!(missing.contains("404") && missing.contains("agency/provider_list"), "{missing}");

  let asked = asked.lock().unwrap();
  let routes: Vec<(String, &str)> =
    asked.iter().map(|(method, path, ..)| (method.to_string(), path.as_str())).collect();

  assert_eq!(
    routes,
    [
      ("GET".to_owned(), "/providers"),
      ("POST".to_owned(), "/providers"),
      ("POST".to_owned(), "/providers"),
      ("PATCH".to_owned(), "/providers/lab-engine"),
      ("PATCH".to_owned(), "/providers/deepseek"),
      ("DELETE".to_owned(), "/providers/lab-engine"),
      ("DELETE".to_owned(), "/providers/named"),
      ("DELETE".to_owned(), "/providers/nobody"),
    ]
  );
  assert!(asked.iter().all(|asked| asked.4 == "Bearer control"), "{asked:?}");
  assert_eq!(asked[1].3, form, "the form goes as the call gives it, a field left out left out");
  assert_eq!(asked[3].3, fields, "a change carries the named fields alone, a null among them");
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
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools").join("agents");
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
      matches!(entry.name, "role_agent_remove" | "provider_remove").then_some(true),
      "{}",
      entry.name
    );
  }

  let file = |name: &str| -> Value {
    serde_json::from_str(&std::fs::read_to_string(folder.join(name)).unwrap()).unwrap()
  };

  for (name, schema) in [
    ("role_agent_list.json", generated::<ListAgents>()),
    ("role_agent_show.json", generated::<NamedAgent>()),
    ("role_agent_add.json", generated::<AddAgent>()),
    ("role_agent_set.json", generated::<SetAgent>()),
    ("role_agent_remove.json", generated::<NamedAgent>()),
    ("provider_list.json", generated::<NoArguments>()),
    ("provider_add.json", generated::<AddProvider>()),
    ("provider_set.json", generated::<SetProvider>()),
    ("provider_remove.json", generated::<NamedProvider>()),
  ] {
    let (properties, required) = shape(&file(name));
    let (typed, typed_required) = shape(&schema);

    assert_eq!(properties, typed, "{name} declares the properties its type reads");
    assert!(required.is_subset(&typed_required), "{name} requires only what its type requires");
    assert_eq!(file(name)["additionalProperties"], json!(false), "{name}");
  }
}
