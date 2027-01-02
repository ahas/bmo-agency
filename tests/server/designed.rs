//! The relations agency's own design holds (`relations.toml`): the file reads, every object stands in agency's
//! namespace, every subject is of a kind the account service takes in a declaration, and the declaration is made
//! under the unit's own key as the account service answers, a refusal said once and never waited on again.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use agency_server::chain;
use agency_server::designed::{Door, RELATIONS, declare, judge, lines, read};
use axum::http::{HeaderMap, Method, Uri};
use tool_call::account_service::{AccountService, Mode};

use crate::support::access::front;
use crate::support::grounds::seeded;
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

#[test]
fn the_relations_read_and_every_object_stands_in_agency_s_namespace() {
  let lines = lines().expect("the relations read");

  assert!(!lines.is_empty());

  for line in &lines {
    assert!(line.object.starts_with("agency/"), "{} stands outside agency's namespace", line.object);
    assert!(!line.why.trim().is_empty(), "{} {} names no why", line.relation, line.object);
    assert!(
      ["owner", "editor", "viewer", "member", "admin", "act_for"].contains(&line.relation.as_str()),
      "{}",
      line.relation
    );

    // Only a service, everyone, every person, the platform or an object stands as a subject; never a person, a unit
    // or a link by number.
    let subject = line.subject.as_str();
    let allowed = subject == "public:anyone"
      || subject == "user:*"
      || subject == "system:root"
      || subject.strip_prefix("service:").is_some_and(|namespace| !namespace.is_empty())
      || subject.starts_with("agency/");

    assert!(allowed, "{subject} is no subject a declaration takes");

    // An object standing for a whole kind takes these relations alone.
    if line.object.ends_with(":*") {
      assert!(
        ["viewer", "editor", "member", "act_for"].contains(&line.relation.as_str()),
        "{}",
        line.object
      );
    }
  }
}

#[test]
fn every_line_the_file_holds_is_read_and_no_unknown_field_hides_in_it() {
  let text = RELATIONS.replace("why = ", "reason = ");

  assert!(read(&text).is_err());
}

#[test]
fn every_right_another_service_may_ask_for_is_opened_in_the_file() {
  let opened: Vec<String> = lines()
    .expect("the relations read")
    .iter()
    .filter(|line| line.subject == "service:?")
    .map(|line| format!("{} {}", line.relation, line.object.strip_prefix("agency/").unwrap()))
    .collect();
  let editor = [
    "hooks",
    "own-room-settings",
    "owned-pipelines",
    "role-agents",
    "room-supervisors",
    "sessions",
    "slot-requests",
    "translation-runs",
  ];
  let viewer = [
    "jobs",
    "launch-room",
    "models",
    "nodes",
    "person-ground",
    "person-nodes",
    "repositories",
    "role-agents",
    "roles",
    "supervisors",
  ];
  let expected: Vec<String> = std::iter::once("act_for user:*".to_owned())
    .chain(editor.iter().map(|route| format!("editor route:{route}")))
    .chain(viewer.iter().map(|route| format!("viewer route:{route}")))
    .collect();

  assert_eq!(opened, expected);
}

// What the console gives a unit that asks for every right the file opens; the naming of a person only where it asks.
fn asked_for(stub: &Stub, unit: &str, names_a_person: bool) {
  for line in lines().unwrap().iter().filter(|line| line.subject == "service:?") {
    if line.relation != "act_for" || names_a_person {
      stub.granting(unit, &line.relation, &line.object);
    }
  }
}

fn service(stub: &Stub, mode: Mode) -> AccountService {
  AccountService {
    address: stub.address.clone(),
    token: "relations-token".to_owned(),
    key: None,
    mode,
  }
}

#[tokio::test]
async fn the_declaration_is_made_under_the_unit_s_key_and_gives_its_callers_their_doors() {
  let stub = Stub::new().await;
  let data = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(data.path().join("env/identity")).unwrap();
  std::fs::write(data.path().join("env/identity/agency.token"), "agency-key\n").unwrap();
  stub.key("agency-key", "agency");

  declare(&service(&stub, Mode::Console), data.path()).await;

  let declared = stub.declared();

  assert_eq!(declared.len(), 1);
  assert_eq!(declared[0].0, "agency");
  assert_eq!(declared[0].1["relations"].as_array().unwrap().len(), lines().unwrap().len());
}

/// The route and the `Caller-Key` of each call a stand-in took.
type Heard = Arc<Mutex<Vec<(String, Option<String>)>>>;

// A stand-in that writes down the route and the `Caller-Key` of every call and answers each one the same object.
async fn keys_heard() -> (String, Heard) {
  let heard = Heard::default();
  let writing = heard.clone();
  let app = axum::Router::new().fallback(move |method: Method, uri: Uri, headers: HeaderMap| {
    let key = headers.get("caller-key").map(|value| value.to_str().unwrap().to_owned());

    writing.lock().unwrap().push((format!("{method} {}", uri.path()), key));

    async { axum::Json(serde_json::json!({ "caller": "agency", "holds": true })) }
  });
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (address, heard)
}

#[tokio::test]
async fn every_ask_of_the_chain_carries_agency_s_key_where_it_holds_one() {
  for key in [Some("agency-key"), None] {
    let (address, heard) = keys_heard().await;
    let service = AccountService {
      address,
      token: "relations-token".to_owned(),
      key: key.map(str::to_owned),
      mode: Mode::Console,
    };

    chain::declare(&service).await.unwrap();
    chain::resolve(&service, "agency.persona", chain::Subject::Person(4)).await.unwrap();
    chain::entry(&service, "agency.persona", "person:4", 4).await.unwrap();
    chain::write_value(&service, "agency.persona", "person:4", 4, serde_json::Value::Null)
      .await
      .unwrap();
    chain::write_delegation(&service, "agency.persona", "person:4", 4, "allow")
      .await
      .unwrap();
    chain::write_rules(&service, "agency.persona", "person:4", 4, serde_json::json!([]))
      .await
      .unwrap();
    chain::read(&service, "/units/2", None).await.unwrap();
    chain::of(&service)
      .check_caller("another-key", "viewer", "agency/route:x", None)
      .await
      .unwrap();

    let heard = heard.lock().unwrap();

    assert!(heard.iter().any(|(route, _)| route.ends_with("/resolve")), "{heard:?}");
    assert!(heard.iter().all(|(_, sent)| sent.as_deref() == key), "{key:?}: {heard:?}");
  }
}

#[tokio::test]
async fn a_declaration_the_service_refuses_is_said_and_never_asked_again() {
  let stub = Stub::new().await;
  let data = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(data.path().join("env/identity")).unwrap();
  std::fs::write(data.path().join("env/identity/agency.token"), "agency-key").unwrap();
  stub.key("agency-key", "agency");
  stub.refusing_declarations(true);

  tokio::time::timeout(Duration::from_secs(20), declare(&service(&stub, Mode::Console), data.path()))
    .await
    .expect("a refusal ends the declaration");

  assert!(stub.declared().is_empty());
}

#[tokio::test]
async fn nothing_is_declared_where_the_unit_holds_no_key_or_the_platform_judges_nothing() {
  let stub = Stub::new().await;
  let data = tempfile::tempdir().unwrap();

  stub.key("agency-key", "agency");
  declare(&service(&stub, Mode::Console), data.path()).await;

  std::fs::create_dir_all(data.path().join("env/identity")).unwrap();
  std::fs::write(data.path().join("env/identity/agency.token"), "agency-key").unwrap();
  declare(&service(&stub, Mode::Standalone), data.path()).await;
  declare(&AccountService::default(), data.path()).await;

  assert!(stub.declared().is_empty());
}

#[tokio::test]
async fn the_work_units_keys_pass_the_doors_the_declaration_gives_them_and_no_other() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let data = home.path().join("data");
  let stub = Stub::on(scratch.db(), &data).await;
  let (get, post, put) = (Method::GET, Method::POST, Method::PUT);
  let doors: [(&str, &[(&Method, &str)]); 9] = [
    (
      "pocket",
      &[
        (&post, "/installed-items/{ownerAccount}/{appId}/place"),
        (&get, "/own-items/{ownerAccount}/{kind}/{name}"),
        (&post, "/review-runs"),
        (&post, "/translation-runs"),
      ],
    ),
    (
      "project",
      &[
        (&post, "/role-agents"),
        (&get, "/supervisors"),
        (&get, "/roles"),
        (&get, "/models"),
        (&get, "/repositories"),
        (&get, "/jobs"),
        (&put, "/hooks/{point}"),
      ],
    ),
    (
      "note",
      &[
        (&post, "/role-agents"),
        (&post, "/slot-requests"),
        (&post, "/sessions"),
        (&get, "/supervisors"),
      ],
    ),
    ("work", &[(&get, "/supervisors"), (&get, "/role-agents"), (&get, "/person-nodes")]),
    (
      "research",
      &[
        (&post, "/slot-requests"),
        (&post, "/sessions"),
        (&post, "/translation-runs"),
        (&get, "/roles"),
        (&get, "/repositories"),
        (&get, "/launch-room"),
      ],
    ),
    ("voice", &[(&post, "/slot-requests"), (&post, "/sessions")]),
    ("mail", &[(&get, "/person-nodes")]),
    ("theater", &[(&get, "/person-ground")]),
    ("receiver", &[(&post, "/translation-runs")]),
  ];

  declare(&service(&stub, Mode::Console), &data).await;

  for (unit, open) in doors {
    let key = format!("{unit}-key");

    stub.key(&key, unit);
    asked_for(&stub, unit, unit == "project");

    for (method, path) in open {
      let caller = judge(&ground, &key, &Door::of(method, path), None).await;

      assert_eq!(caller.ok().as_deref(), Some(unit), "{unit} {method} {path}");
    }

    let shut = judge(&ground, &key, &Door::of(&post, "/person-nodes"), None).await;

    assert!(shut.is_err(), "{unit} holds no change of a node record");
  }

  let placing = Door::of(&post, "/installed-items/{ownerAccount}/{appId}/place");

  assert!(
    judge(&ground, "research-key", &placing, None).await.is_err(),
    "no other service places an item"
  );

  let wording = Door::of(&post, "/translation-runs");

  assert!(
    judge(&ground, "receiver-key", &wording, Some(7)).await.is_ok(),
    "the receiver names a line's owner"
  );

  let supervisors = Door::of(&get, "/supervisors");

  assert!(judge(&ground, "project-key", &supervisors, Some(7)).await.is_ok());
  assert!(
    judge(&ground, "note-key", &supervisors, Some(7)).await.is_err(),
    "only the project names a person"
  );
}

#[tokio::test]
async fn the_telegram_provider_s_key_reads_the_supervisors_and_changes_none() {
  let stub = Stub::new().await;
  let data = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(data.path().join("env/identity")).unwrap();
  std::fs::write(data.path().join("env/identity/agency.token"), "agency-key").unwrap();
  stub.key("agency-key", "agency").key("telegram-key", "telegram");
  declare(&service(&stub, Mode::Console), data.path()).await;
  asked_for(&stub, "telegram", false);

  let chain = chain::of(&service(&stub, Mode::Console));

  for (relation, holds) in [("viewer", true), ("editor", false)] {
    let verdict = chain
      .check_caller("telegram-key", relation, "agency/route:supervisors", None)
      .await
      .unwrap();

    assert_eq!(verdict.holds, holds, "{relation}");
  }
}

// The caller checks of one account service travel one kept client, so a second check reuses the first's connection
// instead of building a client, reading the root certificates and opening a connection of its own.
#[tokio::test]
async fn the_caller_checks_of_one_account_service_reuse_one_connection() {
  use std::collections::BTreeSet;
  use std::net::SocketAddr;

  use axum::extract::ConnectInfo;
  use axum::routing::post;

  let peers: Arc<Mutex<BTreeSet<SocketAddr>>> = Arc::default();
  let seen = peers.clone();
  let app = axum::Router::new().route(
    "/callers/check",
    post(move |ConnectInfo(peer): ConnectInfo<SocketAddr>| {
      let seen = seen.clone();

      async move {
        seen.lock().unwrap().insert(peer);
        axum::Json(serde_json::json!({ "caller": "agency", "holds": true }))
      }
    }),
  );
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move {
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await
  });

  let service = AccountService {
    address,
    token: "kept-client-token".to_owned(),
    key: Some("kept-client-key".to_owned()),
    mode: Mode::Console,
  };

  for _ in 0..3 {
    let verdict = chain::of(&service)
      .check_caller("kept-client-key", "viewer", "agency/door:any", None)
      .await
      .expect("the account service answers");

    assert!(verdict.holds);
  }

  assert_eq!(peers.lock().unwrap().len(), 1, "every check opened a connection of its own");
}

// A unit tries again under an older token only where the answer does not say its key was taken.
#[tokio::test(flavor = "multi_thread")]
async fn a_path_no_route_answers_is_not_found_to_a_known_key_and_a_taken_key_is_said() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let data = home.path().join("data");
  let stub = Stub::on(scratch.db(), &data).await;

  stub.key("web-key", "web").key("narrow-key", "unit-a");
  declare(&service(&stub, Mode::Console), &data).await;
  stub.allow("unit-a", "editor", "agency/route:person-nodes").allow(
    "unit-a",
    "editor",
    "agency/route:fallback",
  );

  let port = front(Arc::new(ground)).await;
  let ask = async |method: Method, path: &str, key: &str| {
    let answer = reqwest::Client::new()
      .request(method, format!("http://127.0.0.1:{port}{path}"))
      .bearer_auth(key)
      .send()
      .await
      .unwrap();

    (answer.status().as_u16(), answer.headers().contains_key("key-taken"))
  };

  assert_eq!(ask(Method::GET, "/console-manifest", "web-key").await, (404, true));
  assert_eq!(ask(Method::GET, "/console-manifest", "no-key").await, (401, false));
  assert_eq!(ask(Method::GET, "/supply-sources", "web-key").await, (403, true), "no person is named");
  assert_eq!(
    ask(Method::DELETE, "/person-nodes/7", "narrow-key").await,
    (403, false),
    "the key holds no editor on the node"
  );

  let added = reqwest::Client::new()
    .patch(format!("http://127.0.0.1:{port}/fallback"))
    .bearer_auth("narrow-key")
    .json(&serde_json::json!({ "action": "add-account" }))
    .send()
    .await
    .unwrap();
  let said = (added.status().as_u16(), added.headers().contains_key("key-taken"));
  let why = added.text().await.unwrap();

  assert_eq!(said, (403, false), "{why}");
  assert!(why.contains("secret-space:platform"), "{why}");
}
