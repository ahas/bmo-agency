//! A tool called under a worker session of a job's run, asked of the front by a caller outside agency's process.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use bmo_agency_client::{AgencyClient, ToolCallAsk};
use serde_json::{Map, Value, json};

use agency_server::control::{Front, router};

use crate::support::access::TOKEN;
use crate::support::grounds::seeded_with;
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

#[derive(Default)]
struct Kept {
  issued: Vec<Value>,
  called: Vec<(String, Value)>,
  revoked: Vec<String>,
}

// A tool host that issues the token `run-token` for each record and answers a call of `fails/broken` as refused and
// any other as a text result, keeping what it was asked.
fn tool_host(socket: &std::path::Path) -> Arc<Mutex<Kept>> {
  let kept = Arc::new(Mutex::new(Kept::default()));
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let (issuing, calling, revoking) = (kept.clone(), kept.clone(), kept.clone());
  let app = axum::Router::new()
    .route(
      "/tool-sessions",
      axum::routing::post(move |axum::Json(mut record): axum::Json<Value>| {
        let issuing = issuing.clone();

        async move {
          issuing.lock().unwrap().issued.push(record.clone());
          record["token"] = json!("run-token");
          record["createdAt"] = json!(1);
          record["expiresAt"] = Value::Null;

          (StatusCode::CREATED, axum::Json(record))
        }
      }),
    )
    .route(
      "/tool-calls",
      axum::routing::post(move |headers: HeaderMap, axum::Json(ask): axum::Json<Value>| {
        let calling = calling.clone();

        async move {
          let bearer =
            headers.get("authorization").and_then(|value| value.to_str().ok()).unwrap_or_default();

          calling.lock().unwrap().called.push((bearer.to_owned(), ask.clone()));

          if ask["namespace"] == "fails" {
            return (
              StatusCode::FORBIDDEN,
              axum::Json(json!({ "error": "this session may not call it", "code": "forbidden" })),
            );
          }

          (
            StatusCode::OK,
            axum::Json(json!({
              "namespace": ask["namespace"],
              "name": ask["name"],
              "result": { "content": [{ "type": "text", "text": "done" }], "isError": false },
              "spentMs": 3,
            })),
          )
        }
      }),
    )
    .route(
      "/tool-sessions/{token}",
      axum::routing::delete(move |Path(token): Path<String>| {
        let revoking = revoking.clone();

        async move {
          revoking.lock().unwrap().revoked.push(token);

          StatusCode::NO_CONTENT
        }
      }),
    );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  kept
}

async fn client_over(
  scratch: &Scratch,
  home: &std::path::Path,
  socket: &std::path::Path,
) -> (AgencyClient, Stub) {
  let more = BTreeMap::from([
    ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
  ]);
  let ground = Arc::new(seeded_with(scratch.db(), home, &more).await);
  let stub = Stub::on(scratch.db(), &home.join("data")).await;
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (AgencyClient::new(&format!("http://127.0.0.1:{port}"), TOKEN).unwrap(), stub)
}

fn ask(namespace: &str) -> ToolCallAsk {
  ToolCallAsk {
    agent: "pipeline-worker".into(),
    role: "coder".into(),
    checkout: "/tmp/checkout".into(),
    run: "job-77".into(),
    namespace: namespace.into(),
    name: "broken".into(),
    input: Map::from_iter([("path".to_owned(), json!("a.txt"))]),
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_is_called_under_a_worker_session_issued_for_the_run_and_taken_back() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let host = tool_host(&socket);
  let (client, _stub) = client_over(&scratch, home.path(), &socket).await;
  let called = client.create_tool_calls(&ask("files")).await.unwrap();

  assert_eq!((called.namespace.as_str(), called.name.as_str()), ("files", "broken"));
  assert_eq!(called.result.content, vec![json!({ "type": "text", "text": "done" })]);
  assert_eq!(called.result.is_error, Some(false));

  let kept = host.lock().unwrap();
  let record = kept.issued.last().expect("a record was issued");

  assert_eq!(record["labels"]["line"], json!("worker"));
  assert_eq!(record["labels"]["role"], json!("coder"));
  assert_eq!(record["labels"]["checkout"], json!("/tmp/checkout"));
  assert_eq!(record["variables"]["BMO_RUN_NAME"], json!("job-77"));
  assert_eq!(record["variables"]["BMO_TURN_AGENT"], json!("pipeline-worker"));
  assert_eq!(record["variables"]["BMO_TURN_ROLE"], json!("coder"));
  assert_eq!(
    kept.called,
    vec![(
      "Bearer run-token".to_owned(),
      json!({ "namespace": "files", "name": "broken", "input": { "path": "a.txt" } })
    )],
    "the call is made under the issued token and no other"
  );
  assert_eq!(kept.revoked, vec!["run-token".to_owned()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_the_tool_host_refuses_is_refused_as_it_said_and_the_session_is_taken_back() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let host = tool_host(&socket);
  let (client, _stub) = client_over(&scratch, home.path(), &socket).await;
  let refused = client.create_tool_calls(&ask("fails")).await.unwrap_err();

  assert!(refused.to_string().contains("this session may not call it"), "{refused}");
  assert_eq!(host.lock().unwrap().revoked, vec!["run-token".to_owned()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_missing_what_names_its_run_is_refused() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let host = tool_host(&socket);
  let (client, _stub) = client_over(&scratch, home.path(), &socket).await;
  let mut nameless = ask("files");

  nameless.run = " ".into();

  let refused = client.create_tool_calls(&nameless).await.unwrap_err();

  assert!(refused.to_string().contains("run is required"), "{refused}");
  assert!(host.lock().unwrap().issued.is_empty(), "no session was issued for it");
}
