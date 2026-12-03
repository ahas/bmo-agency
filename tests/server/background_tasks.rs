//! One task of a supervisor's background work, stopped or read on its own (docs/api.md, 「background-work」;
//! docs/agent-control.md, 「Background work on a line that carries it apart」): a shell's stop writes it stopped
//! and ends its processes alone; a subagent's stop ends the program and every task it ran, and is refused while
//! agency carries a turn there; what a task wrote is read back from the end of its file, a subagent's own record
//! rendered as lines.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use agency_server::background_tasks::{
  OutputRefused, StopRefused, Want, read_output, stop_takes, stop_task,
};
use agency_server::door::place_run::{BackgroundLine, Launch, background_file, begin_run, read_background};
use agency_server::door::tool_clock::task_processes;
use agency_server::lines::place::place_of;
use agency_server::turn_marks;
use agency_server::watches::background_work::Task;
use agent_host::identity::ProcessIdentity;
use serde_json::json;

// A program of the test's own, in a process group of its own so every process it starts is taken down with it.
struct Program {
  child: Child,
  pid: i32,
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

// A program whose background shells each write to the output file of the task named, under a `tasks` folder as
// the program writes its tasks' output.
fn with_tasks(dir: &Path, tasks: &[&str]) -> Program {
  std::fs::create_dir_all(dir.join("tasks")).unwrap();

  let shells: String = tasks
    .iter()
    .map(|task| format!("( sleep 1000 ) >{}/tasks/{task}.output 2>&1 & ", dir.display()))
    .collect();
  let child = Command::new("bash")
    .args(["-c", &format!("{shells} wait")])
    .process_group(0)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .spawn()
    .unwrap();
  let pid = child.id() as i32;

  Program { child, pid }
}

fn launched(task: &str, kind: &str, at: i64) -> BackgroundLine {
  BackgroundLine::Launched(Launch {
    at,
    task: task.to_owned(),
    kind: kind.to_owned(),
    description: format!("the work of {task}"),
    room: Some("-500".to_owned()),
    agent: Some("bmo".to_owned()),
    session: Some("session-1".to_owned()),
    ..Launch::default()
  })
}

// An agent's place whose program is the process `pid`, started at 1000, and whose background record holds `lines`.
fn place_with(data: &Path, agent: &str, pid: i32, lines: &[BackgroundLine]) -> PathBuf {
  let place = place_of(data, agent);
  let identity = ProcessIdentity::of(pid).unwrap();

  std::fs::create_dir_all(&place).unwrap();
  std::fs::write(
    place.join("running.json"),
    json!({ "identity": "one", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": 1_000, "recent": [] })
    .to_string(),
  )
  .unwrap();
  std::fs::write(
    background_file(&place),
    lines
      .iter()
      .map(|line| format!("{}\n", serde_json::to_string(line).unwrap()))
      .collect::<String>(),
  )
  .unwrap();

  place
}

fn stopped(place: &Path) -> Vec<String> {
  read_background(place)
    .into_iter()
    .filter_map(|line| match line {
      BackgroundLine::Stopped { task, .. } => Some(task),
      _ => None,
    })
    .collect()
}

// The processes the task's shell stands on, once it has begun them, within a bound.
async fn standing(program: i32, task: &str) -> Vec<i32> {
  for _ in 0..200 {
    let pids = task_processes(program, &[task.to_owned()]);

    if !pids.is_empty() {
      return pids;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  panic!("the shell of {task} never stood")
}

/// a shell's stop writes it stopped in its place's record and ends its own processes alone: the program and its
/// other shell stand
#[tokio::test]
async fn a_shell_s_stop_writes_it_stopped_and_ends_only_its_own_processes() {
  let data = tempfile::tempdir().unwrap();
  let work = tempfile::tempdir().unwrap();
  let program = with_tasks(work.path(), &["bone", "btwo"]);
  let place = place_with(
    data.path(),
    "shells",
    program.pid,
    &[launched("bone", "shell", 2_000), launched("btwo", "shell", 2_000)],
  );

  standing(program.pid, "bone").await;
  standing(program.pid, "btwo").await;

  let answer = stop_task(data.path(), "bone", Some("no longer needed")).await.unwrap();

  assert_eq!(answer.ended.iter().map(|work| work.task.as_str()).collect::<Vec<_>>(), ["bone"]);
  assert_eq!(answer.ended[0].status, "stopped");
  assert!(!answer.program_ended);
  assert!(answer.left.is_empty(), "{:?}", answer.left);
  assert_eq!(stopped(&place), ["bone"]);
  assert!(task_processes(program.pid, &["bone".to_owned()]).is_empty());
  assert!(!task_processes(program.pid, &["btwo".to_owned()]).is_empty(), "the other shell runs on");
  assert!(
    ProcessIdentity::of(program.pid).is_some_and(|program| program.alive()),
    "the program stands"
  );
  assert_eq!(
    stop_task(data.path(), "bone", None).await.unwrap_err(),
    StopRefused::NotFound,
    "a task already stopped is no longer running"
  );
}

/// a subagent's stop ends the place's program, and every task it ran goes with it, each written stopped first
#[tokio::test]
async fn a_subagent_s_stop_ends_the_program_and_every_task_it_ran() {
  let data = tempfile::tempdir().unwrap();
  let work = tempfile::tempdir().unwrap();
  let program = with_tasks(work.path(), &["bsh"]);
  let place = place_with(
    data.path(),
    "subagents",
    program.pid,
    &[launched("bsh", "shell", 2_000), launched("asub", "subagent", 3_000)],
  );

  standing(program.pid, "bsh").await;

  let answer = stop_task(data.path(), "asub", None).await.unwrap();

  assert_eq!(answer.ended.iter().map(|work| work.task.as_str()).collect::<Vec<_>>(), ["bsh", "asub"]);
  assert!(answer.program_ended);
  assert!(answer.left.is_empty(), "{:?}", answer.left);
  assert_eq!(stopped(&place), ["bsh", "asub"]);
  assert!(task_processes(program.pid, &["bsh".to_owned()]).is_empty());
}

/// a stop that would end the program is refused while agency carries a turn of the agent there, by its room
/// turn's mark or by a run of its own the place names open, and writes nothing; a task no program runs is not
/// found
#[tokio::test]
async fn a_program_s_end_is_refused_while_a_turn_is_carried() {
  let data = tempfile::tempdir().unwrap();
  let agent = "carrying-a-turn";
  // The program is this test's own process, which no refused stop may end.
  let place =
    place_with(data.path(), agent, std::process::id() as i32, &[launched("asub", "subagent", 2_000)]);

  turn_marks::carrying(
    agent,
    "chat:-500:1",
    turn_marks::Mark {
      chat_id: -500,
      privileged: false,
      answers: Vec::new(),
    },
  );
  let marked = stop_task(data.path(), "asub", None).await;
  turn_marks::ended(agent, "chat:-500:1");

  assert_eq!(marked.unwrap_err(), StopRefused::TurnWorking(agent.to_owned()));

  begin_run(&place, "chat:-500:2", "a round", 2_500, Default::default()).unwrap();

  assert_eq!(
    stop_task(data.path(), "asub", None).await.unwrap_err(),
    StopRefused::TurnWorking(agent.to_owned())
  );
  assert!(stopped(&place).is_empty(), "a refused stop writes nothing");
  assert_eq!(stop_task(data.path(), "none", None).await.unwrap_err(), StopRefused::NotFound);
}

fn task(id: &str, kind: &str, at: i64) -> Task {
  let BackgroundLine::Launched(launch) = launched(id, kind, at) else { unreachable!() };

  Task {
    launch,
    ..Task::default()
  }
}

/// a shell on a place standing on a node is reached only through the program's end, which takes every task
#[test]
fn a_shell_on_a_node_takes_the_whole_program() {
  let running = vec![task("bsh", "shell", 2_000), task("asub", "subagent", 1_500)];
  let (taken, whole) = stop_takes(&running[0], true, running.clone());

  assert!(whole);
  assert_eq!(taken.iter().map(|task| task.launch.task.as_str()).collect::<Vec<_>>(), ["asub", "bsh"]);
}

/// a shell's output is read from the end of its file, the last lines asked or the whole of it; one whose file is
/// gone has no output, and an id no record launched is not found
#[test]
fn a_shell_s_output_is_its_file_s_last_lines() {
  let data = tempfile::tempdir().unwrap();
  let temp = tempfile::tempdir().unwrap();
  let tasks = temp.path().join("-work-project").join("session-1").join("tasks");

  std::fs::create_dir_all(&tasks).unwrap();
  std::fs::write(tasks.join("bout.output"), (1..=100).map(|n| format!("line {n}\n")).collect::<String>())
    .unwrap();
  place_with(
    data.path(),
    "output",
    std::process::id() as i32,
    &[launched("bout", "shell", 2_000), launched("bgone", "shell", 2_000)],
  );

  let last = read_output(data.path(), temp.path(), "bout", Want::Last(3)).unwrap();

  assert_eq!(last.lines, ["line 98", "line 99", "line 100"]);
  assert!(last.more && last.running);
  assert_eq!(last.kind, "shell");

  let all = read_output(data.path(), temp.path(), "bout", Want::All).unwrap();

  assert_eq!(all.lines.len(), 100);
  assert!(!all.more);
  assert_eq!(
    read_output(data.path(), temp.path(), "bgone", Want::Last(3)).unwrap_err(),
    OutputRefused::NoOutput
  );
  assert_eq!(
    read_output(data.path(), temp.path(), "none", Want::Last(3)).unwrap_err(),
    OutputRefused::NotFound
  );
}

/// a subagent's output is its own record rendered as lines: each line of the text its model wrote, and each call
/// as one line naming the tool and what it names first; the prompt it was handed and the results are left out
#[test]
fn a_subagent_s_output_is_its_record_rendered() {
  let data = tempfile::tempdir().unwrap();
  let records = tempfile::tempdir().unwrap();
  let transcript = records.path().join("session-1.jsonl");
  let own = records.path().join("session-1").join("subagents");
  let lines = [
    json!({ "type": "user", "message": { "role": "user", "content": "Find the slow test." } }),
    json!({ "type": "assistant", "message": { "content": [
      { "type": "text", "text": "Looking at the suite.\nFirst the timings." },
      { "type": "tool_use", "id": "t1", "name": "Bash",
        "input": { "command": "cargo test\n--release", "description": "Run the suite" } },
    ] } }),
    json!({ "type": "user", "message": { "content": [
      { "type": "tool_result", "tool_use_id": "t1", "content": "ok" },
    ] } }),
    json!({ "type": "assistant", "message": { "content": [
      { "type": "tool_use", "id": "t2", "name": "Read", "input": { "file_path": "/work/tests/slow.rs" } },
      { "type": "tool_use", "id": "t3", "name": "Agent", "input": { "prompt": "\nLook deeper.\nAnd report." } },
    ] } }),
  ];

  std::fs::create_dir_all(&own).unwrap();
  std::fs::write(
    own.join("agent-asub.jsonl"),
    lines.iter().map(|line| format!("{line}\n")).collect::<String>(),
  )
  .unwrap();

  let BackgroundLine::Launched(mut launch) = launched("asub", "subagent", 2_000) else {
    unreachable!()
  };

  launch.transcript = Some(transcript.to_string_lossy().into_owned());
  place_with(
    data.path(),
    "subagent-output",
    std::process::id() as i32,
    &[BackgroundLine::Launched(launch)],
  );

  let read = read_output(data.path(), records.path(), "asub", Want::Last(40)).unwrap();

  assert_eq!(
    read.lines,
    [
      "Looking at the suite.",
      "First the timings.",
      "Bash: Run the suite",
      "Read: /work/tests/slow.rs",
      "Agent: Look deeper."
    ]
  );
  assert!(!read.more);

  let last = read_output(data.path(), records.path(), "asub", Want::Last(2)).unwrap();

  assert_eq!(last.lines, ["Read: /work/tests/slow.rs", "Agent: Look deeper."]);
  assert!(last.more);
}
