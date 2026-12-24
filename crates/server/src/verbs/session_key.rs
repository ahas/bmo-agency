//! The key the brain's handouts are kept under for a resident program's session (docs/agent-control.md, 「The step
//! recall」): the program's own session id, renewed at each compaction, kept in the place and named to the tools
//! in the variables file the program's record names.

use std::path::{Path, PathBuf};

use agent_host::disk::publish_bytes;
use serde_json::{Value, json};

use super::tool_brief::session_name;

/// The variable the key is handed to the tools under.
pub const VARIABLE: &str = "BMO_SESSION_KEY";

/// The file of a place the tool host reads the key from, afresh at each call.
pub fn variables_file(place: &Path) -> PathBuf {
  place.join("session-variables.json")
}

// The session a hook speaks of; none for a subagent's, whose context is its own.
fn session_of(payload: &Value) -> Option<&str> {
  if payload.get("agent_id").is_some() {
    return None;
  }

  payload
    .get("session_id")
    .and_then(Value::as_str)
    .filter(|id| !session_name(id).is_empty())
}

// The file a session's renewed key stands in: one program carries many sessions in turn.
fn kept_file(place: &Path, session: &str) -> PathBuf {
  place.join("step-recall").join(format!("{}.key", session_name(session)))
}

fn write(file: &Path, text: &str) {
  if std::fs::read_to_string(file).is_ok_and(|held| held == text) {
    return;
  }

  let written = file
    .parent()
    .map_or(Ok(()), std::fs::create_dir_all)
    .and_then(|()| publish_bytes(file, text.as_bytes()));

  if let Err(why) = written {
    eprintln!("agent-status: {}: {why}", file.display());
  }
}

fn name(place: &Path, key: &str) {
  write(&variables_file(place), &json!({ VARIABLE: key }).to_string());
}

/// The key a session's handouts are kept under now: the one its last compaction opened, else its session id.
pub fn current(place: &Path, session: &str) -> String {
  std::fs::read_to_string(kept_file(place, session)).unwrap_or_else(|_| session.to_owned())
}

/// Names the key of the hook's session to the tools: the one its last compaction opened, else its session id.
pub fn stand(place: &Path, payload: &Value) {
  if let Some(session) = session_of(payload) {
    name(place, &current(place, session));
  }
}

/// Opens a new key for the hook's session, whose context no longer holds what it was handed.
pub fn renew(place: &Path, payload: &Value, now_ms: i64) {
  if let Some(session) = session_of(payload) {
    let key = format!("{session}:{now_ms}");

    // Kept first, so a hook standing the key alongside never leaves the old one.
    write(&kept_file(place, session), &key);
    name(place, &key);
  }
}
