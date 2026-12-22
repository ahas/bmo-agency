//! What a test playing a resident program stands on: the server's ground over a stand-in herdr and tool host, the
//! program's place, record and hook files, and the process that stands for it. What the program answers is each
//! test's own.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use agency_server::door::endpoint::session_named;
use agency_server::lines::place::Place;
use agency_server::now_ms;
use agency_server::places::Ground;
use agent_host::identity::ProcessIdentity;
use agent_session::{RoomBlock, Send, SendContext, SessionId};
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use serde_json::{Value, json};

use crate::support::common::herdr::HerdrModel;
use crate::support::common::{self, Scratch};

/// The server's ground under `home`, over a stand-in herdr and a tool host issuing `holder` its session token,
/// with the machine's variables `extra` beside its own.
pub fn ground_over_herdr(
  scratch: &Scratch,
  home: &Path,
  holder: &'static str,
  extra: Vec<(String, String)>,
) -> (HerdrModel, Ground) {
  let config = home.join("config");

  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let tools = home.join("tools.sock");

  tool_host(&tools, holder);

  let mut env = vec![
    ("HOME".to_owned(), at(home)),
    ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ("XDG_CONFIG_HOME".to_owned(), at(&config)),
    ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ("BMO_MCP_HOST_SOCKET".to_owned(), at(&tools)),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
  ];

  env.extend(extra);

  let machine = Machine::with_env(env, home.join("data"));
  let service = common::service(scratch, &[("AGENCY_SOURCE_DIR", at(&home.join("source")))]);
  let ground = Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr.socket.clone())));

  (herdr, ground)
}

// A tool host that issues a program its session token.
fn tool_host(socket: &Path, holder: &'static str) {
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let app = axum::Router::new().route(
    "/tool-sessions",
    axum::routing::post(move || async move {
      (
        axum::http::StatusCode::CREATED,
        axum::Json(json!({
          "token": "a tool token", "holderName": holder, "namespaces": [], "capabilities": [], "grants": [],
          "shown": [], "variables": {}, "variablesFile": null, "labels": {}, "expiresAt": null, "createdAt": 1,
        })),
      )
    }),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
}

/// A process stood for the place's program in `pane` where none stands for it yet; answers the moment one was
/// stood, at which the caller writes the status call that says the program is up.
pub fn stood(place: &Place, pane: &str) -> Option<i64> {
  let program = place.program()?;

  if place.program_alive().is_some_and(|running| running.identity == program.identity) {
    return None;
  }

  // The stand-in outlives its test, so it holds none of the test run's streams: a reader of the run's output
  // would otherwise wait on it long after the tests ended.
  let mut process = std::process::Command::new("sleep")
    .arg("600")
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .spawn()
    .unwrap();
  let identity = ProcessIdentity::of(process.id() as i32).unwrap();
  let at = now_ms();

  std::thread::spawn(move || process.wait());
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": program.identity, "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": at, "paneId": pane, "recent": [] })
    .to_string(),
  )
  .unwrap();

  Some(at)
}

/// The record of the session the program stands on.
pub fn record_of(place: &Place) -> Option<PathBuf> {
  let program = place.program()?;
  let session = session_named(&program.command.args)?.to_owned();
  let home = PathBuf::from(program.command.env.get("CLAUDE_CONFIG_DIR")?);

  Some(ClaudeCode::records_under(&home, &program.command.cwd, &session).swap_remove(0))
}

/// Lines appended to a file the program writes, each a JSON value of its own.
pub fn written(path: &Path, lines: &[Value]) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();

  let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();

  for line in lines {
    writeln!(file, "{line}").unwrap();
  }
}

/// The words `hello` sent from a room on `session`.
pub fn room_send(session: &SessionId) -> Send {
  Send {
    session: session.clone(),
    prompt: "hello".into(),
    context: SendContext {
      room: Some(RoomBlock {
        chat_id: -5,
        text: "the room's block".into(),
        mark: "[a]".into(),
      }),
      ..SendContext::default()
    },
  }
}

/// Waits until the server has read the panes' statuses once more, so it has read what they now say.
pub async fn read_working(herdr: &HerdrModel) {
  let read = herdr.asked("agent.list");
  let deadline = std::time::Instant::now() + Duration::from_secs(30);

  while herdr.asked("agent.list") == read {
    assert!(std::time::Instant::now() < deadline, "the server reads the program's status");
    tokio::time::sleep(Duration::from_millis(20)).await;
  }
}
