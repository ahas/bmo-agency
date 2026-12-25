//! What a supervisor of one room never holds (docs/supervisors.md, 「A supervisor of one room」): the shell and
//! file tools whatever its limit names, and the entries through which it would reach past its room.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use agency_server::places::Ground;
use agency_server::supervisor_limits::Limits;
use serde_json::{Value, json};

use crate::support::grounds::seeded_with;
use crate::support::rows;
use crate::support::scratch::Scratch;

const ENTRIES: [(&str, &str); 7] = [
  ("agency", "file_item"),
  ("bmo", "queue_list"),
  ("bmo", "relay"),
  ("bmo", "room"),
  ("bmo", "say"),
  ("bmo", "todo_show"),
  ("unit", "reach_out"),
];

// A tool host standing in on `socket` that lists the entries above where it `lists` them, and keeps every record
// it is asked to issue.
fn tool_host(socket: &Path, lists: bool) -> Arc<Mutex<Vec<Value>>> {
  use axum::extract::Path as Named;
  use axum::routing::{get, post};

  let issued = Arc::new(Mutex::new(Vec::new()));
  let kept = issued.clone();
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let mut app = axum::Router::new().route(
    "/tool-sessions",
    post(move |axum::Json(mut record): axum::Json<Value>| {
      let kept = kept.clone();

      async move {
        kept.lock().unwrap().push(record.clone());
        record["token"] = json!("a-token");
        for (field, empty) in [("shown", json!([])), ("variables", json!({})), ("labels", json!({}))] {
          if record.get(field).is_none() {
            record[field] = empty;
          }
        }
        record["createdAt"] = json!(1);
        record["expiresAt"] = Value::Null;

        (axum::http::StatusCode::CREATED, axum::Json(record))
      }
    }),
  );

  if lists {
    app = app
      .route(
        "/namespaces",
        get(|| async {
          let items: Vec<Value> = [
            ("agency", json!({})),
            ("bmo", json!({})),
            ("unit", json!({ "beyond_room": [{ "name": "reach_out" }] })),
          ]
          .into_iter()
          .map(|(name, facts)| json!({ "name": name, "facts": facts, "toolCount": 1 }))
          .collect();

          axum::Json(json!({ "items": items, "more": false }))
        }),
      )
      .route(
        "/namespaces/{namespace}/tools",
        get(|Named(namespace): Named<String>| async move {
          let items: Vec<Value> = ENTRIES
            .iter()
            .filter(|(of, _)| *of == namespace)
            .map(|(of, name)| {
              json!({
                "namespace": of, "name": name, "description": name, "input": {}, "capabilities": [],
                "system": false, "bundles": [], "reachedBy": "call",
                "hints": { "readOnly": true, "destructive": false, "openWorld": false },
              })
            })
            .collect();

          axum::Json(json!({ "items": items, "more": false }))
        }),
      );
  }

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  issued
}

async fn ground(scratch: &Scratch, home: &Path, lists: bool) -> (Ground, Arc<Mutex<Vec<Value>>>) {
  let socket = home.join("mcp-host.sock");
  let issued = tool_host(&socket, lists);
  let more = BTreeMap::from([
    ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
    ("BMO_DATA_DIR".to_owned(), home.join("data").to_string_lossy().into_owned()),
  ]);
  let ground = seeded_with(scratch.db(), home, &more).await;

  rows::supervisor(
    scratch.db(),
    "bound",
    &[("owner_account", 8i64.into()), ("bound_room_id", (-7i64).into())],
  )
  .await;
  rows::supervisor(scratch.db(), "free", &[("owner_account", 8i64.into())]).await;

  (ground, issued)
}

async fn limit(scratch: &Scratch, agent: &str, tools: Value) {
  scratch
    .run(
      "INSERT INTO supervisor_settings (agent, tools_allowed) VALUES ($1, $2)
       ON CONFLICT(agent) DO UPDATE SET tools_allowed = excluded.tools_allowed",
      vec![agent.into(), tools.to_string().into()],
    )
    .await;
}

async fn issue(ground: &Ground, agent: &str) -> Result<Option<String>, agency_server::Refusal> {
  let env = BTreeMap::from([("BMO_RUN_AGENT".to_owned(), agent.to_owned())]);

  agency_server::lines::token::issue_for_run(ground, "chat", agent, "/tmp", &env, None, u64::MAX).await
}

#[tokio::test]
async fn it_has_no_shell_and_no_file_tool_whatever_its_limit_names() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _) = ground(&scratch, home.path(), true).await;
  let shut = |limits: &Limits| {
    let kept = limits.kept().expect("a supervisor of one room is always limited");
    let denied = limits.denied("");

    for tool in ["Bash", "Read", "Write", "Edit"] {
      assert!(!kept.split(',').any(|named| named == tool), "{tool}: {kept}");
      assert!(denied.split(',').any(|named| named == tool), "{tool}: {denied}");
    }
    assert!(!limits.keeps_server("job") && !limits.keeps_server("agency"), "{limits:?}");
    assert!(limits.narrowed(vec!["deploy".to_owned(), "program.shell".to_owned()]).is_empty());
  };

  shut(&Limits::of(&ground, "bound").await.unwrap());

  limit(&scratch, "bound", json!(["jobs.file", "program.shell", "program.files"])).await;
  shut(&Limits::of(&ground, "bound").await.unwrap());

  let free = Limits::of(&ground, "free").await.unwrap();

  assert_eq!(free.kept(), None, "a supervisor of any room is held to no limit it was not given");
}

#[tokio::test]
async fn its_record_names_the_entries_it_reaches_and_none_reaches_past_its_room() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, issued) = ground(&scratch, home.path(), true).await;

  issue(&ground, "bound").await.unwrap();

  let record = issued.lock().unwrap().pop().expect("a record was issued");

  assert_eq!(record["entries"], json!(["agency/file_item", "bmo/say", "bmo/todo_show"]), "{record}");

  issue(&ground, "free").await.unwrap();

  let record = issued.lock().unwrap().pop().expect("a record was issued");

  assert!(record["entries"].is_null(), "{record}");
}

#[tokio::test]
async fn it_is_issued_no_record_where_the_entries_cannot_be_read() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, issued) = ground(&scratch, home.path(), false).await;

  assert!(issue(&ground, "bound").await.is_err());
  assert!(issued.lock().unwrap().is_empty());
}
