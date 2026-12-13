//! The turn mark a supervisor's program carries, read (docs/api.md, 「turn-marks」): by its route, and by the
//! shell hook's own process, which lets what a supervisor is refused through in the owner's turn alone.

use std::io::Write;
use std::process::Stdio;
use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::turn_marks::{self, Mark};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::seeded;
use crate::support::scratch::Scratch;

const TOKEN: &str = "control";

async fn standing(scratch: &Scratch, home: &std::path::Path) -> u16 {
  let ground = Arc::new(seeded(scratch.db(), home).await);
  let front = Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap());
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();

  tokio::spawn(async move { axum::serve(listener, router(front)).await.unwrap() });
  port
}

async fn read(port: u16, place: &str) -> (u16, Value) {
  let answer = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{port}/turn-marks/{place}"))
    .bearer_auth(TOKEN)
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

// Whether the hook's own process refuses a command that stops a process, for a program standing in `place`.
async fn hook_refuses(port: u16, token: &str, data: &std::path::Path, place: &str) -> bool {
  let call = json!({ "tool_name": "Bash", "tool_input": { "command": "systemctl --user stop x" } });
  let mut hook = std::process::Command::new(crate::support::binary::path("bmo-agency"));

  hook
    .args(["agent-status", "shell", "--refuse-claude", "--place"])
    .arg(data.join("agent-places").join(place))
    .env_clear()
    .env("PATH", "/usr/bin:/bin")
    .env("HOME", data)
    .env("BMO_DATA_DIR", data)
    .env("AGENCY_CONTROL_PORT", port.to_string())
    .env("AGENCY_CONTROL_TOKEN", token)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped());

  let done = tokio::task::spawn_blocking(move || {
    let mut running = hook.spawn().unwrap();

    running.stdin.take().unwrap().write_all(call.to_string().as_bytes()).unwrap();
    running.wait_with_output().unwrap()
  })
  .await
  .unwrap();
  let said: Value = serde_json::from_slice(&done.stdout).unwrap();

  said["hookSpecificOutput"]["permissionDecision"] == "deny"
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shell_hook_opens_in_the_owner_s_turn_and_stays_shut_in_every_other_case() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = tempfile::tempdir().unwrap();
  let port = standing(&scratch, home.path()).await;
  let place = "hooked";

  assert!(hook_refuses(port, TOKEN, data.path(), place).await, "no turn is carried");

  for (turn, refused) in [(mark(true, &[7]), false), (mark(true, &[]), true), (mark(false, &[7]), true)] {
    turn_marks::carrying(place, "run-hooked", turn.clone());

    assert_eq!(hook_refuses(port, TOKEN, data.path(), place).await, refused, "{turn:?}");
  }

  turn_marks::carrying(place, "run-hooked", mark(true, &[7]));

  assert!(
    hook_refuses(port, "another", data.path(), place).await,
    "the server takes no such token"
  );

  // A port nothing listens on: one bound and let go.
  let gone = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();

  assert!(hook_refuses(gone, TOKEN, data.path(), place).await, "no server answers");

  turn_marks::ended(place, "run-hooked");
}
