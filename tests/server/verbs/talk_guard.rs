//! A live talk answers before it looks anything up (docs/agent-control.md): the first tool other than the spoken
//! answer is refused, once, while words asking for an answer have none.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use agency_server::verbs::agent_status::{Asked, Ground, agent_status};
use serde_json::{Value, json};

const PART: &str = "[chat:-100][voice][user:7][message:-1][live][time:01-01 10:00:00]: what came in?";
const UNFINISHED: &str = "[chat:-100][voice][user:7][message:-2][live][more][time:01-01 10:00:00]: what";
const RESTED: &str =
  "[system][time:01-01 10:00]: [live-talk] He has stopped and stayed quiet since message -2.";
const NOTE: &str =
  "[live-talk][time:01-01 10:00]: [live-talk] The working session renewed its note on the room.";

struct Talk {
  _dir: tempfile::TempDir,
  place: PathBuf,
  record: PathBuf,
}

impl Talk {
  fn new() -> Self {
    let dir = tempfile::tempdir().unwrap();
    let place = dir.path().join("live--100_agent");
    let record = dir.path().join("session.jsonl");

    std::fs::write(&record, "").unwrap();

    Self {
      _dir: dir,
      place,
      record,
    }
  }

  async fn hook(&self, kind: &str, mut payload: Value) -> Vec<String> {
    payload["session_id"] = json!("session");
    payload["transcript_path"] = json!(self.record);

    let asked = Asked {
      kind: kind.to_owned(),
      place: self.place.to_string_lossy().into_owned(),
      behind: Some(PathBuf::from("/bin/true")),
      ..Asked::default()
    };
    let env = BTreeMap::new();
    let ground = Ground {
      env: &env,
      code_tree: Path::new("/"),
      machine_config_dir: Path::new("/"),
      now_ms: agency_server::now_ms(),
    };

    agent_status(&asked, &payload.to_string(), &ground).await
  }

  async fn hears(&self, words: &str) {
    self.hook("submit", json!({ "prompt": words })).await;
  }

  // Words a working program took, which no submit hook tells of.
  fn takes(&self, words: &str) {
    self.records(json!({ "type": "attachment", "attachment":
      { "type": "queued_command", "commandMode": "prompt", "prompt": words } }));
  }

  fn records(&self, line: Value) {
    let mut record = std::fs::OpenOptions::new().append(true).open(&self.record).unwrap();

    writeln!(record, "{line}").unwrap();
  }

  async fn refused(&self, call: Value) -> bool {
    self.hook("tool", call).await.iter().any(|printed| printed.contains(r#""deny""#))
  }
}

fn lookup() -> Value {
  json!({ "tool_name": "Bash", "tool_input": { "command": "date" } })
}

fn speak() -> Value {
  json!({ "tool_name": "mcp__bmo__speak", "tool_input": { "text": "one moment" } })
}

#[tokio::test]
async fn a_lookup_before_the_answer_is_refused_once_and_the_refusal_is_timed() {
  let talk = Talk::new();

  talk.hears(PART).await;

  assert!(!talk.refused(json!({ "tool_name": "Bash", "agent_id": "child" })).await);
  assert!(talk.refused(lookup()).await);
  assert!(!talk.refused(lookup()).await);

  let times = std::fs::read_to_string(talk.place.join("talk-times.jsonl")).unwrap();
  let calls: Vec<Value> = times
    .lines()
    .map(|line| serde_json::from_str::<Value>(line).unwrap())
    .filter(|time| time["hook"] == "before")
    .map(|time| json!([time["tool"], time["refused"]]))
    .collect();

  assert_eq!(calls, [json!(["Bash", true]), json!(["Bash", null])]);
}

#[tokio::test]
async fn an_answer_first_lets_the_lookup_through() {
  let talk = Talk::new();
  let through_the_shell = json!({ "tool_name": "Bash",
    "tool_input": { "command": "bmo use bmo/speak --json '{}'" } });

  for answer in [speak(), through_the_shell] {
    talk.hears(PART).await;

    assert!(!talk.refused(answer).await);
    assert!(!talk.refused(lookup()).await);
  }
}

#[tokio::test]
async fn words_that_ask_for_no_answer_and_a_send_already_over_refuse_nothing() {
  let talk = Talk::new();

  for words in [UNFINISHED, NOTE] {
    talk.hears(words).await;

    assert!(!talk.refused(lookup()).await, "{words}");
  }

  talk.hears(PART).await;
  talk.hook("stop", json!({})).await;

  assert!(!talk.refused(lookup()).await);
}

#[tokio::test]
async fn words_taken_mid_send_and_a_talk_s_ask_are_answered_first_too() {
  let talk = Talk::new();

  talk.hears(UNFINISHED).await;

  for words in [PART, RESTED] {
    talk.takes(words);

    assert!(talk.refused(lookup()).await, "{words}");
    assert!(!talk.refused(lookup()).await, "{words}");
  }
}

#[tokio::test]
async fn words_recorded_as_a_user_line_are_refused_over_once() {
  let talk = Talk::new();
  let user = json!({ "type": "user", "message": { "role": "user", "content": PART } });

  talk.hears(UNFINISHED).await;
  talk.records(user.clone());

  assert!(talk.refused(lookup()).await);
  assert!(!talk.refused(lookup()).await);

  talk.hears(PART).await;
  talk.records(user);

  assert!(talk.refused(lookup()).await);
  assert!(!talk.refused(lookup()).await);
}

#[tokio::test]
async fn held_lines_kept_are_an_answer_and_held_lines_dropped_leave_it_owed() {
  let talk = Talk::new();
  let tool = |act: &str| json!({ "tool_name": "mcp__bmo__held_line", "tool_input": { "act": act } });
  let shell = |words: &str| {
    json!({ "tool_name": "Bash",
    "tool_input": { "command": format!("bmo use bmo/held_line {words}") } })
  };

  for kept in [tool("keep"), shell(r#"--json '{"act":"keep"}'"#), shell("--arg act=keep")] {
    talk.hears(PART).await;

    assert!(!talk.refused(kept.clone()).await, "{kept}");
    assert!(!talk.refused(lookup()).await, "{kept}");
  }

  for dropped in [tool("drop"), shell(r#"--json '{"act":"drop"}'"#)] {
    talk.hears(PART).await;

    assert!(!talk.refused(dropped.clone()).await, "{dropped}");
    assert!(talk.refused(lookup()).await, "{dropped}");
    assert!(!talk.refused(lookup()).await, "{dropped}");
  }
}

#[tokio::test]
async fn words_whose_first_words_were_said_aloud_owe_no_answer() {
  let talk = Talk::new();
  let aloud = "[system][time:01-01 10:00]: [live-talk] Said aloud for you: a first sentence.";
  let both = format!("{PART}\n{aloud}");

  talk.hears(&both).await;
  assert!(!talk.refused(lookup()).await);

  talk.hears(PART).await;
  talk.takes(aloud);
  assert!(!talk.refused(lookup()).await, "what was owed is settled");

  // A question taken after it is owed again.
  talk.takes(aloud);
  talk.takes(PART);
  assert!(talk.refused(lookup()).await);
}
