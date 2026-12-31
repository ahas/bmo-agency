//! A job's send stopped at once, working or resting on background work of its own round (docs/sessions.md,
//! 「The handoff a job's session leaves」): the stop is cut with the surface's interrupt and no stop's words are
//! put in, so a resting program is not woken for a send of its own.

use std::collections::BTreeMap;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agency_server::control::claude_accounts::accounts;
use agency_server::door::aside;
use agency_server::door::execution::Identity;
use agency_server::door::looks::GoneConfirm;
use agency_server::door::place_run::{
  ProgramLogin, handed_file, pushed_messages, pushing_file, read_run, record_call,
};
use agency_server::door::record::Notices;
use agency_server::door::resident::{
  AsideOutcome, Ending, OwnPlace, ResidentRun, Seat, Timings, Watch, missing_paths, program_login,
};
use agency_server::door::stall::{StallChange, StallClock};
use agency_server::door::stand::Interrupt;
use agency_server::door::talk_times::{self, HookTime};
use agency_server::door::tool_clock::ToolClock;
use agency_server::lines::place::{FAILURE_KIND, Place};
use agency_server::places::Ground;
use agency_server::queue::running::EXECUTION_CANCEL_PREFIX;
use agency_server::run_log::{AgentKind, RunLog, Target};
use agency_server::supervisor_run::run::Watched;
use agency_testing::door::{answer, append, handed, own_session, send_end};
use agent_host::identity::ProcessIdentity;
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use policy::door_words::DOOR_WORDS;
use policy::resident_run::RESIDENT_RUN;
use policy::run_stop::RUN_STOP;
use policy::tool_clock::TOOL_CLOCK;
use serde_json::{Value, json};
use tokio::task::JoinHandle;

use crate::support::common;
use crate::support::common::Scratch;
use crate::support::common::herdr::HerdrModel;
use crate::support::shell::Shelled;
use crate::support::wait;

// A program of the test's own, in a process group of its own, so every process it starts goes with it.
pub(super) struct Program {
  child: Child,
  pub(super) pid: i32,
}

impl Program {
  pub(super) fn spawn_args(args: &[&str]) -> Self {
    let child = Command::new(args[0])
      .args(&args[1..])
      .process_group(0)
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .spawn()
      .unwrap();
    let pid = child.id() as i32;

    Self { child, pid }
  }

  // An ended program collected, so it no longer reads as standing.
  pub(super) fn reap(&mut self) {
    let _ = self.child.try_wait();
  }
}

impl Drop for Program {
  fn drop(&mut self) {
    // SAFETY: a signal sent to the process group this test started.
    unsafe {
      libc::kill(-self.pid, libc::SIGKILL);
    }

    let _ = self.child.wait();
  }
}

// The check's own notice, and the queue's lines about it: enqueued, carried in as the program's next words,
// and taken off the queue again.
const NOTICE: &str = "<task-notification>\n<task-id>bcheck1</task-id>\n<tool-use-id>t_bg</tool-use-id>\n<output-file>/tmp/s/tasks/bcheck1.output</output-file>\n<status>completed</status>\n<summary>Background command \"Run the change check\" completed (exit code 0)</summary>\n</task-notification>";

fn queued(operation: &str, content: &str) -> Value {
  json!({ "type": "queue-operation", "operation": operation, "content": content })
}

// The check the send's program leaves running in its own background, and the answer that call came back with.
fn background_call() -> Value {
  json!({ "type": "assistant", "message": { "id": "m-0", "model": "claude-sonnet-5", "role": "assistant",
    "content": [{ "type": "tool_use", "id": "t_bg", "name": "Bash",
                  "input": { "command": "bmo check", "run_in_background": true } }] } })
}

fn call_started() -> Value {
  json!({ "type": "user", "message": { "content": [
    { "type": "tool_result", "tool_use_id": "t_bg",
      "content": "Command running in background with ID: bcheck1" } ] } })
}

// The watch of a job's send: it keeps what the door says for the run log and says the run is being stopped
// once the test raises the mark, which is what a stop standing over a send leaves for its watcher.
struct Stopping {
  notes: Arc<Mutex<Vec<String>>>,
  asked: Arc<AtomicBool>,
}

impl Watch for Stopping {
  fn note(&mut self, text: &str) -> impl Future<Output = ()> + Send {
    let notes = self.notes.clone();
    let text = text.to_owned();

    async move { notes.lock().unwrap().push(text) }
  }

  fn stopping(&mut self) -> bool {
    self.asked.load(Ordering::SeqCst)
  }

  fn job(&self) -> Option<i64> {
    Some(41)
  }

  // The watch stands for a job's send, which a stop cuts at once.
  fn cuts_on_stop(&self) -> bool {
    true
  }
}

// What a job's send stands on in these tests: the store, a fake herdr, the program the door finds by its
// session, and the send itself, put into a pane of its own.
pub(crate) struct Stage {
  _scratch: Scratch,
  _home: tempfile::TempDir,
  _program: Program,
  pub(crate) ground: Ground,
  pub(crate) herdr: HerdrModel,
  pub(crate) record: std::path::PathBuf,
  pub(crate) send: ResidentRun,
}

pub(crate) async fn stage(name: &str) -> Stage {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  let cwd = home.path().join("work");
  std::fs::create_dir_all(&cwd).unwrap();
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[("AGENCY_SOURCE_DIR", at(&home.path().join("source")))]);
  let ground = Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone())));
  let session = &own_session(name);
  let record = ClaudeCode::records_under(&config, &cwd, session).swap_remove(0);

  append(&record, &[]);

  let sleep_loop = "while :; do sleep 0.05; done";
  let program = Program::spawn_args(&["bash", "-c", sleep_loop, "--session-id", session]);

  let send = ResidentRun {
    name: format!("job-{name}"),
    title: "the work".into(),
    seat: Seat::Own(herdr::Herdr::there(herdr_model.socket.clone()), None),
    cwd: at(&cwd),
    command: vec!["bash".to_owned(), "-c".to_owned(), sleep_loop.to_owned()],
    env: BTreeMap::from([
      ("CLAUDE_CONFIG_DIR".to_owned(), at(&config)),
      ("HOME".to_owned(), at(home.path())),
    ]),
    prompt: "the work".into(),
    session: session.into(),
    identity: Identity {
      agent: None,
      root: None,
      parent: None,
      role: Some("worker".into()),
      model: Some("claude-sonnet-5".into()),
      effort: None,
    },
    line: "worker".into(),
    provider: "claude-code".into(),
    lead: String::new(),
    trusts_folder: true,
    ends_what_it_starts: false,
    clock: None,
    interrupt: Interrupt::Keys(vec!["escape".into()]),
    timings: Timings {
      settle: Duration::ZERO,
      poll: Duration::from_millis(30),
      redraw: Duration::from_millis(500),
      submit: Duration::from_secs(5),
      gone: GoneConfirm::default(),
    },
  };

  Stage {
    _scratch: scratch,
    _home: home,
    _program: program,
    ground,
    herdr: herdr_model,
    record,
    send,
  }
}

// The caller of a live talk's send, keeping the times it is told.
#[derive(Clone, Default)]
struct Timing(Arc<Mutex<Vec<Value>>>);

impl Watch for Timing {
  async fn timed(&mut self, line: &str) {
    self.0.lock().unwrap().push(serde_json::from_str(line).unwrap());
  }
}

fn stamped(mut line: Value) -> Value {
  line["timestamp"] = json!(chrono::Utc::now().to_rfc3339());
  line
}

// Each word pushed into the working send gets a line under its own room messages, holding the hooks that ran until
// the program took it. A prompt or a word carrying no room message gets no line and still takes its place in the
// record, a hook's time after it going under the messages before.
#[tokio::test(flavor = "multi_thread")]
async fn a_live_talk_s_words_are_each_timed_until_the_program_takes_them() {
  let stage = standing_stage_at("live--100_agent", "timed-50").await;
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let run = stage.send.name.clone();
  let place = Place::of(&stage.ground.roots.data, "live--100_agent").path;
  let timing = Timing::default();
  let told = timing.0.clone();
  let writing = tokio::spawn(async move {
    let hook = |kind: &str, tool: &str| {
      let time = HookTime {
        tool: Some(tool.to_owned()),
        ..HookTime::new(kind, agency_server::now_ms())
      };

      talk_times::note(&place, &time);
    };
    let told = &told;
    let lines = |count: usize| async move {
      comes_to(&format!("{count} lines are told"), || told.lock().unwrap().len() >= count).await;
    };

    comes_to("the send's prompt goes in", || !herdr.prompts().is_empty()).await;
    herdr.agent_status(&pane, "working");
    append(&record, &[stamped(handed("the work"))]);

    let mut words = Vec::new();

    for (text, message) in [("one more thing", 42), ("and another", 43)] {
      let word = pushed(&herdr, &run, text, vec![message]).await;

      append(&record, &[stamped(queued("enqueue", text))]);
      assert_eq!(word.await.unwrap(), AsideOutcome::Delivered);
      words.push(text);
    }

    hook(talk_times::BEFORE, "Bash");
    hook(talk_times::CALL, "Bash");

    for (count, text) in words.into_iter().enumerate() {
      append(&record, &absorbed(text).map(stamped));
      lines(1 + count).await;
    }

    let rested = pushed(&herdr, &run, "answer it now", vec![]).await;

    append(&record, &[stamped(queued("enqueue", "answer it now"))]);
    assert_eq!(rested.await.unwrap(), AsideOutcome::Delivered);
    hook(talk_times::BEFORE, "bmo/speak");
    append(&record, &absorbed("answer it now").map(stamped));
    lines(3).await;
    talk_times::note(&place, &HookTime::new(talk_times::BEHIND, agency_server::now_ms()));
    append(&record, &[answer("All taken in.")]);
    lines(4).await;
    append(&record, &[send_end()]);
    herdr.agent_status(&pane, "idle");
  });

  let mut watch = timing.clone();
  let (ended, ()) = played(
    agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch),
    writing,
    || seen(&stage.herdr, &stage.record, &timing.0),
  )
  .await;

  assert!(matches!(ended, Ending::Answered { .. }), "{ended:?}");

  let lines = timing.0.lock().unwrap().clone();
  let kinds = |line: &Value| -> Vec<String> {
    line["hooks"]
      .as_array()
      .unwrap()
      .iter()
      .map(|hook| format!("{} {}", hook["hook"].as_str().unwrap(), hook["tool"].as_str().unwrap_or("-")))
      .collect()
  };

  assert_eq!(
    lines.iter().map(|line| (line["messages"].clone(), kinds(line))).collect::<Vec<_>>(),
    [
      (json!([42]), vec!["before Bash".to_owned(), "call Bash".to_owned()]),
      (json!([43]), vec![]),
      (json!([43]), vec!["before bmo/speak".to_owned()]),
      (json!([43]), vec!["behind -".to_owned()]),
    ]
  );
}

// A prompt carrying a room message gets its line as the record shows it taken, and the submit hook the program
// runs after that follows under the same message.
#[tokio::test(flavor = "multi_thread")]
async fn a_live_talk_s_prompt_is_timed_with_the_submit_hook_told_after_it() {
  let mut stage = standing_stage_at("live--100_agent", "prompted-50").await;
  stage.send.env.insert("BMO_RUN_MESSAGES".to_owned(), "41".to_owned());

  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let place = Place::of(&stage.ground.roots.data, "live--100_agent").path;
  let timing = Timing::default();
  let told = timing.0.clone();
  let writing = tokio::spawn(async move {
    let told = &told;

    comes_to("the send's prompt goes in", || !herdr.prompts().is_empty()).await;
    herdr.agent_status(&pane, "working");
    append(&record, &[stamped(handed("the work"))]);
    comes_to("the prompt's line is told", || !told.lock().unwrap().is_empty()).await;
    tokio::time::sleep(Duration::from_millis(2)).await;
    talk_times::note(&place, &HookTime::new(talk_times::SUBMIT, agency_server::now_ms()));
    comes_to("the hook's line is told", || told.lock().unwrap().len() >= 2).await;
    append(&record, &[answer("Done."), send_end()]);
    herdr.agent_status(&pane, "idle");
  });

  let mut watch = timing.clone();
  played(
    agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch),
    writing,
    || seen(&stage.herdr, &stage.record, &timing.0),
  )
  .await;

  let lines = timing.0.lock().unwrap().clone();

  assert_eq!(
    lines
      .iter()
      .map(|line| (line["messages"].clone(), line["hooks"][0]["hook"].clone()))
      .collect::<Vec<_>>(),
    [(json!([41]), json!(null)), (json!([41]), json!("submit"))]
  );
}

// A live talk's words are pasted by the door once and `enter` pressed until the record holds them, and nothing is
// typed at a program stopped on a question.
#[tokio::test(flavor = "multi_thread")]
async fn a_live_talk_s_words_are_pasted_once_and_entered_until_taken() {
  let mut stage = standing_stage_at("live--100_agent", "pasted-50").await;

  // A talk's words go in as the chat page's lines, which no lead is typed before.
  stage.send.line = "chat".into();
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let run = stage.send.name.clone();
  let writing = tokio::spawn(async move {
    comes_to("the send's prompt is submitted", || !herdr.prompts().is_empty()).await;
    herdr.agent_status(&pane, "working");
    append(&record, &[stamped(handed("the work"))]);

    let enters = herdr.keys().len();

    herdr.swallows_enters(2);

    let word = pushed(&herdr, &run, "one more thing", vec![42]).await;

    append(&record, &[stamped(queued("enqueue", "one more thing"))]);
    assert_eq!(word.await.unwrap(), AsideOutcome::Delivered);
    assert!(herdr.keys().len() >= enters + 3, "{:?}", herdr.keys());
    append(&record, &absorbed("one more thing").map(stamped));

    herdr.agent_status(&pane, "blocked");

    let asked = herdr.asked("pane.send_text");
    let offered = aside::offer(&run, "not now", vec![43], false).expect("the door listens");

    assert_eq!(offered.answer.await.unwrap(), AsideOutcome::Waiting);
    assert_eq!(herdr.asked("pane.send_text"), asked);
    herdr.agent_status(&pane, "working");
    append(&record, &[answer("All taken in."), send_end()]);
    herdr.agent_status(&pane, "idle");

    let words: Vec<String> = herdr.prompts().into_iter().map(|(_, words)| words).collect();

    assert_eq!(words, ["the work", "one more thing"]);
    assert_eq!(herdr.asked("agent.prompt"), 0);
  });

  let mut watch = Timing::default();
  let told = watch.0.clone();
  played(
    agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch),
    writing,
    || seen(&stage.herdr, &stage.record, &told),
  )
  .await;
}

// A made-up screen holding the program's empty input box, and one asking to sign in.
const EMPTY_BOX: &str = "Claude Code\n────────────────\n❯\u{a0}\n────────────────\n  ? for shortcuts\n";
const SIGN_IN: &str =
  " Select login method:\n\n ❯ 1. Claude account with subscription\n   2. Console account\n";

// herdr reads a new program `unknown` for seconds after its input box shows: a live talk's prompt and the words after
// it go in off the box, and nothing is typed while a screen with no box stands.
#[tokio::test(flavor = "multi_thread")]
async fn a_live_talk_s_words_go_into_a_program_herdr_reads_unknown() {
  let mut stage = standing_stage_at("live--100_agent", "unread-50").await;

  stage.send.line = "chat".into();
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let run = stage.send.name.clone();

  herdr.agent_status(&pane, "unknown");
  herdr.shows(&pane, EMPTY_BOX);

  let writing = tokio::spawn(async move {
    comes_to("the send's prompt is submitted", || !herdr.prompts().is_empty()).await;
    append(&record, &[stamped(handed("the work"))]);

    let word = pushed(&herdr, &run, "one more thing", vec![42]).await;

    append(&record, &[stamped(queued("enqueue", "one more thing"))]);
    assert_eq!(word.await.unwrap(), AsideOutcome::Delivered);
    append(&record, &absorbed("one more thing").map(stamped));

    herdr.shows(&pane, SIGN_IN);

    let pasted = herdr.asked("pane.send_text");
    let pressed = herdr.keys().len();
    let offered = aside::offer(&run, "not now", vec![43], false).expect("the door listens");

    assert_eq!(offered.answer.await.unwrap(), AsideOutcome::Waiting);
    assert_eq!((herdr.asked("pane.send_text"), herdr.keys().len()), (pasted, pressed));

    herdr.shows(&pane, EMPTY_BOX);
    append(&record, &[answer("All taken in."), send_end()]);
    herdr.agent_status(&pane, "idle");

    let words: Vec<String> = herdr.prompts().into_iter().map(|(_, words)| words).collect();

    assert_eq!(words, ["the work", "one more thing"]);
  });

  let mut watch = Timing::default();
  let told = watch.0.clone();
  played(
    agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch),
    writing,
    || seen(&stage.herdr, &stage.record, &told),
  )
  .await;
}

// Nothing is pasted or entered at a sign-in screen; once the box shows the prompt goes in, and it is not counted as
// submitted, `enter` pressed again, until the record holds it.
#[tokio::test(flavor = "multi_thread")]
async fn a_live_talk_s_prompt_waits_for_the_input_box_and_is_entered_until_the_record_holds_it() {
  let mut stage = standing_stage_at("live--100_agent", "signed-50").await;

  stage.send.line = "chat".into();
  stage.send.timings.submit = Duration::from_millis(500);
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();

  herdr.agent_status(&pane, "unknown");
  herdr.shows(&pane, SIGN_IN);

  let notes = Noted::default();
  let noted = notes.0.clone();
  let writing = tokio::spawn(async move {
    comes_to("the screen is read twice", || herdr.asked("pane.read") >= 2).await;
    assert_eq!(
      (herdr.asked("pane.send_text"), herdr.asked("agent.prompt"), herdr.keys().len()),
      (0, 0, 0)
    );

    herdr.shows(&pane, EMPTY_BOX);
    comes_to("the send's prompt is submitted", || !herdr.prompts().is_empty()).await;
    // The note of the `enter` pressed for words the record does not hold, past the paste's own.
    comes_to("`enter` is pressed again", || {
      noted.lock().unwrap().contains(&DOOR_WORDS.notes.enter_pressed)
    })
    .await;
    append(&record, &[stamped(handed("the work")), answer("Done."), send_end()]);
    herdr.agent_status(&pane, "idle");
  });

  let mut watch = notes.clone();
  played(
    agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch),
    writing,
    || seen(&stage.herdr, &stage.record, &notes.0),
  )
  .await;
}

// The caller of a send, keeping what the door notes.
#[derive(Clone, Default)]
struct Noted(Arc<Mutex<Vec<String>>>);

impl Watch for Noted {
  async fn note(&mut self, text: &str) {
    self.0.lock().unwrap().push(text.to_owned());
  }
}

// A live talk looks every tenth of a second, and a rest still ends it only over looks as far apart as its
// settling time.
#[tokio::test(flavor = "multi_thread")]
async fn a_rest_shorter_than_the_settling_time_does_not_end_the_send() {
  let settle = Duration::from_millis(600);
  let mut stage = stage("settling").await;
  stage.send.prompt = "/context".into();
  stage.send.timings.settle = settle;
  let herdr = stage.herdr.clone();
  let command = stage.send.command.clone();
  let resting = tokio::spawn(async move {
    let pane = prompt_taken(&herdr, &command).await;
    herdr.agent_status(&pane, "working");
    tokio::time::sleep(Duration::from_millis(200)).await;

    let rested = tokio::time::Instant::now();
    herdr.agent_status(&pane, "idle");

    rested
  });

  let mut watch = Timing::default();
  let told = watch.0.clone();
  let (_, rested) = played(
    agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch),
    resting,
    || seen(&stage.herdr, &stage.record, &told),
  )
  .await;

  assert!(rested.elapsed() >= settle, "{:?}", rested.elapsed());
}

// The times of a live talk's words stand in the run log as `time` lines, their text whole.
#[tokio::test(flavor = "multi_thread")]
async fn a_live_talk_s_time_is_kept_in_the_run_log() {
  let stage = standing_stage("timed-51").await;
  let mut log = RunLog::new(Target {
    agent: "agent-timed".into(),
    kind: AgentKind::Supervisor,
    run: "run-timed".into(),
    chat_id: Some(-100),
    job_id: None,
  });
  let mut watched = Watched {
    ground: &stage.ground,
    log: &mut log,
    source: "claude-code",
    run: "run-timed".into(),
    guard: None,
    tally: None,
    started: std::time::Instant::now(),
    last_tally: std::time::Instant::now(),
    bound: None,
    cut: None,
    shown: None,
    stalls: false,
  };
  let line = json!({ "messages": [41], "enteredAt": 2 }).to_string();

  watched.timed(&line).await;

  let kept = store::one(
    &stage.ground.db,
    r#"SELECT "text" FROM "agent_log" WHERE "run" = $1 AND "kind" = 'time'"#,
    vec!["run-timed".into()],
  )
  .await
  .unwrap()
  .expect("the time line");

  assert_eq!(kept.try_get::<String>("", "text").unwrap(), line);
}

// What a job's send in a standing program stands on: the store, a fake herdr with the program's pane listed,
// the program's place carrying it as working, and the send on that place.
struct StandingStage {
  _scratch: Scratch,
  _home: tempfile::TempDir,
  _program: Program,
  ground: Ground,
  herdr: HerdrModel,
  record: std::path::PathBuf,
  send: ResidentRun,
  pane: String,
}

async fn standing_stage(name: &str) -> StandingStage {
  standing_stage_at(&format!("worker-{name}"), name).await
}

// The same, in the place of the agent named.
async fn standing_stage_at(agent: &str, name: &str) -> StandingStage {
  standing_stage_running(agent, name, "while :; do sleep 0.05; done").await
}

// The same, its program running `script`.
async fn standing_stage_running(agent: &str, name: &str, script: &str) -> StandingStage {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  let cwd = home.path().join("work");
  std::fs::create_dir_all(&cwd).unwrap();
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let (_workspace, pane) = herdr_model.workspace("the worker", json!(null), None);
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[("AGENCY_SOURCE_DIR", at(&home.path().join("source")))]);
  let ground = Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone())));
  let agent = agent.to_owned();
  let session = own_session(name);
  let record = ClaudeCode::records_under(&config, &cwd, &session).swap_remove(0);

  append(&record, &[]);

  let program = Program::spawn_args(&["bash", "-c", script, "--session-id", session.as_str()]);
  let identity = ProcessIdentity::of(program.pid).unwrap();
  let place = Place::of(&ground.roots.data, &agent);
  let send_name = format!("job-{name}");

  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": 1, "paneId": pane, "recent": [] })
    .to_string(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("loop.jsonl"),
    format!(
      "{}\n",
      json!({ "kind": "start", "id": "w", "name": send_name, "title": "the work", "at": 1 })
    ),
  )
  .unwrap();
  std::fs::write(place.path.join("status.jsonl"), format!("{}\n", json!({ "at": 2 }))).unwrap();

  let home_of = ground.home_of(&agent, &agent).unwrap();
  let send = ResidentRun {
    name: send_name,
    title: "the work".into(),
    seat: Seat::Standing(home_of),
    cwd: at(&cwd),
    command: vec!["bash".to_owned(), "-c".to_owned(), script.to_owned()],
    env: BTreeMap::from([
      ("CLAUDE_CONFIG_DIR".to_owned(), at(&config)),
      ("HOME".to_owned(), at(home.path())),
    ]),
    prompt: "the work".into(),
    session,
    identity: Identity {
      agent: None,
      root: None,
      parent: None,
      role: Some("worker".into()),
      model: Some("claude-sonnet-5".into()),
      effort: None,
    },
    line: "worker".into(),
    provider: "claude-code".into(),
    lead: String::new(),
    trusts_folder: true,
    ends_what_it_starts: false,
    clock: None,
    interrupt: Interrupt::Keys(vec!["escape".into()]),
    timings: Timings {
      settle: Duration::ZERO,
      poll: Duration::from_millis(30),
      redraw: Duration::from_millis(500),
      submit: Duration::from_secs(5),
      gone: GoneConfirm::default(),
    },
  };

  herdr_model.agent_status(&pane, "idle");

  StandingStage {
    _scratch: scratch,
    _home: home,
    _program: program,
    ground,
    herdr: herdr_model,
    record,
    send,
    pane,
  }
}

// The pane the door opened for the send, found by the send's command, read idle until the prompt goes in and
// then working: what the program does once it has taken the prompt.
pub(crate) async fn prompt_taken(herdr: &HerdrModel, command: &[String]) -> String {
  let pane = door_pane(herdr, command).await;

  herdr.agent_status(&pane, "idle");
  comes_to("the send's prompt goes in", || !herdr.prompts().is_empty()).await;
  herdr.agent_status(&pane, "working");
  pane
}

async fn door_pane(herdr: &HerdrModel, command: &[String]) -> String {
  wait::until_async(
    "the door's pane",
    || {
      let found = herdr.panes().into_iter().find(|pane| pane.command.as_deref() == Some(command));

      std::future::ready(found.map(|pane| pane.id))
    },
    || None,
    || format!("panes opened for none of {command:?}"),
  )
  .await
}

// The door past standing the send's pane and watching its program come up: the pane marked as the run's, and its
// screen read over two looks since.
async fn watches_come_up(herdr: &HerdrModel) {
  comes_to("the door marks its pane", || herdr.asked("pane.report_metadata") > 0).await;

  let read = herdr.asked("pane.read");

  comes_to("the door watches its pane", || herdr.asked("pane.read") >= read + 2).await;
}

// The send's first work: the prompt taken, a check left running in the background, the send ended, and the
// program resting on that check's notice.
async fn rests_on_its_check(herdr: &HerdrModel, record: &Path, pane: &str) {
  append(
    record,
    &[
      handed("the work"),
      background_call(),
      call_started(),
      answer("The check runs in the background; I wait for its notice."),
    ],
  );
  append(record, &[send_end()]);
  herdr.agent_status(pane, "idle");
}

// An interrupt's cut asked of the send, waited on until the door has read it and taken it back.
async fn cut_read(db: &sea_orm::DatabaseConnection, run: &str) {
  agency_server::queue::stops::ask_run_cut(db, run).await.unwrap();

  let key = format!("run_cut:{run}");

  let asked = &key;

  wait::until_async(
    &format!("the door to read the cut asked of {run}"),
    || async move { agency_server::queue::settings::get(db, asked).await.unwrap().is_none().then_some(()) },
    || None,
    String::new,
  )
  .await;
}

// A job's send put into a pane whose program leaves a check running in its own background and comes to rest on
// its notice: the stop asked there ends it stopped at once, with no stop's words put into the resting program
// and no send of its own woken for a handoff.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_stopped_while_its_program_rests_ends_stopped_and_wakes_no_send() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let asked = Arc::new(AtomicBool::new(false));
  let stage = stage("stop-41").await;
  let (ground, herdr_model, record, send) =
    (&stage.ground, stage.herdr.clone(), stage.record.clone(), &stage.send);

  // The program the pane plays: the prompt taken, a check left running in the background, the send ended, and
  // the program resting on that check's notice. The stop is asked while it rests.
  let herdr_for_writer = herdr_model.clone();
  let record_for_writer = record.clone();
  let command_for_writer = send.command.clone();
  let asked_for_writer = asked.clone();
  let run = send.name.clone();
  let writing = tokio::spawn(async move {
    let pane = prompt_taken(&herdr_for_writer, &command_for_writer).await;

    rests_on_its_check(&herdr_for_writer, &record_for_writer, &pane).await;

    comes_to("the round rests", || agency_server::run_waits::parked().contains(&run)).await;
    asked_for_writer.store(true, Ordering::SeqCst);
  });

  let kept = notes.clone();
  let mut watch = Stopping {
    notes: notes.clone(),
    asked: asked.clone(),
  };
  let (ended, ()) = played(agency_server::door::resident::put(ground, send, &mut watch), writing, || {
    seen(&stage.herdr, &record, &kept)
  })
  .await;

  assert!(matches!(ended, Ending::Stopped { .. }), "the resting job ends stopped: {ended:?}");
  assert_eq!(
    stage.herdr.prompts().len(),
    1,
    "no stop's words go into the resting program: {:?}",
    stage.herdr.prompts()
  );
  assert!(
    stage.herdr.keys().is_empty(),
    "no key is typed into the resting program: {:?}",
    stage.herdr.keys()
  );
  assert!(
    !kept.lock().unwrap().iter().any(|line| line.contains(RUN_STOP.instruction.as_str())),
    "no stop's words are noted: {:?}",
    kept.lock().unwrap()
  );
}

// The send put in with a watch no stop is raised on, while `writing` plays its program, on either seat's stage.
pub(crate) async fn put_unstopped<T>(
  ground: &Ground,
  send: &ResidentRun,
  herdr: &HerdrModel,
  record: &Path,
  notes: &Arc<Mutex<Vec<String>>>,
  writing: JoinHandle<T>,
) -> (Ending, T) {
  let mut watch = Stopping {
    notes: notes.clone(),
    asked: Arc::new(AtomicBool::new(false)),
  };

  played(agency_server::door::resident::put(ground, send, &mut watch), writing, || {
    seen(herdr, record, notes)
  })
  .await
}

// The send put in while `writing` plays its program: how it ended, with what the writer handed back. A writer
// that panics fails the test at once rather than leaving the put to wait for it, and a send or a writer that
// never ends fails past the waits' bound; either says what was `seen`.
async fn played<T, E: std::fmt::Debug>(
  put: impl Future<Output = Result<Ending, E>>,
  mut writing: JoinHandle<T>,
  seen: impl Fn() -> String,
) -> (Ending, T) {
  let joined = |done: Result<T, tokio::task::JoinError>| {
    done.unwrap_or_else(|failed| {
      eprintln!("{}", seen());
      std::panic::resume_unwind(failed.into_panic())
    })
  };
  let both = async {
    let mut put = std::pin::pin!(put);
    let mut wrote = None;
    let ended = loop {
      tokio::select! {
        ended = &mut put => break ended,
        done = &mut writing, if wrote.is_none() => wrote = Some(joined(done)),
      }
    };
    let ended = ended.expect("the send is put in and ended");

    eprintln!("the send ended: {ended:?}");

    let wrote = match wrote {
      Some(wrote) => wrote,
      None => joined(writing.await),
    };

    (ended, wrote)
  };

  tokio::time::timeout(wait::NEVER, both).await.unwrap_or_else(|_| {
    panic!(
      "the send and its writer did not end in {:?}
{}",
      wait::NEVER,
      seen()
    )
  })
}

// What a failed send or writer is told by: what the watch was told, what herdr was typed and the record.
fn seen(herdr: &HerdrModel, record: &Path, told: &dyn std::fmt::Debug) -> String {
  format!(
    "told: {told:?}
prompts: {:?}
keys: {:?}
record:
{}",
    herdr.prompts(),
    herdr.keys(),
    std::fs::read_to_string(record).unwrap_or_default()
  )
}

// "an interrupt of a job resting on its round keeps its session: no stop's words, no key, the round waits on"
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupt_of_a_job_resting_on_its_round_keeps_its_session_and_the_round_waits_on() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = stage("rest-cut-42").await;
  let db = stage.ground.db.clone();
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let command = stage.send.command.clone();
  let run = stage.send.name.clone();
  let writing = tokio::spawn(async move {
    let pane = prompt_taken(&herdr, &command).await;

    rests_on_its_check(&herdr, &record, &pane).await;

    // The round waits on that check, and the interrupt comes while the program rests.
    comes_to("the round rests", || agency_server::run_waits::parked().contains(&run)).await;
    cut_read(&db, &run).await;

    let after_cut = (herdr.prompts().len(), herdr.keys().len());

    // The check's notice then comes as it would have, and its send ends the round.
    herdr.agent_status(&pane, "working");
    append(
      &record,
      &[
        queued("enqueue", NOTICE),
        handed(NOTICE),
        queued("remove", NOTICE),
        answer("The check passed; the work is done."),
        send_end(),
      ],
    );
    herdr.agent_status(&pane, "idle");

    after_cut
  });

  let (ended, (prompts, keys)) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  assert_eq!(prompts, 1, "no stop's words go into the resting program: {:?}", stage.herdr.prompts());
  assert_eq!(keys, 0, "no key is typed into the resting program: {:?}", stage.herdr.keys());
  assert!(
    notes
      .lock()
      .unwrap()
      .iter()
      .any(|line| line.contains("rests on its round; its session is kept")),
    "the interrupt is told to the run log: {:?}",
    notes.lock().unwrap()
  );

  let Ending::Answered { reply, .. } = ended else {
    panic!("the round goes on to the notice's answer, not {ended:?}");
  };

  assert!(
    reply.text.contains("The check passed"),
    "the notice's send ended the round: {}",
    reply.text
  );
}

// A job's working send stopped from outside is cut at once with the surface's interrupt: Escape goes into the
// standing program, no stop's words go in, and the send ends stopped.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_stopped_while_it_works_is_cut_at_once_with_the_surface_interrupt() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let asked = Arc::new(AtomicBool::new(false));
  let stage = standing_stage("work-stop-44").await;
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let asked_for_writer = asked.clone();
  let herdr_for_writer = herdr.clone();
  let writing = tokio::spawn(async move {
    comes_to("the send's prompt goes in", || !herdr_for_writer.prompts().is_empty()).await;

    herdr_for_writer.agent_status(&pane, "working");
    append(&record, &[handed("the work"), answer("Reading the code first.")]);
    tokio::time::sleep(Duration::from_millis(200)).await;
    asked_for_writer.store(true, Ordering::SeqCst);

    comes_to("the interrupt's key", || {
      herdr_for_writer.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape"))
    })
    .await;

    herdr_for_writer.agent_status(&pane, "idle");
  });

  let mut watch = Stopping {
    notes: notes.clone(),
    asked: asked.clone(),
  };
  let (ended, ()) = played(
    agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch),
    writing,
    || seen(&stage.herdr, &stage.record, &notes),
  )
  .await;

  assert!(matches!(ended, Ending::Stopped { .. }), "the working job ends stopped: {ended:?}");
  assert!(
    stage.herdr.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape")),
    "the working send is cut with the surface's interrupt: {:?}",
    stage.herdr.keys()
  );
  assert_eq!(stage.herdr.prompts().len(), 1, "no stop's words go in: {:?}", stage.herdr.prompts());
}

// A stop landing on a job's send that had already finished its answer hands that answer back: it is the job's
// handoff.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_stopped_after_its_answer_was_written_hands_that_answer_back() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = standing_stage("answered-stop-46").await;
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let db = stage.ground.db.clone();
  let cancel = format!("{EXECUTION_CANCEL_PREFIX}{}", stage.send.name);
  let writing = tokio::spawn(async move {
    comes_to("the send's prompt goes in", || !herdr.prompts().is_empty()).await;

    herdr.agent_status(&pane, "working");
    append(&record, &[handed("the work"), answer("Where the next run picks up."), send_end()]);
    agency_server::queue::settings::set(&db, &cancel, "1").await.unwrap();
  });

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  let Ending::Answered { reply, .. } = ended else {
    panic!("the finished answer is handed back, not {ended:?}");
  };

  assert_eq!(reply.text, "Where the next run picks up.");
}

// A job stopped while it rests on a shell that still runs: the shell is kept and its program killed as the send
// ends.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_stopped_over_a_running_shell_keeps_it_and_kills_its_program() {
  let asked = Arc::new(AtomicBool::new(false));
  let stage = stage("stop-keep-45").await;

  drop(stage._program);

  let dir = tempfile::tempdir().unwrap();
  let shelled = Shelled::stand(dir.path(), "bcheck1", &["--session-id", &stage.send.session]);
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let command = stage.send.command.clone();
  let asked_for_writer = asked.clone();
  let run = stage.send.name.clone();
  let writing = tokio::spawn(async move {
    let pane = prompt_taken(&herdr, &command).await;

    rests_on_its_check(&herdr, &record, &pane).await;
    comes_to("the round rests", || agency_server::run_waits::parked().contains(&run)).await;
    asked_for_writer.store(true, Ordering::SeqCst);
  });
  let mut watch = Stopping {
    notes: Arc::new(Mutex::new(Vec::new())),
    asked,
  };
  let noted = watch.notes.clone();
  let (ended, ()) = played(
    agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch),
    writing,
    || seen(&stage.herdr, &stage.record, &noted),
  )
  .await;

  assert!(matches!(ended, Ending::Stopped { .. }), "the resting job ends stopped: {ended:?}");
  assert!(!shelled.program.alive(), "the send's program still runs");
  assert!(shelled.shell.alive(), "the running shell was ended");

  let records = agency_server::run_groups::kept_records(&stage.ground.roots.data);
  let tasks: Vec<(i64, &str)> = records
    .iter()
    .flat_map(|(_, shells)| shells)
    .map(|shell| (shell.job, shell.task.as_str()))
    .collect();

  assert_eq!(tasks, [(41, "bcheck1")]);
}

// A job's send in a pane of its own, interrupted over a shell that still runs, is answered with that shell kept:
// its program is killed and writes no account line, so the send is priced by the status line's running total,
// waited for while the program stands.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_send_answered_in_its_own_pane_over_a_running_shell_keeps_it_and_its_price() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let mut stage = stage("price-46").await;

  drop(stage._program);

  let dir = tempfile::tempdir().unwrap();
  let shelled = Shelled::stand(dir.path(), "bcheck1", &["--session-id", &stage.send.session]);
  let hooks = dir.path().join("place");

  stage.send.seat = Seat::Own(
    herdr::Herdr::there(stage.herdr.socket.clone()),
    Some(OwnPlace {
      path: hooks.clone(),
      hooks: true,
    }),
  );

  let session = stage.send.session.clone();
  let total = move |hooks: &Path, total: f64| {
    let reading = json!({ "session_id": session, "cost": { "total_cost_usd": total } });

    record_call(hooks, "status", &reading, agency_server::now_ms(), false, None).unwrap();
  };

  total(&hooks, 1.0);

  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let command = stage.send.command.clone();
  let db = stage.ground.db.clone();
  let run = stage.send.name.clone();
  let program = shelled.program.clone();
  let writing = tokio::spawn(async move {
    let pane = prompt_taken(&herdr, &command).await;

    append(
      &record,
      &[handed("the work"), background_call(), call_started(), answer("Reading the code.")],
    );
    agency_server::queue::stops::ask_run_cut(&db, &run).await.unwrap();
    comes_to("the interrupt's key", || !herdr.keys().is_empty()).await;

    let stamp = chrono::Utc::now().to_rfc3339();

    append(
      &record,
      &[json!({ "type": "user", "timestamp": stamp,
        "message": { "role": "user", "content": "[Request interrupted by user]" } })],
    );
    herdr.agent_status(&pane, "idle");
    // The program makes its status-line call a while after the send's end.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(program.alive(), "the program is killed before its status line has priced the send");
    total(&hooks, 1.5);
  });
  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  let Ending::Answered { reply, .. } = ended else {
    panic!("the interrupted send answers: {ended:?}")
  };

  assert_eq!(reply.spend.iter().map(|row| row.cost).sum::<f64>(), 0.5, "{:?}", reply.spend);
  assert!(!shelled.program.alive(), "the send's program still runs");
  assert!(shelled.shell.alive(), "the running shell was ended");

  let records = agency_server::run_groups::kept_records(&stage.ground.roots.data);
  let tasks: Vec<&str> =
    records.iter().flat_map(|(_, shells)| shells).map(|shell| shell.task.as_str()).collect();

  assert_eq!(tasks, ["bcheck1"]);
}

// A condition the door or the stand-in comes to, waited for.
async fn comes_to(what: &str, held: impl Fn() -> bool) {
  wait::until_async(what, || std::future::ready(held().then_some(())), || None, String::new).await;
}

// Words offered to the send and typed into its program, their outcome still to be answered.
async fn pushed(
  herdr: &HerdrModel,
  run: &str,
  words: &str,
  answers: Vec<i64>,
) -> tokio::sync::oneshot::Receiver<AsideOutcome> {
  let before = herdr.prompts().len();

  comes_to("the door listens for the send's words", || aside::listens(run)).await;

  let offer = aside::offer(run, words, answers, false).expect("the door listens");

  comes_to("the words are typed into the program", || herdr.prompts().len() > before).await;
  offer.answer
}

// A word the program took off its queue as the send before it ended has no line yet when that end line is
// written: the send waits for the word's own turn and answers with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_word_taken_off_as_the_send_ends_is_answered_by_that_send() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = busy_stage("gap-58").await;
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let run = stage.send.name.clone();
  let over = Arc::new(AtomicBool::new(false));
  let ended_already = over.clone();
  let writing = tokio::spawn(async move {
    comes_to("the prompt goes into the working program", || !herdr.prompts().is_empty()).await;
    append(&record, &[handed("the work")]);

    let word = pushed(&herdr, &run, "one more thing", vec![31]).await;

    append(&record, &[queued("enqueue", "one more thing")]);
    assert_eq!(word.await.unwrap(), AsideOutcome::Delivered);
    append(&record, &[answer("First answer."), queued("dequeue", ""), send_end()]);
    herdr.agent_status(&pane, "idle");

    let looked = herdr.asked("agent.list");

    // A send that ends here stops looking, so its end is waited for as well as the looks.
    comes_to("twenty more looks or the send's end", || {
      herdr.asked("agent.list") >= looked + 20 || ended_already.load(Ordering::SeqCst)
    })
    .await;

    herdr.agent_status(&pane, "working");
    append(&record, &[handed("one more thing"), answer("Second answer."), send_end()]);
    herdr.agent_status(&pane, "idle");
  });

  let mut watch = Stopping {
    notes: notes.clone(),
    asked: Arc::new(AtomicBool::new(false)),
  };
  let put = async {
    let ended = agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch).await;

    over.store(true, Ordering::SeqCst);
    ended
  };
  let (ended, ()) = played(put, writing, || seen(&stage.herdr, &stage.record, &notes)).await;

  let Ending::Answered { reply, .. } = ended else {
    panic!("the send answers: {ended:?}")
  };

  assert_eq!(reply.text, "Second answer.");
}

// A word pushed just before the send ends is queued by the program, whose end line and stop hook can come before
// the queued line: the run stays open and the door waits for the word, so the next push goes in too.
#[tokio::test(flavor = "multi_thread")]
async fn a_word_pushed_as_the_send_ends_holds_the_run_open_until_the_record_holds_it() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let mut stage = standing_stage("push-end-46").await;
  // The wait a word the record never takes is given.
  stage.send.timings.submit = Duration::from_secs(2);
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let run = stage.send.name.clone();
  let place = Place::of(&stage.ground.roots.data, "worker-push-end-46").path;
  let writing = tokio::spawn(async move {
    let ended_at = || read_run(&place).expect("the send's run").ended_at;

    comes_to("the send's prompt goes in", || !herdr.prompts().is_empty()).await;
    herdr.agent_status(&pane, "working");
    append(&record, &[handed("the work"), answer("Reading the code first.")]);

    let mut first = pushed(&herdr, &run, "one more thing", vec![31, 32]).await;
    assert_eq!(pushed_messages(&place, &run), vec![31, 32], "the numbers are noted as the word goes in");

    append(&record, &[send_end()]);
    record_call(&place, "stop", &Value::Null, agency_server::now_ms(), false, None).unwrap();
    assert_eq!(ended_at(), None, "the stop run before the word is written down closes nothing");
    assert!(
      tokio::time::timeout(Duration::from_millis(150), &mut first).await.is_err(),
      "the door waits for the word past the send's end line"
    );

    append(&record, &[queued("enqueue", "one more thing")]);
    assert_eq!(first.await.unwrap(), AsideOutcome::Delivered);
    assert!(!pushing_file(&place).exists(), "the record holds the word");
    assert_eq!(aside::unread(&run), vec![31, 32], "the word stands queued");

    let second = pushed(&herdr, &run, "and another", vec![]).await;

    append(&record, &[queued("enqueue", "and another")]);
    assert_eq!(second.await.unwrap(), AsideOutcome::Delivered);

    let unwritten = pushed(&herdr, &run, "never written down", vec![]).await;

    assert_eq!(unwritten.await.unwrap(), AsideOutcome::Delivered);
    assert!(
      !pushing_file(&place).exists() && !handed_file(&place).exists(),
      "both marks are taken back"
    );

    append(
      &record,
      &[
        queued("dequeue", ""),
        queued("dequeue", ""),
        handed("one more thing"),
        handed("and another"),
        answer("Done, both taken in."),
        send_end(),
      ],
    );
    assert_eq!(aside::unread(&run), Vec::<i64>::new(), "the program took it off its queue");
    herdr.agent_status(&pane, "idle");
  });

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  let Ending::Answered { reply, .. } = ended else {
    panic!("the send answers: {ended:?}")
  };

  assert_eq!(reply.text, "Done, both taken in.");
}

// A prompt the program took inside work of its own, as the record writes it.
fn absorbed(words: &str) -> [Value; 2] {
  [
    queued("remove", words),
    json!({ "type": "attachment", "isSidechain": false,
      "attachment": { "type": "queued_command", "commandMode": "prompt", "prompt": words } }),
  ]
}

// A chat line's send whose standing program is already at work of its own, on a notice it handed itself.
async fn busy_stage(name: &str) -> StandingStage {
  let mut stage = standing_stage(name).await;

  stage.send.line = "chat".into();
  assert_eq!(Notices::of_line(&stage.send.line), Notices::Apart);
  append(&stage.record, &[handed(NOTICE), background_call(), call_started()]);
  stage.herdr.agent_status(&stage.pane, "working");

  stage
}

// A send put to a program at work goes in at once and so do the words offered meanwhile; what the program says
// of its own work before it takes them is no answer of the send's.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_to_a_working_program_goes_in_at_once_and_answers_with_what_follows_its_prompt() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = busy_stage("busy-47").await;
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let run = stage.send.name.clone();
  let writing = tokio::spawn(async move {
    comes_to("the prompt goes into the working program", || !herdr.prompts().is_empty()).await;
    append(&record, &[queued("enqueue", "the work"), answer("Still at my own work.")]);

    let word = pushed(&herdr, &run, "one more thing", vec![31]).await;

    append(&record, &[queued("enqueue", "one more thing")]);
    assert_eq!(word.await.unwrap(), AsideOutcome::Delivered);
    append(&record, &absorbed("the work"));
    append(&record, &absorbed("one more thing"));
    append(&record, &[answer("Both taken in."), send_end()]);
    herdr.agent_status(&pane, "idle");
  });

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  let Ending::Answered { reply, .. } = ended else {
    panic!("the send answers: {ended:?}")
  };

  assert_eq!(reply.text, "Both taken in.");
}

// A word asked to be read at once cuts short the wait between two looks and, once the program holds it queued,
// is pressed on into it; a word that asks nothing of the kind is left in the queue.
#[tokio::test(flavor = "multi_thread")]
async fn a_word_asked_to_be_read_at_once_is_pressed_on_into_the_working_program() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let mut stage = busy_stage("busy-now").await;
  // No look comes by the pace within the test: each one past the first is an offer's doing.
  stage.send.timings.poll = Duration::from_secs(3600);
  stage.herdr.writes_words_into(&stage.pane, &stage.record);
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let run = stage.send.name.clone();
  let writing = tokio::spawn(async move {
    let pressed = || {
      herdr
        .keys()
        .iter()
        .filter(|(_, keys)| keys == &["ctrl+x".to_owned(), "ctrl+s".to_owned()])
        .count()
    };

    comes_to("the prompt goes into the working program", || !herdr.prompts().is_empty()).await;
    append(&record, &absorbed("the work"));

    let typed = pushed(&herdr, &run, "typed words", vec![]).await;

    assert_eq!(typed.await.unwrap(), AsideOutcome::Delivered);
    assert_eq!(pressed(), 0, "a word asking nothing is left queued");
    append(&record, &absorbed("typed words"));

    let spoken = aside::offer(&run, "spoken words", vec![], true).expect("the door listens");

    assert_eq!(spoken.answer.await.unwrap(), AsideOutcome::Delivered);
    assert_eq!(pressed(), 1, "pressed on: {:?}", herdr.keys());

    append(
      &record,
      &[queued("dequeue", ""), handed("spoken words"), answer("All taken in."), send_end()],
    );
    herdr.agent_status(&pane, "idle");
    // One more word has the door look, and it reads the send ended. No door listening means it already has.
    let _ = aside::offer(&run, "nothing more", vec![], false);
  });

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  assert!(matches!(ended, Ending::Answered { .. }), "the send answers: {ended:?}");
}

// A live talk's prompt put behind a program waiting on a tool is pressed on into it where its words are said to their
// end and wait for an answer; never while the program writes or says a line.
#[tokio::test(flavor = "multi_thread")]
async fn a_live_talk_s_prompt_behind_a_waiting_program_is_pressed_on_into_it() {
  const PART: &str = "[chat:-100][voice][user:7][message:-1][live][time:01-01 10:00:00]: what came in?";
  const MORE: &str = "[chat:-100][voice][user:7][message:-2][live][more][time:01-01 10:00:01]: and then";
  const NOTE: &str = "[live-talk][time:01-01 10:00]: [live-talk] The working session renewed its note.";
  let call = |id: &str, name: &str, input: Value| {
    json!({ "type": "assistant", "message": { "id": "m-1", "model": "claude-sonnet-5", "role": "assistant",
      "content": [{ "type": "tool_use", "id": id, "name": name, "input": input }] } })
  };
  let looking = || call("t_open", "Bash", json!({ "command": "date" }));
  let speaking = call("t_open", "Bash", json!({ "command": "bmo use bmo/speak --json '{}'" }));
  let finished = format!("{PART}\n[live-talk] His turn is over.");
  let spoken = [
    call("t_said", "Bash", json!({ "command": "bmo use bmo/speak --json '{}'" })),
    json!({ "type": "user", "message": { "content": [
      { "type": "tool_result", "tool_use_id": "t_said", "content": "Sent." } ] } }),
  ];
  let cases = [
    ("said", finished.clone(), vec![looking()], 1),
    ("note", NOTE.to_owned(), vec![looking()], 0),
    ("more", format!("{PART}\n{MORE}"), vec![looking()], 0),
    ("speaking", finished.clone(), vec![speaking], 0),
    // A line already handed to the room is no line the program still writes.
    ("handed-over", finished.clone(), [spoken.to_vec(), vec![looking()]].concat(), 1),
    ("writing", finished, vec![], 0),
  ];

  for (name, prompt, open, presses) in cases {
    let mut stage = standing_stage_at("live--100_agent", &format!("behind-{name}")).await;

    stage.send.line = "chat".into();
    stage.send.prompt = prompt.clone();
    append(&stage.record, &[handed(NOTICE)]);
    append(&stage.record, &open);
    stage.herdr.agent_status(&stage.pane, "working");

    let herdr = stage.herdr.clone();
    let record = stage.record.clone();
    let pane = stage.pane.clone();
    let run = stage.send.name.clone();
    let writing = tokio::spawn(async move {
      comes_to("the prompt goes into the working program", || !herdr.prompts().is_empty()).await;
      append(&record, &[queued("enqueue", &prompt)]);

      // Words offered after it are taken only once the prompt is dealt with.
      let word = pushed(&herdr, &run, "one more thing", vec![]).await;

      append(&record, &[queued("enqueue", "one more thing")]);
      assert_eq!(word.await.unwrap(), AsideOutcome::Delivered);

      let pressed = herdr.keys().iter().filter(|(_, keys)| keys == &["ctrl+x", "ctrl+s"]).count();

      assert_eq!(pressed, presses, "{name}: {:?}", herdr.keys());
      append(&record, &absorbed(&prompt));
      append(&record, &absorbed("one more thing"));
      append(&record, &[answer("Both taken in."), send_end()]);
      herdr.agent_status(&pane, "idle");
    });
    let notes = Arc::new(Mutex::new(Vec::new()));
    let (ended, ()) =
      put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

    assert!(matches!(ended, Ending::Answered { .. }), "{name}: {ended:?}");
  }
}

// The program's own work can end with the prompt still queued behind it: that end closes no run and answers no
// send, and words offered then still go in.
#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_still_queued_as_the_programs_own_work_ends_holds_the_send() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = busy_stage("busy-48").await;
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let run = stage.send.name.clone();
  let place = Place::of(&stage.ground.roots.data, "worker-busy-48").path;
  let writing = tokio::spawn(async move {
    comes_to("the prompt goes into the working program", || !herdr.prompts().is_empty()).await;
    append(&record, &[queued("enqueue", "the work"), answer("My own work is done."), send_end()]);
    record_call(&place, "stop", &Value::Null, agency_server::now_ms(), false, None).unwrap();
    assert_eq!(read_run(&place).expect("the send's run").ended_at, None);
    herdr.agent_status(&pane, "idle");

    let word = pushed(&herdr, &run, "and another", vec![]).await;

    append(&record, &[queued("enqueue", "and another")]);
    assert_eq!(word.await.unwrap(), AsideOutcome::Delivered);
    herdr.agent_status(&pane, "working");
    append(&record, &[queued("dequeue", ""), queued("dequeue", ""), handed("the work")]);
    append(&record, &[handed("and another"), answer("Taken in after it."), send_end()]);
    herdr.agent_status(&pane, "idle");
  });

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  let Ending::Answered { reply, .. } = ended else {
    panic!("the send answers: {ended:?}")
  };

  assert_eq!(reply.text, "Taken in after it.");
}

// A queue emptied without the prompt being taken leaves a send nothing answers.
#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_pulled_off_the_queue_of_a_resting_program_ends_the_send_silent() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = busy_stage("busy-49").await;
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let writing = tokio::spawn(async move {
    comes_to("the prompt goes into the working program", || !herdr.prompts().is_empty()).await;
    append(&record, &[queued("enqueue", "the work"), answer("Still at my own work.")]);
    append(&record, &[queued("popAll", ""), send_end()]);
    herdr.agent_status(&pane, "idle");
  });

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  assert!(matches!(ended, Ending::Silent { .. }), "{ended:?}");
}

// "an interrupt of a job's working send cuts that send with the surface's interrupt and puts no stop's words in"
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupt_of_a_jobs_working_send_cuts_it_and_puts_no_stop_words_in() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = stage("work-cut-43").await;
  let db = stage.ground.db.clone();
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let command = stage.send.command.clone();
  let run = stage.send.name.clone();
  let writing = tokio::spawn(async move {
    let pane = prompt_taken(&herdr, &command).await;

    append(&record, &[handed("the work"), answer("Reading the code first.")]);
    cut_read(&db, &run).await;

    comes_to("the interrupt's key", || {
      herdr.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape"))
    })
    .await;

    // The program takes the key as a person's escape: the send is written interrupted and it rests.
    append(
      &record,
      &[json!({ "type": "user", "message": { "role": "user", "content": [
        { "type": "text", "text": "[Request interrupted by user]" } ] } })],
    );
    herdr.agent_status(&pane, "idle");
  });

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  assert!(
    stage.herdr.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape")),
    "the working send is cut with the surface's interrupt: {:?}",
    stage.herdr.keys()
  );
  assert_eq!(stage.herdr.prompts().len(), 1, "no stop's words go in: {:?}", stage.herdr.prompts());
  assert!(!matches!(ended, Ending::Stopped { .. }), "the send is cut, not stopped: {ended:?}");
  assert!(
    notes.lock().unwrap().iter().any(|line| line.contains("cut the working send")),
    "the cut is told to the run log: {:?}",
    notes.lock().unwrap()
  );
}

// A pane that goes away before its program stood ready ends the send vanished and marked unready, since no word of
// the send went in, which is what lets the run be put in again (docs/sessions.md, 「A program gone before it stands
// is put in again」).
#[tokio::test(flavor = "multi_thread")]
async fn a_pane_gone_before_its_program_stands_ends_the_send_unready() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = stage("unready-43").await;
  let herdr_model = stage.herdr.clone();
  let command = stage.send.command.clone();
  let ending = tokio::spawn(async move {
    let pane = door_pane(&herdr_model, &command).await;

    // herdr reads an agent in another pane, so it answers the lists, and none yet in this one, whose program is
    // still drawing itself when its pane goes away.
    herdr_model.agent_status("another-pane", "idle");
    watches_come_up(&herdr_model).await;
    herdr_model.call("pane.close", json!({ "pane_id": pane }));
  });
  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, ending).await;

  assert!(matches!(ended, Ending::Vanished { unready: true, .. }), "{ended:?}");
  assert!(stage.herdr.prompts().is_empty(), "no word of the send went in");
}

// The paths a command names that stand nowhere are its folder and each absolute word of it, or the path after a
// word's `=`, each once; a word that names no path is no path.
#[test]
fn the_paths_a_command_names_that_stand_nowhere_are_its_folder_and_its_absolute_words() {
  let here = tempfile::tempdir().unwrap();
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let kept = here.path().join("kept.json");

  std::fs::write(&kept, "{}").unwrap();

  let gone = at(&here.path().join("gone.json"));
  let command = vec![
    "claude".to_owned(),
    "--settings".to_owned(),
    at(&kept),
    "--mcp-config".to_owned(),
    gone.clone(),
    format!("--plugin-dir={gone}"),
    "--model".to_owned(),
    "a-model".to_owned(),
  ];

  assert_eq!(missing_paths(&command, &at(here.path())), vec![gone.clone()]);

  let no_folder = at(&here.path().join("no-folder"));

  assert_eq!(missing_paths(&command, &no_folder), [no_folder.clone(), gone]);
}

// A pane gone before its program stands, whose command names a file that stands nowhere, says that path with its
// screen, so the ending names a missing file where one is its cause.
#[tokio::test(flavor = "multi_thread")]
async fn a_pane_gone_before_its_program_stands_says_the_paths_its_command_names_that_stand_nowhere() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let mut stage = stage("unready-44").await;
  let gone = format!("{}/no-such-place/settings.json", stage.send.cwd);

  stage.send.command.extend(["--settings".to_owned(), gone.clone()]);

  let herdr_model = stage.herdr.clone();
  let command = stage.send.command.clone();
  let ending = tokio::spawn(async move {
    let pane = door_pane(&herdr_model, &command).await;

    herdr_model.agent_status("another-pane", "idle");
    watches_come_up(&herdr_model).await;
    herdr_model.call("pane.close", json!({ "pane_id": pane }));
  });
  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, ending).await;

  assert!(matches!(ended, Ending::Vanished { unready: true, .. }), "{ended:?}");

  let said = notes.lock().unwrap().join("\n");

  assert!(said.contains(&format!("stand nowhere: {gone}.")), "{said}");
}

// The full window as Claude Code leaves it: its error in the answer's place, the notice of a task it took
// up after it, and no closing line at all — the program stands at its own choice of what to do next.
fn limit_error() -> Value {
  json!({ "type": "assistant", "isApiErrorMessage": true, "error": "rate_limit", "apiErrorStatus": 429,
    "message": { "id": "e-1", "model": "<synthetic>", "role": "assistant",
      "content": [{ "type": "text", "text": "You've hit your weekly limit · resets Oct 16, 6am (Asia/Seoul)" }] } })
}

fn taken_notice() -> Value {
  json!({ "type": "user", "message": { "role": "user", "content": NOTICE } })
}

fn failure_hook() -> Value {
  json!({
    "hook_event_name": "StopFailure",
    "error": "rate_limit",
    "last_assistant_message": "You've hit your weekly limit · resets Oct 16, 6am (Asia/Seoul)",
  })
}

// A job's send in a pane of its own ends on the failure its hooks place reported, whatever its record
// still lacks and however herdr still reads the pane: the StopFailure stands in the apart place's
// hooks.jsonl, not a standing place's, and the door reads it from there — without it the working pane
// would be waited on for ever. On an account that runs by its token, the reading the program makes after that
// end is waited for, and its full window kept.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_send_in_its_own_pane_fails_on_the_hook_of_its_hooks_place() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let mut stage = stage("limit-45").await;
  let hooks = tempfile::tempdir().unwrap();

  stage.send.seat = Seat::Own(
    herdr::Herdr::there(stage.herdr.socket.clone()),
    Some(OwnPlace {
      path: hooks.path().to_path_buf(),
      hooks: true,
    }),
  );

  let config = stage.send.env["CLAUDE_CONFIG_DIR"].clone();
  let db = stage.ground.db.clone();

  store::run(&db, r#"DELETE FROM "claude_accounts""#, vec![]).await.unwrap();
  store::run(
    &db,
    r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "needs_login_at")
       VALUES ('carried', 'carried', 1, 1, 'directory', $1, 0, 1)"#,
    vec![config.clone().into()],
  )
  .await
  .unwrap();

  let token = accounts(&db).await.unwrap()[0].node_token_file(&stage.ground.roots.data).unwrap();

  std::fs::create_dir_all(token.parent().unwrap()).unwrap();
  std::fs::write(token, "node-token").unwrap();

  let login = ProgramLogin {
    config_dir: config,
    token: None,
    node: None,
    account: None,
  };
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let command = stage.send.command.clone();
  let session = stage.send.session.clone();
  let hooks_path = hooks.path().to_path_buf();
  let writing = tokio::spawn(async move {
    prompt_taken(&herdr, &command).await;

    append(&record, &[handed("the work"), limit_error(), taken_notice()]);

    // The program's hook reported the failed request into the place its hooks write into, and the notice
    // the program handed itself came after it: the submit of a notice bounds nothing.
    record_call(&hooks_path, FAILURE_KIND, &failure_hook(), agency_server::now_ms(), false, None).unwrap();
    record_call(
      &hooks_path,
      "submit",
      &json!({ "prompt": NOTICE, "session_id": session }),
      agency_server::now_ms(),
      false,
      None,
    )
    .unwrap();

    // The program makes its status-line call a while after the send's end.
    tokio::time::sleep(Duration::from_millis(500)).await;

    let reading =
      json!({ "session_id": session, "rate_limits": { "seven_day": { "used_percentage": 100 } } });

    record_call(&hooks_path, "status", &reading, agency_server::now_ms(), false, Some(&login)).unwrap();
  });

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;
  let slot = usage_windows::Slot {
    mode: "claude-code",
    account: "carried",
  };
  let kept = stage.ground.windows.read(slot).await.unwrap().windows;

  assert_eq!(kept.iter().map(|kept| kept.window.utilization).collect::<Vec<_>>(), [1.0]);

  let Ending::Errored { error, kind } = ended else {
    panic!("the send ends on the failure its own place reported, not {ended:?}");
  };

  assert_eq!(kind.as_deref(), Some("rate_limit"));
  assert!(error.contains("weekly limit"), "the program's own words stand: {error}");
  assert_eq!(stage.herdr.prompts().len(), 1, "only the send's own prompt went in");
}

// An answered send in a pane of its own on a token account, its program's one status reading made `after` the
// send's end where one is given: the windows kept.
async fn answered_on_a_token(name: &str, after: Option<Duration>) -> Vec<f64> {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let mut stage = stage(name).await;
  // The longer bound on a reading is set past the test's own, so only the short one lets an answer through.
  stage.ground = stage.ground.with_status_after(Duration::from_secs(3600));
  let place = tempfile::tempdir().unwrap();
  let file = place.path().join("held.token");
  let db = stage.ground.db.clone();

  std::fs::write(&file, "made-up-token\n").unwrap();
  store::run(&db, r#"DELETE FROM "claude_accounts""#, vec![]).await.unwrap();
  store::run(
    &db,
    r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at")
       VALUES ('held', 'held', 1, 1, 'token', $1, 0)"#,
    vec![file.to_str().unwrap().into()],
  )
  .await
  .unwrap();
  stage.send.env.insert("CLAUDE_CODE_OAUTH_TOKEN".into(), "made-up-token".into());
  stage.send.seat = Seat::Own(
    herdr::Herdr::there(stage.herdr.socket.clone()),
    Some(OwnPlace {
      path: place.path().to_path_buf(),
      hooks: false,
    }),
  );

  let login = program_login(&place.path().join("config"), &stage.send.env);
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let command = stage.send.command.clone();
  let session = stage.send.session.clone();
  let path = place.path().to_path_buf();
  let writing = tokio::spawn(async move {
    let pane = prompt_taken(&herdr, &command).await;

    herdr.agent_status(&pane, "working");
    append(&record, &[handed("the work"), answer("Done."), send_end()].map(stamped));

    herdr.agent_status(&pane, "idle");

    if let Some(after) = after {
      tokio::time::sleep(after).await;

      let reading =
        json!({ "session_id": session, "rate_limits": { "seven_day": { "used_percentage": 30 } } });

      record_call(&path, "status", &reading, agency_server::now_ms(), false, Some(&login)).unwrap();
    }
  });

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;
  let slot = usage_windows::Slot {
    mode: "claude-code",
    account: "held",
  };
  let kept = stage.ground.windows.read(slot).await.unwrap().windows;

  assert!(matches!(ended, Ending::Answered { .. }), "{ended:?}");

  kept.iter().map(|kept| kept.window.utilization).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answered_send_on_a_token_account_keeps_a_reading_made_after_its_answer() {
  let kept = answered_on_a_token("token-47", Some(Duration::from_millis(500))).await;

  assert_eq!(kept, [0.3]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_on_a_token_account_is_not_held_for_long_by_a_reading_that_never_comes() {
  assert!(RESIDENT_RUN.apart_reading_ms < RESIDENT_RUN.status_after_ms / 2);

  let kept = answered_on_a_token("token-48", None).await;

  assert!(kept.is_empty());
}

// The limit menu on a standing program: the send ends errored on the failure its place reported, past the
// notice's submit that followed it, and the menu is closed with the surface's interrupt so the next send's
// words find the input box and not one of its answers.
#[tokio::test(flavor = "multi_thread")]
async fn a_standing_send_ended_on_the_limit_menu_is_errored_and_the_menu_closed() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = standing_stage("limit-menu-46").await;
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let session = stage.send.session.clone();
  let place = Place::of(&stage.ground.roots.data, "worker-limit-menu-46");
  let writing = {
    let herdr = herdr.clone();
    let record = record.clone();
    let pane = pane.clone();
    let place = place.path.clone();

    tokio::spawn(async move {
      comes_to("the send's prompt goes in", || !herdr.prompts().is_empty()).await;

      herdr.agent_status(&pane, "working");
      append(&record, &[handed("the work"), limit_error(), taken_notice()]);
      record_call(&place, FAILURE_KIND, &failure_hook(), agency_server::now_ms(), false, None).unwrap();
      record_call(
        &place,
        "submit",
        &json!({ "prompt": NOTICE, "session_id": session }),
        agency_server::now_ms(),
        false,
        None,
      )
      .unwrap();

      // The program at rest on its error, standing at the menu of what to do next: herdr reads the
      // question it asks.
      herdr.agent_status(&pane, "blocked");
    })
  };

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  let Ending::Errored { error, kind } = ended else {
    panic!("the send ends on the failure its place reported, not {ended:?}");
  };

  assert_eq!(kind.as_deref(), Some("rate_limit"));
  assert!(error.contains("weekly limit"), "the program's own words stand: {error}");
  assert!(
    stage.herdr.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape")),
    "the menu is closed with the surface's interrupt: {:?}",
    stage.herdr.keys()
  );
  assert_eq!(stage.herdr.prompts().len(), 1, "no wake words go into the resting program");
}

// The same menu where the program reported no failure at all: the record's own error line, standing under
// the notice it took up after it, says the send is over — and the wait must not sit on a closing line the
// program will never write.
#[tokio::test(flavor = "multi_thread")]
async fn a_standing_send_resting_on_its_record_error_ends_errored_without_the_hook() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = standing_stage("limit-menu-47").await;
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let pane = stage.pane.clone();
  let writing = {
    let herdr = herdr.clone();
    let record = record.clone();
    let pane = pane.clone();

    tokio::spawn(async move {
      comes_to("the send's prompt goes in", || !herdr.prompts().is_empty()).await;

      herdr.agent_status(&pane, "working");
      append(&record, &[handed("the work"), limit_error(), taken_notice()]);

      // The program at rest on its error, standing at the menu of what to do next.
      herdr.agent_status(&pane, "blocked");
    })
  };

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  let Ending::Errored { error, kind } = ended else {
    panic!("the send ends on the error its record rests on, not {ended:?}");
  };

  assert_eq!(kind.as_deref(), Some("rate_limit"));
  assert!(error.contains("weekly limit"), "the program's own words stand: {error}");
  assert!(
    stage.herdr.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape")),
    "the menu is closed with the surface's interrupt: {:?}",
    stage.herdr.keys()
  );
  assert_eq!(stage.herdr.prompts().len(), 1, "no wake words go into the resting program");
}

// The round wait goes on past the first send over a check left in the background, and the notice it wakes on
// opens a second send that meets the full window: the menu is closed there too.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_the_rounds_notice_opened_ending_at_the_limit_menu_closes_it() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = standing_stage("limit-rest-48").await;
  let (herdr, record, pane) = (stage.herdr.clone(), stage.record.clone(), stage.pane.clone());
  let run = stage.send.name.clone();
  let writing = tokio::spawn(async move {
    comes_to("the prompt goes in", || !herdr.prompts().is_empty()).await;
    herdr.agent_status(&pane, "working");
    rests_on_its_check(&herdr, &record, &pane).await;
    comes_to("the door rests on the round's check", || {
      agency_server::run_waits::parked().contains(&run)
    })
    .await;
    herdr.agent_status(&pane, "working");
    append(&record, &[taken_notice(), limit_error()]);
    herdr.agent_status(&pane, "blocked");
  });

  let (ended, ()) =
    put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

  let Ending::Errored { kind, .. } = ended else {
    panic!("the round ends on the limit its second send met, not {ended:?}");
  };

  assert_eq!(kind.as_deref(), Some("rate_limit"));
  assert_eq!(stage.herdr.keys(), vec![(stage.pane.clone(), vec!["escape".to_owned()])]);
  assert_eq!(stage.herdr.prompts().len(), 1, "no words go into the menu");
}

// The watch of a job held to a clock whose stall span is the test's own: it keeps each stall and move told.
struct Stalls {
  told: Arc<Mutex<Vec<StallChange>>>,
  asked: Arc<AtomicBool>,
}

impl Watch for Stalls {
  async fn note(&mut self, _text: &str) {}

  fn stopping(&mut self) -> bool {
    self.asked.load(Ordering::SeqCst)
  }

  fn job(&self) -> Option<i64> {
    Some(41)
  }

  fn cuts_on_stop(&self) -> bool {
    true
  }

  fn tool_clock(&self) -> Option<ToolClock> {
    Some(ToolClock {
      look_ms: 40,
      stall_ms: i64::MAX / 4,
      stop_stall_ms: i64::MAX / 4,
      ..ToolClock::from(&TOOL_CLOCK.call)
    })
  }

  fn stall_clock(&self) -> StallClock {
    StallClock {
      after_ms: 1_500,
      ..StallClock::policy()
    }
  }

  fn stalled(&mut self, change: &StallChange) -> impl Future<Output = ()> + Send {
    self.told.lock().unwrap().push(change.clone());

    async {}
  }
}

// A round left standing at a question of the program's own, with no error to end it on: whoever ordered the work
// is told once that it stalled, and nothing is typed into the program.
#[tokio::test(flavor = "multi_thread")]
async fn a_round_standing_blocked_is_told_as_stalled_once_and_typed_into_by_nothing() {
  let told = Arc::new(Mutex::new(Vec::new()));
  let asked = Arc::new(AtomicBool::new(false));
  let stage = standing_stage("blocked-49").await;
  let (herdr, record, pane) = (stage.herdr.clone(), stage.record.clone(), stage.pane.clone());
  let (seen_told, stop) = (told.clone(), asked.clone());
  let writing = tokio::spawn(async move {
    comes_to("the prompt goes in", || !herdr.prompts().is_empty()).await;
    herdr.agent_status(&pane, "working");
    rests_on_its_check(&herdr, &record, &pane).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    herdr.agent_status(&pane, "blocked");
    comes_to("the stall is told", || !seen_told.lock().unwrap().is_empty()).await;
    // Many looks past the telling, for a second one to come.
    tokio::time::sleep(Duration::from_millis(500)).await;
    stop.store(true, Ordering::SeqCst);
  });
  let mut watch = Stalls {
    told: told.clone(),
    asked,
  };

  played(
    agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch),
    writing,
    || seen(&stage.herdr, &stage.record, &told),
  )
  .await;

  assert_eq!(told.lock().unwrap().len(), 1, "one stall is told");
  assert!(stage.herdr.keys().is_empty(), "no key is typed: {:?}", stage.herdr.keys());
  assert_eq!(stage.herdr.prompts().len(), 1, "no words go into the program");
}

// The send's last lines land after the door has left its watch of the working program: the move they make is told
// all the same, so a stall told is withdrawn. The program starts no process as it stands, so none of its own
// moves the send.
#[tokio::test(flavor = "multi_thread")]
async fn a_stalled_send_whose_result_answer_and_end_land_together_is_told_as_moving_again() {
  let told = Arc::new(Mutex::new(Vec::new()));
  let stage = standing_stage_running("worker-stall-ends-50", "stall-ends-50", "sleep 600; :").await;
  let (herdr, record, pane) = (stage.herdr.clone(), stage.record.clone(), stage.pane.clone());
  let seen = told.clone();
  let writing = tokio::spawn(async move {
    comes_to("the prompt goes in", || !herdr.prompts().is_empty()).await;
    herdr.agent_status(&pane, "working");
    append(
      &record,
      &[
        handed("the work"),
        json!({ "type": "assistant", "message": { "content": [
          { "type": "tool_use", "id": "t_run", "name": "Bash", "input": { "command": "bmo check" } } ] } }),
      ],
    );
    comes_to("the stall is told", || !seen.lock().unwrap().is_empty()).await;
    herdr.agent_status(&pane, "idle");
    // Many looks for the door to read the rest and wait for the send's end.
    tokio::time::sleep(Duration::from_millis(500)).await;
    append(
      &record,
      &[
        json!({ "type": "user", "message": { "content": [
          { "type": "tool_result", "tool_use_id": "t_run", "content": "passed" } ] } }),
        answer("The check passed."),
        send_end(),
      ],
    );
  });
  let mut watch = Stalls {
    told: told.clone(),
    asked: Arc::new(AtomicBool::new(false)),
  };

  tokio::time::timeout(
    Duration::from_secs(30),
    agency_server::door::resident::put(&stage.ground, &stage.send, &mut watch),
  )
  .await
  .expect("the send ends within its bound")
  .expect("the send is put in and ended");
  writing.await.unwrap();

  let told = told.lock().unwrap();

  assert!(matches!(told[..], [StallChange::Stalled(_), StallChange::Resumed]), "{told:?}");
}

// A program a notice woke while the round rests runs commands of its own: they are read as the working send's
// are, so the wait names them.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_of_a_woken_program_is_read_while_the_round_waits() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let stage = stage("rest-woken-48").await;
  let herdr = stage.herdr.clone();
  let record = stage.record.clone();
  let command = stage.send.command.clone();
  let run = stage.send.name.clone();
  let writing = tokio::spawn(async move {
    let pane = prompt_taken(&herdr, &command).await;

    rests_on_its_check(&herdr, &record, &pane).await;
    comes_to("the round rests", || agency_server::run_waits::parked().contains(&run)).await;

    herdr.agent_status(&pane, "working");
    append(
      &record,
      &[
        queued("enqueue", NOTICE),
        handed(NOTICE),
        queued("remove", NOTICE),
        json!({ "type": "assistant", "timestamp": "2026-01-01T00:00:00Z", "message": {
          "content": [{ "type": "tool_use", "id": "t_read", "name": "Bash",
                        "input": { "command": "cat the-log" } }] } }),
      ],
    );
    comes_to("the woken program's command is read", || {
      agency_server::run_waits::command_run(&run).is_some()
    })
    .await;

    append(
      &record,
      &[json!({ "type": "user", "message": { "content": [
        { "type": "tool_result", "tool_use_id": "t_read", "content": "passed" } ] } })],
    );
    comes_to("the answered command is let go", || {
      agency_server::run_waits::command_run(&run).is_none()
    })
    .await;

    append(&record, &[answer("The check passed."), send_end()]);
    herdr.agent_status(&pane, "idle");
  });

  put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;
}
