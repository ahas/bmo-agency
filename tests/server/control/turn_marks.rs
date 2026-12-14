//! The turn mark a supervisor's program carries, read by its route (docs/api.md, 「turn-marks」).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::turn_marks::{self, Mark};
use axum::http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::seeded_with;
use crate::support::scratch::Scratch;

const TOKEN: &str = "control";

// A tool host answering to the issuer token alone: a session token stands for the holder its name begins with.
fn session_host(socket: &Path) {
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let app = axum::Router::new().route(
    "/tool-sessions/{token}",
    axum::routing::get(
      |headers: HeaderMap, axum::extract::Path(token): axum::extract::Path<String>| async move {
        let issuer =
          headers.get("authorization").and_then(|value| value.to_str().ok()) == Some("Bearer issuer");

        match token.strip_suffix("-token").filter(|_| issuer) {
          Some(holder) => (
            StatusCode::OK,
            axum::Json(json!({
              "id": "record", "holderName": holder, "namespaces": [], "capabilities": [], "grants": [],
              "shown": [], "variables": [], "labels": {}, "expiresAt": null, "createdAt": 0, "connected": [],
            })),
          ),
          None => (
            StatusCode::NOT_FOUND,
            axum::Json(json!({ "code": "not-found", "error": "no session stands for that token" })),
          ),
        }
      },
    ),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
}

async fn standing(scratch: &Scratch, home: &Path) -> u16 {
  let socket = home.join("host.sock");

  session_host(&socket);

  let vars = BTreeMap::from([
    ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
  ]);
  let ground = Arc::new(seeded_with(scratch.db(), home, &vars).await);
  let front = Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap());
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();

  tokio::spawn(async move { axum::serve(listener, router(front)).await.unwrap() });
  port
}

async fn read(port: u16, place: &str) -> (u16, Value) {
  read_as(port, place, TOKEN).await
}

async fn read_as(port: u16, place: &str, token: &str) -> (u16, Value) {
  let answer = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{port}/turn-marks/{place}"))
    .bearer_auth(token)
    .send()
    .await
    .unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap())
}

fn mark(privileged: bool, answers: &[i64]) -> Mark {
  Mark {
    chat_id: -40,
    privileged,
    answers: answers.to_vec(),
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_place_s_turn_mark_is_answered_while_its_turn_is_carried() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let port = standing(&scratch, home.path()).await;
  let place = "own--40_marked";

  let (status, body) = read(port, place).await;

  assert_eq!((status, &body["code"]), (409, &json!("no-turn")));

  turn_marks::carrying(place, "run-marked", mark(true, &[7, 9]));

  assert_eq!(
    read(port, place).await,
    (200, json!({ "chatId": -40, "privileged": true, "answers": [7, 9] }))
  );

  turn_marks::ended(place, "run-marked");

  assert_eq!(read(port, place).await.0, 409);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_token_reads_the_marks_of_its_own_supervisor_s_places_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let port = standing(&scratch, home.path()).await;
  let room = "own--40_reader";

  turn_marks::carrying(room, "run-reader", mark(true, &[7]));

  assert_eq!(read_as(port, room, "reader-token").await.0, 200);
  assert_eq!(read_as(port, "reader", "reader-token").await.1["code"], "no-turn");

  for place in [room, "reader"] {
    let (status, body) = read_as(port, place, "worker-token").await;

    assert_eq!((status, &body["code"]), (403, &json!("forbidden")), "{place}");
  }

  assert_eq!(read_as(port, room, "unknown").await.0, 401);

  turn_marks::ended(room, "run-reader");
}
