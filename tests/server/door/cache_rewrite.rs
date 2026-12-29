//! The line a large cache rewrite leaves (docs/run-records.md, 「Agent log」): told of a send's first answer
//! where the session had answered before and nothing folded it since, with the first cause the record shows.

use agency_server::door::cache_rewrite::{Rewrite, judge};
use serde_json::{Value, json};

fn shape(hash: &str, prompt: &str, tools: &[(&str, &str)]) -> Value {
  let tools: Vec<Value> =
    tools.iter().map(|(name, said)| json!({ "name": name, "description": said })).collect();

  json!({ "type": "api-request-shape", "shapeHash": hash,
          "shape": { "system": [{ "type": "text", "text": prompt }], "tools": tools } })
}

fn answered(id: &str, at: &str, hash: &str, read: i64, written: i64) -> [Value; 2] {
  [
    json!({ "type": "api-request", "querySource": "repl_main_thread", "shapeHash": hash, "timestamp": at }),
    json!({ "type": "assistant", "requestId": id, "timestamp": at, "message": {
      "model": "claude-sonnet-5",
      "usage": { "cache_read_input_tokens": read, "cache_creation_input_tokens": written } } }),
  ]
}

// The verdict on the answer after `between`, a session's second send, over a record holding both.
fn verdict(between: Vec<Value>, at: &str, hash: &str, read: i64) -> Option<Rewrite> {
  let first = [
    vec![shape("a", "one", &[("Bash", "runs"), ("Wait", "waits")])],
    answered("req_1", "2026-12-28T10:00:00Z", "a", 0, 90_000).into(),
  ]
  .concat();
  let from = first.len();
  let synthetic =
    json!({ "type": "assistant", "requestId": "req_x", "message": { "model": "<synthetic>" } });
  let lines = [first, between, vec![synthetic], answered("req_2", at, hash, read, 80_000).into()].concat();
  let folder = tempfile::tempdir().unwrap();
  let record = folder.path().join("session.jsonl");

  std::fs::write(&record, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();

  assert_eq!(judge(&lines[..from], from, &record, "claude-code"), None, "no answer yet");

  judge(&lines, from, &record, "claude-code").unwrap()
}

#[test]
fn a_rewrite_names_the_first_cause_the_record_shows() {
  let soon = "2026-12-28T10:05:00Z";
  let why = |between: Value| verdict(vec![between], soon, "b", 10).unwrap().why;
  let dropped = verdict(vec![shape("b", "one", &[("Bash", "runs")])], soon, "b", 10).unwrap();

  assert_eq!(
    dropped,
    Rewrite {
      at: soon.into(),
      read: 10,
      written: 80_000,
      gap_seconds: 300,
      why: "the listed tools changed (-Wait)".into()
    }
  );
  assert_eq!(
    why(shape("b", "two", &[("Bash", "runs"), ("Wait", "waits")])),
    "the system prompt changed"
  );
  assert_eq!(
    why(shape("b", "one", &[("Bash", "runs longer"), ("Wait", "waits")])),
    "the definitions or order of its tools changed"
  );

  let mut written = shape("b", "one", &[("Bash", "runs")]);

  written["shape"] = json!(written["shape"].to_string());
  assert_eq!(why(written), "the listed tools changed (-Wait)");

  assert_eq!(verdict(vec![], soon, "a", 10).unwrap().why, "the record shows no cause");
  let late = "2026-12-28T11:30:00Z";
  let past = "its last answer is past the cache lifetime";

  assert_eq!(verdict(vec![], late, "a", 10).unwrap().why, past);
  assert_eq!(verdict(vec![shape("b", "one", &[("Bash", "runs")])], late, "b", 10).unwrap().why, past);
}

#[test]
fn a_write_after_a_compaction_or_a_session_read_from_its_cache_tells_nothing() {
  let soon = "2026-12-28T10:05:00Z";
  let compacted = json!({ "type": "system", "subtype": "compact_boundary" });

  assert_eq!(verdict(vec![compacted], soon, "a", 10), None);
  assert_eq!(verdict(vec![], soon, "a", 90_000), None);
}
