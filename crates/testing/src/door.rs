//! What a test playing a send's program writes: the lines of its transcript and a session id of the test's own.

use std::io::Write as _;
use std::path::Path;

use serde_json::{Value, json};

/// Appends the lines to a program's transcript, its folder made where missing.
pub fn append(path: &Path, lines: &[Value]) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();

  let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();

  for line in lines {
    writeln!(file, "{line}").unwrap();
  }
}

/// A program's line of the words it was handed.
pub fn handed(words: &str) -> Value {
  json!({ "type": "user", "message": { "role": "user", "content": words } })
}

pub fn answer(words: &str) -> Value {
  json!({ "type": "assistant", "message": {
    "id": "m-1", "model": "claude-sonnet-5", "role": "assistant",
    "content": [{ "type": "text", "text": words }],
    "usage": { "input_tokens": 10, "output_tokens": 2 },
  }})
}

/// A session id of this test's own. The door finds a send's program by the session its command line carries
/// on the whole machine, so a fixed id would find the same test's program in another harness running beside
/// this one, and read that program's end as this send's.
pub fn own_session(name: &str) -> String {
  format!("{name}-{}-{}", std::process::id(), agency_server::now_ms())
}

pub fn send_end() -> Value {
  json!({ "type": "system", "subtype": "turn_duration" })
}
