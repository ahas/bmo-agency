//! The step recall (docs/agent-control.md, 「The step recall」): what a prompt and a tool call ask the brain by, what
//! a session keeps between them, and the memories read out of the brain's answer.

use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use agency_server::door::place_run::begin_run;
use agency_server::door::talk_times::{self, HookTime};
use agency_server::lines::token::TOKEN_VARIABLE;
use agency_server::peers::gate::attach;
use agency_server::verbs::behind::{Left, leave, run};
use agency_server::verbs::hook_text::{Brief, Rank, limit, units};
use agency_server::verbs::named_people;
use agency_server::verbs::pc_news;
use agency_server::verbs::session_key::renew;
use agency_server::verbs::step_recall::{
  after_call, ahead, asked_after_call, asked_at_prompt, memories_in,
};
use bmo_gate_client::Entry;
use policy::fill_marks;
use policy::job_notices::JOB_NOTICES;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt as _;

use crate::support::common::executable;
use crate::support::screen;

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

// The notice of a job's end names its memories by id alone, so their text comes only where the recall asks
// about the items it names.
#[test]
fn an_after_work_notice_s_items_are_subjects_of_the_recall_both_submitted_and_queued() {
  let listed = fill_marks(&JOB_NOTICES.after_work_order, &[("item", "41"), ("memories", "memory 11")]);
  let unread = fill_marks(&JOB_NOTICES.after_work_unread, &[("item", "43")]);
  let notice = format!("Job#41 closed: done; {listed}; Job#43 closed: done; {unread}");
  let items = json!([{ "type": "item", "key": "41" }, { "type": "item", "key": "43" }]);
  let place = tempfile::tempdir().unwrap();

  assert_eq!(asked_at_prompt(place.path(), &prompt(&notice), None).unwrap()["subjects"], items);

  let working = tempfile::tempdir().unwrap();
  let record = working.path().join("session.jsonl");
  let ran = recorded(call("Read", json!({ "file_path": "/trees/own/a/b.rs" })), &record);

  append(&record, "");
  asked_at_prompt(working.path(), &recorded(prompt("Go on."), &record), None).unwrap();
  append(&record, &enqueued(&notice));

  assert_eq!(asked_after_call(working.path(), &ran).unwrap()["subjects"], items);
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

  let command = "exec </dev/null\n/opt/bin/bmo-agency command-scope toolu_9 >/dev/null 2>&1 || :\n\
    cd crates && timeout 60 cargo test --workspace -p a-package-with-a-long-name";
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

// A brain that answers the rules at once, unless the test says it is slow, and every other ask, and a tool's
// description, only once released; it
// gives up of itself where a test leaves it waiting. An ask for people is answered with the test's, and the
// rules' ask fails once where the test says the brain is down. Each ask is written down, the rules, the memory and
// the manual are the test's where it has its own, and one answer holds rows back where the test says so.
const FAKE_BMO: &str = r#"#!/bin/sh
held() {
  tries=0
  while [ ! -e "$FAKE/release" ] && [ "$tries" -lt 400 ]; do sleep 0.05; tries=$((tries + 1)); done
}
answer() {
  people=null
  case "$2" in *'"people":true'*) [ -e "$FAKE/people.json" ] && people=$(cat "$FAKE/people.json") ;; esac
  more=false
  if [ -e "${FAKE:?}/more" ]; then rm "${FAKE:?}/more"; more=true; fi
  recorded=true
  [ -e "$FAKE/unrecorded" ] && recorded=false
  printf '{"block":"%s","people":%s,"more":%s,"recorded":%s}' "$1" "$people" "$more" "$recorded"
}
own() {
  if [ -e "$FAKE/$1" ]; then cat "$FAKE/$1"; else printf '%s' "$2"; fi
}
[ "$2" = bmo/brain_recall ] && printf '%s\n' "$4" >> "$FAKE/asks"
case "$2 $3 $4" in
  "bmo/brain_recall --json "*'"step":false'*)
    [ -e "$FAKE/slow" ] && held
    if [ -e "$FAKE/down" ]; then
      rm "$FAKE/down"
      [ -e "$FAKE/again" ] && rm "$FAKE/release"
      exit 1
    fi
    answer "$(own rule '- the rule')" "$4" ;;
  "bmo/brain_recall "*) held; answer "$(own memory '- the memory')" "$4" ;;
  "bmo/brain_list "*) printf '{"memories":[]}' ;;
  *" --describe --raw") held; printf '{"manual":"%s"}' "$(own manual 'the manual')" ;;
  *" --describe ") held; own manual 'the manual' ;;
  *) exit 1 ;;
esac
"#;

// A live talk's place, its hooks run as the program runs them: the verbs binary with the brain above.
struct Talk {
  root: tempfile::TempDir,
  place: PathBuf,
  rules_bound_ms: Option<u64>,
}

impl Talk {
  fn new() -> Self {
    let root = tempfile::tempdir().unwrap();
    let place = root.path().join("live--100_agent");
    let fake = root.path().join("bin/bmo");

    std::fs::create_dir_all(&place).unwrap();
    std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
    executable(&fake, FAKE_BMO);

    Self {
      root,
      place,
      rules_bound_ms: None,
    }
  }

  // What one hook hands the program; a hook waiting on a held read runs past the bound.
  async fn hook(&self, kind: &str, payload: &Value) -> String {
    self.hook_as(&["--live-talk"], kind, payload).await
  }

  async fn hook_as(&self, seat: &[&str], kind: &str, payload: &Value) -> String {
    let root = self.root.path();
    let mut hook = tokio::process::Command::new(crate::support::binary::path("bmo-agency"))
      .args(["agent-status", kind])
      .args(seat)
      .arg("--place")
      .arg(&self.place)
      .env_clear()
      .env("PATH", format!("{}:/usr/bin:/bin", root.join("bin").display()))
      .env("HOME", root)
      .env("BMO_DATA_DIR", root.join("data"))
      .env(TOKEN_VARIABLE, "a-token")
      .env("FAKE", root)
      .envs(self.rules_bound_ms.map(|millis| ("BMO_RULES_BOUND_MS", millis.to_string())))
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::null())
      .kill_on_drop(true)
      .spawn()
      .unwrap();

    hook.stdin.take().unwrap().write_all(payload.to_string().as_bytes()).await.unwrap();

    let output = tokio::time::timeout(Duration::from_secs(10), hook.wait_with_output())
      .await
      .expect("the hook waits for no read")
      .unwrap();

    String::from_utf8(output.stdout).unwrap()
  }

  // The lines the cut and late reads left.
  fn cuts(&self) -> Vec<String> {
    std::fs::read_to_string(self.root.path().join("data/agency/recall-cuts"))
      .unwrap_or_default()
      .lines()
      .map(str::to_owned)
      .collect()
  }

  // What a door starting a new program asks of `payload` ahead of it.
  async fn asks_ahead(&self, payload: &Value) {
    let root = self.root.path();
    let env = [
      ("PATH", format!("{}:/usr/bin:/bin", root.join("bin").display())),
      ("HOME", root.to_string_lossy().into_owned()),
      (TOKEN_VARIABLE, "a-token".to_owned()),
      ("FAKE", root.to_string_lossy().into_owned()),
    ]
    .map(|(name, value)| (name.to_owned(), value));

    ahead(&self.place, payload, env.into()).await;
  }

  // Waits for no read of rules to be under way.
  async fn rules_read(&self, session: &str) {
    let mark = self.place.join(format!("step-recall/{session}.ruling"));

    for _ in 0..600 {
      if !mark.exists() {
        return;
      }

      tokio::time::sleep(Duration::from_millis(20)).await;
    }

    panic!("the rules of {session} are still being read");
  }

  // The times each submit hook left for the door.
  fn submit_times(&self) -> Vec<HookTime> {
    std::fs::read_to_string(self.place.join("talk-times.jsonl"))
      .unwrap()
      .lines()
      .map(|line| serde_json::from_str::<HookTime>(line).unwrap())
      .filter(|time| time.hook == talk_times::SUBMIT)
      .collect()
  }

  // Two people go by Bo, one of them with a form of address.
  fn knows_people(&self) {
    let people = json!([
      { "key": "1", "names": ["Alder", "Bo"], "lines": [{ "id": 1, "text": "Call Alder chief." }] },
      { "key": "2", "names": ["Bo"], "lines": [] },
    ]);

    std::fs::write(self.root.path().join("people.json"), people.to_string()).unwrap();
  }

  fn says(&self, what: &str, text: &str) {
    std::fs::write(self.root.path().join(what), text).unwrap();
  }

  fn asks(&self) -> Vec<Value> {
    std::fs::read_to_string(self.root.path().join("asks"))
      .unwrap()
      .lines()
      .map(|line| serde_json::from_str(line).unwrap())
      .collect()
  }

  // The place's run is the opening's, which answers no message of the room.
  fn opening(&self) {
    let env = BTreeMap::from([("BMO_RUN_MESSAGES".to_owned(), String::new())]);

    begin_run(&self.place, "run", "title", 1, env).unwrap();
  }

  fn release(&self) {
    std::fs::write(self.root.path().join("release"), "").unwrap();
  }

  async fn read_behind(&self, count: usize) {
    let pile = self.place.join("step-recall/session-a.answers");
    let left = || std::fs::read_dir(&pile).map_or(0, |entries| entries.count());

    for _ in 0..600 {
      if left() >= count {
        return;
      }

      tokio::time::sleep(Duration::from_millis(20)).await;
    }

    panic!("{count} reads are left in the place, not {}", left());
  }
}

impl Drop for Talk {
  fn drop(&mut self) {
    let _ = std::fs::write(self.root.path().join("release"), "");
  }
}

fn spoken(id: u32, words: &str) -> Value {
  prompt(&format!("[chat:-100][voice][user:7][message:{id}][time:12-21 14:16]: {words}"))
}

fn opening() -> Value {
  prompt(
    "[chat:-100][user:7] opened this talk and speaks in it.\n[live-talk][time:12-21 14:16]: [live-talk] A live \
     talk has opened in this room. Say nothing now.",
  )
}

// The next words' hook, still running while the rules are held and answered once they are let go.
async fn held_then_released(talk: &Talk) -> String {
  let words = spoken(1, "hello");
  let mut next = std::pin::pin!(talk.hook("submit", &words));
  let early = tokio::time::timeout(Duration::from_millis(500), &mut next).await;

  assert!(early.is_err(), "the next words waited for no rules: {early:?}");
  talk.release();
  next.await
}

#[tokio::test]
async fn a_talk_s_opening_waits_for_no_rules_and_the_next_words_for_what_is_left_of_the_read() {
  let talk = Talk::new();

  talk.opening();
  talk.says("slow", "");

  let opened = talk.hook("submit", &opening()).await;

  assert!(!opened.contains("- the rule"), "{opened}");

  let next = held_then_released(&talk).await;

  assert!(next.contains("- the rule"), "{next}");
}

#[tokio::test]
async fn words_waiting_on_rules_that_could_not_be_read_behind_ask_for_them_themselves() {
  let talk = Talk::new();

  talk.opening();
  talk.says("slow", "");
  talk.says("down", "");
  talk.hook("submit", &opening()).await;

  let next = held_then_released(&talk).await;

  assert!(next.contains("- the rule"), "{next}");
}

#[tokio::test]
async fn words_wait_one_bound_for_rules_that_fail_behind_and_are_asked_again() {
  let mut talk = Talk::new();

  talk.rules_bound_ms = Some(2_000);
  talk.opening();
  talk.says("slow", "");
  talk.says("down", "");
  talk.says("again", "");
  talk.hook("submit", &opening()).await;

  let words = spoken(1, "hello");
  let mut next = std::pin::pin!(talk.hook("submit", &words));

  assert!(tokio::time::timeout(Duration::from_millis(1_200), &mut next).await.is_err());
  talk.release();
  next.await;

  let waited = talk.submit_times().last().unwrap().recall_ms.unwrap();

  assert!(waited < 2_800, "{waited}");
  assert!(talk.asks().iter().filter(|ask| ask["step"] == false).count() >= 2);
}

#[tokio::test]
async fn words_go_in_past_the_bound_of_the_rules_and_the_late_read_is_left_as_one_cut() {
  let mut talk = Talk::new();

  talk.rules_bound_ms = Some(500);
  talk.opening();
  talk.says("slow", "");
  talk.hook("submit", &opening()).await;

  let next = talk.hook("submit", &spoken(1, "hello")).await;

  assert!(!next.contains("- the rule"), "{next}");

  talk.release();
  talk.rules_read("session-a").await;

  let cuts = talk.cuts();

  assert!(matches!(cuts.as_slice(), [cut] if cut.ends_with(" late")), "{cuts:?}");
}

#[tokio::test]
async fn a_send_tried_again_after_its_program_did_not_start_gets_the_rules_at_its_first_words() {
  // The answer left in the place, under the same session.
  let talk = Talk::new();

  talk.opening();
  talk.asks_ahead(&opening()).await;
  talk.rules_read("session-a").await;
  talk.asks_ahead(&opening()).await;

  let first = talk.hook("submit", &opening()).await;

  assert!(first.contains("- the rule"), "{first}");
  assert_eq!(talk.asks().len(), 1);

  // A read that failed is asked again, under the same session.
  let talk = Talk::new();

  talk.opening();
  talk.says("down", "");
  talk.asks_ahead(&opening()).await;
  talk.rules_read("session-a").await;
  talk.asks_ahead(&opening()).await;
  talk.rules_read("session-a").await;

  let first = talk.hook("submit", &opening()).await;

  assert!(first.contains("- the rule"), "{first}");

  // Another session was told nothing by the one before it.
  let mut retried = opening();

  retried["session_id"] = json!("session-b");
  talk.asks_ahead(&retried).await;
  talk.rules_read("session-b").await;

  let first = talk.hook("submit", &retried).await;

  assert!(first.contains("- the rule"), "{first}");
}

#[tokio::test]
async fn a_live_talk_waits_for_the_rules_alone_and_gets_each_memory_once() {
  let talk = Talk::new();
  let opening = talk.hook("submit", &spoken(1, "hello")).await;

  assert!(opening.contains("- the rule"), "{opening}");

  let next = talk.hook("submit", &spoken(2, "feed the bees")).await;

  assert!(!next.contains("- the"), "{next}");

  // The wait on the brain is timed apart, for the prompt that had one alone.
  let times = talk.submit_times();

  assert!(
    matches!(times.as_slice(), [waited, unwaited]
    if waited.recall_ms.is_some() && unwaited.recall_ms.is_none()),
    "{times:?}"
  );

  let read = call("Read", json!({ "file_path": "/trees/own/a/b.rs" }));

  assert_eq!(talk.hook("recall", &read).await.trim(), "");

  talk.release();
  talk.read_behind(2).await;

  let handed = talk.hook("recall", &read).await;

  assert_eq!(handed.matches("- the memory").count(), 2, "{handed}");
  assert_eq!(talk.hook("recall", &read).await.trim(), "");

  // A compaction opens a new key: what was read under the old one is dropped, and the rules are asked again.
  talk.hook("submit", &spoken(3, "and the hens")).await;
  talk.read_behind(1).await;
  renew(&talk.place, &spoken(3, ""), 1);

  assert_eq!(talk.hook("recall", &read).await.trim(), "");
  assert!(talk.hook("submit", &spoken(4, "once more")).await.contains("- the rule"));
}

#[tokio::test]
async fn a_live_talk_s_tool_call_waits_for_no_brief_and_the_next_hook_hands_it() {
  let talk = Talk::new();
  let sent = call("mcp__mail__read", json!({}));

  assert_eq!(talk.hook("tool", &sent).await.trim(), "");
  assert_eq!(talk.hook("tool", &sent).await.trim(), "", "one reading of a brief at a time");

  talk.release();
  talk.read_behind(1).await;

  let handed = talk.hook("tool", &sent).await;

  assert!(handed.contains("the manual") && handed.contains("PreToolUse"), "{handed}");
  assert_eq!(handed.matches("the manual").count(), 1, "{handed}");
}

#[tokio::test]
async fn a_live_talk_opens_with_its_people_and_a_later_name_is_matched_with_no_wait() {
  let talk = Talk::new();

  talk.knows_people();

  let opening = talk.hook("submit", &spoken(1, "hello")).await;

  assert!(opening.contains("Call Alder chief."), "{opening}");

  // The brain is held from here on.
  let next = talk.hook("submit", &spoken(2, "greet Bo")).await;

  assert!(next.contains("Do not choose") && !next.contains("- the"), "{next}");
  assert!(talk.submit_times().last().unwrap().recall_ms.is_none());
}

#[tokio::test]
async fn people_read_for_one_room_are_not_told_to_words_of_another() {
  let talk = Talk::new();
  let record = talk.root.path().join("session.jsonl");
  let queued = |room: &str| {
    enqueued(&format!("[chat:{room}][voice][user:7][message:2][live][time:12-21 14:17:00]: greet Bo"))
  };
  let read = recorded(call("Read", json!({ "file_path": "/trees/own/a/b.rs" })), &record);

  talk.knows_people();
  append(&record, "");
  talk.hook("submit", &recorded(spoken(1, "hello"), &record)).await;
  // No later ask answers people, so the kept list stays the first room's.
  std::fs::remove_file(talk.root.path().join("people.json")).unwrap();
  append(&record, &queued("-200"));

  let elsewhere = talk.hook("recall", &read).await;

  assert!(!elsewhere.contains("Bo") && !elsewhere.contains("Alder"), "{elsewhere}");

  append(&record, &queued("-100"));

  let back = talk.hook("recall", &read).await;

  assert!(back.contains("Do not choose"), "{back}");
}

#[tokio::test]
async fn a_name_in_queued_words_is_matched_at_the_next_tool_hook() {
  let talk = Talk::new();
  let record = talk.root.path().join("session.jsonl");

  talk.knows_people();
  append(&record, "");
  talk.hook("submit", &recorded(spoken(1, "hello"), &record)).await;
  append(
    &record,
    &enqueued("[chat:-100][voice][user:7][message:2][live][time:12-21 14:17:00]: greet Bo"),
  );

  let read = recorded(call("Read", json!({ "file_path": "/trees/own/a/b.rs" })), &record);
  let handed = talk.hook("recall", &read).await;

  assert!(handed.contains("Do not choose") && handed.contains("PostToolUse"), "{handed}");
}

#[tokio::test]
async fn people_whose_first_ask_was_cut_come_at_the_next_hook() {
  let talk = Talk::new();

  talk.knows_people();
  std::fs::write(talk.root.path().join("down"), "").unwrap();

  let opening = talk.hook("submit", &spoken(1, "hello")).await;

  assert!(!opening.contains("Alder"), "{opening}");

  talk.read_behind(1).await;

  let next = talk.hook("recall", &call("Read", json!({ "file_path": "/trees/own/a/b.rs" }))).await;

  assert!(next.contains("Call Alder chief."), "{next}");
}

#[tokio::test]
async fn a_session_outside_the_talk_s_place_asks_for_people_by_a_live_line_alone() {
  let talk = Talk::new();

  talk.knows_people();
  talk.release();

  let typed = talk.hook_as(&[], "submit", &spoken(1, "hello")).await;

  assert!(!typed.contains("Alder"), "{typed}");

  let line = "[chat:-100][voice][user:7][message:2][live][time:12-21 14:17:00]: hello";
  let live = talk.hook_as(&[], "submit", &prompt(line)).await;

  assert!(live.contains("Call Alder chief."), "{live}");
}

// The added context of a hook's answer.
fn added(printed: &str) -> String {
  if printed.trim().is_empty() {
    return String::new();
  }

  let answer: Value = serde_json::from_str(printed.trim()).unwrap();

  answer["hookSpecificOutput"]["additionalContext"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn an_ask_is_bounded_to_the_room_and_named_and_rows_held_back_are_asked_for_again() {
  let talk = Talk::new();
  let room = limit() - units("Memories this step calls up:\n");

  talk.release();
  talk.hook("submit", &spoken(1, "hello")).await;
  talk.hook("submit", &spoken(2, "feed the bees")).await;
  talk.read_behind(1).await;

  let asks = talk.asks();
  let [waited, behind] = asks.as_slice() else { panic!("{asks:?}") };

  assert_eq!(waited["max_chars"], json!(room));
  // The people's room holds the line they stand under beside their entries.
  let spare = waited["spare_chars"].as_u64().unwrap() as usize;

  assert!(spare >= named_people::OPENING_CHARS + units(named_people::HEAD), "{spare}");
  assert_eq!((&behind["max_chars"], behind.get("spare_chars")), (&json!(room), None));
  assert!(waited["hand_key"].is_string() && waited["hand_key"] != behind["hand_key"], "{asks:?}");

  let read = call("Read", json!({ "file_path": "/trees/own/a/b.rs" }));

  talk.says("more", "");

  for _ in 0..3 {
    talk.hook_as(&[], "recall", &read).await;
  }

  assert_eq!(talk.asks().len(), 4, "the same words are asked once more, for the rows held back");
}

#[tokio::test]
async fn a_brief_and_memories_that_do_not_fit_one_hook_come_whole_and_once() {
  let talk = Talk::new();
  let sent = call("mcp__mail__read", json!({}));
  let memory = format!("- {}", "m".repeat(3_000));
  let manual = "z".repeat(8_000);

  talk.hook("submit", &spoken(1, "hello")).await;
  talk.says("memory", &memory);
  talk.says("manual", &manual);
  talk.hook("tool", &sent).await;
  talk.hook("submit", &spoken(2, "feed the bees")).await;
  talk.release();
  // The memory and the three pieces the brief is cut into.
  talk.read_behind(4).await;

  let handed = [
    added(&talk.hook("tool", &sent).await),
    added(&talk.hook("tool", &sent).await),
    added(&talk.hook("tool", &sent).await),
  ];
  let whole = |text: &str| handed.iter().filter(|one| one.contains(text)).count();

  let of_manual: usize = handed.iter().map(|one| one.matches('z').count()).sum();

  assert_eq!((whole(&memory), of_manual), (1, manual.len()));
  assert!(handed.iter().all(|one| units(one) <= limit()), "{handed:?}");
  assert_eq!(handed[2], "");
}

#[tokio::test]
async fn people_go_ahead_of_the_rest_of_a_brief_that_waits() {
  let talk = Talk::new();

  talk.knows_people();

  for at in 0..4 {
    let left = Left {
      key: None,
      hand_key: None,
      text: format!("piece {at} {}", "z".repeat(2_900)),
      brief: Some(Brief {
        book: "book:a".to_owned(),
        section: at,
        rank: Rank::Later,
      }),
      news: false,
    };

    leave(&talk.place, "session-a", &left).unwrap();
  }

  let opening = added(&talk.hook("submit", &spoken(1, "hello")).await);

  let at = |text: &str| opening.find(text).unwrap_or_else(|| panic!("{text} is missing: {opening}"));

  assert!(
    at("- the rule") < at("Call Alder chief.") && at("Call Alder chief.") < at("piece 0"),
    "{opening}"
  );
  assert!(!opening.contains("piece 3") && units(&opening) <= limit(), "{opening}");
}

#[tokio::test]
async fn people_a_full_hook_left_out_are_not_taken_as_told() {
  let talk = Talk::new();

  talk.knows_people();
  talk.says("rule", &"r".repeat(limit() - 100));

  let opening = talk.hook("submit", &spoken(1, "hello")).await;

  assert!(!opening.contains("Alder"), "{opening}");

  let next = talk.hook("recall", &call("Read", json!({ "file_path": "/trees/own/a/b.rs" }))).await;

  assert!(next.contains("Call Alder chief."), "{next}");
}

#[tokio::test]
async fn memories_that_do_not_fit_beside_what_a_submit_already_adds_come_at_the_next_hook() {
  let talk = Talk::new();
  let memory = format!("- {}", "m".repeat(limit() - 100));
  // What a notice's submit adds by itself: the line of a background command ended for memory.
  let manager = "#!/bin/sh\ncase \"$*\" in *show*) printf 'Id=bmo-command-1f-toolu_grow.scope\\nResult=oom-kill\\n' ;; esac\n";

  for (name, script) in [("systemctl", manager), ("journalctl", "#!/bin/sh\n")] {
    let path = talk.root.path().join("bin").join(name);

    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
  }

  let record = talk.root.path().join("record.jsonl");
  let ran = json!({ "type": "assistant", "message": { "content": [
    { "type": "tool_use", "id": "toolu_grow", "name": "Bash", "input": { "command": "g".repeat(200) } },
  ] } });

  std::fs::write(&record, format!("{ran}\n")).unwrap();

  let mut notice = prompt(
    "<task-notification><task-id>a1</task-id><tool-use-id>toolu_grow</tool-use-id><status>failed</status>\
     <summary>Background command \"grow\" failed with exit code 1</summary></task-notification>",
  );

  notice["transcript_path"] = json!(record);

  talk.says("memory", &memory);
  talk.release();

  let told = added(&talk.hook_as(&[], "submit", &notice).await);

  assert!(told.starts_with("command ended for memory:"), "{told}");
  assert!(!told.contains(&memory) && units(&told) <= limit(), "{told}");

  // The brain has nothing new from here on.
  talk.says("memory", "");

  let next = added(&talk.hook_as(&[], "recall", &call("Read", json!({ "file_path": "/a/b.rs" }))).await);

  assert!(next.contains(&memory), "{next}");
}

// A call of the session whose record stands at `record`.
fn read_of(record: &Path, file: &str) -> Value {
  let mut payload = call("Read", json!({ "file_path": file }));

  payload["transcript_path"] = json!(record);
  payload
}

// The record's line of an added context, as the program writes it.
fn took(record: &Path, content: &str) {
  let line = json!({
    "type": "attachment",
    "attachment": { "type": "hook_additional_context", "content": [content] },
  });
  let mut file = std::fs::OpenOptions::new().create(true).append(true).open(record).unwrap();

  writeln!(file, "{line}").unwrap();
}

#[tokio::test]
async fn memories_that_never_came_are_asked_back_until_the_brain_records_it() {
  let talk = Talk::new();
  let record = talk.root.path().join("session.jsonl");
  let read = |file: &str| read_of(&record, file);

  std::fs::write(&record, "").unwrap();
  talk.release();
  talk.hook_as(&[], "recall", &read("/a/one.rs")).await;
  talk.says("memory", "- another");

  let second = added(&talk.hook_as(&[], "recall", &read("/b/two.rs")).await);

  took(&record, &second);
  talk.says("unrecorded", "");

  let mut asked_again = prompt("hello again");

  asked_again["transcript_path"] = json!(record);
  talk.hook_as(&[], "submit", &asked_again).await;
  std::fs::remove_file(talk.root.path().join("unrecorded")).unwrap();
  talk.hook_as(&[], "recall", &read("/d/four.rs")).await;
  talk.hook_as(&[], "recall", &read("/e/five.rs")).await;

  let asks = talk.asks();
  let sent: Vec<&Value> = asks.iter().map(|ask| &ask["unreached"]).collect();
  let lost = json!([asks[0]["hand_key"]]);

  assert_eq!(sent, [&Value::Null, &Value::Null, &lost, &lost, &Value::Null]);
}

#[tokio::test]
async fn a_compaction_in_a_live_talk_asks_for_the_room_s_rules_before_the_next_words() {
  let talk = Talk::new();
  let compacted = json!({ "session_id": "session-a", "source": "compact" });

  talk.release();
  talk.hook("submit", &spoken(1, "hello")).await;

  let started = added(&talk.hook("start", &compacted).await);

  assert!(started.contains("- the rule") && units(&started) <= limit(), "{started}");

  let asks = talk.asks();
  let asked = asks.last().unwrap();

  assert_eq!((&asked["step"], &asked["people"]), (&json!(false), &json!(true)));
  assert_eq!(asked["words"], "hello");

  // The rules it was handed are not waited for again.
  talk.hook("submit", &spoken(2, "and the hens")).await;
  talk.read_behind(1).await;

  assert_eq!(talk.asks().last().unwrap()["step"], true);
}

// The context the hook after a call of `tool` hands, empty where it hands none.
async fn handed_after(place: &Path, env: &BTreeMap<String, String>, payload: &Value) -> String {
  let printed = after_call(place, payload, env, None, None).await.unwrap_or_default();
  let answer: Value = serde_json::from_str(&printed).unwrap_or_default();

  answer["hookSpecificOutput"]["additionalContext"]
    .as_str()
    .unwrap_or_default()
    .to_owned()
}

#[tokio::test]
async fn after_a_pc_call_the_screen_news_is_handed_once_ahead_of_the_memories() {
  let (place, stand) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
  let (place, dir) = (place.path(), stand.path());
  let env = screen::env_in(dir);
  let read = screen::called("session-a", "Read");

  screen::news(dir, true, "a window opened");
  handed_after(place, &env, &read).await;

  assert!(screen::asked(dir).is_empty(), "a session that called no PC tool asks for no news");

  std::fs::write(dir.join("memory"), "- a memory").unwrap();

  let first = handed_after(place, &env, &screen::called("session-a", "mcp__bmo__pc")).await;
  let at = |text: &str| first.find(text).unwrap_or_else(|| panic!("{text} is missing: {first}"));

  assert!(at("a window opened") < at("- a memory"), "{first}");

  // The news is in no file of the place, the check of what was handed included.
  for entry in std::fs::read_dir(place.join("step-recall/session-a.handed")).unwrap() {
    let kept = std::fs::read_to_string(entry.unwrap().path()).unwrap_or_default();

    assert!(!kept.contains("a window opened"), "{kept}");
  }

  assert!(!handed_after(place, &env, &read).await.contains("a window opened"));

  // Words the brain was asked by before still bring the news.
  screen::news(dir, true, "the window closed");

  assert!(handed_after(place, &env, &read).await.contains("the window closed"));

  let asked = screen::asked(dir).len();
  let mut theirs = read.clone();

  theirs["agent_id"] = json!("agent-1");
  handed_after(place, &env, &theirs).await;

  assert_eq!(screen::asked(dir).len(), asked, "a subagent asks for none");

  screen::news(dir, false, "the watching ended");

  assert!(handed_after(place, &env, &read).await.contains("the watching ended"));
  handed_after(place, &env, &read).await;

  assert_eq!(screen::asked(dir).len(), asked + 1, "an ended watching is asked for no more");
}

#[tokio::test]
async fn a_pc_call_through_the_shell_or_the_toolbook_begins_the_watching() {
  let calls = [
    ("Bash", json!({ "command": "bmo use bmo/pc --json '{}'" })),
    ("mcp__toolbook__act", json!({ "tool": "bmo/pc", "arguments": {} })),
    ("Bash", json!({ "command": "bmo use bmo/pc --describe" })),
  ];
  let mut asked = Vec::new();

  for (tool, input) in calls {
    let (place, stand) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let env = screen::env_in(stand.path());
    let mut payload = screen::called("session-a", tool);

    payload["tool_input"] = input;
    handed_after(place.path(), &env, &payload).await;
    asked.push(screen::asked(stand.path()).len());
  }

  assert_eq!(asked, [1, 1, 0]);
}

#[tokio::test]
async fn a_tool_host_with_no_news_tool_is_asked_once() {
  let (place, stand) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
  let env = screen::env_in(stand.path());

  std::fs::write(stand.path().join("gone"), "").unwrap();
  handed_after(place.path(), &env, &screen::called("session-a", "mcp__bmo__pc")).await;
  handed_after(place.path(), &env, &screen::called("session-a", "Read")).await;

  assert_eq!(screen::asked(stand.path()).len(), 1);
}

#[tokio::test]
async fn news_read_behind_waits_in_the_place_and_goes_ahead_of_what_else_waits() {
  let (place, stand) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
  let (place, dir) = (place.path(), stand.path());
  let env = screen::env_in(dir);
  let brief = Left {
    key: None,
    hand_key: None,
    text: "a brief".to_owned(),
    brief: Some(Brief {
      book: "book:a".to_owned(),
      section: 0,
      rank: Rank::Head,
    }),
    news: false,
  };

  leave(place, "session-a", &brief).unwrap();
  screen::news(dir, true, "a window opened");
  run(place, &json!({ "session": "session-a", "read": "News" }).to_string(), &env).await;

  let handed = handed_after(place, &env, &screen::called("session-a", "Read")).await;
  let at = |text: &str| handed.find(text).unwrap_or_else(|| panic!("{text} is missing: {handed}"));

  assert!(at("a window opened") < at("a brief"), "{handed}");
}

#[test]
fn news_past_its_bound_keeps_the_state_and_the_newest_changes() {
  let changes: Vec<String> = (0..200).map(|at| format!("- change {at} of the screen")).collect();
  let text = format!("node-a, seen 1 s ago\nNow: a form\nChanges:\n{}", changes.join("\n"));
  let told = pc_news::told(&text);

  assert!(units(&told) <= pc_news::NEWS_UNITS, "{}", units(&told));
  assert!(told.contains("Now: a form") && told.ends_with("- change 199 of the screen"), "{told}");
  assert!(!told.contains("- change 0 of"), "{told}");
}
