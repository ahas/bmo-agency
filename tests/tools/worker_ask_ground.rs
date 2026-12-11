//! The ground a worker ask judges its `folder` against (docs/account-isolation.md, 「A hosted entry's path」):
//! a folder of the caller's own made and answered where it stands, a folder beyond that ground refused in one
//! sentence that says nothing of whether it stands, and the machine whole for a hand naming no account, for a
//! job's run, for an account the account service's relations answer `admin` on the platform, and for any account
//! of a standalone deployment.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use tool_call::{Labels, Session};
use worker_ask_tool::ground::{OUTSIDE, Reach};

/// A receiver of this file's own: one answer, and every path it was asked for.
#[derive(Clone)]
struct Receiver {
  answer: Arc<Mutex<Value>>,
  asked: Arc<Mutex<Vec<String>>>,
}

impl Receiver {
  fn count(&self) -> usize {
    self.asked.lock().unwrap().len()
  }
}

async fn acting(State(stand): State<Receiver>) -> Json<Value> {
  stand.asked.lock().unwrap().push("/acting-account".to_owned());

  Json(stand.answer.lock().unwrap().clone())
}

/// The receiver standing at an address of its own, and the two variables a call reads it from.
async fn receiver(answer: Value) -> (Receiver, BTreeMap<String, String>) {
  let stand = Receiver {
    answer: Arc::new(Mutex::new(answer)),
    asked: Arc::new(Mutex::new(Vec::new())),
  };
  let app = Router::new().route("/acting-account", get(acting)).with_state(stand.clone());
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (
    stand,
    BTreeMap::from([
      ("RECEIVER_ADDRESS".to_owned(), format!("http://127.0.0.1:{port}")),
      ("RECEIVER_TOKEN".to_owned(), "a-token".to_owned()),
    ]),
  )
}

/// One account's own folder beside a folder of somebody else's, a link inside the own folder leading out of it,
/// and the answered folder of a room that does not stand yet.
struct Ground {
  root: tempfile::TempDir,
  own: PathBuf,
  theirs: PathBuf,
  out_link: PathBuf,
  room: PathBuf,
}

impl Ground {
  fn new() -> Self {
    let root = tempfile::tempdir().unwrap();
    let own = root.path().join("own");
    let theirs = root.path().join("someone-else");
    let out_link = own.join("looks-own");
    let room = root.path().join("collected").join("112");

    std::fs::create_dir_all(&own).unwrap();
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(theirs.join("private.txt"), "what the owner wrote").unwrap();
    std::os::unix::fs::symlink(&theirs, &out_link).unwrap();

    Self {
      root,
      own,
      theirs,
      out_link,
      room,
    }
  }

  fn text(&self, path: &Path) -> String {
    path.to_string_lossy().into_owned()
  }

  /// The receiver's answer for the account: these folders of its own.
  fn answer(&self) -> Value {
    json!({ "account": 60, "folders": [self.own, self.room] })
  }
}

/// No variable beyond the record's own, so what the shell running the suite holds reaches no call.
fn bare(_: &str) -> Option<String> {
  None
}

/// A call acting for its account in a turn of its own, reading the receiver the variables name.
fn call(root: &Path, mut variables: BTreeMap<String, String>) -> Session {
  variables.insert("BMO_DATA_DIR".to_owned(), root.to_string_lossy().into_owned());
  variables.insert("BMO_TURN_AGENT".to_owned(), "agent-a".to_owned());

  Session {
    owner_account: Some("60".to_owned()),
    variables,
    ..Session::default()
  }
}

/// The reach of a call acting for an account, on the answer the test names.
async fn own_reach(ground: &Ground) -> Reach {
  let (_, variables) = receiver(ground.answer()).await;

  Reach::of(&call(ground.root.path(), variables), &bare)
    .await
    .expect("the receiver answers the ground")
}

#[tokio::test]
async fn a_folder_of_the_callers_own_ground_is_made_and_answered_where_it_stands() {
  let ground = Ground::new();
  let reached = own_reach(&ground).await;
  let named = ground.own.join("notes").join("chapter-1");

  let stands = reached.work_folder(&ground.text(&named)).expect("its own ground reaches it");

  assert!(stands.is_dir(), "the folder was made");
  assert_eq!(stands, std::fs::canonicalize(&named).unwrap(), "answered as the place it stands at");
}

#[tokio::test]
async fn a_folder_under_an_answered_folder_that_does_not_stand_yet_is_made() {
  let ground = Ground::new();
  let reached = own_reach(&ground).await;
  let named = ground.room.join("the run");

  let stands = reached.work_folder(&ground.text(&named)).expect("an answered folder is stood up first");

  assert!(
    ground.room.is_dir() && stands.is_dir(),
    "the answered folder and the folder below it both stand"
  );
}

#[tokio::test]
async fn a_folder_of_somebody_else_is_refused_without_saying_whether_it_stands() {
  let ground = Ground::new();
  let reached = own_reach(&ground).await;
  let beyond = [
    ground.text(&ground.theirs.join("private")),
    ground.text(&ground.theirs.join("nowhere")),
    ground.text(&ground.out_link.join("underneath")),
    format!("{}/../someone-else/climbed", ground.own.display()),
    "/nowhere/at/all".to_owned(),
    "notes".to_owned(),
  ];

  for named in beyond {
    assert_eq!(reached.work_folder(&named).expect_err("beyond the caller's ground"), OUTSIDE, "{named}");
  }

  assert_eq!(
    std::fs::read(ground.theirs.join("private.txt")).unwrap(),
    b"what the owner wrote",
    "nothing of it was touched"
  );
  for absent in ["nowhere", "climbed", "all"] {
    assert!(!ground.theirs.join(absent).exists(), "nothing was made for {absent}");
  }
  assert!(
    !ground.root.path().join("notes").exists(),
    "a bare name reaches none of several folders"
  );
}

#[tokio::test]
async fn a_hand_that_names_no_account_makes_the_folder_as_it_always_did() {
  let ground = Ground::new();
  let (stand, _) = receiver(ground.answer()).await;
  let session = Session {
    variables: BTreeMap::from([("BMO_DATA_DIR".to_owned(), ground.text(ground.root.path()).clone())]),
    ..Session::default()
  };
  let reached = Reach::of(&session, &bare)
    .await
    .expect("a hand naming no account keeps the machine whole");
  let named = ground.theirs.join("as-written");

  let stands = reached.work_folder(&ground.text(&named)).expect("anywhere of this machine");

  assert_eq!(stands, named, "answered as its own words named it");
  assert!(stands.is_dir());
  assert_eq!(stand.count(), 0, "a hand that keeps the machine whole asks nothing");
}

#[tokio::test]
async fn a_jobs_run_keeps_todays_behaviour_and_asks_nothing() {
  let ground = Ground::new();
  let (stand, variables) = receiver(ground.answer()).await;
  let mut session = call(ground.root.path(), variables);
  session.variables.insert("BMO_TASK_LOCKED".to_owned(), "1".to_owned());
  let reached = Reach::of(&session, &bare).await.expect("a job's run is the deployment's own hand");
  let named = ground.theirs.join("from-a-job");

  let stands = reached.work_folder(&ground.text(&named)).expect("anywhere of this machine");

  assert!(stands.is_dir());
  assert_eq!(stand.count(), 0, "the receiver is asked nothing for a job's run");
}

#[tokio::test]
async fn a_jobs_marker_the_environment_alone_holds_keeps_the_machine_whole() {
  let ground = Ground::new();
  let (stand, variables) = receiver(ground.answer()).await;
  let session = call(ground.root.path(), variables);
  let job = |name: &str| (name == "BMO_TASK_LOCKED").then(|| "1".to_owned());

  let reached = Reach::of(&session, &job).await.expect("a job's run is the deployment's own hand");

  assert!(
    matches!(reached, Reach::Machine),
    "the environment's marker stands where the record names none"
  );
  assert_eq!(stand.count(), 0, "the receiver is asked nothing for a job's run");
}

#[tokio::test]
async fn a_platform_administrators_account_keeps_the_machine_whole() {
  let ground = Ground::new();
  let (stand, variables) = receiver(ground.answer()).await;
  let session = call(ground.root.path(), variables);
  let relations = crate::support::relations::Stub::new().await;

  relations.name_to(ground.root.path());
  relations.admin(60);

  let reached = Reach::of(&session, &bare)
    .await
    .expect("a platform administrator keeps the machine whole");
  let named = ground.theirs.join("as-administrator");

  let stands = reached.work_folder(&ground.text(&named)).expect("any folder, as it was");

  assert!(stands.is_dir());
  assert_eq!(stand.count(), 0, "the relations answer it, and the receiver is asked nothing");
}

// A standalone deployment judges no permission: every account is a platform administrator's, with no account
// service named and none asked (docs/account-isolation.md, 「The platform mode」).
#[tokio::test]
async fn a_standalone_deployment_keeps_the_machine_whole_asking_no_account_service() {
  let ground = Ground::new();
  let (stand, variables) = receiver(ground.answer()).await;
  let session = call(ground.root.path(), variables);

  std::fs::create_dir_all(ground.root.path().join("env")).unwrap();
  std::fs::write(ground.root.path().join(tool_call::account_service::MODE_FILE), "standalone\n").unwrap();

  let reached = Reach::of(&session, &bare)
    .await
    .expect("a standalone deployment keeps the machine whole");
  let named = ground.theirs.join("standalone");

  assert!(reached.work_folder(&ground.text(&named)).expect("any folder, as it was").is_dir());
  assert_eq!(stand.count(), 0, "the receiver is asked nothing");
}

#[tokio::test]
async fn a_receiver_calling_the_account_an_administrator_widens_nothing() {
  let ground = Ground::new();
  let (_, variables) =
    receiver(json!({ "account": 60, "administrator": true, "folders": [ground.own] })).await;
  let session = call(ground.root.path(), variables);
  let relations = crate::support::relations::Stub::new().await;

  relations.name_to(ground.root.path());

  let reached = Reach::of(&session, &bare).await.expect("the receiver answers the ground");

  assert_eq!(
    reached.work_folder(&ground.text(&ground.theirs.join("work"))).unwrap_err(),
    OUTSIDE,
    "only the relations make a platform administrator"
  );

  // The account service not answering judges the call on its own folders all the same.
  relations.answering(false);

  let reached = Reach::of(&session, &bare).await.expect("the receiver answers the ground");

  assert!(reached.work_folder(&ground.text(&ground.theirs.join("work"))).is_err());
}

/// The reason a call's ground could not be read, panicking where it was read instead.
async fn refused(session: &Session) -> String {
  match Reach::of(session, &bare).await {
    Ok(_) => panic!("a ground was read where none should have been"),
    Err(why) => why,
  }
}

#[tokio::test]
async fn a_turn_that_names_no_supervisor_is_refused_without_asking() {
  let ground = Ground::new();
  let (stand, variables) = receiver(ground.answer()).await;
  let mut held = variables;
  held.remove("BMO_TURN_AGENT");
  held.insert("BMO_DATA_DIR".to_owned(), ground.text(ground.root.path()));
  let session = Session {
    owner_account: Some("60".to_owned()),
    variables: held,
    ..Session::default()
  };

  let why = refused(&session).await;

  assert!(why.starts_with("ground-unknown"), "{why}");
  assert_eq!(stand.count(), 0, "nothing was asked of the receiver");
}

#[tokio::test]
async fn a_resident_programs_turn_is_read_off_the_run_its_place_names() {
  let ground = Ground::new();
  let (stand, mut variables) = receiver(ground.answer()).await;
  variables.insert("BMO_DATA_DIR".to_owned(), ground.text(ground.root.path()));
  // One record serves every turn of a resident program: it names the place, never the turn's agent.
  let place = ground.root.path().join("place");
  std::fs::create_dir_all(&place).unwrap();
  let session = Session {
    owner_account: Some("60".to_owned()),
    variables,
    labels: Labels {
      place: Some(place.clone()),
      ..Labels::default()
    },
    ..Session::default()
  };

  std::fs::write(place.join("run.json"), json!({ "env": { "BMO_TURN_AGENT": "agent-a" } }).to_string())
    .unwrap();
  let reached = Reach::of(&session, &bare).await.expect("the place names the turn's supervisor");

  assert!(matches!(reached, Reach::Own { .. }), "an account's own folders, not the machine");
  assert_eq!(stand.count(), 1);

  // A person's turn at the program names no supervisor, so nothing is asked of the receiver.
  std::fs::write(
    place.join("run.json"),
    json!({ "person": true, "env": { "BMO_TURN_AGENT": "agent-a" } }).to_string(),
  )
  .unwrap();
  let why = refused(&session).await;

  assert!(why.starts_with("ground-unknown"), "{why}");
  assert_eq!(stand.count(), 1, "nothing more was asked of the receiver");
}

#[tokio::test]
async fn a_receiver_answering_no_folders_is_refused_rather_than_reaching_the_machine() {
  let ground = Ground::new();
  let (_, variables) = receiver(json!({ "account": 60, "folders": [] })).await;
  let session = call(ground.root.path(), variables);

  let why = refused(&session).await;

  assert!(why.starts_with("ground-unknown"), "{why}");
  assert!(!ground.theirs.join("made-anyway").exists(), "a refused ground makes nothing");
}

#[tokio::test]
async fn a_receiver_that_does_not_answer_is_refused() {
  let ground = Ground::new();
  let session = call(
    ground.root.path(),
    BTreeMap::from([
      ("RECEIVER_ADDRESS".to_owned(), "http://127.0.0.1:1".to_owned()),
      ("RECEIVER_TOKEN".to_owned(), "a-token".to_owned()),
    ]),
  );

  let why = refused(&session).await;

  assert!(why.starts_with("ground-unknown"), "{why}");
  assert!(why.contains("the receiver"), "{why}");
}

#[tokio::test]
async fn the_receiver_is_read_from_the_data_roots_env_file_when_the_call_names_nothing() {
  let ground = Ground::new();
  let (stand, variables) = receiver(ground.answer()).await;
  let address = variables["RECEIVER_ADDRESS"].clone();
  std::fs::create_dir_all(ground.root.path().join("env")).unwrap();
  std::fs::write(
    ground.root.path().join("env").join("receiver.env"),
    format!("RECEIVER_ADDRESS={address}\nRECEIVER_TOKEN=a#token$value\n"),
  )
  .unwrap();
  let session = Session {
    owner_account: Some("60".to_owned()),
    variables: BTreeMap::from([
      ("BMO_DATA_DIR".to_owned(), ground.text(ground.root.path())),
      ("BMO_TURN_AGENT".to_owned(), "agent-a".to_owned()),
    ]),
    ..Session::default()
  };

  let reached = Reach::of(&session, &bare)
    .await
    .expect("the file names the receiver, as a deployment writes it");

  assert!(matches!(reached, Reach::Own { .. }), "an account's own folders, not the machine");
  assert_eq!(stand.count(), 1, "the file's address was asked, with the token read as it stands");
}
