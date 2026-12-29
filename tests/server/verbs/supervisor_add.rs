//! A supervisor added from the shell (docs/cli.md, 「A supervisor added from the shell」): the name it takes where
//! none is given, the account it is filed under where no owner is named, and who is handed the control token.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use agency_server::verbs::VerbError;
use agency_server::verbs::supervisor_add::{AddArgs, Chosen, GreetArgs, add, greet, operator_token};
use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use serde_json::{Value, json};

struct Peers {
  vars: BTreeMap<String, String>,
  data: tempfile::TempDir,
  added: Arc<Mutex<Vec<Value>>>,
  greeted_for: Arc<Mutex<Vec<String>>>,
  port: u16,
}

// One server standing for the account service, holding `administrators`, the receiver and agency's own, keeping
// what it is sent.
async fn peers(administrators: &[i64]) -> Peers {
  let subjects: Vec<String> = administrators.iter().map(|user| format!("user:{user}")).collect();
  let added = Arc::new(Mutex::new(Vec::new()));
  let kept = added.clone();
  let greeted_for = Arc::new(Mutex::new(Vec::new()));
  let asked_for = greeted_for.clone();
  let app = axum::Router::new()
    .route(
      "/relations/subjects",
      post(move || async move { Json(json!({ "subjects": subjects })) }),
    )
    .route(
      "/supervisors",
      post(move |Json(body): Json<Value>| async move {
        kept.lock().unwrap().push(body);
        (StatusCode::CREATED, Json(json!({})))
      }),
    )
    .route(
      "/greeting-runs",
      post(move |headers: HeaderMap| async move {
        let person = headers.get("owner-key").and_then(|value| value.to_str().ok()).unwrap_or_default();

        asked_for.lock().unwrap().push(person.to_owned());
        Json(json!({ "text": "Hello." }))
      }),
    );
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let address = format!("http://127.0.0.1:{port}");

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let data = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(data.path().join("env")).unwrap();
  std::fs::write(data.path().join("env/platform-mode"), "console").unwrap();

  let vars = BTreeMap::from(
    [
      ("BMO_RECEIVER_URL", address.as_str()),
      ("BMO_RECEIVER_TOKEN", "receiver"),
      ("WEB_ADDRESS", address.as_str()),
      ("WEB_TOKEN", "web"),
      ("AGENCY_AGENT_KEY", "house"),
    ]
    .map(|(name, value)| (name.to_owned(), value.to_owned())),
  );

  Peers {
    vars,
    data,
    added,
    greeted_for,
    port,
  }
}

fn asked() -> AddArgs {
  AddArgs {
    chosen: Chosen {
      label: "Helper".to_owned(),
      provider: "claude-code".to_owned(),
      model: "a-model".to_owned(),
      ..Chosen::default()
    },
    ..AddArgs::default()
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn no_name_and_no_owner_take_the_deployment_s_name_and_its_one_administrator() {
  let peers = peers(&[7]).await;

  add(&asked(), peers.data.path(), &peers.vars).await.unwrap();

  assert_eq!(
    *peers.added.lock().unwrap(),
    [json!({ "name": "house", "label": "Helper", "room": "Helper", "provider": "claude-code",
      "model": "a-model", "ownerAccount": 7 })]
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn several_administrators_or_none_add_nothing_until_an_owner_is_named() {
  for (administrators, told) in [(&[1, 2][..], "accounts 1, 2"), (&[], "no platform administrator")] {
    let peers = peers(administrators).await;
    let refused = add(&asked(), peers.data.path(), &peers.vars).await;

    assert!(
      matches!(&refused, Err(VerbError::Refused(why)) if why.contains(told) && why.contains("--owner")),
      "{refused:?}"
    );
    assert!(peers.added.lock().unwrap().is_empty());

    let named = AddArgs {
      owner: Some(2),
      ..asked()
    };

    add(&named, peers.data.path(), &peers.vars).await.unwrap();
    assert_eq!(peers.added.lock().unwrap()[0]["ownerAccount"], 2);
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_greeting_is_asked_for_the_owner_named_else_the_one_administrator() {
  let peers = peers(&[7]).await;

  for owner in [None, Some(9)] {
    let asked = GreetArgs {
      chosen: asked().chosen,
      language: "en".to_owned(),
      owner,
    };

    greet(&asked, "control", peers.port, peers.data.path(), &peers.vars).await.unwrap();
  }

  assert_eq!(*peers.greeted_for.lock().unwrap(), ["7", "9"]);
}

#[test]
fn a_run_s_session_is_not_handed_the_deployment_s_control_token() {
  let data = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(data.path().join("env")).unwrap();
  std::fs::write(data.path().join("env/agency.env"), "AGENCY_CONTROL_TOKEN=filed\n").unwrap();

  assert_eq!(operator_token(data.path(), None, false).as_deref(), Some("filed"));
  assert_eq!(operator_token(data.path(), None, true), None);
}
