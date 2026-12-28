//! `bmo-agency run stop` on a work order, run as a shell runs it against a stand-in server: what the server
//! refuses is not recorded as stopped, and what nothing answers is (docs/agent-control.md, 「Stopping one from a
//! shell」).

use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::State;
use axum::http::{StatusCode, Uri};
use axum::response::IntoResponse;
use common::Scratch;
use serde_json::json;
use tokio::net::TcpListener;

use crate::support::{binary, common};

type Asked = Arc<Mutex<Vec<String>>>;

// Refuses the first job's stop and takes every other call.
async fn answered(State(asked): State<Asked>, uri: Uri) -> axum::response::Response {
  asked.lock().unwrap().push(uri.path().to_owned());

  if uri.path() == "/jobs/1" {
    let refusal = json!({ "code": "conflict", "error": "the job is closing" });

    return (StatusCode::CONFLICT, Json(refusal)).into_response();
  }

  Json(json!({})).into_response()
}

async fn job(scratch: &Scratch, id: i64, item: i64) {
  scratch
    .run(
      r#"INSERT INTO "assignments" ("item_id", "holder_name", "worker_name", "state", "created_at", "changed_at")
         VALUES ($1, 'tester', 'worker', 'running', 0, 0)"#,
      vec![item.into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
              "state", "started_at", "prompt")
         SELECT $1, "item_id", 1, 'tester', "id", 'worker', 'running', $1, 'the item'
         FROM "assignments" WHERE "item_id" = $2"#,
      vec![id.into(), item.into()],
    )
    .await;
}

// How many of the job's rows and its assignment's still stand as they were laid down.
async fn untouched(scratch: &Scratch, id: i64) -> i64 {
  scratch
    .count(
      r#"SELECT COUNT(*) FROM "jobs" "j" JOIN "assignments" "a" ON "a"."id" = "j"."assignment_id"
         WHERE "j"."id" = $1 AND "j"."state" = 'running' AND "a"."state" = 'running'"#,
      vec![id.into()],
    )
    .await
}

async fn stop(scratch: &Scratch, home: &Path, port: u16, args: &[&str]) -> (i32, String) {
  let done = tokio::process::Command::new(binary::path("bmo-agency"))
    .args(["run", "stop"])
    .args(args)
    .env_clear()
    .env("HOME", home)
    .env("PATH", common::systemd_stand_in(&home.join("bin")))
    .env("XDG_CONFIG_HOME", home.join("config"))
    .env("BMO_DATA_DIR", home.join("data"))
    .env("BMO_DEPLOY_DIR", env!("CARGO_MANIFEST_DIR"))
    .env("BMO_ARCHIVE_URL", scratch.address())
    .env("AGENCY_CONTROL_PORT", port.to_string())
    .env("AGENCY_CONTROL_TOKEN", "secret")
    .stdin(std::process::Stdio::null())
    .kill_on_drop(true)
    .output();
  let done = tokio::time::timeout(std::time::Duration::from_secs(60), done)
    .await
    .expect("the verb ends within its bound")
    .unwrap();
  let said = [done.stdout, done.stderr].concat();

  (done.status.code().unwrap_or(-1), String::from_utf8_lossy(&said).into_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_the_server_refuses_writes_nothing_and_one_nothing_answers_writes_the_rows() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let asked: Asked = Arc::default();
  let app = axum::Router::new().fallback(answered).with_state(asked.clone());
  let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  job(&scratch, 1, 2038).await;
  job(&scratch, 2, 2039).await;

  let (code, said) = stop(&scratch, home.path(), port, &["item:2038", "--why", "halt"]).await;

  assert_eq!(code, 1, "{said}");
  assert!(
    said.contains("item:2038") && said.contains("409") && said.contains("the job is closing"),
    "{said}"
  );
  assert_eq!(untouched(&scratch, 1).await, 1);

  asked.lock().unwrap().clear();

  let (code, said) = stop(&scratch, home.path(), port, &["--all"]).await;

  assert_eq!(code, 1, "{said}");
  assert!(said.contains("the job is closing"), "{said}");
  assert!(
    asked.lock().unwrap().iter().any(|path| path == "/jobs/2"),
    "{:?}",
    asked.lock().unwrap()
  );
  assert_eq!(untouched(&scratch, 1).await, 1);

  server.abort();
  let _ = server.await;

  let (code, said) = stop(&scratch, home.path(), port, &["item:2038", "--why", "halt"]).await;

  assert_eq!(code, 0, "{said}");
  assert_eq!(untouched(&scratch, 1).await, 0);
}
