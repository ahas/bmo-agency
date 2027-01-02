//! The status-line command and the hooks of an agent's resident program as `bmo-agency agent-status`
//! answers them (docs/agent-control.md, 「What a resident send reads」): what each call writes into the
//! place, the status line, the holds a stop is given while its background work runs or its answer uses a
//! banned word, a send's end left open while the round owes a send, and a person's typed line answered with
//! the service's composition, and the shell hook's answer to a command: its standard input closed, and a
//! Claude launch refused where the line asks. Each call is the verb's own function, run on a place of the
//! test's own.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use agency_server::door::place_run::{
  BackgroundLine, begin_run, end_run, hand_run, person_submits, push_run, read_background, read_hooks,
  read_run, read_status,
};
use agency_server::lines::place::Program;
use agency_server::verbs::agent_status::{
  Asked, CLOSED_INPUT, Ground, Refuses, add_context, agent_status, as_written, shell_guard,
  typed_hook_output, typed_submission,
};
use agency_server::verbs::behind::run;
use agency_server::verbs::hook_text::limit;
use agency_server::verbs::work_records::{journal_line, records_file};
use agency_server::watches::links::mark_place_node;
use agent_host::place::ResidentCommand;
use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use bmo_text::wording::{WORDING_DOCUMENT, parse_glossary};
use harness_providers::claude_code::ClaudeCode;
use http_body_util::BodyExt;
use policy::door_words::DOOR_WORDS;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::common::executable;
use crate::support::screen;
use crate::support::standing::HeldPort;

const SESSION: &str = "7b357775-bf0e-4e3a-8b77-823abe359a4d";

// The wording document of the code tree a hook reads, holding one banned term a line can carry alone.
const GLOSSARY: &str = "# Wording\n\n## Banned terms\n\n- en · utilise → use\n";

// The hook's whole environment is `env`: its data root is one of its own, holding no key until a test writes
// one, so nothing of the environment the test runs in, a real key or a session token, reaches what it sends.
struct Hook {
  place: tempfile::TempDir,
  config: tempfile::TempDir,
  tree: tempfile::TempDir,
  data: tempfile::TempDir,
  env: BTreeMap<String, String>,
}

impl Hook {
  fn new() -> Self {
    let tree = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();

    std::fs::write(tree.path().join(WORDING_DOCUMENT), GLOSSARY).unwrap();

    Self {
      place: tempfile::tempdir().unwrap(),
      config: tempfile::tempdir().unwrap(),
      tree,
      env: BTreeMap::from([("BMO_DATA_DIR".to_owned(), data.path().to_string_lossy().into_owned())]),
      data,
    }
  }

  fn path(&self) -> &Path {
    self.place.path()
  }

  // Agency's key written into the hook's data root (docs/account-isolation.md, 「A unit's key」).
  fn hold_key(&self, key: &str) {
    let identity = self.data.path().join("env/identity");

    std::fs::create_dir_all(&identity).unwrap();
    std::fs::write(identity.join("agency.token"), key).unwrap();
  }

  // One call of the hook with its flags, handed `payload`, at the moment named.
  async fn call(&self, kind: &str, flags: &[&str], payload: &Value) -> Vec<String> {
    let asked = Asked {
      kind: kind.to_owned(),
      place: self.path().to_string_lossy().into_owned(),
      hold_tasks: flags.contains(&"--hold-tasks"),
      hold_text_tool_call: flags.contains(&"--hold-text-tool-call"),
      hold_wording: flags.contains(&"--hold-wording"),
      hold_unrecorded: flags.contains(&"--hold-unrecorded"),
      compose_typed: flags.contains(&"--compose-typed"),
      chat_line: flags.contains(&"--chat-line"),
      carry_background: flags.contains(&"--carry-background"),
      refuses: Refuses {
        claude: flags.contains(&"--refuse-claude"),
        job: flags.contains(&"--guard-job"),
      },
      behind: None,
    };
    let ground = Ground {
      env: &self.env,
      code_tree: self.tree.path(),
      machine_config_dir: self.config.path(),
      now_ms: chrono::Utc::now().timestamp_millis(),
    };

    agent_status(&asked, &payload.to_string(), &ground).await
  }
}

fn now() -> i64 {
  chrono::Utc::now().timestamp_millis()
}

fn at(ms: i64) -> String {
  chrono::DateTime::from_timestamp_millis(ms).unwrap().to_rfc3339()
}

fn transcript(dir: &Path, lines: &[Value]) -> PathBuf {
  let path = dir.join("session.jsonl");

  std::fs::write(&path, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
  path
}

/// the script records what it is handed and answers the status line
#[tokio::test]
async fn the_hook_records_what_it_is_handed_and_answers_the_status_line() {
  let hook = Hook::new();

  begin_run(hook.path(), "worker-job-7", "job seven", now(), BTreeMap::new()).unwrap();

  let said = hook
    .call("status", &[], &json!({ "session_id": "s", "cost": { "total_cost_usd": 0.1 } }))
    .await;

  assert_eq!(said.len(), 1);
  assert!(said[0].contains("worker-job-7") && said[0].contains("job seven"), "{said:?}");
  assert_eq!(read_status(hook.path(), 0).len(), 1);
  assert!(read_status(hook.path(), 0)[0].login.is_some());

  assert!(hook.call("stop", &[], &json!({})).await.is_empty());
  assert!(read_run(hook.path()).unwrap().ended_at.is_some());
}

/// the command an agent's program runs, handed no HOME and no config dir, still records its status line
#[test]
fn the_status_command_records_for_a_program_started_without_a_home() {
  let hook = Hook::new();

  begin_run(hook.path(), "worker-job-7", "job seven", now(), BTreeMap::new()).unwrap();

  let mut child = std::process::Command::new(crate::support::binary::path("bmo-agency"))
    .args(["agent-status", "status", "--place"])
    .arg(hook.path())
    .env_clear()
    .envs(&hook.env)
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::null())
    .spawn()
    .unwrap();

  std::io::Write::write_all(&mut child.stdin.take().unwrap(), br#"{"session_id":"s"}"#).unwrap();

  assert!(child.wait().unwrap().success());
  assert_eq!(read_status(hook.path(), 0).len(), 1);
}

/// a compaction of the main conversation is answered with the words to read again, a chat's as the chat's line
#[tokio::test]
async fn a_compaction_s_start_hands_the_program_the_words_to_read_again() {
  let hook = Hook::new();
  let compacted = json!({ "source": "compact", "session_id": SESSION });
  let context = |said: &[String]| {
    assert_eq!(said.len(), 1, "{said:?}");

    let said: Value = serde_json::from_str(&said[0]).unwrap();

    assert_eq!(said["hookSpecificOutput"]["hookEventName"], "SessionStart");
    said["hookSpecificOutput"]["additionalContext"].as_str().unwrap().to_owned()
  };

  assert_eq!(context(&hook.call("start", &[], &compacted).await), DOOR_WORDS.notes.compacted);

  let chat = context(&hook.call("start", &["--chat-line"], &compacted).await);

  assert!(chat.starts_with("[session][time:"), "{chat}");
  assert!(chat.ends_with(&format!("]: {}", DOOR_WORDS.chat.compacted)), "{chat}");

  let subagent = json!({ "source": "compact", "session_id": SESSION, "agent_id": "a-1" });

  assert!(hook.call("start", &[], &subagent).await.is_empty());
  assert!(
    hook
      .call("start", &[], &json!({ "source": "resume", "session_id": SESSION }))
      .await
      .is_empty()
  );
}

/// a line that asks for the hold has a stop with its background work running answered with a block
#[tokio::test]
async fn a_stop_with_its_background_work_running_is_answered_with_a_block_once_then_let_through() {
  let hook = Hook::new();
  let started = now() - 1_000;
  let launch = [
    json!({ "type": "user", "timestamp": at(started + 10), "message": { "content": "the work" } }),
    json!({ "type": "assistant", "timestamp": at(started + 20), "message": { "content": [
      { "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "bmo check", "run_in_background": true } }
    ] } }),
    json!({ "type": "user", "timestamp": at(started + 30), "message": { "content": [
      { "type": "tool_result", "tool_use_id": "t1", "content": "Command running in background with ID: b1" }
    ] } }),
  ];
  let record = transcript(hook.place.path(), &launch);
  let running = json!({ "transcript_path": record, "background_tasks": [
    { "id": "b1", "type": "shell", "status": "running", "description": "dev server" },
    { "id": "b3", "type": "shell", "status": "running",
      "description": format!("{CLOSED_INPUT}\n/opt/bin/bmo-agency command-scope toolu_9 >/dev/null 2>&1 || :\nbun dev") },
    { "id": "b2", "type": "shell", "status": "completed" }
  ] });

  begin_run(hook.path(), "worker-job-8", "job eight", started, BTreeMap::new()).unwrap();

  // One reminder: stop the helpers no longer needed, and end the send leaving a run still needed going.
  let said = hook.call("stop", &["--hold-tasks"], &running).await;
  let block: Value = serde_json::from_str(&said[0]).unwrap();
  let reason = block["reason"].as_str().unwrap();

  assert_eq!(block["decision"], "block");
  assert_eq!(reason, "background held: b1 (dev server); b3 (bun dev), hold 1 of 1");
  assert!(read_run(hook.path()).unwrap().ended_at.is_none());
  assert_eq!(
    read_hooks(hook.path(), 0).iter().map(|hook| hook.kind.as_str()).collect::<Vec<_>>(),
    ["held"]
  );

  // The next stop ends the send with the work still running, and the run stays open: the round waits for its notice.
  assert!(hook.call("stop", &["--hold-tasks"], &running).await.is_empty());
  assert!(read_run(hook.path()).unwrap().ended_at.is_none());

  // The send the notice opens ends the run.
  let notice =
    "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n</task-notification>";
  let noticed = [
    json!({ "type": "system", "subtype": "turn_duration", "timestamp": at(started + 40) }),
    json!({ "type": "queue-operation", "operation": "enqueue", "content": notice, "timestamp": at(started + 50) }),
    json!({ "type": "queue-operation", "operation": "dequeue", "timestamp": at(started + 60) }),
    json!({ "type": "user", "timestamp": at(started + 70), "message": { "content": notice } }),
  ];
  let record = transcript(hook.place.path(), &[&launch[..], &noticed[..]].concat());

  assert!(
    hook
      .call("stop", &["--hold-tasks"], &json!({ "transcript_path": record }))
      .await
      .is_empty()
  );
  assert!(read_run(hook.path()).unwrap().ended_at.is_some());
}

// The first term the glossary sets aside that a line can carry alone, and what it is to be written as.
fn banned() -> (String, String) {
  parse_glossary(GLOSSARY)
    .unwrap()
    .into_iter()
    .find(|term| term.keeps.is_empty() && !term.term.contains(' '))
    .map(|term| (term.term, term.instead))
    .expect("a banned term in the glossary")
}

/// a line that holds its wording has a stop whose answer uses a banned word answered with a block
#[tokio::test]
async fn a_stop_whose_answer_uses_a_banned_word_is_answered_with_a_block_and_an_answer_written_again_passes()
 {
  let hook = Hook::new();
  let (term, instead) = banned();
  let started = now() - 1_000;

  begin_run(hook.path(), "worker-job-9", "job nine", started, BTreeMap::new()).unwrap();

  let handed = hook
    .call(
      "stop",
      &["--hold-tasks", "--hold-wording"],
      &json!({ "last_assistant_message": format!("{term}.") }),
    )
    .await;
  let block: Value = serde_json::from_str(&handed[0]).unwrap();

  assert_eq!(block["decision"], "block");
  assert!(block["reason"].as_str().unwrap().contains(&format!("\"{term}\" → {instead}")));

  // Without the program's own last message, the answer is read off the session record.
  let record = transcript(
    hook.place.path(),
    &[json!({ "type": "assistant", "timestamp": at(started + 10),
      "message": { "id": "m1", "content": [{ "type": "text", "text": format!("{term}.") }] } })],
  );
  let read = hook.call("stop", &["--hold-wording"], &json!({ "transcript_path": record })).await;

  assert!(
    serde_json::from_str::<Value>(&read[0]).unwrap()["reason"]
      .as_str()
      .unwrap()
      .contains(&term)
  );

  assert!(
    hook
      .call("stop", &["--hold-wording"], &json!({ "last_assistant_message": format!("{instead}.") }))
      .await
      .is_empty()
  );
  assert!(read_run(hook.path()).unwrap().ended_at.is_some());
}

/// a line that holds a text-form tool call has such an answer answered with a block, and an ordinary report passes
#[tokio::test]
async fn a_stop_whose_answer_is_a_tool_call_written_as_text_is_answered_with_a_block_and_a_report_passes() {
  let hook = Hook::new();
  let raw = "<tool_call><function=Read><parameter=file_path>/tmp/one</parameter></function></tool_call>";

  begin_run(hook.path(), "worker-job-11", "job eleven", now() - 1_000, BTreeMap::new()).unwrap();

  let handed = hook
    .call(
      "stop",
      &["--hold-tasks", "--hold-text-tool-call"],
      &json!({ "last_assistant_message": raw }),
    )
    .await;
  let block: Value = serde_json::from_str(&handed[0]).unwrap();

  assert_eq!(block["decision"], "block");
  assert!(block["reason"].as_str().unwrap().contains("native tool call"), "{}", block["reason"]);
  assert!(read_run(hook.path()).unwrap().ended_at.is_none(), "a held stop ends nothing");

  assert!(
    hook
      .call(
        "stop",
        &["--hold-text-tool-call"],
        &json!({ "last_assistant_message": "The work is done; the report stands." }),
      )
      .await
      .is_empty()
  );
  assert!(read_run(hook.path()).unwrap().ended_at.is_some());
}

/// the hold lets through a stop with nothing running, and a person's send
#[tokio::test]
async fn the_hold_lets_through_a_stop_with_nothing_running_and_a_persons_send() {
  let hook = Hook::new();
  let let_through = |payload: Value| {
    let hook = &hook;

    async move { hook.call("stop", &["--hold-tasks"], &payload).await }
  };

  begin_run(hook.path(), "worker-job-10", "job ten", now() - 1_000, BTreeMap::new()).unwrap();
  assert!(let_through(json!({ "background_tasks": [] })).await.is_empty());
  assert!(read_run(hook.path()).unwrap().ended_at.is_some());

  hook.call("submit", &[], &json!({})).await;
  assert!(read_run(hook.path()).unwrap().person);
  assert!(
    let_through(json!({ "background_tasks": [{ "id": "b", "status": "running" }] }))
      .await
      .is_empty()
  );
  assert_eq!(read_hooks(hook.path(), 0).last().unwrap().kind, "stop");
}

/// a send's end leaves the room's run open while the round still owes a send
#[tokio::test]
async fn a_sends_end_leaves_the_bots_run_open_while_the_round_still_owes_a_send() {
  let hook = Hook::new();
  let started = now() - 1_000;
  let record = transcript(
    hook.place.path(),
    &[
      json!({ "type": "user", "timestamp": at(started + 10), "message": { "content": "the work" } }),
      json!({ "type": "queue-operation", "operation": "enqueue", "timestamp": at(started + 20) }),
      json!({ "type": "queue-operation", "operation": "dequeue", "timestamp": at(started + 30) }),
      json!({ "type": "system", "subtype": "turn_duration", "timestamp": at(started + 40) }),
    ],
  );
  let stop = json!({ "session_id": "s1", "transcript_path": record });

  begin_run(hook.path(), "chat:9", "chat", started, BTreeMap::new()).unwrap();
  hook.call("stop", &[], &stop).await;
  assert!(read_run(hook.path()).unwrap().ended_at.is_none());

  hook.call("stop", &[], &stop).await;
  assert!(read_run(hook.path()).unwrap().ended_at.is_some());
}

/// read with notices apart, a send's end leaves the run open while a word taken off the queue has no line
/// yet
#[tokio::test]
async fn a_sends_end_leaves_a_chat_run_open_until_the_word_taken_off_has_its_turn() {
  let hook = Hook::new();
  let started = now() - 1_000;
  let mut lines = vec![
    json!({ "type": "user", "timestamp": at(started + 10), "message": { "content": "the work" } }),
    json!({ "type": "queue-operation", "operation": "enqueue", "timestamp": at(started + 20) }),
    json!({ "type": "queue-operation", "operation": "dequeue", "timestamp": at(started + 30) }),
    json!({ "type": "system", "subtype": "turn_duration", "timestamp": at(started + 40) }),
  ];
  let record = transcript(hook.place.path(), &lines);
  let stop = json!({ "session_id": "s1", "transcript_path": record });

  begin_run(hook.path(), "chat:9", "chat", started, BTreeMap::new()).unwrap();
  hook.call("stop", &["--carry-background"], &stop).await;
  assert!(read_run(hook.path()).unwrap().ended_at.is_none());

  lines
    .push(json!({ "type": "user", "timestamp": at(started + 50), "message": { "content": "more words" } }));
  transcript(hook.place.path(), &lines);
  hook.call("stop", &["--carry-background"], &stop).await;
  assert!(read_run(hook.path()).unwrap().ended_at.is_some());
}

/// a place on a node closes its run only on a copy of the record that has come as far as this end, and only where
/// that copy leaves nothing owed
#[tokio::test]
async fn a_node_s_run_stays_open_while_its_record_s_copy_is_behind_or_still_owes_something() {
  let hook = Hook::new();
  let started = now() - 1_000;
  let cwd = Path::new("/srv/work");
  let copy = ClaudeCode::records_under(hook.config.path(), cwd, SESSION).remove(0);
  let program = Program {
    identity: "node-program".to_owned(),
    command: ResidentCommand {
      args: vec!["claude".to_owned()],
      cwd: cwd.to_path_buf(),
      env: BTreeMap::from([(
        "CLAUDE_CONFIG_DIR".to_owned(),
        hook.config.path().to_string_lossy().into_owned(),
      )]),
      login_file: None,
    },
    restart: None,
    opened: None,
  };
  let line = |kind: &str, content: Value| json!({ "type": kind, "timestamp": at(started + 10), "message": { "content": content } });
  let asked = line("user", json!("the work"));
  let answer = line("assistant", json!([{ "type": "text", "text": "all done" }]));
  let queued = json!({ "type": "queue-operation", "operation": "enqueue", "timestamp": at(started + 20) });
  let launched = [
    line(
      "assistant",
      json!([{ "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "bmo check", "run_in_background": true } }]),
    ),
    line(
      "user",
      json!([{ "type": "tool_result", "tool_use_id": "t1", "content": "Command running in background with ID: b1" }]),
    ),
  ];
  let stop = json!({
    "session_id": SESSION,
    "transcript_path": "/srv/records/session.jsonl",
    "last_assistant_message": "all done\n",
  });
  let open_after_a_stop = async |lines: Option<&[Value]>| {
    if let Some(lines) = lines {
      std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
      std::fs::write(&copy, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
    }

    begin_run(hook.path(), "job-7", "worker", started, BTreeMap::new()).unwrap();
    hook.call("stop", &[], &stop).await;
    read_run(hook.path()).unwrap().ended_at.is_none()
  };

  mark_place_node(hook.path(), Some("pc")).unwrap();
  std::fs::write(hook.path().join("program.json"), serde_json::to_vec(&program).unwrap()).unwrap();

  assert!(open_after_a_stop(None).await, "no copy has come");
  assert!(open_after_a_stop(Some(std::slice::from_ref(&asked))).await, "the answer has not come");

  let owing = [asked.clone(), queued, answer.clone()];
  assert!(open_after_a_stop(Some(&owing)).await, "a word is still queued");

  let [call, result] = launched;
  let working = [asked.clone(), call, result, answer.clone()];
  assert!(open_after_a_stop(Some(&working)).await, "background work still goes");

  assert!(
    !open_after_a_stop(Some(&[asked, answer])).await,
    "the copy holds this end and owes nothing"
  );
}

/// a notice the program took before the run's own prompt owes the run no send, so the run's one end closes it
#[tokio::test]
async fn a_notice_taken_before_the_runs_prompt_owes_the_run_no_send() {
  let hook = Hook::new();
  let started = now() - 1_000;
  let prompt = "the work";
  let record = transcript(
    hook.place.path(),
    &[
      // An earlier life of the session left a background run; its notice is handed over as the program comes up.
      json!({ "type": "queue-operation", "operation": "enqueue", "timestamp": at(started + 10), "content": "<task-notification> <task-id>b1</task-id> <status>stopped</status> </task-notification>" }),
      json!({ "type": "queue-operation", "operation": "dequeue", "timestamp": at(started + 20) }),
      json!({ "type": "user", "timestamp": at(started + 30), "message": { "content": "<task-notification> <task-id>b1</task-id> <status>stopped</status> </task-notification>" } }),
      json!({ "type": "user", "timestamp": at(started + 40), "message": { "content": prompt } }),
      json!({ "type": "system", "subtype": "turn_duration", "timestamp": at(started + 50) }),
    ],
  );

  begin_run(hook.path(), "job-9", "worker", started, BTreeMap::new()).unwrap();
  hook
    .call(
      "submit",
      &[],
      &json!({ "session_id": "s1", "transcript_path": record, "prompt": prompt }),
    )
    .await;
  hook.call("stop", &[], &json!({ "session_id": "s1", "transcript_path": record })).await;

  assert!(read_run(hook.path()).unwrap().ended_at.is_some(), "the run's one send has ended");
}

/// a failed request's end is a send's end: counted against what the round owes, never held, and closing the run
#[tokio::test]
async fn a_failed_requests_end_is_a_sends_end_counted_and_never_held() {
  let hook = Hook::new();
  let started = now() - 1_000;
  let record = transcript(
    hook.place.path(),
    &[
      json!({ "type": "user", "timestamp": at(started + 10), "message": { "content": "the words" } }),
      json!({ "type": "queue-operation", "operation": "enqueue", "timestamp": at(started + 20) }),
      json!({ "type": "queue-operation", "operation": "dequeue", "timestamp": at(started + 30) }),
      json!({ "type": "system", "subtype": "turn_duration", "timestamp": at(started + 40) }),
    ],
  );
  let failed = json!({
    "session_id": "s1",
    "transcript_path": record,
    "hook_event_name": "StopFailure",
    "error": "server_error",
    "last_assistant_message": "API Error: 503 card busy",
    "background_tasks": [{ "id": "b", "status": "running" }],
  });

  begin_run(hook.path(), "chat:9", "chat", started, BTreeMap::new()).unwrap();

  // The first of the round's two sends failed: the run stays open for the second.
  assert!(hook.call("failure", &[], &failed).await.is_empty());
  assert!(read_run(hook.path()).unwrap().ended_at.is_none());

  // The second failed too, with work still running, and is let through whatever the hook was asked to hold.
  assert!(hook.call("failure", &["--hold-tasks"], &failed).await.is_empty());
  assert!(read_run(hook.path()).unwrap().ended_at.is_some());
  assert_eq!(read_hooks(hook.path(), 0).last().unwrap().kind, "failure");
}

// A service answering `/typed-line-contexts` with a composition, writing down what it was asked and with what token.
async fn composing() -> (u16, Arc<Mutex<Vec<(Option<String>, Value)>>>) {
  composing_refusing(None).await
}

// The same service refusing 401 the one bearer named, as a server that does not take agency's key yet.
async fn composing_refusing(
  refused: Option<&'static str>,
) -> (u16, Arc<Mutex<Vec<(Option<String>, Value)>>>) {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let asked = Arc::new(Mutex::new(vec![]));
  let heard = asked.clone();
  let app = Router::new().fallback(move |request: Request| {
    let heard = heard.clone();

    async move {
      let token = request
        .headers()
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
      let body = request.into_body().collect().await.unwrap().to_bytes();
      let refuses = refused.is_some_and(|refused| token.as_deref() == Some(&format!("Bearer {refused}")));

      heard.lock().unwrap().push((token, serde_json::from_slice(&body).unwrap()));

      if refuses {
        (StatusCode::UNAUTHORIZED, axum::Json(json!({ "error": "unauthorized" })))
      } else {
        (StatusCode::OK, axum::Json(json!({ "context": "<round of the owner's chat>" })))
      }
    }
  });

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (port, asked)
}

// A service standing only where a composition is answered: an ask put anywhere else is 404, as a route that
// is not there answers it, and its path is written down with the ask.
async fn composing_only(at: &str) -> (u16, Arc<Mutex<Vec<(String, Value)>>>) {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let heard = Arc::new(Mutex::new(vec![]));
  let seen = heard.clone();
  let wanted = at.to_owned();

  let app = Router::new().fallback(move |request: Request| {
    let seen = seen.clone();
    let wanted = wanted.clone();

    async move {
      let path = request.uri().path().to_string();
      let body = request.into_body().collect().await.unwrap().to_bytes();
      let answering = path == wanted;

      seen.lock().unwrap().push((path, serde_json::from_slice(&body).unwrap()));

      if answering {
        (StatusCode::OK, axum::Json(json!({ "context": "<round of the owner's chat>" })))
      } else {
        (StatusCode::NOT_FOUND, axum::Json(json!({ "error": "not-found" })))
      }
    }
  });

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (port, heard)
}

/// the submit hook asks for a typed line at the route that answers compositions, not at the point's name
#[tokio::test]
async fn a_typed_line_asked_at_the_route_answers_with_the_composition_and_not_the_missing_note() {
  let (port, heard) = composing_only("/typed-line-contexts").await;
  let mut hook = Hook::new();

  hook.env.insert("AGENCY_CONTROL_PORT".into(), port.to_string());
  hook.env.insert("AGENCY_CONTROL_TOKEN".into(), "typed-token".into());

  let line = json!({ "prompt": "sort out today's plan", "session_id": SESSION });

  begin_run(hook.path(), "chat:9", "chat", now() - 1_000, BTreeMap::new()).unwrap();
  assert!(hook.call("submit", &["--compose-typed"], &line).await.is_empty());
  end_run(hook.path(), now()).unwrap();

  let said = hook.call("submit", &["--compose-typed"], &line).await;

  assert_eq!(
    serde_json::from_str::<Value>(&said[0]).unwrap()["hookSpecificOutput"]["additionalContext"],
    json!("<round of the owner's chat>")
  );
  assert_eq!(
    heard.lock().unwrap().iter().map(|(path, _)| path.to_owned()).collect::<Vec<String>>(),
    ["/typed-line-contexts".to_owned()],
    "the ask reaches the route that answers compositions: nothing else was asked"
  );
}

/// a line that composes typed lines hands a person's line the service's composition, and nothing else
#[tokio::test]
async fn a_persons_typed_line_is_handed_the_services_composition_and_nothing_else_is() {
  let (port, asked) = composing().await;
  let mut hook = Hook::new();

  hook.env.insert("AGENCY_CONTROL_PORT".into(), port.to_string());
  hook.env.insert("AGENCY_CONTROL_TOKEN".into(), "typed-token".into());

  let line = json!({ "prompt": "sort out today's plan", "session_id": SESSION });

  begin_run(hook.path(), "chat:9", "chat", now() - 1_000, BTreeMap::new()).unwrap();
  assert!(hook.call("submit", &["--compose-typed"], &line).await.is_empty());
  end_run(hook.path(), now()).unwrap();

  assert!(
    hook
      .call("submit", &["--compose-typed"], &json!({ "prompt": "/compact", "session_id": SESSION }))
      .await
      .is_empty()
  );
  hook.call("stop", &[], &json!({})).await;

  let said = hook.call("submit", &["--compose-typed"], &line).await;

  assert_eq!(
    serde_json::from_str::<Value>(&said[0]).unwrap(),
    json!({ "hookSpecificOutput": { "hookEventName": "UserPromptSubmit", "additionalContext": "<round of the owner's chat>" } })
  );
  assert_eq!(bearers(&asked.lock().unwrap()), ["the control token"]);
  assert_eq!(
    bodies(&asked.lock().unwrap()),
    [json!({ "text": "sort out today's plan", "sessionId": SESSION })]
  );
  assert!(read_run(hook.path()).unwrap().person);
}

/// a typed line is asked under agency's key with the control token behind it, and under the control token alone
/// where the key is its run's session token (docs/account-isolation.md, 「A unit's key」)
#[tokio::test]
async fn a_typed_line_is_asked_under_agencys_key_and_again_under_the_control_token_where_it_is_refused() {
  async fn typed(hook: Hook) -> Vec<String> {
    let line = json!({ "prompt": "sort out today's plan", "session_id": SESSION });

    begin_run(hook.path(), "chat:9", "chat", now() - 1_000, BTreeMap::new()).unwrap();
    assert!(hook.call("submit", &["--compose-typed"], &line).await.is_empty());
    end_run(hook.path(), now()).unwrap();

    hook.call("submit", &["--compose-typed"], &line).await
  }
  let keyed = |port: u16, run: Option<&str>| {
    let mut hook = Hook::new();

    hook.hold_key("agency-key");
    hook.env.insert("AGENCY_CONTROL_PORT".into(), port.to_string());
    hook.env.insert("AGENCY_CONTROL_TOKEN".into(), "typed-token".into());
    if let Some(run) = run {
      hook.env.insert("BMO_MCP_TOKEN".into(), run.to_owned());
    }
    hook
  };

  let (port, asked) = composing().await;
  let said = typed(keyed(port, Some("a-run's-token"))).await;

  assert_eq!(
    serde_json::from_str::<Value>(&said[0]).unwrap()["hookSpecificOutput"]["additionalContext"],
    json!("<round of the owner's chat>")
  );
  assert_eq!(bearers(&asked.lock().unwrap()), ["agency's key"]);

  let (port, asked) = composing_refusing(Some("agency-key")).await;
  let said = typed(keyed(port, None)).await;

  assert_eq!(
    serde_json::from_str::<Value>(&said[0]).unwrap()["hookSpecificOutput"]["additionalContext"],
    json!("<round of the owner's chat>")
  );
  assert_eq!(bearers(&asked.lock().unwrap()), ["agency's key", "the control token"]);

  let (port, asked) = composing().await;

  typed(keyed(port, Some("typed-token"))).await;
  assert_eq!(bearers(&asked.lock().unwrap()), ["the control token"]);
}

// The bearers a service heard, each named by the test's own credential it is; any other is named only as such,
// so a real key that reached the service is never printed by a failing test.
fn bearers(asked: &[(Option<String>, Value)]) -> Vec<&'static str> {
  asked
    .iter()
    .map(|(bearer, _)| match bearer.as_deref() {
      Some("Bearer typed-token") => "the control token",
      Some("Bearer agency-key") => "agency's key",
      Some(_) => "another bearer",
      None => "no bearer",
    })
    .collect()
}

fn bodies(asked: &[(Option<String>, Value)]) -> Vec<Value> {
  asked.iter().map(|(_, body)| body.clone()).collect()
}

/// a stop run before the program has written down a word pushed into the send leaves the run open
#[tokio::test]
async fn a_stop_run_before_the_program_has_written_down_a_pushed_word_leaves_the_run_open() {
  let hook = Hook::new();
  let session = tempfile::tempdir().unwrap();
  let started_at = now() - 1_000;
  let stamped = |mut line: Value| {
    line["timestamp"] = json!(at(now()));
    line
  };
  let mut lines = vec![
    stamped(json!({ "type": "user", "message": { "content": "the work" } })),
    stamped(json!({ "type": "system", "subtype": "turn_duration" })),
  ];
  let stopped = json!({ "session_id": SESSION, "transcript_path": transcript(session.path(), &lines) });
  let ended_at = || read_run(hook.path()).unwrap().ended_at;

  begin_run(hook.path(), "job-1", "a job", started_at, BTreeMap::new()).unwrap();
  push_run(hook.path(), true);
  hook.call("stop", &[], &stopped).await;
  assert_eq!(ended_at(), None, "the word is on its way");

  lines.push(stamped(
    json!({ "type": "queue-operation", "operation": "enqueue", "content": "one more" }),
  ));
  transcript(session.path(), &lines);
  push_run(hook.path(), false);
  hook.call("stop", &[], &stopped).await;
  assert_eq!(ended_at(), None, "the record holds the word, which the round still owes");

  lines.extend([
    stamped(json!({ "type": "queue-operation", "operation": "dequeue" })),
    stamped(json!({ "type": "user", "message": { "content": "one more" } })),
    stamped(json!({ "type": "system", "subtype": "turn_duration" })),
  ]);
  transcript(session.path(), &lines);
  hook.call("stop", &[], &stopped).await;
  assert!(ended_at().is_some(), "nothing is owed and no word is on its way");
}

/// a word the service pushed that lands after the send's end is the round's, not a typed line
#[tokio::test]
async fn a_word_the_service_pushed_that_lands_after_the_sends_end_is_the_rounds_not_a_typed_line() {
  let (port, asked) = composing().await;
  let mut hook = Hook::new();

  hook.env.insert("AGENCY_CONTROL_PORT".into(), port.to_string());
  hook.env.insert("AGENCY_CONTROL_TOKEN".into(), "typed-token".into());

  let env = BTreeMap::from([("BMO_RUN_NAME".to_owned(), "chat:-9:1:174".to_owned())]);

  begin_run(hook.path(), "chat:-9:1:174", "chat", now() - 1_000, env).unwrap();
  hook.call("stop", &["--compose-typed"], &json!({ "session_id": SESSION })).await;
  assert!(read_run(hook.path()).unwrap().ended_at.is_some());

  hand_run(hook.path(), true);
  assert!(
    hook
      .call(
        "submit",
        &["--compose-typed"],
        &json!({ "prompt": "More for the answer you are making now", "session_id": SESSION })
      )
      .await
      .is_empty()
  );
  assert!(asked.lock().unwrap().is_empty());

  let run = read_run(hook.path()).unwrap();

  assert_eq!((run.name.as_deref(), run.person, run.ended_at), (Some("chat:-9:1:174"), false, None));

  // The submit took the mark away, so once that send has ended the next line is judged afresh.
  hook.call("stop", &["--compose-typed"], &json!({ "session_id": SESSION })).await;
  assert!(person_submits(hook.path()));
}

/// is handed over with its session, and an empty line, a slash command or no session is left alone
#[test]
fn a_typed_line_is_handed_over_with_its_session_and_an_empty_line_a_slash_command_or_no_session_is_left_alone()
 {
  assert_eq!(
    typed_submission(&json!({ "prompt": "sort it out", "session_id": SESSION })),
    Some(("sort it out".to_owned(), SESSION.to_owned()))
  );
  assert_eq!(typed_submission(&json!({ "prompt": "  ", "session_id": SESSION })), None);
  assert_eq!(typed_submission(&json!({ "prompt": " /compact", "session_id": SESSION })), None);
  assert_eq!(typed_submission(&json!({ "prompt": "plan", "session_id": "" })), None);
  assert_eq!(typed_submission(&json!("not json")), None);
}

// What a supervisor's program has its shell hook refuse.
const SUPERVISOR_S: Refuses = Refuses {
  claude: true,
  job: false,
};

// The shell hook's answer to a Bash call on a supervisor's program, which refuses a Claude launch: the
// reason it denies one, or none for a call let through.
fn shell_refusal(command: &str) -> Option<String> {
  let answer = shell_guard(&bash_call(command), SUPERVISOR_S).unwrap();
  let answer: Value = serde_json::from_str(&answer).unwrap();

  answer["hookSpecificOutput"]["permissionDecisionReason"].as_str().map(str::to_owned)
}

// A Bash call as the program hands it to the hook.
fn bash_call(command: &str) -> String {
  json!({ "tool_name": "Bash", "tool_input": {
    "command": command, "description": "what it does", "timeout": 600_000, "run_in_background": false,
  } })
  .to_string()
}

// The call the shell hook hands the program back in place of the one it was handed.
fn rewritten(command: &str, refuse_claude: bool) -> Value {
  let refuses = Refuses {
    claude: refuse_claude,
    job: false,
  };
  let answer: Value = serde_json::from_str(&shell_guard(&bash_call(command), refuses).unwrap()).unwrap();

  assert_eq!(answer["hookSpecificOutput"]["hookEventName"], "PreToolUse");
  assert!(answer["hookSpecificOutput"].get("permissionDecision").is_none(), "{answer}");

  answer["hookSpecificOutput"]["updatedInput"].clone()
}

/// hands every shell call back whole with its command behind the line that closes the shell's standard
/// input, on every program, and a Claude launch too where the line does not refuse one
#[test]
fn the_shell_hook_closes_every_command_s_standard_input_and_keeps_the_rest_of_the_call() {
  let command = r#"rg -n '"<tool_call>"|<function=' -g '*.rs' | head"#;
  let call = rewritten(command, false);

  assert_eq!(call["command"], format!("{CLOSED_INPUT}\n{command}"));
  assert_eq!(call["description"], "what it does");
  assert_eq!(call["timeout"], 600_000);
  assert_eq!(call["run_in_background"], false);
  assert_eq!(
    rewritten(&format!("{CLOSED_INPUT}\nls ."), false)["command"],
    format!("{CLOSED_INPUT}\nls .")
  );
  assert_eq!(rewritten("claude -p hi", false)["command"], format!("{CLOSED_INPUT}\nclaude -p hi"));
  assert_eq!(rewritten("ls -la .", true)["command"], format!("{CLOSED_INPUT}\nls -la ."));
}

/// puts the line that moves the shell into its scope behind the closing one, for a call the program names, and
/// neither line twice
#[test]
fn the_shell_hook_names_the_call_s_scope_once() {
  let rewritten = |command: &str| {
    let call =
      json!({ "tool_name": "Bash", "tool_use_id": "toolu_9", "tool_input": { "command": command } });
    let answer: Value =
      serde_json::from_str(&shell_guard(&call.to_string(), Refuses::default()).unwrap()).unwrap();

    answer["hookSpecificOutput"]["updatedInput"]["command"].as_str().unwrap().to_owned()
  };
  let once = rewritten("ls -la .");
  let lines: Vec<&str> = once.lines().collect();

  assert_eq!(lines.len(), 3, "{once}");
  assert_eq!([lines[0], lines[2]], [CLOSED_INPUT, "ls -la ."]);
  assert!(lines[1].ends_with(" command-scope toolu_9 >/dev/null 2>&1 || :"), "{once}");
  assert_eq!(rewritten(&once), once);
  assert_eq!(rewritten(&format!("{CLOSED_INPUT}\nls -la .")), once);
}

/// names the call to the testbed for a job's command alone, once, on a line its readers take off again
#[test]
fn the_shell_hook_names_a_job_s_call_to_the_testbed_once() {
  let rewritten = |command: &str, job: bool| {
    let call = json!({
      "tool_name": "Bash",
      "transcript_path": format!("/home/tester/sessions/{SESSION}.jsonl"),
      "tool_use_id": "toolu_9",
      "tool_input": { "command": command },
    });
    let refuses = Refuses {
      job,
      ..Refuses::default()
    };
    let answer: Value = serde_json::from_str(&shell_guard(&call.to_string(), refuses).unwrap()).unwrap();

    answer["hookSpecificOutput"]["updatedInput"]["command"].as_str().unwrap().to_owned()
  };
  let named = format!("export BMO_TESTBED_CALL={SESSION}-toolu_9");
  let once = rewritten("ls -la .", true);

  assert_eq!(once.lines().filter(|line| *line == named).count(), 1, "{once}");
  assert_eq!(rewritten(&once, true), once);
  assert_eq!(as_written(&once), "ls -la .");
  assert!(!rewritten("ls -la .", false).contains("BMO_TESTBED_CALL"));
}

/// sends a command the owner's list names as one that runs alongside its send into the background as the call
/// is written, whatever the call named, and leaves every other call where the agent put it
#[test]
fn the_shell_hook_sends_the_commands_that_run_alongside_into_the_background() {
  for command in ["bmo job close", "bmo job ask --question 'x'", "bmo test suite --since main"] {
    let call = rewritten(command, true);

    assert_eq!(call["run_in_background"], true, "{command}");
    assert_eq!(call["command"], format!("{CLOSED_INPUT}\n{command}"), "{command}");
  }

  for command in [
    "ls -la .",
    "bmo testbed status",
    "bun test a.test.ts",
    "git status",
    "bmo check --since main",
    "git -C /tmp/x push origin work/1",
    "bmo testbed run -- cargo test",
  ] {
    assert_eq!(rewritten(command, true)["run_in_background"], false, "{command}");
  }
}

/// a reader given nothing to read ends at once under the rewritten command, though the shell itself stands
/// on an input nothing ever writes to or closes, as the program's shell does where it reads a redirection
#[test]
fn a_reader_named_nothing_ends_under_the_rewritten_command_while_its_shell_s_input_stays_open() {
  let command = rewritten("cat; echo ended", false)["command"].as_str().unwrap().to_owned();
  let mut shell = std::process::Command::new("bash")
    .args(["-c", &command])
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .spawn()
    .unwrap();
  // Held, never written to and never closed, until the shell has ended.
  let input = shell.stdin.take();
  let ended = (0..200).find_map(|_| {
    let done = shell.try_wait().unwrap();

    if done.is_none() {
      std::thread::sleep(std::time::Duration::from_millis(10));
    }

    done
  });

  if ended.is_none() {
    let _ = shell.kill();
  }

  let output = shell.wait_with_output().unwrap();

  drop(input);
  assert!(ended.is_some_and(|status| status.success()), "the reader waited on the open input");
  assert_eq!(String::from_utf8_lossy(&output.stdout), "ended\n");
}

/// refuses a shell command that starts Claude Code, and lets every other through
#[test]
fn the_shell_guard_refuses_a_shell_command_that_starts_claude_code_and_lets_every_other_through() {
  for command in ["claude -p hi", "env A=1 claude", "bash -c 'claude --resume x'"] {
    let reason = shell_refusal(command).unwrap_or_else(|| panic!("let through: {command}"));

    assert!(reason.starts_with("refused: it starts the Claude Code CLI"), "{reason}");
    assert!(
      reason.contains("file it as an item with file_item and launch it with assign_worker and run_job"),
      "{reason}"
    );
  }

  for command in ["ls ~/.claude", "echo claude", "git log"] {
    assert_eq!(shell_refusal(command), None, "{command}");
  }

  assert_eq!(
    shell_guard(
      &json!({ "tool_name": "Read", "tool_input": { "file_path": "/x" } }).to_string(),
      SUPERVISOR_S
    ),
    None
  );
  assert_eq!(shell_guard("not json", SUPERVISOR_S), None);
}

// A call of `tool` as the program hands it to the hook, asked to run in the background or not.
fn call_of(tool: &str, background: bool) -> String {
  let input = match tool {
    "Bash" => json!({ "command": "sleep 900", "description": "wait", "run_in_background": background }),
    _ => {
      json!({
        "description": "find it", "prompt": "find it", "subagent_type": "general-purpose",
        "run_in_background": background,
      })
    }
  };

  json!({ "tool_name": tool, "tool_input": input }).to_string()
}

/// lets a supervisor's program put a shell call or a subagent in its own background: the shell's command is
/// handed back with its input closed as any other, and a subagent goes ahead untouched
#[test]
fn a_supervisor_s_background_shell_or_subagent_goes_ahead() {
  let shell: Value =
    serde_json::from_str(&shell_guard(&call_of("Bash", true), SUPERVISOR_S).unwrap()).unwrap();

  assert!(shell["hookSpecificOutput"].get("permissionDecision").is_none(), "{shell}");
  assert_eq!(shell["hookSpecificOutput"]["updatedInput"]["run_in_background"], true);
  assert_eq!(
    shell["hookSpecificOutput"]["updatedInput"]["command"],
    format!("{CLOSED_INPUT}\nsleep 900")
  );

  for tool in ["Agent", "Task"] {
    assert_eq!(shell_guard(&call_of(tool, true), SUPERVISOR_S), None, "{tool}");
  }
}

// A service that refuses every line.
async fn refusing() -> u16 {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = Router::new().fallback(|| async {
    (
      StatusCode::NOT_IMPLEMENTED,
      axum::Json(json!({ "error": "no consumer composes a typed line" })),
    )
  });

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  port
}

/// goes on with a line saying why where the service cannot compose it
#[tokio::test]
async fn a_typed_line_goes_on_with_a_line_saying_why_where_the_service_cannot_compose_it() {
  let context = |printed: String| {
    let said: Value = serde_json::from_str(&printed).unwrap();

    assert_eq!(said["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    said["hookSpecificOutput"]["additionalContext"].as_str().unwrap().to_owned()
  };
  let refused = refusing().await;
  // A data root holding no key, so the token the program names is the one bearer.
  let data = tempfile::tempdir().unwrap();
  // A port nothing listens on.
  let gone = HeldPort::take().number;

  assert!(
    context(typed_hook_output("plan", SESSION, gone, None, None, data.path()).await)
      .starts_with("[typed][time:")
  );
  assert!(
    context(typed_hook_output("plan", SESSION, refused, Some("t"), None, data.path()).await)
      .ends_with("]: plan")
  );
  assert!(
    context(typed_hook_output("plan", SESSION, gone, Some("t"), None, data.path()).await)
      .ends_with("]: plan")
  );
}

/// lets through a shell command that reaches a unit's port, its store or its token files: the machine is the
/// owner's and the agent acts on it with his hands (docs/agents.md, 「A supervisor's shell reaches the whole
/// machine」)
#[test]
fn the_shell_guard_lets_a_command_reach_a_unit_s_port_its_store_and_its_token_files() {
  for command in [
    r#"psql "dbname=bmo_brain" -c "select 1""#,
    "sqlite3 /tmp/x.db .tables",
    "curl -s http://127.0.0.1:13104/agents",
    "nc localhost 5432",
    "cat $BMO_DATA_DIR/env/agency.token",
    "cat ~/.local/share/bmo/data/env/job.token",
    "bmo use bmo/brain_list --subject person:90000001",
    "ls /tmp && echo done",
  ] {
    assert_eq!(shell_refusal(command), None, "{command}");
  }
}

/// a conversational agent's dsh shell asks the same guard in its start-up file and never runs a refused
/// command (docs/agent-control.md, the shell guard in dsh's shell start-up)
#[test]
fn a_dsh_shell_refuses_before_it_runs_and_runs_every_other_command() {
  let data = tempfile::tempdir().unwrap();
  let script = agency_server::lines::place::carry_script(data.path()).unwrap();
  let guard = crate::support::binary::path("bmo-agency");
  let marker = data.path().join("ran");
  let run = |command: &str| {
    std::process::Command::new("bash")
      .args(["-c", command])
      .env_clear()
      .env("PATH", "/usr/bin:/bin")
      .env("BASH_ENV", &script)
      .env("BMO_DATA_DIR", data.path())
      .env(agency_server::lines::place::SHELL_GUARD_VARIABLE, &guard)
      .stdin(std::process::Stdio::null())
      .output()
      .unwrap()
  };

  let refused = run(&format!("touch {} ; claude -p hi", marker.display()));

  assert_eq!(refused.status.code(), Some(126));
  assert!(String::from_utf8_lossy(&refused.stderr).contains("refused: it starts the Claude Code CLI"));
  assert!(!marker.exists(), "nothing of a refused command runs");

  let allowed = run("echo fine");

  assert_eq!(String::from_utf8_lossy(&allowed.stdout), "fine\n");
  assert_eq!(allowed.status.code(), Some(0));
}

const NOTICE: &str = "<task-notification>\n<task-id>a60</task-id>\n<status>completed</status>\n<result>Six sets.</result>\n</task-notification>";

/// on a line that carries its background apart, a stop writes each task it names running under the room of the
/// run standing in the place, once; the notice's submit is written beside it and is the program's own send,
/// opening no person's send and composing nothing; and the run closes at the stop with the work still running
#[tokio::test]
async fn a_supervisor_s_stop_writes_its_background_under_the_room_and_the_notice_opens_no_person_s_send() {
  let hook = Hook::new();
  let carry = ["--carry-background", "--compose-typed"];
  let env = BTreeMap::from([
    ("BMO_RUN_CHAT".to_owned(), "-500".to_owned()),
    ("BMO_RUN_AGENT".to_owned(), "bmo".to_owned()),
  ]);

  begin_run(hook.path(), "chat:-500:1", "a send in a room", now(), env).unwrap();

  let stop = json!({
    "session_id": "s", "transcript_path": "/records/s.jsonl",
    "background_tasks": [
      { "id": "a60", "type": "subagent", "status": "running", "description": "Split the stickers" },
      { "id": "b1", "type": "shell", "status": "completed", "description": "done before", "command": "ls" },
    ],
  });

  assert!(
    hook.call("stop", &carry, &stop).await.is_empty(),
    "a stop with work running is not held"
  );
  assert!(read_run(hook.path()).unwrap().ended_at.is_some(), "the run closes at its stop");
  hook.call("stop", &carry, &stop).await;

  let notice = json!({ "session_id": "s", "prompt": NOTICE });

  assert!(
    hook.call("submit", &carry, &notice).await.is_empty(),
    "a notice is composed nothing: the page says what a task notification is"
  );

  let run = read_run(hook.path()).unwrap();

  assert!(
    !run.person && run.name.as_deref() == Some("chat:-500:1"),
    "the notice opened no person's send: {run:?}"
  );

  let lines = read_background(hook.path());

  assert_eq!(lines.len(), 2, "{lines:?}");

  let BackgroundLine::Launched(launch) = &lines[0] else { panic!("{lines:?}") };

  assert_eq!(
    (
      launch.task.as_str(),
      launch.kind.as_str(),
      launch.room.as_deref(),
      launch.agent.as_deref()
    ),
    ("a60", "subagent", Some("-500"), Some("bmo"))
  );
  assert_eq!(launch.transcript.as_deref(), Some("/records/s.jsonl"));
  assert!(
    matches!(&lines[1], BackgroundLine::Notice { notice, .. } if notice.task == "a60" && notice.ended())
  );
}

/// a call's hook asks the brain nothing where the program holds no session token, and the memories a prompt calls
/// up join what the submit hook already adds, in its one answer
#[tokio::test]
async fn the_step_recall_needs_the_session_s_token_and_answers_a_submit_once() {
  let hook = Hook::new();
  let call = json!({ "session_id": "s", "tool_name": "Read", "tool_input": { "file_path": "/a/b.rs" } });

  assert!(hook.call("recall", &[], &call).await.is_empty());
  assert!(!hook.path().join("step-recall").exists());

  let mut printed = Vec::new();

  add_context(&mut printed, "Added before.");

  add_context(&mut printed, "Memories this step calls up:\n- one");

  let said: Value = serde_json::from_str(&printed[0]).unwrap();
  let context = said["hookSpecificOutput"]["additionalContext"].as_str().unwrap();

  assert_eq!(printed.len(), 1);
  assert_eq!(said["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
  assert!(context.starts_with("Added before."), "{context}");
  assert!(context.ends_with("\n\nMemories this step calls up:\n- one"), "{context}");
}

/// a call's hook calls `bmo use bmo/brain_recall` for a step and hands the program the memories under their line,
/// and nothing where the answer's block is empty; a failed ask leaves a line, a run with nothing to ask none
#[tokio::test]
async fn a_call_s_hook_hands_on_what_the_brain_calls_up_and_nothing_for_an_empty_block() {
  let hook = Hook::new();
  let bin = tempfile::tempdir().unwrap();
  let answered = |block: &str| {
    let answer = json!({ "block": block, "chosen": [] });
    let stand_in = bin.path().join("bmo");
    let asked = bin.path().join("asked");

    let script = format!(
      "#!/bin/sh\necho \"$@\" > '{}'\ncat '{}' > '{}'\necho '{answer}'\n",
      asked.display(),
      hook.path().join("session-variables.json").display(),
      bin.path().join("key").display()
    );

    executable(&stand_in, &script);
  };
  let called = |file: &str| {
    let payload = json!({ "session_id": "s", "hook_event_name": "PostToolUse", "tool_name": "Read",
      "tool_input": { "file_path": file } });
    let mut child = std::process::Command::new(crate::support::binary::path("bmo-agency"))
      .args(["agent-status", "recall", "--place"])
      .arg(hook.path())
      .env_clear()
      .env("PATH", format!("{}:/usr/bin:/bin", bin.path().display()))
      .env("BMO_DATA_DIR", hook.data.path())
      .env("BMO_MCP_TOKEN", "a-session-token")
      .stdin(std::process::Stdio::piped())
      .stdout(std::process::Stdio::piped())
      .spawn()
      .unwrap();

    std::io::Write::write_all(&mut child.stdin.take().unwrap(), payload.to_string().as_bytes()).unwrap();

    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
  };

  answered("- [#1 tip] Walk first.");

  let said: Value = serde_json::from_str(called("/a/one.rs").trim()).unwrap();
  let asked = std::fs::read_to_string(bin.path().join("asked")).unwrap();

  assert_eq!(said["hookSpecificOutput"]["hookEventName"], "PostToolUse");
  assert_eq!(
    said["hookSpecificOutput"]["additionalContext"],
    "Memories this step calls up:\n- [#1 tip] Walk first."
  );
  assert!(
    asked.starts_with("use bmo/brain_recall --json ") && asked.contains("\"step\":true"),
    "{asked}"
  );
  // The key stands before the brain is asked, so the tool's process reads it.
  assert_eq!(std::fs::read_to_string(bin.path().join("key")).unwrap(), r#"{"BMO_SESSION_KEY":"s"}"#);

  answered("");

  assert_eq!(called("/a/two.rs"), "");

  let cuts = hook.data.path().join("agency/recall-cuts");

  assert!(!cuts.exists());

  let refused = |why: &str| {
    std::fs::write(bin.path().join("bmo"), format!("#!/bin/sh\necho '{why}' >&2\nexit 1\n")).unwrap();
  };

  refused("bmo: `bmo/brain_recall` was refused: refused: the agent \"a\" has no brain");

  assert_eq!(called("/a/three.rs"), "");
  assert!(!cuts.exists());

  refused("bmo: `bmo/brain_recall` was refused: refused: ERROR: Tool bmo/brain_recall not found");

  assert_eq!(called("/a/unheld.rs"), "");
  assert!(!cuts.exists());

  refused("bmo: `bmo/brain_recall` was refused: unreachable: words-of-the-failure");

  assert_eq!(called("/a/four.rs"), "");

  let kept = std::fs::read_to_string(&cuts).unwrap();

  assert_eq!(kept.lines().count(), 1, "{kept}");
  assert!(kept.trim_end().ends_with(" exit status: 1"), "{kept}");
}

/// a session's key is renewed by the start a compaction makes and by no other
#[tokio::test]
async fn a_session_s_key_changes_at_a_compaction_alone() {
  let hook = Hook::new();
  let started = |source: &'static str| {
    let hook = &hook;

    async move {
      hook.call("start", &[], &json!({ "session_id": "s", "source": source })).await;

      let held = std::fs::read_to_string(hook.path().join("session-variables.json")).unwrap();

      serde_json::from_str::<Value>(&held).unwrap()["BMO_SESSION_KEY"]
        .as_str()
        .unwrap()
        .to_owned()
    }
  };

  assert_eq!(started("startup").await, "s");

  let compacted = started("compact").await;

  assert!(compacted.starts_with("s:"), "{compacted}");
  assert_eq!(started("resume").await, compacted);
}

/// a prompt's recall runs the `bmo` the hook's own environment finds, never one of the process's around it
#[tokio::test]
async fn a_prompt_s_recall_runs_in_the_hook_s_own_environment() {
  let mut hook = Hook::new();
  let bin = tempfile::tempdir().unwrap();
  let answer = json!({ "block": "- [#1 tip] Walk first.", "chosen": [] });

  // Written by a child, so no handle of this process's holds the file open as it is run.
  let written = std::process::Command::new("sh")
    .args(["-c", r#"printf '#!/bin/sh\necho "%s"\n' "$1" > "$2" && chmod 755 "$2""#, "sh"])
    .arg(answer.to_string().replace('"', "\\\""))
    .arg(bin.path().join("bmo"))
    .status()
    .unwrap();

  assert!(written.success());
  hook.env.insert("PATH".into(), bin.path().to_string_lossy().into_owned());
  hook.env.insert("BMO_MCP_TOKEN".into(), "a-session-token".into());

  let said = hook.call("submit", &[], &json!({ "session_id": "s", "prompt": "walk the dog" })).await;

  assert!(said[0].contains("- [#1 tip] Walk first."), "{said:?}");
}

/// the start a compaction makes hands the rules of the room the session stood in behind the words to read again,
/// under the program's limit; a subagent's asks nothing
#[tokio::test]
async fn a_compaction_s_start_hands_the_rooms_rules_under_the_limit() {
  let mut hook = Hook::new();
  let bin = tempfile::tempdir().unwrap();
  let asks = bin.path().join("asks");
  let script = format!(
    "#!/bin/sh\nprintf '%s\\n' \"$4\" >> '{}'\nprintf '%s' '{}'\n",
    asks.display(),
    json!({ "block": "- [#1 rule] Answer briefly here.", "chosen": [], "recorded": true })
  );

  // Written by a child, so no handle of this process's holds the file open as it is run.
  let written = std::process::Command::new("sh")
    .args(["-c", r#"printf '%s' "$1" > "$2" && chmod 755 "$2""#, "sh"])
    .arg(script)
    .arg(bin.path().join("bmo"))
    .status()
    .unwrap();

  assert!(written.success());
  hook.env.insert("PATH".into(), format!("{}:/usr/bin:/bin", bin.path().display()));
  hook.env.insert("BMO_MCP_TOKEN".into(), "a-session-token".into());
  hook
    .call("submit", &[], &json!({ "session_id": SESSION, "prompt": "[chat:-100][user:7]: hello" }))
    .await;

  let compacted = json!({ "source": "compact", "session_id": SESSION });
  let subagent = json!({ "source": "compact", "session_id": SESSION, "agent_id": "a-1" });

  assert!(hook.call("start", &[], &subagent).await.is_empty());

  let printed = hook.call("start", &[], &compacted).await;
  let said: Value = serde_json::from_str(&printed[0]).unwrap();
  let said = said["hookSpecificOutput"]["additionalContext"].as_str().unwrap();

  assert!(said.starts_with(&DOOR_WORDS.notes.compacted), "{said}");
  assert!(said.ends_with("- [#1 rule] Answer briefly here."), "{said}");
  assert!(said.encode_utf16().count() <= limit(), "{said}");

  let asked = std::fs::read_to_string(&asks).unwrap();
  let asked: Vec<Value> = asked.lines().map(|line| serde_json::from_str(line).unwrap()).collect();

  assert_eq!(asked.len(), 2, "{asked:?}");
  assert_eq!(asked[1]["subjects"][0], json!({ "type": "room", "key": "-100" }));
  assert_eq!((&asked[1]["words"], &asked[1]["step"]), (&json!("hello"), &json!(true)));
}

/// a job's line carries nothing apart: neither its stop nor a notice's submit writes a background record, and
/// the notice is handed no word on what it is, which the worker's rules say
#[tokio::test]
async fn a_job_s_stop_writes_no_background_record() {
  let hook = Hook::new();

  begin_run(hook.path(), "worker-job-9", "a job", now(), BTreeMap::new()).unwrap();
  hook
    .call(
      "stop",
      &[],
      &json!({ "background_tasks": [{ "id": "a60", "type": "subagent", "status": "running" }] }),
    )
    .await;
  let said = hook.call("submit", &[], &json!({ "session_id": "s", "prompt": NOTICE })).await;

  assert!(said.is_empty(), "{said:?}");
  assert!(read_background(hook.path()).is_empty());
}

// A tool host and a brain for one tool of a long manual: the brain fails while `down` stands, and otherwise
// answers once `release` does.
const BRIEFING_BMO: &str = r#"#!/bin/sh
case "$2 $3 $4" in
  "bmo/brain_list --json "*)
    echo asked >> "$FAKE/asked"
    [ -e "$FAKE/down" ] && exit 1
    tries=0
    while [ ! -e "$FAKE/release" ] && [ "$tries" -lt 80 ]; do sleep 0.05; tries=$((tries + 1)); done
    printf '{"memories":[{"text":"Seal every letter."}]}' ;;
  "bmo/brain_recall "*) printf '{"block":""}' ;;
  "mail/read --describe --raw") cat "$FAKE/raw.json" ;;
  "mail/read --describe ") cat "$FAKE/described" ;;
  *) exit 1 ;;
esac
"#;

struct Briefed {
  hook: Hook,
  fake: tempfile::TempDir,
  marks: Vec<String>,
}

impl Briefed {
  fn new() -> Self {
    let fake = tempfile::tempdir().unwrap();
    let stand_in = fake.path().join("bmo");
    let marks: Vec<String> = (0..2_500).map(|at| format!("mark{at:04};")).collect();
    let manual = format!("# Mail\n\n- {}", marks.join("\n- "));

    executable(&stand_in, BRIEFING_BMO);
    std::fs::write(fake.path().join("raw.json"), json!({ "manual": manual }).to_string()).unwrap();
    std::fs::write(fake.path().join("described"), format!("mail/read\n\nReads.\n\nManual:\n{manual}\n"))
      .unwrap();

    Self {
      hook: Hook::new(),
      fake,
      marks,
    }
  }

  // The context one hook adds, run as the program runs it.
  fn added(&self, kind: &str) -> String {
    let (event, tool) = match kind {
      "tool" => ("PreToolUse", "mcp__mail__read"),
      _ => ("PostToolUse", "Read"),
    };
    let payload =
      json!({ "session_id": "s", "hook_event_name": event, "tool_name": tool, "tool_input": {} });
    let mut child = std::process::Command::new(crate::support::binary::path("bmo-agency"))
      .args(["agent-status", kind, "--place"])
      .arg(self.hook.path())
      .env_clear()
      .env("PATH", format!("{}:/usr/bin:/bin", self.fake.path().display()))
      .env("HOME", self.fake.path())
      .env("FAKE", self.fake.path())
      .env("BMO_DATA_DIR", self.hook.data.path())
      .env("BMO_MCP_TOKEN", "a-session-token")
      .stdin(std::process::Stdio::piped())
      .stdout(std::process::Stdio::piped())
      .spawn()
      .unwrap();

    std::io::Write::write_all(&mut child.stdin.take().unwrap(), payload.to_string().as_bytes()).unwrap();

    let printed = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();

    if printed.trim().is_empty() {
      return String::new();
    }

    let answer: Value = serde_json::from_str(printed.trim()).unwrap();

    answer["hookSpecificOutput"]["additionalContext"].as_str().unwrap().to_owned()
  }

  // What the recall hooks hand until nothing waits.
  fn rest(&self) -> Vec<String> {
    let mut handed = Vec::new();

    for _ in 0..20 {
      let added = self.added("recall");

      if added.is_empty() {
        return handed;
      }

      handed.push(added);
    }

    panic!("the pieces never ran out: {handed:?}");
  }

  fn says(&self, file: &str) {
    std::fs::write(self.fake.path().join(file), "").unwrap();
  }

  fn lesson_asks(&self) -> usize {
    std::fs::read_to_string(self.fake.path().join("asked")).map_or(0, |asked| asked.lines().count())
  }

  fn claim(&self) -> Option<PathBuf> {
    std::fs::read_dir(self.hook.path().join("tool-briefs"))
      .unwrap()
      .map(|entry| entry.unwrap().path())
      .find(|file| file.extension().is_some_and(|extension| extension == "asking"))
  }

  fn each_mark_once(&self, handed: &[String]) {
    let whole = handed.join("\n");

    for mark in &self.marks {
      assert_eq!(whole.matches(mark).count(), 1, "{mark}");
    }
  }
}

/// a long manual's first call is handed its lessons under the program's limit, and the hooks after it the rest,
/// each part once
#[test]
fn a_long_manual_comes_in_hooks_under_the_limit_each_part_once() {
  let briefed = Briefed::new();

  briefed.says("release");

  let first = briefed.added("tool");

  assert!(first.contains("Seal every letter.") && first.contains("mark0000;"), "{first}");

  let mut handed = vec![first];

  handed.extend(briefed.rest());

  assert!(handed.len() > 2);
  assert!(handed.iter().all(|one| one.encode_utf16().count() <= limit()));
  briefed.each_mark_once(&handed);
  assert_eq!(handed.join("\n").matches("Seal every letter.").count(), 1);
  assert_eq!(briefed.added("tool"), "");
  assert_eq!(briefed.claim(), None);
}

/// a brain that does not answer holds back no manual; the next call asks nothing again, and a call a minute on
/// reads the lessons behind without waiting for them
#[test]
fn lessons_that_could_not_be_read_are_read_again_behind_a_minute_on() {
  let briefed = Briefed::new();

  briefed.says("down");

  let mut handed = vec![briefed.added("tool")];

  assert!(handed[0].contains("mark0000;") && !handed[0].contains("Seal"), "{}", handed[0]);

  handed.push(briefed.added("tool"));

  assert_eq!(briefed.lesson_asks(), 1);

  let claim = briefed.claim().expect("a reading that fell short keeps its claim");
  let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(61);

  std::fs::File::options()
    .write(true)
    .open(&claim)
    .unwrap()
    .set_modified(long_ago)
    .unwrap();
  std::fs::remove_file(briefed.fake.path().join("down")).unwrap();
  // The brain is held here, so a call that waited for it would hand nothing of its answer later.
  handed.push(briefed.added("tool"));

  assert!(!handed.join("\n").contains("Seal"));

  briefed.says("release");

  for _ in 0..200 {
    if briefed.claim().is_none() {
      break;
    }

    std::thread::sleep(std::time::Duration::from_millis(50));
  }

  assert_eq!(briefed.claim(), None);
  handed.extend(briefed.rest());

  assert_eq!(briefed.lesson_asks(), 2);
  assert_eq!(handed.join("\n").matches("Seal every letter.").count(), 1);
  briefed.each_mark_once(&handed);
}

const HOLDING: [&str; 1] = ["--hold-unrecorded"];

// A hook whose bot's run is going, its turn begun a second ago.
fn working() -> Hook {
  let hook = Hook::new();

  begin_run(hook.path(), "chat:1", "a send", now() - 1_000, BTreeMap::new()).unwrap();
  hook
}

fn used(tool: &str, input: Value) -> Value {
  json!({ "session_id": "s", "hook_event_name": "PostToolUse", "tool_name": tool, "tool_input": input })
}

fn failed(tool: &str, input: Value) -> Value {
  let mut call = used(tool, input);

  call["hook_event_name"] = json!("PostToolUseFailure");
  call
}

fn shell(command: &str) -> Value {
  used("Bash", json!({ "command": command }))
}

fn stopping() -> Value {
  used("mcp__agency__stop_job", json!({ "item": 1, "reason": "replaced" }))
}

fn noting() -> Value {
  used("mcp__job__job_note_add", json!({ "item": 1, "body": "stopped: replaced" }))
}

fn answering(answer: &str) -> Value {
  json!({ "session_id": "s", "last_assistant_message": answer })
}

// The reason a stop was held with, none where it was let through.
async fn held_at_stop(hook: &Hook, answer: &str) -> Option<String> {
  let said = hook.call("stop", &HOLDING, &answering(answer)).await;

  said.first().map(|block| {
    let block: Value = serde_json::from_str(block).unwrap();

    assert_eq!(block["decision"], "block");
    block["reason"].as_str().unwrap().to_owned()
  })
}

/// a turn that moved work and recorded nothing is held past the three holds of other reasons, until a record is
/// written; the file keeps a time, a kind and a tool's name alone
#[tokio::test]
async fn a_turn_that_moved_work_is_held_until_it_records() {
  let hook = working();

  hook.call("recall", &[], &stopping()).await;

  for _ in 0..4 {
    let reason = held_at_stop(&hook, "Done.").await.expect("held");

    assert!(reason.contains("agency/stop_job"), "{reason}");
  }

  let kept = std::fs::read_to_string(records_file(hook.path())).unwrap();

  assert!(!kept.contains("replaced"), "{kept}");

  hook.call("recall", &[], &noting()).await;

  assert_eq!(held_at_stop(&hook, "Done.").await, None);
  assert!(!records_file(hook.path()).exists());
}

/// a marker line with a reason ends the turn, and one with none does not
#[tokio::test]
async fn a_line_saying_why_nothing_is_recorded_ends_the_turn() {
  let hook = working();

  hook.call("recall", &[], &stopping()).await;

  assert!(held_at_stop(&hook, "Done.\nNothing to record:").await.is_some());
  assert_eq!(held_at_stop(&hook, "Done.\nCould not record: the tool is gone.").await, None);
}

/// two record calls failing after the first hold let the turn go; failures before it do not count
#[tokio::test]
async fn record_calls_that_fail_after_a_hold_let_the_turn_go() {
  let hook = working();
  let failing = failed("mcp__job__job_note_add", json!({ "item": 1 }));

  hook.call("recall", &[], &stopping()).await;
  hook.call("recall", &[], &failing).await;
  hook.call("recall", &[], &failing).await;
  assert!(held_at_stop(&hook, "Done.").await.is_some());
  hook.call("recall", &[], &failing).await;
  assert!(held_at_stop(&hook, "Done.").await.is_some());
  hook.call("recall", &[], &failing).await;
  assert_eq!(held_at_stop(&hook, "Done.").await, None);
}

/// a turn that recorded, moved nothing, failed to move, only relabelled, only read a tool's description, or
/// whose move was a subagent's is let through
#[tokio::test]
async fn a_turn_owing_no_record_is_let_through() {
  let mut of_a_subagent = stopping();

  of_a_subagent["agent_id"] = json!("a1");

  for calls in [
    vec![noting(), stopping()],
    vec![stopping(), shell(&format!("{CLOSED_INPUT}\nbmo use job/job_note_add --arg item=1"))],
    vec![
      stopping(),
      shell(&format!(
        "{CLOSED_INPUT}\n/opt/bin/bmo-agency command-scope toolu_9 >/dev/null 2>&1 || :\n\
         bmo use job/job_note_add --arg item=1"
      )),
    ],
    vec![used("Read", json!({ "file_path": "/a" }))],
    vec![failed("mcp__agency__stop_job", json!({ "item": 1 }))],
    vec![used("mcp__job__job_item_update", json!({ "id": 1, "labels": { "a": "b" } }))],
    vec![used("mcp__agency__review_job", json!({ "action": "ask" }))],
    vec![shell("bmo use agency/stop_job --describe")],
    vec![shell("echo bmo use agency/stop_job")],
    vec![of_a_subagent],
  ] {
    let hook = working();

    for call in &calls {
      hook.call("recall", &[], call).await;
    }

    assert_eq!(held_at_stop(&hook, "Done.").await, None, "{calls:?}");
  }

  let idle = working();

  idle.call("recall", &[], &used("Read", json!({}))).await;
  assert!(!records_file(idle.path()).exists(), "a call that is neither writes no file");
}

/// a move is read through the shell's `bmo use`, in either quoting and inside a substitution, through the
/// toolbook's proxy, and by an argument's value or presence
#[tokio::test]
async fn a_move_is_read_on_every_road_a_tool_is_called_by() {
  for (call, tool) in [
    (shell("bmo use agency/stop_job --arg item=1 2>&1 | tail -3"), "agency/stop_job"),
    (shell(r#"bmo use --json '{"action":"pass"}' agency/review_job"#), "agency/review_job"),
    (
      shell(r#"out=$(bmo use job/job_item_update --json "{\"state\":\"done\"}")"#),
      "job/job_item_update",
    ),
    (shell(r#"cd /a && bmo use bmo/todo_set --arg state="open""#), "bmo/todo_set"),
    (shell("sh -c 'bmo use agency/run_job --arg item=1'"), "agency/run_job"),
    (
      shell(&format!("{CLOSED_INPUT}\nbmo use agency/stop_job --arg item=1")),
      "agency/stop_job",
    ),
    (
      shell(r#"bmo use job/job_item_update --json '{"state":"done","note":"it'\''s replaced"}'"#),
      "job/job_item_update",
    ),
    (
      used("mcp__toolbook__act", json!({ "tool": "agency/move_job", "arguments": {} })),
      "agency/move_job",
    ),
    (
      used("mcp__job__job_item_update", json!({ "id": 1, "approval": "plan" })),
      "job/job_item_update",
    ),
  ] {
    let hook = working();

    hook.call("recall", &[], &call).await;

    let reason = held_at_stop(&hook, "Done.").await.unwrap_or_else(|| panic!("{call}"));

    assert!(reason.contains(tool), "{reason}");
  }
}

/// a person's typed turn is never held, and its move is not carried into the bot's next turn
#[tokio::test]
async fn a_persons_turn_is_never_held_and_its_move_is_not_carried_over() {
  let hook = Hook::new();

  hook.call("submit", &[], &json!({ "prompt": "stop it", "session_id": "s" })).await;
  hook.call("recall", &[], &stopping()).await;
  assert_eq!(held_at_stop(&hook, "Done.").await, None);

  begin_run(hook.path(), "chat:1", "a send", now(), BTreeMap::new()).unwrap();
  assert_eq!(held_at_stop(&hook, "Done.").await, None);
}

/// a turn a background task's notice opened, with no run going, is held as a bot's is
#[tokio::test]
async fn a_turn_a_background_notice_opened_is_held() {
  let hook = working();

  end_run(hook.path(), now()).unwrap();
  hook
    .call("submit", &["--carry-background"], &json!({ "session_id": "s", "prompt": NOTICE }))
    .await;
  hook.call("recall", &[], &stopping()).await;

  assert!(held_at_stop(&hook, "Done.").await.is_some());
}

/// a record file that cannot be written holds nothing
#[tokio::test]
async fn a_record_file_that_cannot_be_written_holds_nothing() {
  use std::os::unix::fs::PermissionsExt as _;

  let hook = working();

  hook.call("recall", &[], &stopping()).await;
  std::fs::set_permissions(records_file(hook.path()), std::fs::Permissions::from_mode(0o400)).unwrap();

  assert_eq!(held_at_stop(&hook, "Done.").await, None);
}

/// after ten holds the turn is let go, and agency is told whose turn it was and what moved work
#[tokio::test]
async fn a_turn_held_ten_times_is_let_go_and_agency_is_warned() {
  let (port, heard) = composing_only("/events").await;
  let mut hook = Hook::new();
  let env = BTreeMap::from([("BMO_RUN_AGENT".to_owned(), "helper".to_owned())]);
  let started_at = now() - 1_000;

  hook.env.insert("AGENCY_CONTROL_PORT".into(), port.to_string());
  hook.env.insert("AGENCY_CONTROL_TOKEN".into(), "typed-token".into());
  begin_run(hook.path(), "chat:1", "a send", started_at, env).unwrap();
  hook.call("recall", &[], &stopping()).await;

  for _ in 0..10 {
    assert!(held_at_stop(&hook, "Done.").await.is_some());
  }

  assert_eq!(held_at_stop(&hook, "Done.").await, None);

  let heard = heard.lock().unwrap().clone();

  assert_eq!(heard.len(), 1);
  assert_eq!(
    heard[0].1,
    json!({
      "kind": "turn.unrecorded",
      "data": { "agent": "helper", "since": started_at, "tools": ["agency/stop_job"] },
    })
  );

  let line = journal_line(&heard[0].1["data"]);

  assert!(line.contains("helper") && line.contains("agency/stop_job"), "{line}");
  assert!(line.contains(&at(started_at)[..19]) && !line.contains('\n'), "{line}");
}

// A user manager holding the failed scope of each call named `toolu_<id>` of these until it is cleared, and a
// kernel log saying what ended two of them.
const MANAGER: &str = r#"#!/bin/sh
here=${0%/*}
case "$*" in
  *reset-failed*) echo "$3" >> "$here/cleared" ;;
  *show*)
    for id in call notice queued; do
      case "$3" in
        *"toolu_$id.scope")
          grep -qs "toolu_$id" "$here/cleared" ||
            printf 'Id=bmo-command-1f-toolu_%s.scope\nResult=oom-kill\nActiveState=failed\n' "$id" ;;
      esac
    done ;;
esac
"#;

const KERNEL_LOG: &str = r#"#!/bin/sh
line() {
  echo "oom-kill:constraint=CONSTRAINT_MEMCG,oom_memcg=/u/bmo-command.slice$1,task_memcg=/u/bmo-command.slice/bmo-command-1f-toolu_$2.scope,task=$3,pid=7"
}
line /bmo-command-1f-toolu_call.scope call python3
line "" notice chrome
"#;

/// tells a session of a command of its own that was ended for memory, once: after the call, at a background
/// task's notice and at a notice taken in mid-turn; a command that only ended with such a code hears nothing
#[tokio::test]
async fn a_command_ended_for_memory_is_told_once_and_an_ordinary_end_is_not() {
  let mut hook = Hook::new();
  let bin = tempfile::tempdir().unwrap();

  for (name, script) in [("systemctl", MANAGER), ("journalctl", KERNEL_LOG)] {
    executable(&bin.path().join(name), script);
  }

  hook.env.insert("PATH".into(), format!("{}:/usr/bin:/bin", bin.path().display()));

  let failed = |id: &str, code: u8| {
    json!({
      "hook_event_name": "PostToolUseFailure", "tool_name": "Bash", "tool_use_id": id,
      "error": format!("Exit code {code}\nbefore"),
      "tool_input": { "command": format!("{CLOSED_INPUT}\n./grow\n  {id}") },
    })
  };
  let context = |said: &[String]| {
    let said: Value = serde_json::from_str(&said[0]).unwrap();

    said["hookSpecificOutput"]["additionalContext"].as_str().unwrap().to_owned()
  };

  assert!(hook.call("recall", &[], &failed("toolu_plain", 137)).await.is_empty());

  let said = hook.call("recall", &[], &failed("toolu_call", 1)).await;
  let told = context(&said);

  assert!(said[0].contains("PostToolUseFailure"), "{said:?}");
  assert_eq!(told, "command ended for memory: own limit 4 GB + 2 GB swap, python3: ./grow toolu_call");
  assert!(hook.call("recall", &[], &failed("toolu_call", 1)).await.is_empty(), "told twice");

  let notice = |id: &str| {
    format!(
      "<task-notification>\n<task-id>b-{id}</task-id>\n<tool-use-id>{id}</tool-use-id>\n\
       <status>failed</status>\n<summary>Background command \"grow\" failed with exit code 1</summary>\n\
       </task-notification>"
    )
  };
  let record = transcript(
    hook.place.path(),
    &[json!({ "type": "assistant", "message": { "content": [
      { "type": "tool_use", "id": "toolu_notice", "name": "Bash", "input": { "command": "bun grow" } },
    ] } })],
  );
  let submitted = json!({ "session_id": "s", "transcript_path": record, "prompt": notice("toolu_notice") });
  let told = context(&hook.call("submit", &["--carry-background"], &submitted).await);

  assert_eq!(told, "command ended for memory: the limit all commands share, chrome: bun grow");

  let record = transcript(
    hook.place.path(),
    &[json!({ "type": "queue-operation", "operation": "enqueue", "content": notice("toolu_queued") })],
  );
  let next = json!({ "tool_name": "Read", "transcript_path": record, "tool_input": {} });
  let told = context(&hook.call("recall", &[], &next).await);

  assert!(told.starts_with("command ended for memory: limit unread:"), "{told}");
  assert!(hook.call("recall", &[], &next).await.is_empty(), "told twice");

  // A memory that would fit alone is left out rather than pushing the words past the program's limit.
  let block = "x".repeat(limit() - 100);
  let answer = json!({ "block": block, "chosen": [], "recorded": true });

  executable(&bin.path().join("bmo"), &format!("#!/bin/sh\nprintf '%s' '{answer}'\n"));
  hook.env.insert("BMO_MCP_TOKEN".into(), "a-session-token".into());
  std::fs::remove_file(bin.path().join("cleared")).unwrap();

  let told = context(&hook.call("recall", &[], &failed("toolu_call", 1)).await);

  assert!(told.contains("own limit") && told.encode_utf16().count() <= limit(), "{told}");
}

/// a send with screen news not yet told goes on with it once, and one with none leaves one call waiting
#[tokio::test]
async fn a_stop_is_held_with_screen_news_once_and_one_call_waits_for_the_next_change() {
  let mut hook = Hook::new();
  let stand = tempfile::tempdir().unwrap();
  let dir = stand.path();

  hook.env = screen::env_in(dir);
  begin_run(hook.path(), "worker-job-7", "job seven", now() - 1_000, BTreeMap::new()).unwrap();

  let stop = json!({ "session_id": SESSION });
  let waiting = || screen::asked(dir).iter().filter(|call| call.contains("--async")).count();
  let pc = screen::called(SESSION, "mcp__bmo__pc");

  assert!(hook.call("stop", &[], &stop).await.is_empty());
  assert!(screen::asked(dir).is_empty(), "a session watching nothing asks nothing at its stop");

  begin_run(hook.path(), "worker-job-7", "job seven", now() - 1_000, BTreeMap::new()).unwrap();
  hook.call("recall", &[], &pc).await;
  screen::news(dir, true, "a window opened");

  let said = hook.call("stop", &[], &stop).await;
  let block: Value = serde_json::from_str(&said[0]).unwrap();

  assert_eq!(block["decision"], "block");
  assert!(block["reason"].as_str().unwrap().contains("a window opened"), "{block}");
  assert!(read_run(hook.path()).unwrap().ended_at.is_none());

  // No call came between, so news waits for the call left waiting rather than holding again.
  screen::news(dir, true, "the window closed");

  assert!(hook.call("stop", &[], &stop).await.is_empty());
  assert_eq!(waiting(), 1);
  assert!(dir.join("news").exists(), "news not handed on is not asked for");

  begin_run(hook.path(), "worker-job-7", "job seven", now() - 1_000, BTreeMap::new()).unwrap();
  hook.call("stop", &[], &stop).await;

  assert_eq!(waiting(), 1, "one call waits at a time");

  std::fs::write(dir.join("state"), "done").unwrap();
  begin_run(hook.path(), "worker-job-7", "job seven", now() - 1_000, BTreeMap::new()).unwrap();
  hook.call("stop", &[], &stop).await;

  assert_eq!(waiting(), 2, "an answered call is followed by another");
}

/// a session's end takes away the screen news left in its place, and a read that finishes after it leaves none
#[tokio::test]
async fn a_sessions_end_takes_its_left_screen_news_out_of_the_place() {
  let mut hook = Hook::new();
  let stand = tempfile::tempdir().unwrap();
  let dir = stand.path();

  hook.env = screen::env_in(dir);
  hook.call("recall", &[], &screen::called(SESSION, "mcp__bmo__pc")).await;

  let pile = hook.path().join("step-recall").join(format!("{SESSION}.answers"));
  let left = || std::fs::read_dir(&pile).map_or(0, |entries| entries.count());
  let read = json!({ "session": SESSION, "read": "News" }).to_string();

  screen::news(dir, true, "a window opened");
  run(hook.path(), &read, &hook.env).await;
  assert_eq!(left(), 1);

  hook.call("end", &[], &json!({ "session_id": SESSION })).await;
  assert_eq!(left(), 0);

  screen::news(dir, true, "the window closed");
  run(hook.path(), &read, &hook.env).await;
  assert_eq!(left(), 0);
}
