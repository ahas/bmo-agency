//! A Messages request on an engine behind a chat address goes without its earlier answers' thinking, the same way
//! on every request, and every other block and message stands as it came.

use llm_gateway::history::without_thinking;
use serde_json::{Value, json};

fn sent(body: Value) -> Option<Value> {
  without_thinking(&serde_json::to_vec(&body).unwrap()).map(|bytes| serde_json::from_slice(&bytes).unwrap())
}

#[test]
fn every_assistant_message_goes_without_its_thinking() {
  let body = json!({
    "model": "bong-q4",
    "system": [{ "type": "text", "text": "rules" }],
    "messages": [
      { "role": "user", "content": "do the work" },
      { "role": "assistant", "content": [
        { "type": "thinking", "thinking": "a long thought", "signature": "" },
        { "type": "text", "text": "reading" },
        { "type": "tool_use", "id": "t1", "name": "Read", "input": { "file_path": "a" } }
      ] },
      { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": "words" }] },
      { "role": "assistant", "content": [
        { "type": "redacted_thinking", "data": "x" },
        { "type": "tool_use", "id": "t2", "name": "Bash", "input": { "command": "ls" } }
      ] },
      { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "t2", "content": "files" }] }
    ]
  });

  let sent = sent(body.clone()).expect("thinking was taken out");

  assert_eq!(
    sent["messages"][1]["content"],
    json!([
      { "type": "text", "text": "reading" },
      { "type": "tool_use", "id": "t1", "name": "Read", "input": { "file_path": "a" } }
    ])
  );
  assert_eq!(
    sent["messages"][3]["content"],
    json!([{ "type": "tool_use", "id": "t2", "name": "Bash", "input": { "command": "ls" } }])
  );
  // Everything else stands as it came.
  for at in [0, 2, 4] {
    assert_eq!(sent["messages"][at], body["messages"][at]);
  }
  assert_eq!(sent["system"], body["system"]);
  assert_eq!(sent["model"], body["model"]);
}

#[test]
fn the_same_history_goes_out_the_same_on_every_request() {
  let turn = json!({ "role": "assistant", "content": [
    { "type": "thinking", "thinking": "thought one", "signature": "" },
    { "type": "tool_use", "id": "t1", "name": "Read", "input": {} }
  ] });
  let first = json!({ "messages": [{ "role": "user", "content": "go" }, turn, { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": "a" }] }] });
  let mut second = first.clone();
  second["messages"].as_array_mut().unwrap().extend([
    json!({ "role": "assistant", "content": [{ "type": "thinking", "thinking": "thought two", "signature": "" }, { "type": "tool_use", "id": "t2", "name": "Read", "input": {} }] }),
    json!({ "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "t2", "content": "b" }] }),
  ]);

  let first = sent(first).unwrap();
  let second = sent(second).unwrap();

  // What the first request sent is the second's prefix, so an engine's cache of it still stands.
  assert_eq!(second["messages"].as_array().unwrap()[..3], first["messages"].as_array().unwrap()[..]);
}

#[test]
fn a_body_with_nothing_to_take_is_left_alone() {
  assert!(sent(json!({ "messages": [{ "role": "user", "content": "hi" }, { "role": "assistant", "content": "hello" }] })).is_none());
  // A message that held thinking alone keeps it, so none is left empty.
  assert!(sent(json!({ "messages": [{ "role": "assistant", "content": [{ "type": "thinking", "thinking": "t", "signature": "" }] }] })).is_none());
  assert!(without_thinking(b"not json").is_none());
}
