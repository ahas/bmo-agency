//! Whether a session is cheaper opened anew than resumed (docs/sessions.md, 「The warm/cold criterion」): only one
//! whose cache has cooled and that has grown long since its first request.

use std::path::Path;

use agency_server::worker_session::warmth::{reopens, session_reopens};
use harness_providers::claude_code::ClaudeCode;
use serde_json::{Value, json};

use crate::support::grounds::{seeded, signed_in};
use crate::support::scratch::Scratch;

const MODEL: &str = "claude-sonnet-5";
const HOUR_MS: i64 = 3_600_000;

fn answer(at_ms: i64, tokens: i64) -> Value {
  let at = chrono::DateTime::from_timestamp_millis(at_ms).unwrap().to_rfc3339();

  json!({ "type": "assistant", "requestId": format!("req_{tokens}"), "timestamp": at, "message": {
    "model": MODEL,
    "usage": { "input_tokens": 1_000, "cache_read_input_tokens": tokens - 3_000,
               "cache_creation_input_tokens": 2_000 } } })
}

// A record whose first request carried 20,000 tokens and whose last, answered at `last_ms`, carried `last`, a
// subagent's far longer request after it.
pub fn record(path: &Path, last_ms: i64, last: i64) {
  let mut aside = answer(last_ms, 500_000);

  aside["isSidechain"] = json!(true);

  let lines = [answer(last_ms - 1_000, 20_000), answer(last_ms, last), aside];

  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(path, lines.map(|line| format!("{line}\n")).concat()).unwrap();
}

#[test]
fn only_a_cold_session_grown_long_is_opened_anew() {
  let folder = tempfile::tempdir().unwrap();
  let path = folder.path().join("session.jsonl");
  let now = agency_server::now_ms();
  let judged = |mode: &str, model: &str, idle_ms: i64, last: i64| {
    record(&path, now - idle_ms, last);
    reopens(mode, model, &path, now)
  };

  assert!(judged("claude-code", MODEL, 2 * HOUR_MS, 80_001));
  assert!(!judged("claude-code", MODEL, 2 * HOUR_MS, 80_000), "cold and short");
  assert!(!judged("claude-code", MODEL, HOUR_MS / 2, 200_000), "warm and long");
  assert!(!judged("deepseek", "deepseek-flash", 2 * HOUR_MS, 200_000), "no lifetime declared");
  assert!(!reopens("claude-code", MODEL, &folder.path().join("gone.jsonl"), now));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_judged_on_the_record_answered_last_under_any_login() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let cwd = home.path().join("checkout");
  let now = agency_server::now_ms();
  let kept = async |login: &str, place: i64| {
    let config = home.path().join(login);

    signed_in(&config);
    scratch
      .run(
        r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path",
                                           "added_at", "owner_account")
           VALUES ($1, $1, $2, 1, 'directory', $3, 0, 1)"#,
        vec![login.into(), place.into(), config.to_string_lossy().into_owned().into()],
      )
      .await;

    ClaudeCode::records_under(&config, &cwd, "kept-session").remove(0)
  };
  let first = kept("first", 7).await;
  let second = kept("second", 8).await;
  let judged =
    async || session_reopens(&ground, "claude-code", MODEL, &cwd, "kept-session", now).await.unwrap();

  assert!(!judged().await, "no record");
  record(&first, now - 2 * HOUR_MS, 200_000);
  assert!(judged().await);
  record(&second, now - HOUR_MS / 2, 200_000);
  assert!(!judged().await, "a later answer keeps it warm");
}
