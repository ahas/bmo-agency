//! What agency gives the tool host that serves the marketplace: its registration and handover, the settings the
//! host declares as its own, and the keeping it asks the host for first.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agency_server::catalogue_index::write_setting;
use agency_server::chain;
use agency_server::places::Ground;
use agency_server::pocket_catalogue::{Registrar, keep};
use axum::extract::{Path as Segment, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use bmo_agency_client::CatalogueIndexes;
use serde_json::{Value, json};
use store::run;
use tool_call::account_service::{AccountService, Mode};

use crate::support::grounds::{ground_with, standalone};
use crate::support::scratch::Scratch;

/// What the stand-in host answers and was sent.
#[derive(Default)]
struct Host {
  /// Whether it knows neither the receiver nor the handover.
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
  let counts = json!({ "given": 1, "held": 1, "kept": 0, "missing": 0 });

  match uri.path() {
    "/item-receiver" | "/catalogue-handover" if old => (StatusCode::NOT_FOUND, no_route),
    "/item-receiver" => (StatusCode::NO_CONTENT, String::new()),
    "/catalogue-handover" => (
      StatusCode::OK,
      json!({ "github": counts, "registry": counts, "indexes": counts }).to_string(),
    ),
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
async fn an_old_host_is_left_be_and_a_new_one_is_handed_what_stands_each_pass() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let host = standing_host(&socket);
  let ground = ground(&scratch, home.path(), &socket);
  let address: SocketAddr = "127.0.0.1:4321".parse().unwrap();
  let mut registrar = Registrar::default();

  run(
    scratch.db(),
    r#"INSERT INTO "catalogue_github" ("company", "item", "repository", "git_ref", "commit", "account")
       VALUES (1, 'u8--notes', 'https://github.com/tester/notes', 'HEAD', 'aaa', '8')"#,
    vec![],
  )
  .await
  .unwrap();

  host.lock().unwrap().old = true;
  assert_eq!(registrar.pass(&ground, address).await, None);
  assert!(sent(&host, "PUT /catalogue-handover").is_empty());

  host.lock().unwrap().old = false;
  assert!(registrar.pass(&ground, address).await.unwrap().contains("repositories 1 given"));
  assert_eq!(
    sent(&host, "PUT /item-receiver").last().unwrap(),
    &json!({ "address": "http://127.0.0.1:4321" })
  );

  let lists = CatalogueIndexes {
    lists: Vec::new(),
    blocked: vec!["tester".to_owned()],
  };

  run(scratch.db(), r#"UPDATE "catalogue_github" SET "commit" = 'bbb'"#, vec![])
    .await
    .unwrap();
  write_setting(scratch.db(), Some(&lists)).await.unwrap();
  registrar.pass(&ground, address).await;

  let handed = sent(&host, "PUT /catalogue-handover");

  assert_eq!(handed.len(), 2);
  assert_eq!(handed[0]["github"][0]["commit"], "aaa");
  assert_eq!(handed[0].get("indexes"), None);
  assert_eq!(handed[1]["github"][0]["commit"], "bbb");
  assert_eq!(handed[1]["github"][0]["item"], "u8--notes");
  assert_eq!(handed[1]["indexes"]["blocked"], json!(["tester"]));
}

#[tokio::test]
async fn a_keeping_the_host_does_not_do_is_done_by_agency() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let ground = ground(&scratch, home.path(), &socket);
  let wait = Duration::from_millis(500);

  // No host stands on the socket yet.
  assert!(keep(&ground, "8", wait).await.is_some());

  let host = standing_host(&socket);

  host.lock().unwrap().keeping = Some(204);
  assert_eq!(keep(&ground, "8", wait).await, None);
  assert_eq!(sent(&host, "POST /catalogue/8/keep").len(), 1);

  host.lock().unwrap().keeping = Some(503);
  assert!(keep(&ground, "8", wait).await.is_some());

  host.lock().unwrap().keeping = None;
  assert!(keep(&ground, "8", wait).await.is_some());
}

type Declared = Arc<Mutex<Vec<(String, String, Option<String>)>>>;

#[tokio::test]
async fn a_refusal_of_the_host_s_kinds_leaves_agency_s_declared() {
  let declared = Declared::default();
  let app = axum::Router::new()
    .route(
      "/chain/kinds/{key}",
      axum::routing::put(
        |State(declared): State<Declared>,
         Segment(key): Segment<String>,
         headers: HeaderMap,
         axum::Json(body): axum::Json<Value>| async move {
          let by = body["declaredBy"].as_str().unwrap_or_default().to_owned();
          let asking = headers.get("declared-by").map(|value| value.to_str().unwrap().to_owned());
          let held = by == "pocket";

          declared.lock().unwrap().push((key, by, asking));
          if held { StatusCode::CONFLICT } else { StatusCode::OK }
        },
      ),
    )
    .with_state(declared.clone());
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let service = AccountService {
    address: format!("http://{}", listener.local_addr().unwrap()),
    token: "chain-token".to_owned(),
    key: None,
    mode: Mode::Console,
  };

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  chain::declare(&service).await.unwrap();

  let declared = declared.lock().unwrap();
  let pockets: Vec<_> = declared.iter().filter(|(_, by, _)| by == "pocket").collect();
  let keys: Vec<&str> = pockets.iter().map(|(key, _, _)| key.as_str()).collect();

  assert!(keys.contains(&"personal-apps.share-scope"));
  assert!(keys.contains(&"personal-apps.share-review"));
  assert!(keys.contains(&"personal-apps.install"));
  assert!(keys.iter().any(|key| key.starts_with("catalogue.registry.")));
  assert!(pockets.iter().all(|(_, _, asking)| asking.as_deref() == Some("agency")));
  assert_eq!(declared.len() - pockets.len(), chain::kinds().len());
  assert!(
    declared
      .iter()
      .filter(|(_, by, _)| by == "agency")
      .all(|(key, _, _)| !keys.contains(&key.as_str()))
  );
}
