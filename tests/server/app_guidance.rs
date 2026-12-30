//! The apps' pieces as a composition reads them off the brain (`agency_server::app_guidance`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use agency_server::Service;
use agency_server::app_guidance::read;
use agency_server::config::Config;
use agency_server::places::Ground;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use harness_providers::Machine;
use serde_json::{Value, json};
use tokio::net::TcpListener;

/// What the stand-in brain answers: the pieces of both lines; none where it fails.
pub(crate) type Said = Arc<Mutex<Option<Vec<Value>>>>;

/// A piece as the brain answers one, held to the roles and moments named.
pub(crate) fn piece(line: &str, part: &str, roles: &[&str], when: &[&str], text: &str) -> Value {
  json!({ "heldBy": "app", "key": format!("app.{part}-{}", when.len() + roles.len()), "line": line,
          "part": part, "order": 1, "when": when, "roles": roles, "text": text })
}

async fn prompts(
  State(said): State<Said>,
  Query(asked): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  let Some(pieces) = said.lock().unwrap().clone() else {
    return (
      StatusCode::INTERNAL_SERVER_ERROR,
      axum::Json(json!({ "code": "down", "error": "The brain is down." })),
    )
      .into_response();
  };
  let items: Vec<_> = pieces.into_iter().filter(|piece| piece["line"] == asked["line"]).collect();

  axum::Json(json!({ "items": items })).into_response()
}

/// A brain answering `said`, and the address it stands at.
pub(crate) async fn brain(said: &Said) -> String {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}/", listener.local_addr().unwrap());
  let routes = axum::Router::new()
    .route("/prompts", axum::routing::get(prompts))
    .with_state(said.clone());

  tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });

  address
}

fn ground(home: &std::path::Path, address: Option<&str>) -> Ground {
  let service = Service::new(
    sea_orm::DatabaseConnection::Disconnected,
    Config::read(|name| address.filter(|_| name == "AGENCY_BRAIN_URL").map(str::to_owned)).unwrap(),
  );
  let machine =
    Machine::with_env([("HOME".to_owned(), home.to_string_lossy().into_owned())], home.join("data"));

  Ground::new(&service, &machine, None)
}

#[tokio::test]
async fn the_brain_s_answer_is_read_and_stands_in_while_the_brain_fails() {
  let home = tempfile::tempdir().unwrap();
  let said: Said = Arc::new(Mutex::new(Some(vec![
    piece("chat", "tags", &[], &[], "[one]: a tag."),
    piece("worker", "item", &[], &[], "## Items"),
  ])));
  let address = brain(&said).await;
  let ground = ground(home.path(), Some(&address));
  let answered = read(&ground).await.unwrap();

  assert_eq!(answered.chat.block("tags", None).as_deref(), Some("[one]: a tag."));
  assert_eq!(answered.worker.block("item", None).as_deref(), Some("## Items"));

  *said.lock().unwrap() = None;

  assert_eq!(read(&ground).await.unwrap(), answered, "the reading kept stands in");
}

#[tokio::test]
async fn a_failing_brain_with_nothing_kept_refuses_and_says_why() {
  let home = tempfile::tempdir().unwrap();
  let address = brain(&Said::default()).await;
  let refused = read(&ground(home.path(), Some(&address))).await.unwrap_err();

  assert!(
    refused.detail.contains("The brain is down.") && refused.detail.contains("app-guidance.json"),
    "{}",
    refused.detail
  );
}

#[tokio::test]
async fn a_deployment_with_no_brain_composes_with_no_piece() {
  let home = tempfile::tempdir().unwrap();
  let read = read(&ground(home.path(), None)).await.unwrap();

  assert!(read.chat.0.is_empty() && read.worker.0.is_empty());
}
