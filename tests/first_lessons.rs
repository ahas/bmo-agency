//! The starting lessons the deployment's first chat agent is given, written against a brain standing in for the
//! published one (docs/supervisors.md, 「A fresh brain's starting lessons」): an empty brain is given every
//! shipped lesson through the brain's own learning route, and a brain already holding a memory is left as it is.

use std::sync::{Arc, Mutex};

use agency_server::config::Config;
use agency_server::peers::Peers;
use axum::extract::State;
use axum::http::Method;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tokio::sync::Notify;

const BRAIN: i64 = 7;

#[derive(Default)]
pub(crate) struct Brain {
  held: Vec<Value>,
  made: bool,
  pub(crate) written: Vec<Value>,
  /// Told as each lesson is written.
  pub(crate) learned: Arc<Notify>,
}

pub(crate) type Held = Arc<Mutex<Brain>>;

fn memory() -> Value {
  json!({
    "id": 1, "brainId": BRAIN, "key": null, "type": "fact", "text": "held", "layerId": null, "position": 0,
    "subjects": [], "status": "active", "lineageId": 1, "supersededBy": null, "validFrom": 1, "validTo": null,
    "importance": 5, "useCount": 0, "lastUsedAt": null, "lastConfirmedAt": null, "consolidatedAt": null,
    "actorName": "agent", "labels": {}, "createdAt": 1,
  })
}

async fn answered(
  State(brain): State<Held>,
  method: Method,
  uri: axum::http::Uri,
  body: String,
) -> Response {
  let mut brain = brain.lock().unwrap();
  let path = uri.path().to_owned();
  let record = json!({
    "id": BRAIN, "kind": "agent", "accountKey": "9", "agentKey": "agent", "name": "agent", "createdAt": 1,
  });

  match (method, path.as_str()) {
    (Method::GET, "/brains") => {
      let items = if brain.made { vec![record] } else { vec![] };

      axum::Json(json!({ "items": items, "more": false })).into_response()
    }
    (Method::POST, "/brains") => {
      brain.made = true;

      axum::Json(record).into_response()
    }
    (Method::GET, _) if path.ends_with("/memories") => {
      let items: Vec<Value> = brain.held.iter().take(1).cloned().collect();

      axum::Json(json!({ "items": items, "more": false })).into_response()
    }
    (Method::POST, _) if path.ends_with("/learnings") => {
      brain.written.push(serde_json::from_str(&body).unwrap());
      brain.learned.notify_one();

      axum::Json(json!({ "confirmedCount": 0, "invalidatedIds": [], "written": null, "versioned": false }))
        .into_response()
    }
    _ => axum::http::StatusCode::NOT_FOUND.into_response(),
  }
}

/// A brain standing in, keeping the agent's brain where `made` and `held` memories in it, and agency's peers
/// naming it.
pub(crate) async fn stand(made: bool, held: Vec<Value>) -> (Held, Peers) {
  let brain: Held = Arc::new(Mutex::new(Brain {
    held,
    made,
    written: vec![],
    learned: Arc::default(),
  }));
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}/", listener.local_addr().unwrap());
  let app = axum::Router::new().fallback(answered).with_state(brain.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let config = Config::read(|name| (name == "AGENCY_BRAIN_URL").then(|| address.clone())).unwrap();

  (brain, Peers::of(&config.peers))
}

pub(crate) fn shipped() -> Vec<Value> {
  let text =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/deploy/first-lessons.json")).unwrap();
  let file: Value = serde_json::from_str(&text).unwrap();

  file["lessons"].as_array().unwrap().clone()
}

#[test]
fn every_shipped_lesson_has_words_and_the_situation_that_recalls_it() {
  let lessons = shipped();

  assert!(!lessons.is_empty());
  for lesson in &lessons {
    for words in [&lesson["text"], &lesson["situations"][0]] {
      let words = words.as_str().unwrap_or_default();
      assert!(!words.trim().is_empty(), "a lesson lacks its words or its situation: {lesson}");
    }
  }
}

#[tokio::test]
async fn an_empty_brain_is_given_every_lesson() {
  let (brain, peers) = stand(true, vec![]).await;

  peers.brain.first_lessons("agent").await.unwrap();

  let written = brain.lock().unwrap().written.clone();
  let lessons = shipped();

  assert_eq!(written.len(), lessons.len());
  for (memory, lesson) in written.iter().zip(&lessons) {
    assert_eq!(memory["text"], lesson["text"]);
    assert_eq!(memory["situations"], json!([{ "text": lesson["situations"][0], "new": true }]));
    assert_eq!(memory["type"], "rule");
    assert_eq!(memory["source"], "own");
    assert_eq!(memory["labels"], json!({ "source": "seed" }));
    assert_eq!(memory["actorName"], "install");
  }
}

#[tokio::test]
async fn a_brain_that_already_holds_a_memory_is_left_alone() {
  let (brain, peers) = stand(true, vec![memory()]).await;

  peers.brain.first_lessons("agent").await.unwrap();

  assert!(brain.lock().unwrap().written.is_empty());
}
