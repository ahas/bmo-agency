//! What agency gives the tool host that serves the marketplace: its registration as the receiver of installed
//! items, and the keeping it asks the host for.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agency_server::places::Ground;
use agency_server::pocket_catalogue::{self, Registrar, keep};
use axum::extract::State;
use axum::http::{Method, StatusCode, Uri};
use serde_json::{Value, json};

use crate::support::grounds::{ground_with, standalone};
use crate::support::scratch::Scratch;

/// What the stand-in host answers and was sent.
#[derive(Default)]
struct Host {
  /// Whether it has no receiver route yet.
  old: bool,
  /// What it answers a keeping with, none where it never answers.
  keeping: Option<u16>,
  asked: Vec<(String, Value)>,
}

async fn answer(
  State(host): State<Arc<Mutex<Host>>>,
  method: Method,
  uri: Uri,
  body: String,
) -> (StatusCode, String) {
  let (old, keeping) = {
    let mut host = host.lock().unwrap();
    let sent = serde_json::from_str(&body).unwrap_or(Value::Null);

    host.asked.push((format!("{method} {}", uri.path()), sent));
    (host.old, host.keeping)
  };
  let no_route = json!({ "code": "no-route", "error": "No route answers" }).to_string();

  match uri.path() {
    "/item-receiver" if old => (StatusCode::NOT_FOUND, no_route),
    "/item-receiver" => (StatusCode::NO_CONTENT, String::new()),
    _ => match keeping {
      Some(status) => (StatusCode::from_u16(status).unwrap(), String::new()),
      None => std::future::pending().await,
    },
  }
}

fn standing_host(socket: &Path) -> Arc<Mutex<Host>> {
  let host = Arc::new(Mutex::new(Host::default()));
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let app = axum::Router::new().fallback(answer).with_state(host.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  host
}

fn ground(scratch: &Scratch, home: &Path, socket: &Path) -> Ground {
  standalone(&home.join("data"));

  let more = BTreeMap::from([
    ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
  ]);

  ground_with(scratch.db().clone(), home, &more)
}

fn sent(host: &Mutex<Host>, route: &str) -> Vec<Value> {
  let asked = &host.lock().unwrap().asked;

  asked.iter().filter(|(one, _)| one == route).map(|(_, body)| body.clone()).collect()
}

#[tokio::test]
async fn a_host_without_the_route_is_left_be_and_one_with_it_is_registered_with_at_each_pass() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let host = standing_host(&socket);
  let ground = ground(&scratch, home.path(), &socket);
  let address: SocketAddr = "127.0.0.1:4321".parse().unwrap();
  let mut registrar = Registrar::default();

  host.lock().unwrap().old = true;
  assert_eq!(registrar.pass(&ground, address).await, None);

  host.lock().unwrap().old = false;
  assert!(registrar.pass(&ground, address).await.is_some());
  assert_eq!(registrar.pass(&ground, address).await, None, "the same line is logged once");

  let registered = sent(&host, "PUT /item-receiver");

  assert_eq!(registered.len(), 3);
  assert_eq!(registered[2], json!({ "address": "http://127.0.0.1:4321" }));
}

#[tokio::test]
async fn a_keeping_the_host_did_not_answer_is_asked_again_at_the_next_pass() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let ground = Arc::new(ground(&scratch, home.path(), &socket));
  let host = standing_host(&socket);
  let kept = |count: usize| {
    let host = host.clone();

    async move {
      tokio::time::timeout(Duration::from_secs(10), async {
        while sent(&host, "POST /catalogue/8/keep").len() < count {
          tokio::task::yield_now().await;
        }
      })
      .await
      .expect("the keeping was asked");
    }
  };

  host.lock().unwrap().keeping = Some(503);
  keep(&ground, "8", Duration::from_secs(10)).await;
  host.lock().unwrap().keeping = Some(204);
  pocket_catalogue::pass(&ground).await.unwrap();
  kept(2).await;

  // What was answered is owed no longer.
  pocket_catalogue::pass(&ground).await.unwrap();
  assert_eq!(sent(&host, "POST /catalogue/8/keep").len(), 2);
}
