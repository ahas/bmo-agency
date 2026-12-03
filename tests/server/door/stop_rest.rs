//! A job stopped while its program rests on background work of its own round (docs/sessions.md, 「The handoff
//! a job's session leaves」): no turn is there to read the stop's words, so the round's watch puts them into the
//! program for one turn of its own, and the answer of that turn — never an answer the round holds from before
//! them — is what the turn hands over for the job's handoff.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agency_server::door::execution::Identity;
use agency_server::door::looks::GoneConfirm;
use agency_server::door::stand::Interrupt;
use agency_server::door::turn::{Ending, Seat, Timings, Turn, Watch};
use agency_server::places::Ground;
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use policy::run_stop::RUN_STOP;
use serde_json::{Value, json};

use crate::integration::common;
use crate::integration::common::Scratch;
use crate::integration::common::herdr::HerdrModel;

// A program of the test's own, in a process group of its own, so every process it starts goes with it.
struct Program {
  child: Child,
  pid: i32,
}

impl Program {
  fn spawn_args(args: &[&str]) -> Self {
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

// A session id of this test's own: the door finds a turn's program by the session its command line carries on
// the whole machine.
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

fn handed(words: &str) -> Value {
  json!({ "type": "user", "message": { "role": "user", "content": words } })
}

fn answer(words: &str) -> Value {
  json!({ "type": "assistant", "message": {
    "id": "m-1", "model": "claude-sonnet-5", "role": "assistant",
    "content": [{ "type": "text", "text": words }],
    "usage": { "input_tokens": 10, "output_tokens": 2 },
  }})
}

fn turn_end() -> Value {
  json!({ "type": "system", "subtype": "turn_duration" })
}

// The check's own notice, and the queue's lines about it: enqueued, carried in as the program's next words,
// and taken off the queue again.
const NOTICE: &str = "<task-notification>\n<task-id>bcheck1</task-id>\n<tool-use-id>t_bg</tool-use-id>\n<output-file>/tmp/s/tasks/bcheck1.output</output-file>\n<status>completed</status>\n<summary>Background command \"Run the change check\" completed (exit code 0)</summary>\n</task-notification>";

fn queued(operation: &str, content: &str) -> Value {
  json!({ "type": "queue-operation", "operation": operation, "content": content })
}

// The check the turn's program leaves running in its own background, and the answer that call came back with.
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

// The watch of a job's turn: it keeps what the door says for the run log and says the run is being stopped
// once the test raises the mark, which is what a stop standing over a turn leaves for its watcher.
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
}

const HANDOFF: &str = "HANDOFF: the change is made and committed; two test files were left open.";

// A job's turn put into a pane whose program leaves a check running in its own background and comes to rest on
// its notice: the stop asked there puts its words into the program for a turn of its own, that turn ends with
// the handoff, and the handoff — not the answer the round holds from before — is what the turn hands over.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_stopped_while_its_program_rests_wakes_one_turn_for_its_handoff() {
  let notes = Arc::new(Mutex::new(Vec::new()));
  let asked = Arc::new(AtomicBool::new(false));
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
  let session = &own_session("session-stop-rest");
  let record = ClaudeCode::records_under(&config, &cwd, session).swap_remove(0);

  append(&record, &[]);

  let sleep_loop = "while :; do sleep 0.05; done";
  let _program = Program::spawn_args(&["bash", "-c", sleep_loop, "--session-id", session]);

  let turn = Turn {
    name: "job-stop-41".into(),
    title: "the work".into(),
    seat: Seat::Own(herdr::Herdr::there(herdr_model.socket.clone())),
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
      poll: Duration::from_millis(30),
      redraw: Duration::from_millis(500),
      submit: Duration::from_secs(5),
      gone: GoneConfirm::default(),
    },
  };

  // The program the pane plays: the prompt taken, a check left running in the background, the turn ended, and
  // the program resting on that check's notice. The stop is asked there; its words go in as a turn of their
  // own, which ends with the handoff.
  let herdr_for_writer = herdr_model.clone();
  let record_for_writer = record.clone();
  let command_for_writer = turn.command.clone();
  let asked_for_writer = asked.clone();
  let writing = tokio::spawn(async move {
    let mut pane = None;

    for _ in 0..400 {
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

    herdr_for_writer.agent_status(&pane, "idle");

    for _ in 0..400 {
      if !herdr_for_writer.prompts().is_empty() {
        break;
      }

      tokio::time::sleep(Duration::from_millis(10)).await;
    }

    herdr_for_writer.agent_status(&pane, "working");
    append(
      &record_for_writer,
      &[
        handed("the work"),
        background_call(),
        call_started(),
        answer("The check runs in the background; I wait for its notice."),
      ],
    );
    append(&record_for_writer, &[turn_end()]);
    herdr_for_writer.agent_status(&pane, "idle");

    // The round waits on that check, and the stop is asked while the program rests.
    tokio::time::sleep(Duration::from_millis(400)).await;
    asked_for_writer.store(true, Ordering::SeqCst);

    let mut stop_words = None;

    for _ in 0..600 {
      let prompts = herdr_for_writer.prompts();

      if prompts.len() > 1 {
        stop_words = Some(prompts.last().unwrap().1.clone());
        break;
      }

      tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let stop_words = stop_words.expect("the stop's words put into the resting program");

    herdr_for_writer.agent_status(&pane, "working");
    append(&record_for_writer, &[handed(&stop_words), answer(HANDOFF), turn_end()]);
    herdr_for_writer.agent_status(&pane, "idle");

    // The check's notice goes in only after that turn: the round the stop's words opened now owes a turn of
    // its own, and the handoff just written is handed over rather than held for that turn.
    append(
      &record_for_writer,
      &[queued("enqueue", NOTICE), handed(NOTICE), queued("remove", NOTICE)],
    );

    stop_words
  });

  let checking = record.clone();
  let kept = notes.clone();
  let ended = tokio::time::timeout(Duration::from_secs(30), async {
    let mut watch = Stopping {
      notes: notes.clone(),
      asked: asked.clone(),
    };

    agency_server::door::turn::put(&ground, &turn, &mut watch).await
  })
  .await
  .unwrap_or_else(|_| {
    panic!(
      "the turn ends within its bound; notes: {:?}; writer finished: {}; record:\n{}",
      kept.lock().unwrap(),
      writing.is_finished(),
      std::fs::read_to_string(&checking).unwrap_or_default()
    )
  })
  .expect("the turn is put in and ended");

  let stop_words = writing.await.unwrap();

  let Ending::Answered { reply, .. } = ended else {
    panic!("the turn ends with the answer its stop words woke, not {ended:?}");
  };

  assert_eq!(reply.text, HANDOFF, "the handoff is the answer of the turn the stop's words opened");
  assert!(
    !reply.text.contains("I wait for its notice"),
    "the answer from before the stop's words stands out of it: {}",
    reply.text
  );
  assert!(
    stop_words.contains(RUN_STOP.instruction.as_str()),
    "the words put in are the stop's own: {stop_words}"
  );
  assert!(
    kept.lock().unwrap().iter().any(|line| line.contains("stopped while it rests")),
    "the wake is said to the run log: {:?}",
    kept.lock().unwrap()
  );
}
