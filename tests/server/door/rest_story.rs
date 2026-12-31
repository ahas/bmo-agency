//! One resting job of a scratch agency, carried through the three moments this work is for, on one send of one
//! program with one real command running in its own background: the word said to the job goes into the program
//! while it rests and while that command still lives, the command gone silent and idle is handed to its orderer's
//! ask road as the background command it is, with the log its output really reaches, and a stop asked there wakes
//! one send of its own whose answer is the handoff (docs/agent-control.md, 「Words for a running job」, 「A command
//! the round rests on is held to the same clock」, docs/sessions.md, 「The handoff a job's session leaves」).
//!
//! The three moments are read in the order they come, on one job, over the door that carries its send. Each is
//! tested on its own besides (`job_word_rest` and `door::resident` for the word, `door::tool_clock` for the resting
//! command, `door::stop_rest` for the stop), and this file is the one reading that they hold together on a round
//! that rests: a word reaching a program idle because it waits, its wait named to whoever is asked about it, and
//! the stop still finding a send that reads it.
//!
//! Nothing here waits on the policy's minutes: the send's watch hands the clock its own numbers the way a job's
//! watch hands the policy's, so the silent window is a few hundred milliseconds of the machine's real clock.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agency_server::door::execution::Identity;
use agency_server::door::looks::GoneConfirm;
use agency_server::door::resident::{AsideOutcome, Ending, ResidentRun, Seat, Timings, Watch, put};
use agency_server::door::stall::StallClock;
use agency_server::door::stand::Interrupt;
use agency_server::door::tool_clock::{
  CallVerdict, RestCall, RestClock, SilentCall, SilentClock, ToolClock, task_processes,
};
use agency_server::places::Ground;
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use policy::run_stop::RUN_STOP;
use policy::tool_clock::TOOL_CLOCK;
use serde_json::{Value, json};

use crate::support::common;
use crate::support::common::Scratch;
use crate::support::common::herdr::HerdrModel;

/// The word said to the job while it rests on its run.
const WORDS: &str = "stop the long run and finish with what you have";
/// The answer the send the stop's words opened writes.
const HANDOFF: &str = "HANDOFF: the run is stopped; the change is committed, two tests were left open.";
/// The answer the round holds from before the stop's words, which is never its handoff.
const BEFORE: &str = "The suite runs in the background; I rest on its notice.";
/// The line the resting command writes once, before it goes silent for good.
const WRITTEN: &str = "waiting for the console to answer";
/// The task the program runs its background command under.
const TASK: &str = "bsilent";

// A program of the test's own, in a process group of its own, so every process it started goes with it.
struct Program {
  child: Child,
  pid: i32,
}

impl Program {
  fn spawn(args: &[&str]) -> Self {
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

// A session id of this test's own: the door finds a send's program by the session its command line carries.
fn own_session(name: &str) -> String {
  format!("{name}-{}-{}", std::process::id(), agency_server::now_ms())
}

fn append(path: &Path, lines: &[Value]) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();

  let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();

  for line in lines {
    writeln!(file, "{line}").unwrap();
  }
}

fn stamp(at: i64) -> String {
  chrono::DateTime::from_timestamp_millis(at).unwrap().to_rfc3339()
}

fn handed(words: &str, at: i64) -> Value {
  json!({ "type": "user", "timestamp": stamp(at), "message": { "role": "user", "content": words } })
}

fn answer(words: &str, at: i64) -> Value {
  json!({ "type": "assistant", "timestamp": stamp(at), "message": {
    "id": "m-1", "model": "claude-sonnet-5", "role": "assistant",
    "content": [{ "type": "text", "text": words }],
    "usage": { "input_tokens": 10, "output_tokens": 2 },
  }})
}

fn send_end(at: i64) -> Value {
  json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(at) })
}

// The command the send leaves running in its own background, and the answer that call came back with: the task
// it names, and the output file named with it, are what the round's reading looks for in the program's tree.
fn background(at: i64, output: &str) -> Vec<Value> {
  let launched =
    format!("Command running in background with ID: {TASK}. Output is being written to: {output}.");

  vec![
    json!({ "type": "assistant", "timestamp": stamp(at), "message": { "id": "m-0", "model": "claude-sonnet-5",
      "role": "assistant",
      "content": [{ "type": "tool_use", "id": "t_bg", "name": "Bash",
                    "input": { "command": "bmo-testbed cargo test --workspace",
                               "run_in_background": true } }] } }),
    // The answer that call came back with, as the program writes it: a tool result naming the call it answers,
    // for it is by that pairing the round's reading knows the shell it left running.
    json!({ "type": "user", "timestamp": stamp(at + 1), "message": { "role": "user",
            "content": [{ "type": "tool_result", "tool_use_id": "t_bg", "content": launched }] } }),
  ]
}

/// What the door's send watch was told, in the order it came.
#[derive(Default)]
struct Told {
  /// The words the door took from this watch, each with what became of them.
  given: Vec<(String, String)>,
  /// Each command the clock found gone silent and idle, as it reached the caller's ask road.
  asks: Vec<SilentCall>,
  /// The lines the door said for the run log.
  notes: Vec<String>,
}

/// The watch of a job's send: it hands the clock its own numbers, owes the run one word from the moment its
/// round reads as resting, keeps every ask and note the door hands it, and asks for the stop once the test
/// raises the mark.
struct Resting {
  told: Arc<Mutex<Told>>,
  /// The words still owed to the run; a word stays owed until a look took it in.
  owed: Arc<Mutex<Vec<String>>>,
  resting: Arc<AtomicBool>,
  stopping: Arc<AtomicBool>,
  /// When each moment of the rest came, as the watch or the program living it saw it.
  marks: Arc<Mutex<Vec<(String, i64)>>>,
  clock: ToolClock,
}

impl Watch for Resting {
  fn note(&mut self, text: &str) -> impl Future<Output = ()> + Send {
    let told = self.told.clone();
    let text = text.to_owned();

    async move { told.lock().unwrap().notes.push(text) }
  }

  // The word owed to the run, offered from the moment its round reads as resting on its own background work.
  fn words(&mut self) -> impl Future<Output = Option<String>> + Send {
    let told = self.told.clone();
    let owed = self.owed.clone();
    let resting = self.resting.clone();

    async move {
      if !resting.load(Ordering::SeqCst) {
        return None;
      }

      let word = owed.lock().unwrap().first().cloned()?;
      let mut told = told.lock().unwrap();

      if told.given.last().is_none_or(|(given, _)| *given != word) {
        told.given.push((word.clone(), "offered".to_owned()));
      }

      Some(word)
    }
  }

  // What became of the word this watch last offered: taken in, or left owed for the next look that can take it.
  fn said(&mut self, outcome: AsideOutcome) -> impl Future<Output = ()> + Send {
    let told = self.told.clone();
    let owed = self.owed.clone();
    let marks = self.marks.clone();

    async move {
      let mut told = told.lock().unwrap();
      let Some(given) = told.given.last_mut() else { return };

      given.1 = format!("{outcome:?}");

      if matches!(outcome, AsideOutcome::Delivered) {
        owed.lock().unwrap().remove(0);
        marks.lock().unwrap().push(("word".to_owned(), agency_server::now_ms()));
      }
    }
  }

  // The ask road: every command the clock finds silent and idle is kept here as it reached it, with all the
  // facts it carries. The run is left to go on, which is what a reader weighing only the facts answers with.
  fn silent_call(&mut self, call: &SilentCall) -> impl Future<Output = CallVerdict> + Send {
    let told = self.told.clone();
    let marks = self.marks.clone();
    let one = call.clone();

    async move {
      marks.lock().unwrap().push(("ask".to_owned(), agency_server::now_ms()));
      told.lock().unwrap().asks.push(one);

      CallVerdict::NotAsked
    }
  }

  fn stopping(&mut self) -> bool {
    self.stopping.load(Ordering::SeqCst)
  }

  fn tool_clock(&self) -> Option<ToolClock> {
    Some(self.clock.clone())
  }

  // The round's stall is no part of this story: its span stands past the test, so only the silent command is
  // ever told.
  fn stall_clock(&self) -> StallClock {
    Self::stall()
  }
}

impl Resting {
  fn stall() -> StallClock {
    StallClock {
      after_ms: i64::MAX / 4,
      end_at_rest_ms: i64::MAX / 4,
      end_working_ms: i64::MAX / 4,
      idle_cpu_percent: 30,
      recent: 16,
      lines: 5,
      chars: 300,
    }
  }
}

// The same clock a job's send is held to, with only its spans the test's own: the silent window is a few hundred
// milliseconds, and nothing is ever cut for a stall.
fn resting_clock() -> ToolClock {
  let base = ToolClock::from(&TOOL_CLOCK.call);

  ToolClock {
    min_ms: 0,
    stall_ms: i64::MAX / 4,
    look_ms: 40,
    stop_stall_ms: i64::MAX / 4,
    stop_bound_ms: 60_000,
    silent: SilentClock {
      window_ms: 400,
      ..base.silent.clone()
    },
    ..base
  }
}

// Waited on until `seen` says the moment came, for as long as a slow machine may take and no longer.
async fn until(label: &str, mut seen: impl FnMut() -> bool) {
  for _ in 0..1_500 {
    if seen() {
      return;
    }

    tokio::time::sleep(Duration::from_millis(20)).await;
  }

  panic!("{label}");
}

// The words put into the pane that read as the ones awaited. What the door pushes at rest comes to the same
// socket as the send's own prompt, so a count of pushes says nothing of which words arrived: the words say it.
async fn until_said(herdr: &HerdrModel, mut awaited: impl FnMut(&str) -> bool) -> String {
  for _ in 0..1_500 {
    if let Some((_, text)) = herdr.prompts().into_iter().find(|(_, said)| awaited(said)) {
      return text;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  panic!("the awaited words were never put into the pane")
}

// A command the rest was handed, and a record whose one answer was given `idle_minutes` before `now`.
fn waited(task: &str) -> Vec<RestCall> {
  vec![RestCall {
    task: task.to_owned(),
    command: "cargo test".to_owned(),
    description: None,
    started_at: None,
  }]
}

fn idle_since(now: i64, idle_minutes: i64) -> Vec<Value> {
  let mut last = answer("Waiting on the run.", now - idle_minutes * 60_000);

  last["requestId"] = json!("req-1");

  vec![last, send_end(now)]
}

#[test]
fn a_rest_is_put_a_line_only_as_its_cache_is_about_to_cool_and_only_so_often() {
  let now = agency_server::now_ms();
  let stall = Resting::stall();
  let mut rest = RestClock::taken_up(resting_clock(), stall.clone());
  let calls = waited(TASK);
  let mut put = |calls: &[RestCall], idle: i64, at: i64| {
    rest.keep_warm("claude-code", calls, &idle_since(at, idle), at).is_some()
  };

  assert!(!put(&calls, 54, now), "not yet due");
  assert!(!put(&calls, 61, now), "already cooled");
  assert!(!put(&[], 56, now), "no command runs");
  assert!(put(&calls, 56, now));
  assert!(!put(&calls, 56, now), "the same answer is followed once");

  for round in 1..i64::from(TOOL_CLOCK.round.keep_warm_times) {
    assert!(put(&calls, 56, now + round * 3_600_000), "round {round}");
  }

  assert!(!put(&calls, 56, now + 10 * 3_600_000), "the rest has had its count");
  assert!(
    put(&waited("another"), 56, now + 11 * 3_600_000),
    "a rest on other commands counts anew"
  );
  assert!(
    rest.keep_warm("deepseek", &calls, &idle_since(now, 56), now).is_none(),
    "a provider declaring no lifetime"
  );
}

#[tokio::test]
async fn a_command_with_no_process_left_is_not_one_a_rest_is_kept_warm_for() {
  let mut rest = RestClock::taken_up(resting_clock(), Resting::stall());
  let calls = waited("gone");
  let program = i32::try_from(std::process::id()).unwrap();

  rest.look("job-41", program, &calls, false, agency_server::now_ms()).await;

  assert!(rest.standing(&calls).is_empty());
}

// The parts the program the pane plays is handed.
struct ProgramParts {
  herdr: HerdrModel,
  record: PathBuf,
  command: Vec<String>,
  resting: Arc<AtomicBool>,
  output: PathBuf,
  told: Arc<Mutex<Told>>,
  stopping: Arc<AtomicBool>,
  marks: Arc<Mutex<Vec<(String, i64)>>>,
}

// The program the pane plays: the prompt taken, the command moved to its own background, the send ended, and
// the program at rest on that command's notice. Then its send on the word said to it, then the send the stop's
// words open, which is where it writes its handoff.
async fn program_plays(parts: ProgramParts) -> String {
  let ProgramParts {
    herdr: herdr_for_writer,
    record: record_for_writer,
    command: command_for_writer,
    resting: resting_for_writer,
    output: output_for_writer,
    told: told_for_writer,
    stopping: stopping_for_writer,
    marks: marks_for_writer,
  } = parts;

  let mut pane = None;

  for _ in 0..1_500 {
    pane = herdr_for_writer
      .panes()
      .into_iter()
      .find(|pane| pane.command.as_ref() == Some(&command_for_writer))
      .map(|pane| pane.id);

    if pane.is_some() {
      break;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  let pane = pane.expect("the door's pane");

  // The program waits at its input box for the send's words: a pane read as working keeps them on the line.
  herdr_for_writer.agent_status(&pane, "idle");

  for _ in 0..1_500 {
    if !herdr_for_writer.prompts().is_empty() {
      break;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  herdr_for_writer.agent_status(&pane, "working");

  // The send the door's prompt opened, read back a moment: the call that moved its command to the background
  // stands a second before the rest of it, as a send's lines stand behind the call that opened the rest.
  let began = agency_server::now_ms();

  append(&record_for_writer, &[handed("the work", began + 1_000)]);
  append(&record_for_writer, &background(began, &output_for_writer.to_string_lossy()));
  // The send's last answer stands five minutes short of its cache lifetime, so the rest is due its one line.
  let mut before = answer(BEFORE, began - 56 * 60_000);

  before["requestId"] = json!("req-1");
  append(&record_for_writer, &[before, send_end(began + 1_002)]);
  herdr_for_writer.agent_status(&pane, "idle");
  resting_for_writer.store(true, Ordering::SeqCst);

  // The word said to the resting job, read as a send of its own.
  let word = until_said(&herdr_for_writer, |said| said == WORDS).await;

  herdr_for_writer.agent_status(&pane, "working");
  append(
    &record_for_writer,
    &[
      handed(&word, began + 2_000),
      answer("Stopping it now.", began + 2_001),
      send_end(began + 2_002),
    ],
  );
  herdr_for_writer.agent_status(&pane, "idle");

  // The silent run has been told to the ask road before the stop is asked: the order of the three moments is
  // the story, and the stop comes from this program, since the door's wait holds the test's own thread.
  for _ in 0..1_500 {
    if !told_for_writer.lock().unwrap().asks.is_empty() {
      break;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  stopping_for_writer.store(true, Ordering::SeqCst);
  marks_for_writer.lock().unwrap().push(("stop".to_owned(), agency_server::now_ms()));

  // The stop's words, read as the send that ends the round with its handoff.
  let stop = until_said(&herdr_for_writer, |said| said.contains(RUN_STOP.instruction.as_str())).await;
  let ended = agency_server::now_ms();

  append(
    &record_for_writer,
    &[handed(&stop, ended), answer(HANDOFF, ended + 1), send_end(ended + 2)],
  );
  herdr_for_writer.agent_status(&pane, "idle");

  stop
}

async fn a_word_said_at_rest_goes_in(
  told: &Arc<Mutex<Told>>,
  marks: &Arc<Mutex<Vec<(String, i64)>>>,
  began: i64,
  program: i32,
) -> i64 {
  // 1. The word said while the program rested went into it then, with the command it waits on still alive: the
  // word that asks a job to stop a run reaches the job before that run ends.
  until("the word went into the resting program", || {
    told
      .lock()
      .unwrap()
      .given
      .iter()
      .any(|(word, outcome)| word == WORDS && outcome == "Delivered")
  })
  .await;

  let given_at = moment(marks, "word") - began;
  let alive = !task_processes(program, &[TASK.to_owned()]).is_empty();
  let (given, _, _) = heard(told);

  println!("EVIDENCE 1: the word went in {given_at}ms into the send, its run still on: {alive}");
  assert!(alive, "the round goes on counting its background work as the word goes in");
  assert_eq!(given.len(), 1, "the word is taken once: {given:?}");
  assert_eq!(given[0].1, "Delivered", "the look took it in: {given:?}");

  given_at
}

async fn the_silent_command_is_asked_about(
  told: &Arc<Mutex<Told>>,
  marks: &Arc<Mutex<Vec<(String, i64)>>>,
  began: i64,
) -> i64 {
  // 2. The command the round rests on came to the caller's ask road named as one, with the log its output really
  // reaches: the file its own tree writes, holding the line it wrote before it went silent.
  until("the silent background command was handed to the ask road", || {
    !told.lock().unwrap().asks.is_empty()
  })
  .await;

  let asked_at = moment(marks, "ask") - began;
  let (_, asks, _) = heard(told);
  let ask = asks.first().cloned().expect("the ask the resting round handed over");
  let log = ask
    .log
    .clone()
    .unwrap_or_else(|| panic!("the ask carries the log its run writes: {ask:?}"));

  println!(
    "EVIDENCE 2: {asked_at}ms in, the ask named {} as the resting background command; its log {} last grew at \
     {}; its lines {:?}; {} of one processor for {}ms",
    ask.tool, log.path, log.grew_at, log.lines, ask.cpu_percent, ask.window_ms
  );

  assert_eq!(ask.id, format!("rest/{TASK}"), "keyed by the task its program runs it under");
  assert!(ask.background, "an ask on it is a background command's, not a working call's");
  assert!(ask.tool.contains("cargo test"), "the ask carries the command it waits on: {}", ask.tool);
  assert!(ask.work.is_none(), "it waits on no other work of the job's own");
  assert!(
    log.path.ends_with(&format!("{TASK}.output")),
    "the log is the file its tree writes: {}",
    log.path
  );
  assert!(
    log.lines.iter().any(|line| line == WRITTEN),
    "its last lines are read off that log: {:?}",
    log.lines
  );

  asked_at
}

// What the last check of the story reads.
struct Stopped<'a> {
  writing: tokio::task::JoinHandle<String>,
  herdr: &'a HerdrModel,
  ended: Ending,
  told: &'a Arc<Mutex<Told>>,
  marks: &'a Arc<Mutex<Vec<(String, i64)>>>,
  began: i64,
  given_at: i64,
  asked_at: i64,
}

async fn the_stop_ends_in_the_handoff(stopped: Stopped<'_>) {
  let Stopped {
    writing,
    herdr: herdr_model,
    ended,
    told,
    marks,
    began,
    given_at,
    asked_at,
  } = stopped;
  // 3. The stop asked there finds a send of its own: its words went into the resting program, and the handoff is
  // the answer of that send alone.
  let stop_words = writing.await.unwrap();
  let kept_warm = herdr_model
    .prompts()
    .iter()
    .filter(|(_, said)| said.contains(TOOL_CLOCK.round.keep_warm_words.as_str()))
    .count();

  assert_eq!(kept_warm, 1, "one line keeps the cache of a rest on a running command");
  let stopped_at = moment(marks, "stop") - began;
  let (_, _, notes) = heard(told);
  let Ending::Answered { reply, .. } = ended else {
    panic!("the send ends with the answer its stop words woke, not {ended:?}");
  };

  println!(
    "EVIDENCE 3: {stopped_at}ms in, the stop woke one send of its own whose answer is {:?}; what the round \
     answered before those words stands out of it: {}",
    reply.text,
    !reply.text.contains(BEFORE)
  );

  assert!(
    stop_words.contains(RUN_STOP.instruction.as_str()),
    "the words put in are the stop's own: {stop_words}"
  );
  assert_eq!(reply.text, HANDOFF, "the handoff is the answer of the send the stop's words opened");
  assert!(
    !reply.text.contains(BEFORE),
    "what the round answered before them is not the handoff: {}",
    reply.text
  );
  // The order is read off the order the moments were marked in, not off their milliseconds: the stop is raised
  // only once the ask stands, so it is always marked after it, yet both can fall in the same millisecond.
  let order = sequence(marks);

  assert_eq!(
    order,
    ["word", "ask", "stop"],
    "the word reached the round, then its run was told, then the stop came: {given_at}ms, {asked_at}ms, \
     {stopped_at}ms"
  );
  assert!(
    notes.iter().any(|line| line.contains("stopped while it rests")),
    "the wake is said to the run log: {notes:?}"
  );
}

/// One resting job in its order: the word goes in at rest while its run still lives, the silent run is handed to
/// the ask road as a background command with the log its output really reaches, and the stop asked there is
/// answered with the handoff of the send its words opened.
#[tokio::test(flavor = "multi_thread")]
async fn a_resting_job_takes_a_word_is_told_of_its_silent_run_and_is_stopped_in_order() {
  let told: Arc<Mutex<Told>> = Arc::new(Mutex::new(Told::default()));
  let owed = Arc::new(Mutex::new(vec![WORDS.to_owned()]));
  let resting = Arc::new(AtomicBool::new(false));
  let stopping = Arc::new(AtomicBool::new(false));
  let marks: Arc<Mutex<Vec<(String, i64)>>> = Arc::new(Mutex::new(Vec::new()));
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  let cwd = home.path().join("work");
  let tasks = home.path().join("tasks");

  std::fs::create_dir_all(&cwd).unwrap();
  std::fs::create_dir_all(&tasks).unwrap();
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
  let session = &own_session("session-rest-story");
  let record = ClaudeCode::records_under(&config, &cwd, session).swap_remove(0);
  let output = tasks.join(format!("{TASK}.output"));

  append(&record, &[]);

  // The program: one command of its own running in the background, writing one line and then nothing at all,
  // and the program waiting on it. That command is all the round has left to rest on.
  let script = format!(
    "( echo {WRITTEN}; while :; do sleep 0.2; done ) >{} 2>&1 & sleep 1000 & wait",
    output.display()
  );
  // The session rides the command line in two arguments, the way a program of a send carries it: that pairing is
  // how the door finds the process its send runs on, and with no program the round's own commands go unread.
  let program = Program::spawn(&["bash", "-c", &script, "--session-id", session]);

  let send = ResidentRun {
    name: "job-41".into(),
    title: "the work".into(),
    seat: Seat::Own(herdr::Herdr::there(herdr_model.socket.clone()), None),
    cwd: at(&cwd),
    command: vec!["bash".to_owned(), "-c".to_owned(), script.clone()],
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
      poll: Duration::from_millis(20),
      redraw: Duration::from_millis(500),
      submit: Duration::from_secs(5),
      gone: GoneConfirm::default(),
    },
  };

  let writing = tokio::spawn(program_plays(ProgramParts {
    herdr: herdr_model.clone(),
    record: record.clone(),
    command: send.command.clone(),
    resting: resting.clone(),
    output: output.clone(),
    told: told.clone(),
    stopping: stopping.clone(),
    marks: marks.clone(),
  }));

  let checking = record.clone();
  let kept = told.clone();
  let began = agency_server::now_ms();
  let ended = tokio::time::timeout(Duration::from_secs(40), async {
    let mut watch = Resting {
      told: told.clone(),
      owed: owed.clone(),
      resting: resting.clone(),
      stopping: stopping.clone(),
      marks: marks.clone(),
      clock: resting_clock(),
    };

    put(&ground, &send, &mut watch).await
  })
  .await
  .unwrap_or_else(|_| {
    let (given, asks, notes) = heard(&kept);

    panic!(
      "the send ends within its bound; notes: {notes:?}; words: {given:?}; asks: {}; writer finished: {}; \
       record:\n{}",
      asks.len(),
      writing.is_finished(),
      std::fs::read_to_string(&checking).unwrap_or_default()
    )
  })
  .expect("the send is put in and ended");

  let given_at = a_word_said_at_rest_goes_in(&told, &marks, began, program.pid).await;

  let asked_at = the_silent_command_is_asked_about(&told, &marks, began).await;

  the_stop_ends_in_the_handoff(Stopped {
    writing,
    herdr: &herdr_model,
    ended,
    told: &told,
    marks: &marks,
    began,
    given_at,
    asked_at,
  })
  .await;
}

// When one moment of the rest came, as the one living it marked it.
fn moment(marks: &Arc<Mutex<Vec<(String, i64)>>>, label: &str) -> i64 {
  marks
    .lock()
    .unwrap()
    .iter()
    .find(|(one, _)| one == label)
    .unwrap_or_else(|| panic!("the {label} moment was never marked"))
    .1
}

// The moments of the rest in the order they were marked, each named once by its first mark.
fn sequence(marks: &Arc<Mutex<Vec<(String, i64)>>>) -> Vec<String> {
  let mut order: Vec<String> = Vec::new();

  for (label, _) in marks.lock().unwrap().iter() {
    if !order.contains(label) {
      order.push(label.clone());
    }
  }

  order
}

// What the watch was told, in one reading of one lock: a message built from three separate readings of the same
// mutex would hang the very failure it is written to explain.
fn heard(told: &Arc<Mutex<Told>>) -> (Vec<(String, String)>, Vec<SilentCall>, Vec<String>) {
  let kept = told.lock().unwrap();

  (kept.given.clone(), kept.asks.clone(), kept.notes.clone())
}
