//! The step recall (docs/agent-control.md, 「The step recall」): what a prompt and a tool call ask the brain by, what
//! a session keeps between them, and the memories read out of the brain's answer.

use std::io::Write;
use std::path::Path;

use agency_server::peers::gate::attach;
use agency_server::verbs::step_recall::{asked_after_call, asked_at_prompt, memories_in};
use bmo_gate_client::Entry;
use serde_json::{Value, json};

fn prompt(text: &str) -> Value {
  json!({ "session_id": "session-a", "cwd": "/trees/own", "prompt": text })
}

fn call(tool: &str, input: Value) -> Value {
  json!({ "session_id": "session-a", "cwd": "/trees/own", "tool_name": tool, "tool_input": input })
}

#[test]
fn a_prompt_s_items_and_checkouts_are_its_subjects_and_the_origin_stands_where_none_is_named() {
  let place = tempfile::tempdir().unwrap();
  let named =
    prompt("Item #12 (a goal). This job runs in `own-w2`, a checkout of `own-repo` at `/x`. Item #12.");
  let ask = asked_at_prompt(place.path(), &named, Some("origin-repo")).unwrap();

  assert_eq!(ask["step"], true);
  assert_eq!(
    ask["subjects"],
    json!([{ "type": "item", "key": "12" }, { "type": "repository", "key": "own-repo" }])
  );
  assert_eq!(ask["concepts"], json!([]));

  let next = asked_at_prompt(place.path(), &prompt("Now item #13."), Some("origin-repo")).unwrap();

  assert_eq!(
    next["subjects"],
    json!([{ "type": "repository", "key": "own-repo" }, { "type": "item", "key": "13" }])
  );

  let other = tempfile::tempdir().unwrap();
  let unnamed = asked_at_prompt(other.path(), &prompt("Go on."), Some("origin-repo")).unwrap();

  assert_eq!(unnamed["subjects"], json!([{ "type": "repository", "key": "origin-repo" }]));
}

// The gate picks no instruction for the words of a launch's sheet or a job's send, so the brain is asked for them.
#[test]
fn the_first_prompt_after_a_launch_still_asks_for_its_tied_instructions() {
  let place = tempfile::tempdir().unwrap();
  let sheet = Entry {
    path: "holders/sheet.md".to_owned(),
    text: "Standing instructions.".to_owned(),
    source: "memory".to_owned(),
  };
  let ask = asked_at_prompt(place.path(), &prompt(&attach("Item #12", &[sheet])), None).unwrap();

  assert_eq!(ask.get("only"), None, "{ask}");
}

#[test]
fn a_background_notice_is_a_concept_and_a_secret_shaped_value_is_not_asked_by() {
  let place = tempfile::tempdir().unwrap();
  let notice =
    prompt("<task-notification><task-id>a1</task-id><status>completed</status></task-notification>");
  let ask = asked_at_prompt(place.path(), &notice, None).unwrap();

  assert_eq!(ask["concepts"], json!(["background work finished"]));

  let secret = format!("ghp_{}", "a1B2".repeat(9));
  let ask = asked_at_prompt(place.path(), &prompt(&format!("Push with {secret} now.")), None).unwrap();
  let words = ask["words"].as_str().unwrap();

  assert!(!words.contains(&secret) && words.contains("[redacted]"), "{words}");
}

#[test]
fn a_shell_call_asks_by_the_command_s_first_two_words_about_what_the_prompt_named() {
  let place = tempfile::tempdir().unwrap();

  asked_at_prompt(place.path(), &prompt("Item #12"), None).unwrap();

  let command =
    "exec </dev/null\ncd crates && timeout 60 cargo test --workspace -p a-package-with-a-long-name";
  let ran = call("Bash", json!({ "command": command, "description": "Run the tests" }));
  let ask = asked_after_call(place.path(), &ran).unwrap();
  let words = ask["words"].as_str().unwrap();

  assert_eq!(ask["concepts"], json!(["cargo test"]));
  assert_eq!(ask["subjects"], json!([{ "type": "item", "key": "12" }]));
  assert!(words.contains("Run the tests") && words.ends_with("cargo test"), "{words}");
  assert!(!words.contains("/dev/null"), "{words}");
  assert_eq!(
    asked_after_call(place.path(), &ran),
    None,
    "the words last asked by are not asked again"
  );
}

#[test]
fn a_file_s_top_folders_and_a_failure_s_first_line_are_among_a_call_s_words() {
  let place = tempfile::tempdir().unwrap();
  let inside = call("Read", json!({ "file_path": "/trees/own/crates/server/src/verbs/a.rs" }));
  let words = asked_after_call(place.path(), &inside).unwrap()["words"].as_str().unwrap().to_owned();

  assert!(words.ends_with("crates server"), "{words}");

  let outside = call(
    "Read",
    json!({ "file_path": "/trees/another-checkout-with-a-long-name/docs/design/a.md" }),
  );
  let words = asked_after_call(place.path(), &outside).unwrap()["words"].as_str().unwrap().to_owned();

  assert!(words.ends_with("docs design"), "{words}");

  let mut failed = call("mcp__bmo__node_exec", json!({ "node": "node-a" }));

  failed["error"] = json!("Exit code 101\n\nerror[E0432]: unresolved import\nmore");

  let words = asked_after_call(place.path(), &failed).unwrap()["words"].as_str().unwrap().to_owned();

  assert!(words.starts_with("bmo node exec"), "{words}");
  assert!(words.ends_with("error[E0432]: unresolved import"), "{words}");
}

#[test]
fn a_subagent_s_call_and_an_interrupted_one_ask_nothing() {
  let place = tempfile::tempdir().unwrap();
  let mut theirs = call("Read", json!({ "file_path": "/a/b.rs" }));

  theirs["agent_id"] = json!("agent-1");

  assert_eq!(asked_after_call(place.path(), &theirs), None);

  let mut stopped = call("Read", json!({ "file_path": "/a/b.rs" }));

  stopped["is_interrupt"] = json!(true);

  assert_eq!(asked_after_call(place.path(), &stopped), None);
}

fn append(record: &Path, text: &str) {
  let mut file = std::fs::OpenOptions::new().create(true).append(true).open(record).unwrap();

  file.write_all(text.as_bytes()).unwrap();
}

fn enqueued(content: &str) -> String {
  format!("{}\n", json!({ "type": "queue-operation", "operation": "enqueue", "content": content }))
}

fn recorded(mut payload: Value, record: &Path) -> Value {
  payload["transcript_path"] = json!(record);
  payload
}

#[test]
fn a_chat_line_s_room_and_sender_are_its_subjects() {
  let place = tempfile::tempdir().unwrap();
  let lines = "[chat:-100][user:7][message:1][time:12-21 14:16]: one\n\
               [chat:-100][user:8][message:2][time:12-21 14:17]: two\n  [chat:-200][user:9] quoted\n\
               [chat:-100][voice][user:10][message:3][time:12-21 14:18]: three";
  let ask = asked_at_prompt(place.path(), &prompt(lines), None).unwrap();

  assert_eq!(
    ask["subjects"],
    json!([
      { "type": "room", "key": "-100" },
      { "type": "person", "key": "7" },
      { "type": "person", "key": "8" },
      { "type": "person", "key": "10" }
    ])
  );
}

#[test]
fn a_chat_line_is_asked_by_what_it_says_as_a_message_and_other_words_as_a_step() {
  let place = tempfile::tempdir().unwrap();
  let spoken = |id: u32| {
    prompt(&format!(
      "[chat:-100][voice][user:7][message:{id}][audio:3s][time:12-21 14:16]: feed the bees"
    ))
  };
  let ask = asked_at_prompt(place.path(), &spoken(1), None).unwrap();

  assert_eq!((&ask["words"], &ask["moment"]), (&json!("feed the bees"), &json!("message")));
  assert_eq!(
    ask["subjects"],
    json!([{ "type": "room", "key": "-100" }, { "type": "person", "key": "7" }])
  );
  assert!(
    asked_at_prompt(place.path(), &spoken(2), None).is_some(),
    "another message of the same words"
  );

  let step = asked_at_prompt(place.path(), &prompt("Go on."), None).unwrap();

  assert_eq!(step["moment"], "step");
}

#[test]
fn words_queued_since_the_last_read_are_the_next_call_s_situation_once() {
  let place = tempfile::tempdir().unwrap();
  let record = place.path().join("session.jsonl");
  let ran = recorded(call("Read", json!({ "file_path": "/trees/own/a/b.rs" })), &record);

  append(&record, &enqueued("[chat:-100][user:6][message:1]: before the prompt"));
  asked_at_prompt(place.path(), &recorded(prompt("Go on."), &record), None).unwrap();

  let line = "[chat:-100][user:7][message:2]: are you back?";

  append(&record, &enqueued("<task-notification><task-id>a1</task-id></task-notification>"));
  append(&record, &enqueued(line));

  let next = enqueued("[chat:-300][user:8][message:3]: half written");
  let (head, tail) = next.split_at(20);

  append(&record, head);

  let ask = asked_after_call(place.path(), &ran).unwrap();

  assert_eq!((&ask["words"], &ask["moment"]), (&json!("are you back?"), &json!("message")));
  assert_eq!(ask["concepts"], json!([]));
  assert_eq!(
    ask["subjects"],
    json!([{ "type": "room", "key": "-100" }, { "type": "person", "key": "7" }])
  );

  let by_tool = asked_after_call(place.path(), &ran).unwrap();

  assert!(by_tool["words"].as_str().unwrap().ends_with(" a"), "{by_tool}");

  append(&record, tail);

  let ask = asked_after_call(place.path(), &ran).unwrap();

  assert_eq!(
    ask["subjects"],
    json!([{ "type": "room", "key": "-300" }, { "type": "person", "key": "8" }])
  );
}

#[test]
fn a_session_with_no_offset_yet_reads_no_queued_words() {
  let place = tempfile::tempdir().unwrap();
  let record = place.path().join("session.jsonl");
  let ran = recorded(call("Read", json!({ "file_path": "/trees/own/a/b.rs" })), &record);

  append(&record, &enqueued("an old word"));

  let ask = asked_after_call(place.path(), &ran).unwrap();

  assert_ne!(ask["words"], "an old word");

  append(&record, &enqueued("a new word"));

  assert_eq!(asked_after_call(place.path(), &ran).unwrap()["words"], "a new word");
}

#[test]
fn an_answer_with_an_empty_block_hands_nothing() {
  assert_eq!(memories_in(&json!({ "block": "", "chosen": [] }).to_string()), None);
  assert_eq!(memories_in("the agent \"worker\" has no brain"), None);
  assert_eq!(
    memories_in(&json!({ "block": "- [#1 tip] Walk first.\n", "chosen": [] }).to_string()).as_deref(),
    Some("Memories this step calls up:\n- [#1 tip] Walk first.")
  );
}
