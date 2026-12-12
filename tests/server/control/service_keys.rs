//! A call carrying the key of a unit (docs/api.md, 「The control port」): the account service's word on the key
//! decides it, a key that holds no door for the route is refused 403, a key it holds passes, a call naming a person
//! passes only where the unit acts for them, and no answer from the account service is a refusal and never a pass.
//! The control token is still taken beside the keys.

use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::person_nodes::Marks;
use agency_server::places::Ground;
use agency_server::queue::stops::mark_job_stopped;
use reqwest::Method;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::seeded;
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

const TOKEN: &str = "secret";

// A front on a seeded ground, with the account service stand-in named in its data root, which knows these keys.
async fn standing(scratch: &Scratch, home: &std::path::Path) -> (u16, Stub) {
  let ground: Arc<Ground> = Arc::new(seeded(scratch.db(), home).await);
  let stub = Stub::on(scratch.db(), &home.join("data")).await;
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  stub.key("key-a", "agent-a").key("key-b", "agent-b");

  (port, stub)
}

async fn call(
  port: u16,
  method: Method,
  path: &str,
  bearer: Option<&str>,
  person: Option<&str>,
) -> (u16, Value) {
  let mut request = reqwest::Client::new().request(method, format!("http://127.0.0.1:{port}{path}"));

  if let Some(bearer) = bearer {
    request = request.bearer_auth(bearer);
  }

  if let Some(person) = person {
    request = request.header("Owner-Key", person);
  }

  let answer = request.json(&json!({})).send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn a_key_the_account_service_holds_no_door_for_is_refused_403() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, stub) = standing(&scratch, home.path()).await;

  stub.allow("agent-b", "viewer", "agency/route:quiet");

  // A key it knows that holds nothing, one that holds another route, and one it does not know at all.
  assert_eq!(call(port, Method::GET, "/quiet", Some("key-a"), None).await.0, 403);
  assert_eq!(call(port, Method::GET, "/events", Some("key-b"), None).await.0, 403);
  assert_eq!(call(port, Method::GET, "/quiet", Some("nobody"), None).await.0, 403);
}

#[tokio::test]
async fn a_declared_key_passes_a_read_on_viewer_and_a_change_only_on_editor() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, stub) = standing(&scratch, home.path()).await;

  stub.allow("agent-a", "viewer", "agency/route:stop-marks");
  stub.allow("agent-b", "editor", "agency/route:*");

  mark_job_stopped(scratch.db(), 1, "stopped").await.unwrap();

  assert_eq!(call(port, Method::GET, "/stop-marks/1", Some("key-a"), None).await.0, 200);
  assert_eq!(call(port, Method::PUT, "/stop-marks/1", Some("key-a"), None).await.0, 403);

  // An editor on every route reads and changes.
  let change = call(port, Method::PUT, "/stop-marks/1", Some("key-b"), None).await.0;

  assert!(![401, 403, 404].contains(&change), "{change}");
  assert_eq!(call(port, Method::GET, "/quiet", Some("key-b"), None).await.0, 200);
}

#[tokio::test]
async fn a_call_naming_a_person_passes_only_where_the_unit_acts_for_them() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, stub) = standing(&scratch, home.path()).await;

  stub.allow("agent-a", "editor", "agency/route:*");

  assert_eq!(call(port, Method::GET, "/quiet", Some("key-a"), Some("7")).await.0, 403);

  stub.allow("agent-a", "act_for", "agency/user:7");

  assert_eq!(call(port, Method::GET, "/quiet", Some("key-a"), Some("7")).await.0, 200);
  // The right is on that person alone.
  assert_eq!(call(port, Method::GET, "/quiet", Some("key-a"), Some("8")).await.0, 403);

  stub.allow("agent-a", "act_for", "agency/user:*");

  assert_eq!(call(port, Method::GET, "/quiet", Some("key-a"), Some("8")).await.0, 200);
}

#[tokio::test]
async fn a_service_sets_a_node_record_only_where_it_holds_editor_on_the_node() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, stub) = standing(&scratch, home.path()).await;

  stub.allow("agent-a", "editor", "agency/route:*");

  let refused = call(port, Method::DELETE, "/person-nodes/7?node=lab", Some("key-a"), None).await;

  assert_eq!(refused.0, 403, "{refused:?}");

  stub.allow("agent-a", "editor", "agency/node:*");
  agency_server::person_nodes::set(scratch.db(), "7", "lab", Marks::default())
    .await
    .unwrap()
    .unwrap();

  let passed = call(port, Method::DELETE, "/person-nodes/7?node=lab", Some("key-a"), None).await;

  assert_eq!(passed.0, 204, "{passed:?}");
}

#[tokio::test]
async fn no_credential_is_refused_401_and_an_account_service_that_does_not_answer_is_refused_503() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, stub) = standing(&scratch, home.path()).await;

  stub.allow("agent-a", "editor", "agency/route:*");

  assert_eq!(call(port, Method::GET, "/quiet", None, None).await.0, 401);
  assert_eq!(call(port, Method::GET, "/quiet", Some("key-a"), None).await.0, 200);

  stub.answering(false);

  // A key that cannot be judged passes nowhere; the control token is the deployment's and answers on its own.
  assert_eq!(call(port, Method::GET, "/quiet", Some("key-a"), None).await.0, 503);
  assert_eq!(call(port, Method::GET, "/quiet", Some(TOKEN), None).await.0, 200);
}

#[tokio::test]
async fn a_deployment_naming_no_account_service_refuses_a_bearer_it_does_not_know_401() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground: Arc<Ground> = Arc::new(seeded(scratch.db(), home.path()).await);
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  assert_eq!(call(port, Method::GET, "/quiet", Some("key-a"), None).await.0, 401);
  assert_eq!(call(port, Method::GET, "/quiet", Some(TOKEN), None).await.0, 200);
}
