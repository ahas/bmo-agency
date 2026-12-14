//! The server with its job pipeline in a process of its own, a stand-in answering for it: an ended job's open run is
//! left while that process says it carries a turn of the job, or does not answer, and closed as cut once it says it
//! does not.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, header};
use axum::routing::get;
use axum::{Json, http::StatusCode};
use serde_json::json;

use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";

// A pipeline that carries job 41 alone, keeping the jobs it was asked of.
async fn pipeline(asked: Arc<Mutex<Vec<i64>>>) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let router = Router::new().route(
    "/jobs/{job}/carried",
    get(move |Path(job): Path<i64>, headers: HeaderMap| async move {
      if headers.get(header::AUTHORIZATION).is_none_or(|said| said != &format!("Bearer {TOKEN}")) {
        return (StatusCode::UNAUTHORIZED, Json(json!({})));
      }

      asked.lock().unwrap().push(job);
      (StatusCode::OK, Json(json!({ "carried": job == 41 })))
    }),
  );

  tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
  address
}

// Two ended jobs, each with its run still open.
async fn two_ended_jobs(scratch: &Scratch) {
  scratch
    .run(
      r#"INSERT INTO "runs"
           ("id", "agent", "chat_id", "work_unit", "depth", "started_at", "finished_at", "outcome", "carried")
         VALUES (1, 'worker-a', NULL, 'job-41', 0, 1, NULL, NULL, false),
                (2, 'worker-a', NULL, 'job-42', 0, 1, NULL, NULL, false)"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name", "run_id",
                             "run_name", "state", "outcome", "started_at", "prompt")
         VALUES (41, 1, 1, 'holder', 1, 'worker-a', 1, 'job-41', 'ended', 'stopped', 1, 'work'),
                (42, 2, 2, 'holder', 2, 'worker-a', 2, 'job-42', 'ended', 'stopped', 1, 'work')"#,
      vec![],
    )
    .await;
}

// The server started over the store with its pipeline at `address`, its start pass run once it says its port.
async fn started_over(scratch: &Scratch, address: &str) -> [Option<String>; 2] {
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();

  let _server = standing::stand_server_with(
    home.path(),
    &data,
    &scratch.address(),
    TOKEN,
    &[("AGENCY_JOB_ROUTES", address)],
  );
  let mut outcomes = [None, None];

  for (outcome, id) in outcomes.iter_mut().zip([1_i64, 2]) {
    *outcome = store::one(scratch.db(), r#"SELECT "outcome" FROM "runs" WHERE "id" = $1"#, vec![id.into()])
      .await
      .unwrap()
      .and_then(|row| row.try_get::<Option<String>>("", "outcome").ok().flatten());
  }

  outcomes
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ended_job_s_run_is_closed_only_once_the_pipeline_apart_says_it_carries_no_turn_of_it() {
  let scratch = Scratch::new().await;
  let asked = Arc::new(Mutex::new(Vec::new()));
  let address = pipeline(asked.clone()).await;

  two_ended_jobs(&scratch).await;

  assert_eq!(started_over(&scratch, &address).await, [None, Some("cut".to_owned())]);
  assert_eq!(asked.lock().unwrap()[..2], [41, 42]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ended_job_s_run_is_left_where_the_pipeline_apart_does_not_answer() {
  let scratch = Scratch::new().await;
  let dead = {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();

    format!("http://{}", listener.local_addr().unwrap())
  };

  two_ended_jobs(&scratch).await;

  assert_eq!(started_over(&scratch, &dead).await, [None, None]);
}
