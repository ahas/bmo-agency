//! The worker ask: a slot of the worker role asked under the source `ask` and waited for however long the line
//! takes, one run of the role at the task's folder on the road the slot carries, its words and the files it
//! changed answered and the slot finished; a repository's checkout of this machine is worked in and one on a
//! node is refused (docs/tools.md, 「The worker ask」).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tool_call::account_service::{AccountService, Mode};
use tool_call::{Control, Session};
use worker_ask_tool::{Api, AskInput, ask_with};

#[derive(Default)]
struct Asked {
  slot: Option<Value>,
  admissions: usize,
  started: Option<Value>,
  sent: Option<(String, Value)>,
  finished: Vec<Value>,
  translated: Option<Value>,
  translated_before_slot: bool,
  // The open requests the line lists, how often they were read, and the owners released.
  open: Vec<Value>,
  listed: usize,
  released: Vec<String>,
}

#[derive(Clone)]
struct Stub {
  folder: String,
  // How many admissions answer the slot not let in before one lets it in.
  waits: usize,
  // Whether the send is refused.
  refuses: bool,
  // How the send came to its end, where it is not an answer, and whether the run changed no file.
  ends: Option<Value>,
  changes_nothing: bool,
  asked: Arc<Mutex<Asked>>,
}

fn stub(folder: &std::path::Path, waits: usize) -> Stub {
  Stub {
    folder: folder.to_string_lossy().into_owned(),
    waits,
    refuses: false,
    ends: None,
    changes_nothing: false,
    asked: Arc::default(),
  }
}

fn slot(state: &str) -> Value {
  json!({ "token": "t1", "state": state, "role": "worker", "provider": "deepseek", "model": "deepseek-flash" })
}

async fn repositories(State(stub): State<Stub>) -> Json<Value> {
  Json(json!({ "items": [
    { "name": "bmo", "path": "/work/bmo", "nodeName": null,
      "checkouts": [{ "name": "bmo-w1", "path": stub.folder, "nodeName": null },
                    { "name": "bmo@n3", "path": "/work/bmo-n3", "nodeName": "n3" }] },
  ], "more": false }))
}

async fn ask_slot(State(stub): State<Stub>, Json(body): Json<Value>) -> (StatusCode, Json<Value>) {
  stub.asked.lock().unwrap().slot = Some(body);

  (StatusCode::CREATED, Json(slot("waiting")))
}

async fn move_slot(State(stub): State<Stub>, Json(body): Json<Value>) -> Json<Value> {
  let mut asked = stub.asked.lock().unwrap();

  match body["state"].as_str() {
    Some("bound") => Json(slot("active")),
    Some("finished") => {
      asked.finished.push(body);
      Json(json!({ "held": true }))
    }
    _ => {
      asked.admissions += 1;

      if asked.admissions > stub.waits {
        Json(json!({ "request": slot("active"), "demand": null }))
      } else {
        Json(json!({ "request": null, "demand": null }))
      }
    }
  }
}

async fn read_slot() -> Json<Value> {
  Json(slot("waiting"))
}

async fn open_slots(State(stub): State<Stub>) -> Json<Value> {
  let mut asked = stub.asked.lock().unwrap();

  asked.listed += 1;

  Json(json!({ "items": asked.open, "more": false }))
}

async fn release(State(stub): State<Stub>, Query(query): Query<BTreeMap<String, String>>) -> Json<Value> {
  stub.asked.lock().unwrap().released.push(query["owner"].clone());

  Json(json!({ "released": 1 }))
}

async fn start(State(stub): State<Stub>, Json(body): Json<Value>) -> (StatusCode, Json<Value>) {
  stub.asked.lock().unwrap().started = Some(body);

  (StatusCode::CREATED, Json(json!({ "id": "worker@run:1" })))
}

async fn send(
  Path(id): Path<String>,
  State(stub): State<Stub>,
  Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
  stub.asked.lock().unwrap().sent = Some((id.clone(), body));

  if stub.refuses {
    return (StatusCode::CONFLICT, Json(json!({ "error": "the session is in a run" })));
  }

  if let Some(ends) = stub.ends {
    return (StatusCode::CREATED, Json(ends));
  }

  let answer = format!("Done in {} via {id}.", stub.folder);

  (StatusCode::CREATED, Json(json!({ "answer": answer, "outcome": "answered" })))
}

async fn lines(State(stub): State<Stub>) -> Json<Value> {
  if stub.changes_nothing {
    return Json(json!({ "lines": [] }));
  }

  Json(json!({ "lines": [
    { "kind": "bashEditDiff", "path": format!("{}/a.rs", stub.folder) },
    { "kind": "edit", "path": format!("{}/b.rs", stub.folder) },
    { "kind": "edit", "path": "/elsewhere/c.rs" }
  ] }))
}

// A stand-in gate reading every original into the one English text, keeping what it was asked.
async fn translations(State(stub): State<Stub>, Json(body): Json<Value>) -> Json<Value> {
  let mut asked = stub.asked.lock().unwrap();

  asked.translated_before_slot = asked.slot.is_none();
  asked.translated = Some(body);

  Json(json!({ "readings": [{ "text": "Add a file named notes.md.", "whole": true }] }))
}

async fn server(stub: Stub) -> Api {
  let app = Router::new()
    .route("/repositories", get(repositories))
    .route("/slot-requests", post(ask_slot).get(open_slots).delete(release))
    .route("/slot-requests/{token}", patch(move_slot).get(read_slot))
    .route("/sessions", post(start))
    .route("/sessions/{id}/messages", post(send))
    .route("/log/agents/{name}/lines", get(lines))
    .route("/translations", post(translations))
    .with_state(stub);
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  Api {
    control: Control {
      port,
      token: "control".to_owned(),
      old_token: None,
    },
    pace: Duration::from_millis(10),
  }
}

/// No variable beyond the record's own, so what the shell running the suite holds reaches no ask.
fn bare(_: &str) -> Option<String> {
  None
}

fn session(root: &std::path::Path) -> Session {
  Session {
    variables: BTreeMap::from([
      ("BMO_DATA_DIR".to_owned(), root.to_string_lossy().into_owned()),
      ("BMO_RUN_AGENT".to_owned(), "bmo".to_owned()),
    ]),
    ..Session::default()
  }
}

fn asked(words: &str, folder: &std::path::Path) -> AskInput {
  AskInput {
    words: words.into(),
    folder: Some(folder.to_string_lossy().into_owned()),
    app: None,
  }
}

#[tokio::test]
async fn a_slot_waits_in_line_and_the_worker_run_answers_with_its_words_and_the_files_it_changed() {
  let home = tempfile::tempdir().unwrap();
  let folder = home.path().join("scratch");
  std::fs::create_dir_all(&folder).unwrap();
  let stub = stub(&folder, 3);
  let held = stub.asked.clone();
  let api = server(stub).await;
  let answer = ask_with(&api, &bare, &session(home.path()), asked("add a file", &folder)).await;
  let answer = serde_json::to_string(&answer).unwrap();

  assert!(answer.contains("Done in"), "{answer}");
  assert!(answer.contains("via worker@run:1"), "{answer}");
  assert!(answer.contains("a.rs") && answer.contains("b.rs"), "{answer}");
  assert!(!answer.contains("c.rs"), "a file outside the folder is not the run's: {answer}");

  let held = held.lock().unwrap();
  let slot = held.slot.clone().unwrap();

  assert_eq!(slot["role"], "worker");
  assert_eq!(slot["source"], "ask");
  assert_eq!(slot["askedBy"], "bmo");
  assert_eq!(slot["path"], folder.display().to_string());
  assert_eq!(held.admissions, 4, "it asked for its admission as long as the line held it");

  let started = held.started.clone().unwrap();

  assert_eq!(started["scope"], "role");
  assert_eq!(started["slot"], "t1", "the run starts on the slot it was let in on");
  assert_eq!(started["cwd"], folder.display().to_string());
  assert!(
    started.get("provider").is_none() && started.get("options").is_none(),
    "the road is the slot's"
  );

  let (session, body) = held.sent.clone().unwrap();

  assert_eq!(session, "worker@run:1");
  assert!(
    body.get("model").is_none() && body.get("mapping").is_none(),
    "the send's road is the session's"
  );
  assert_eq!(body["endsSession"], true, "agency ends the session, and the slot with it");
  assert!(held.finished.is_empty(), "{:?}", held.finished);
}

#[tokio::test]
async fn a_run_that_failed_stopped_or_said_nothing_is_answered_as_a_failure_saying_why() {
  let home = tempfile::tempdir().unwrap();

  for (ends, changes_nothing, said) in [
    (
      json!({ "outcome": "failed", "reason": "the node was lost", "answer": null }),
      true,
      "the node was lost",
    ),
    (
      json!({ "outcome": "failed", "answer": null, "engineError": { "kind": "overloaded" } }),
      true,
      "overloaded",
    ),
    (json!({ "outcome": "stopped", "answer": "half done" }), false, "half done"),
    (json!({ "outcome": "answered", "answer": "  " }), true, "no words and changed no file"),
  ] {
    let stub = Stub {
      ends: Some(ends),
      changes_nothing,
      ..stub(home.path(), 0)
    };
    let api = server(stub).await;
    let answer = ask_with(&api, &bare, &session(home.path()), asked("do it", home.path())).await;
    let answer = serde_json::to_value(&answer).unwrap();

    assert_eq!(answer["isError"], true, "{answer}");
    assert!(answer.to_string().contains(said), "{answer}");
  }
}

#[tokio::test]
async fn a_send_that_does_not_come_back_gives_its_slot_back() {
  let home = tempfile::tempdir().unwrap();
  let stub = Stub {
    refuses: true,
    ..stub(home.path(), 0)
  };
  let held = stub.asked.clone();
  let api = server(stub).await;
  let answer =
    serde_json::to_string(&ask_with(&api, &bare, &session(home.path()), asked("do it", home.path())).await)
      .unwrap();

  assert!(answer.contains("the run did not come back"), "{answer}");

  let held = held.lock().unwrap();

  assert_eq!(held.finished.len(), 1, "{:?}", held.finished);
  assert_eq!(held.finished[0]["cancel"], false);
}

#[tokio::test]
async fn only_what_a_dead_ask_left_unbound_is_given_back_before_the_slot_and_while_it_waits() {
  let home = tempfile::tempdir().unwrap();
  let stub = stub(home.path(), 30);
  let held = stub.asked.clone();
  // No process holds the highest number.
  let gone = u32::MAX;
  let request = |owner: String, source: &str, session: Option<&str>| json!({ "owner": owner, "source": source, "session": session });

  held.lock().unwrap().open = vec![
    request(format!("ask:bmo:1:{gone}"), "ask", None),
    request(format!("ask:bmo:2:{}", std::process::id()), "ask", None),
    request(format!("ask:bmo:3:{gone}"), "ask", Some("worker@run:9")),
    request(format!("ask:bmo:4:{gone}"), "job", None),
  ];

  let api = server(stub).await;

  ask_with(&api, &bare, &session(home.path()), asked("do it", home.path())).await;

  let held = held.lock().unwrap();
  let dead = format!("ask:bmo:1:{gone}");

  assert_eq!(held.listed, 2, "once before the slot, once in thirty looks");
  assert_eq!(held.released, [dead.clone(), dead]);
}

#[tokio::test]
async fn a_repository_checkout_of_this_machine_is_worked_in_and_one_on_a_node_is_refused() {
  let home = tempfile::tempdir().unwrap();
  let stub = stub(home.path(), 0);
  let held = stub.asked.clone();
  let api = server(stub).await;

  let node = asked("do it", std::path::Path::new("/work/bmo-n3"));
  let answer = serde_json::to_string(&ask_with(&api, &bare, &session(home.path()), node).await).unwrap();

  assert!(answer.contains("on n3"), "{answer}");
  assert!(held.lock().unwrap().slot.is_none(), "nothing was asked");

  let answer =
    serde_json::to_string(&ask_with(&api, &bare, &session(home.path()), asked("do it", home.path())).await)
      .unwrap();

  assert!(answer.contains("Done in"), "{answer}");
  assert_eq!(held.lock().unwrap().slot.clone().unwrap()["path"], home.path().display().to_string());
}

// "an app names a personal app of the person the session acts for: the run works in that app's folder of 'my apps'
// and its words are led by the app guide; an app and a folder together, and an app under a record naming no
// account, are refused"
#[tokio::test]
async fn an_app_s_run_works_in_its_folder_of_my_apps_led_by_the_guide() {
  let home = tempfile::tempdir().unwrap();
  let folder = home.path().join("my-apps").join("weekly_summary");
  let stub = stub(&folder, 0);
  let held = stub.asked.clone();
  let api = server(stub).await;
  let app = |folder: Option<&str>, app: &str| AskInput {
    words: "sum up the week's notes".into(),
    folder: folder.map(str::to_owned),
    app: Some(app.to_owned()),
  };
  let owned = Session {
    owner_account: Some("8".to_owned()),
    ..session(home.path())
  };
  let refused = |answer: tool_call::Answer| serde_json::to_string(&answer).unwrap();

  assert!(
    refused(ask_with(&api, &bare, &owned, app(Some("/work/x"), "weekly_summary")).await)
      .contains("not both")
  );
  assert!(
    refused(ask_with(&api, &bare, &session(home.path()), app(None, "weekly_summary")).await)
      .contains("acts for no person")
  );
  assert!(refused(ask_with(&api, &bare, &owned, app(None, "../up")).await).contains("no app's name"));
  assert!(held.lock().unwrap().slot.is_none(), "nothing was asked");

  let answer = refused(ask_with(&api, &bare, &owned, app(None, "weekly_summary")).await);

  assert!(answer.contains("Done in"), "{answer}");

  let held = held.lock().unwrap();

  assert_eq!(held.slot.clone().unwrap()["path"], folder.display().to_string());
  assert_eq!(held.started.clone().unwrap()["cwd"], folder.display().to_string());

  let prompt = held.sent.clone().unwrap().1["prompt"].as_str().unwrap().to_owned();

  assert!(prompt.contains("the personal app weekly_summary"), "{prompt}");
  assert!(prompt.contains("sum up the week's notes"), "{prompt}");
  assert!(prompt.contains("# Writing a personal app"), "the guide leads the words: {prompt}");
}

#[tokio::test]
async fn empty_words_are_refused_before_a_slot_is_asked() {
  let home = tempfile::tempdir().unwrap();
  let stub = stub(home.path(), 0);
  let held = stub.asked.clone();
  let api = server(stub).await;
  let answer =
    serde_json::to_string(&ask_with(&api, &bare, &session(home.path()), asked("  ", home.path())).await)
      .unwrap();

  assert!(answer.contains("words must not be empty"), "{answer}");
  assert!(held.lock().unwrap().slot.is_none());
}

#[test]
fn the_account_service_is_read_from_the_environment_or_the_web_unit_s_env_file() {
  let root = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(root.path().join("env")).unwrap();
  std::fs::write(
    root.path().join("env").join("web.env"),
    "WEB_ADDRESS=http://127.0.0.1:4/\nWEB_TOKEN=from-file\n",
  )
  .unwrap();

  assert_eq!(
    AccountService::read(root.path(), Mode::Console, |_| None),
    AccountService {
      address: "http://127.0.0.1:4".into(),
      token: "from-file".into(),
      key: None,
      mode: Mode::Console,
    }
  );

  let token = root.path().join("web.token");

  std::fs::write(&token, "in-a-file\n").unwrap();

  let token = token.to_string_lossy().into_owned();
  let named = AccountService::read(root.path(), Mode::Console, |name| match name {
    "WEB_ADDRESS" => Some("http://127.0.0.1:5".into()),
    "WEB_TOKEN_FILE" => Some(token.clone()),
    _ => None,
  });

  assert_eq!(named.address, "http://127.0.0.1:5");
  assert_eq!(named.token, "from-file", "a token by value in the env file stands before a file named");
}

#[tokio::test]
async fn agency_is_asked_where_the_data_roots_env_file_names_it() {
  let agency = super::agency_named_by_its_file().await;
  let api = Api::read(agency.root.path(), |_| None).unwrap();
  let input = AskInput {
    words: "fix the typo".to_owned(),
    folder: Some("/work/elsewhere".to_owned()),
    app: None,
  };

  ask_with(&api, &bare, &session(agency.root.path()), input).await;

  agency.assert_asked_under_the_files_token();
}

#[tokio::test]
async fn korean_words_reach_the_run_in_english_through_the_gate_the_record_names() {
  let home = tempfile::tempdir().unwrap();
  let folder = home.path().join("scratch");
  std::fs::create_dir_all(&folder).unwrap();
  let stub = stub(&folder, 0);
  let held = stub.asked.clone();
  let api = server(stub).await;
  let token = home.path().join("gate.token");
  std::fs::write(&token, "gate-token").unwrap();
  let mut session = session(home.path());
  session
    .variables
    .insert("BMO_GATE_URL".to_owned(), format!("http://127.0.0.1:{}", api.control.port));
  session
    .variables
    .insert("BMO_GATE_TOKEN_FILE".to_owned(), token.to_string_lossy().into_owned());
  // Korean words, their syllables counted out rather than written into the test.
  let korean: String = (0..5).map(|at| char::from_u32(0xac00 + at * 29).unwrap()).collect();

  ask_with(&api, &bare, &session, asked(&korean, &folder)).await;

  let held = held.lock().unwrap();
  let translated = held.translated.clone().unwrap();
  let (_, send) = held.sent.clone().unwrap();

  assert!(held.translated_before_slot, "no slot is held while the words are translated");
  assert_eq!(translated["language"], "en");
  assert_eq!(translated["originals"][0], korean.as_str());
  assert!(send["prompt"].as_str().unwrap().ends_with("\n\nAdd a file named notes.md."), "{send}");
  assert!(!send["prompt"].as_str().unwrap().contains(&korean), "{send}");
}

/// A receiver of the test's own, answering one acting-account body, and the two variables a call reads it
/// from. A test names the answer, never the road.
async fn receiver(answer: Value) -> BTreeMap<String, String> {
  let answer = Arc::new(Mutex::new(answer));
  let app = Router::new().route(
    "/acting-account",
    get(move || {
      let answer = answer.clone();

      async move { Json(answer.lock().unwrap().clone()) }
    }),
  );
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  BTreeMap::from([
    ("RECEIVER_ADDRESS".to_owned(), format!("http://127.0.0.1:{port}")),
    ("RECEIVER_TOKEN".to_owned(), "a-token".to_owned()),
  ])
}

/// A call acting for an account rather than for the deployment's own hand, reading the receiver this file
/// stands for it.
async fn acting(home: &std::path::Path, answer: Value) -> Session {
  let mut session = session(home);

  session.owner_account = Some("60".to_owned());
  session.variables.extend(receiver(answer).await);

  session
}

// "a folder beyond the caller's own ground is refused in the one sentence, and its name is never carried to
// agency; a folder of its own ground is carried to the slot as the place it stands at"
#[tokio::test]
async fn a_folder_beyond_the_callers_ground_is_refused_before_agency_hears_its_name() {
  let home = tempfile::tempdir().unwrap();
  let own = home.path().join("own");
  let theirs = home.path().join("someone-else");
  std::fs::create_dir_all(&own).unwrap();
  std::fs::create_dir_all(theirs.join("work")).unwrap();
  let stub = stub(&theirs, 0);
  let held = stub.asked.clone();
  let api = server(stub).await;
  let session = acting(home.path(), json!({ "account": 60, "folders": [own] })).await;

  let answer =
    serde_json::to_string(&ask_with(&api, &bare, &session, asked("do it", &theirs.join("work"))).await)
      .unwrap();

  assert!(answer.contains("path-outside: the path is not one of the caller's own"), "{answer}");
  assert!(held.lock().unwrap().slot.is_none(), "the folder was never named to agency");
  assert_eq!(std::fs::read_dir(&theirs).unwrap().count(), 1, "a refused folder makes nothing");
}

#[tokio::test]
async fn a_folder_of_the_callers_own_ground_is_carried_to_the_slot_as_the_place_it_stands_at() {
  let home = tempfile::tempdir().unwrap();
  let own = home.path().join("own");
  std::fs::create_dir_all(&own).unwrap();
  let named = own.join("the run");
  let stub = stub(&named, 0);
  let held = stub.asked.clone();
  let api = server(stub).await;
  let session = acting(home.path(), json!({ "account": 60, "folders": [own.clone()] })).await;

  ask_with(&api, &bare, &session, asked("do it", &named)).await;

  let slot = held.lock().unwrap().slot.clone().unwrap();

  assert_eq!(
    slot["path"],
    std::fs::canonicalize(&named).unwrap().to_string_lossy().into_owned(),
    "the run is set to the place the judged folder stands at"
  );
  assert!(named.is_dir(), "the folder was made beneath the caller's own ground");
}
