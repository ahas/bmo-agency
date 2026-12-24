//! The DeepSeek top-up's WebDriver BiDi connection against a stand-in browser: why a command went unanswered.

use std::time::Duration;

use deepseek_top_up_tool::{Connection, Unanswered};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

/// Longer than a busy machine takes over any step; only the silent case runs it out, on a paused clock.
const PATIENCE: Duration = Duration::from_secs(600);

/// What a page held, quoted by the browser's error message.
const QUOTED: &str = "quoted-from-the-page";

enum Reply {
  Success,
  Error,
  Silence,
  HangUp,
}

/// The endpoint of a stand-in browser answering each command as `reply` says for its method.
async fn browser(reply: fn(&str) -> Reply) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let endpoint = format!("ws://{}", listener.local_addr().unwrap());

  tokio::spawn(async move {
    let (stream, _) = listener.accept().await.unwrap();
    let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();

    while let Some(Ok(Message::Text(text))) = socket.next().await {
      let command: Value = serde_json::from_str(&text).unwrap();
      let answer = match reply(command["method"].as_str().unwrap()) {
        Reply::Success => json!({ "id": command["id"], "type": "success", "result": {} }),
        Reply::Error => json!({
          "id": command["id"], "type": "error", "error": "no such frame", "message": QUOTED,
        }),
        Reply::Silence => continue,
        Reply::HangUp => return,
      };

      socket.send(Message::text(answer.to_string())).await.unwrap();
    }
  });
  endpoint
}

#[tokio::test]
async fn an_error_reply_is_told_by_its_code_alone() {
  let endpoint =
    browser(|method| if method == "session.new" { Reply::Success } else { Reply::Error }).await;
  let connection = Connection::open(&endpoint, PATIENCE).await.ok().unwrap();
  let why = connection.call("browsingContext.getTree", json!({})).await.unwrap_err();

  assert!(matches!(&why, Unanswered::Refused(code) if code == "no such frame"), "{why:?}");
  assert!(!format!("{why} {why:?}").contains(QUOTED), "{why:?}");

  let endpoint = browser(|_| Reply::Error).await;
  let why = Connection::open(&endpoint, PATIENCE).await.err().unwrap();

  assert!(why.contains("no such frame") && !why.contains(QUOTED), "{why}");
}

#[tokio::test]
async fn a_command_left_without_a_reply_is_told_as_silence() {
  let endpoint =
    browser(|method| if method == "session.new" { Reply::Success } else { Reply::Silence }).await;
  let connection = Connection::open(&endpoint, PATIENCE).await.ok().unwrap();

  tokio::time::pause();

  let why = connection.call("browsingContext.getTree", json!({})).await.unwrap_err();

  assert!(matches!(why, Unanswered::Silent(PATIENCE)), "{why:?}");
}

#[tokio::test]
async fn a_closed_connection_ends_the_waiting_command_and_every_later_one() {
  let endpoint =
    browser(|method| if method == "session.new" { Reply::Success } else { Reply::HangUp }).await;
  let connection = Connection::open(&endpoint, PATIENCE).await.ok().unwrap();
  let waiting = connection.call("browsingContext.getTree", json!({})).await.unwrap_err();

  assert!(matches!(waiting, Unanswered::Gone), "{waiting:?}");

  // A command that waited for a reply here would run the paused clock out and be told as silence.
  tokio::time::pause();

  let later = connection.call("browsingContext.getTree", json!({})).await.unwrap_err();

  assert!(matches!(later, Unanswered::Gone), "{later:?}");
}
