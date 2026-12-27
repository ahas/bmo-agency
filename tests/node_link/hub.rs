//! A link to a person's PC (docs/person-nodes.md, 「The link over the hub」): the hub let go of the listens it keeps for
//! the agent, and the folders and the bridge the far end serves.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::{Query, State};
use node_link::spec::HubVariables;
use serde_json::{Value, json};

type Calls = Arc<Mutex<Vec<String>>>;

// The scope a credential names, which stands ahead of its mac.
fn scope(headers: &axum::http::HeaderMap) -> String {
  headers
    .get("authorization")
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .and_then(|credential| credential.rsplit_once('.'))
    .map_or(String::new(), |(scope, _)| scope.to_owned())
}

async fn listens(State(calls): State<Calls>, headers: axum::http::HeaderMap) -> axum::Json<Value> {
  calls.lock().unwrap().push(format!("GET as {}", scope(&headers)));

  axum::Json(json!({ "listens": [
    { "port": 13123, "target": "127.0.0.1:13123", "listening": false },
    { "port": 18030, "target": "127.0.0.1:18030", "listening": true },
  ] }))
}

async fn unlisten(
  State(calls): State<Calls>,
  headers: axum::http::HeaderMap,
  Query(query): Query<Vec<(String, String)>>,
) -> axum::Json<Value> {
  let port = query
    .iter()
    .find(|(key, _)| key == "port")
    .map(|(_, port)| port.clone())
    .unwrap_or_default();

  calls.lock().unwrap().push(format!("DELETE {port} as {}", scope(&headers)));

  axum::Json(json!({ "ok": true }))
}

// "every listen the hub keeps for the agent is let go of, with a credential scoped to that agent alone"
#[tokio::test]
async fn every_listen_the_hub_keeps_for_the_agent_is_let_go_of() {
  let calls: Calls = Arc::default();
  let app = Router::new()
    .route("/listens", axum::routing::get(listens))
    .route("/listen", axum::routing::delete(unlisten))
    .with_state(calls.clone());
  let hub = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = hub.local_addr().unwrap().port();
  let settings = tempfile::NamedTempFile::new().unwrap();

  tokio::spawn(async move { axum::serve(hub, app).await });
  std::fs::write(settings.path(), format!("STAND_IN_PORT={port}\nSTAND_IN_TOKEN=t\nSTAND_IN_KEY=k\n"))
    .unwrap();

  let variables = HubVariables {
    key: "STAND_IN_KEY".into(),
    port: "STAND_IN_PORT".into(),
    ..HubVariables::default()
  };

  assert_eq!(
    node_link::hub::drop_listens(settings.path(), &variables, "pc").await.unwrap(),
    [13123, 18030]
  );
  assert_eq!(*calls.lock().unwrap(), ["GET as pc", "DELETE 13123 as pc", "DELETE 18030 as pc"]);
}

// "the folders the placed programs work in are made on the node, and one that stands is left as it is"
#[test]
fn the_folders_the_placed_programs_work_in_are_made_on_the_node() {
  let node = tempfile::tempdir().unwrap();
  let standing = node.path().join("data/supervisor-homes/kept");
  let wanted = node.path().join("data/supervisor-homes/new");

  std::fs::create_dir_all(&standing).unwrap();
  std::fs::write(standing.join("notes.md"), "kept").unwrap();

  node_link::serve::make_folders(&[standing.display().to_string(), wanted.display().to_string()], None)
    .unwrap();

  assert!(wanted.is_dir());
  assert_eq!(std::fs::read_to_string(standing.join("notes.md")).unwrap(), "kept");
}

// "a run on the node asks the home bridge and ends as the run at home ended, its output and errors its own"
#[tokio::test]
async fn a_run_on_the_node_asks_the_home_bridge_and_ends_as_the_run_at_home_ended() {
  use std::os::unix::fs::PermissionsExt;

  let dir = tempfile::tempdir().unwrap();
  let deploy = dir.path().join("deploy");
  let verbs = deploy.join("bin/bmo");

  std::fs::create_dir_all(verbs.parent().unwrap()).unwrap();
  std::fs::write(&verbs, "#!/bin/sh\necho \"$@\"\ncat\necho said >&2\nexit 5\n").unwrap();
  std::fs::set_permissions(&verbs, std::fs::Permissions::from_mode(0o755)).unwrap();

  let socket = dir.path().join("bridge.sock");
  let listener = tokio::net::UnixListener::bind(&socket).unwrap();

  tokio::spawn(async move {
    let (stream, _) = listener.accept().await.unwrap();

    node_link::bridge::answer(stream, deploy, "pc".into(), None, |path| path.replace("/n/data", "/h/data"))
      .await
      .unwrap();
  });

  let (mut out, mut err) = (Vec::new(), Vec::new());
  let args = ["agent-status", "status", "--place", "/n/data/agent-places/w"].map(str::to_owned);
  let code =
    node_link::bridge::ask(&socket, "bin/bmo", &args, Duration::ZERO, &b"payload"[..], &mut out, &mut err)
      .await;

  assert_eq!(code, 5);
  assert_eq!(
    String::from_utf8_lossy(&out),
    "agent-status status --place /h/data/agent-places/w\npayload"
  );
  assert_eq!(String::from_utf8_lossy(&err), "said\n");
}

async fn hook(socket: &std::path::Path, kind: &str, wait: Duration) -> i32 {
  let args = ["agent-status", kind].map(str::to_owned);
  let (mut out, mut err) = (Vec::new(), Vec::new());
  let asked = node_link::bridge::ask(socket, "bin/bmo", &args, wait, &b""[..], &mut out, &mut err);

  tokio::time::timeout(Duration::from_secs(10), asked).await.expect("the call ends")
}

// A call made while the server is restarting finds no socket yet and is carried once it stands.
#[tokio::test]
async fn a_call_waits_for_a_bridge_that_is_not_there_yet() {
  use std::os::unix::fs::PermissionsExt;

  let dir = tempfile::tempdir().unwrap();
  let deploy = dir.path().join("deploy");
  let verbs = deploy.join("bin/bmo");

  std::fs::create_dir_all(verbs.parent().unwrap()).unwrap();
  std::fs::write(&verbs, "#!/bin/sh\nexit 0\n").unwrap();
  std::fs::set_permissions(&verbs, std::fs::Permissions::from_mode(0o755)).unwrap();

  let socket = dir.path().join("bridge.sock");
  let bound = socket.clone();
  let serving = tokio::spawn(async move {
    tokio::time::sleep(Duration::from_millis(300)).await;

    let listener = tokio::net::UnixListener::bind(&bound).unwrap();
    let (stream, _) = listener.accept().await.unwrap();

    node_link::bridge::answer(stream, deploy, "pc".into(), None, str::to_owned)
      .await
      .unwrap();
  });

  assert_eq!(hook(&socket, "stop", Duration::from_secs(8)).await, 0);
  serving.await.unwrap();
}

// A stop hook's 2 tells the program not to end, so a bridge that is away answers it with 1; only the hooks
// guarding a tool keep refusing.
#[tokio::test]
async fn a_call_the_bridge_never_carries_refuses_only_a_tool() {
  let dir = tempfile::tempdir().unwrap();
  let socket = dir.path().join("bridge.sock");
  let short = Duration::from_millis(300);

  assert_eq!(hook(&socket, "stop", short).await, 1);
  assert_eq!(hook(&socket, "shell", short).await, 2);
  assert_eq!(hook(&socket, "tool", short).await, 2);
  // The status line is asked over and over, so it waits for nothing.
  assert_eq!(hook(&socket, "status", Duration::from_secs(600)).await, 1);

  let listener = tokio::net::UnixListener::bind(&socket).unwrap();
  let dropping = tokio::spawn(async move { drop(listener.accept().await.unwrap()) });

  assert_eq!(hook(&socket, "stop", short).await, 1);
  dropping.await.unwrap();
}

// On an account's isolation node every folder the far end makes on the way is opened to this machine's user through
// its access list, its default with it, so what the account's programs make in it later is opened too
// (docs/account-isolation.md, 「The isolation node」); on any other node it is the account's alone.
#[test]
fn a_folder_made_on_an_isolation_node_is_opened_to_this_machine_s_user() {
  let dir = tempfile::tempdir().unwrap();
  let shared = dir.path().join("shared/home");
  let alone = dir.path().join("alone");
  let user: u32 = String::from_utf8(std::process::Command::new("id").arg("-u").output().unwrap().stdout)
    .unwrap()
    .trim()
    .parse()
    .unwrap();

  node_link::serve::make_folders(&[shared.display().to_string()], Some(user)).unwrap();
  node_link::serve::make_folders(&[alone.display().to_string()], None).unwrap();

  let list = |path: &std::path::Path| {
    String::from_utf8(
      std::process::Command::new("getfacl")
        .args(["-n", "--omit-header"])
        .arg(path)
        .output()
        .unwrap()
        .stdout,
    )
    .unwrap()
  };
  let opened = list(&shared);

  assert!(opened.lines().any(|line| line == format!("user:{user}:rwx")), "{opened}");
  assert!(opened.lines().any(|line| line == format!("default:user:{user}:rwx")), "{opened}");
  assert!(opened.lines().any(|line| line == "mask::rwx"), "{opened}");

  let between = list(&dir.path().join("shared"));

  assert!(
    between.lines().any(|line| line == format!("user:{user}:rwx")),
    "a folder made on the way: {between}"
  );
  assert!(
    !list(&alone).contains(&format!("user:{user}:")),
    "a folder of any other node names no one"
  );
}
