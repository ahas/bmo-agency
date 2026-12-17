//! One task of a supervisor's background work, stopped or read on its own (docs/api.md, 「background-work」;
//! docs/agent-control.md, 「Background work on a line that carries it apart」): a shell's stop writes it stopped
//! and ends its processes alone; a subagent's stop ends the program and every task it ran, and is refused while
//! agency carries a send there; what a task wrote is read back from the end of its file, a subagent's own record
//! rendered as lines.

use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use agency_server::background_tasks::{
  Cursor, LinesRefused, OutputRefused, RecordLine, StopRefused, Want, read_lines, read_output, stop_takes,
  stop_task,
};
use agency_server::door::place_run::{BackgroundLine, Launch, background_file, begin_run, read_background};
use agency_server::door::tool_clock::task_processes;
use agency_server::lines::place::place_of;
use agency_server::run_log::secrets::MASKED_VALUE;
use agency_server::watches::background_work::Task;
use agent_host::identity::ProcessIdentity;
use policy::background_work::BACKGROUND_WORK;
use serde_json::{Value, json};

use crate::support::scratch::Scratch;
use crate::support::{relations, rows, standing};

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

/// a stop that would end the program is refused while a run of its own the place names open, and writes nothing;
/// a task no program runs is not found
#[tokio::test]
async fn a_program_s_end_is_refused_while_a_send_is_carried() {
  let data = tempfile::tempdir().unwrap();
  let agent = "carrying-a-send";
  // The program is this test's own process, which no refused stop may end.
  let place =
    place_with(data.path(), agent, std::process::id() as i32, &[launched("asub", "subagent", 2_000)]);

  begin_run(&place, "chat:-500:1", "a round", 2_500, Default::default()).unwrap();

  assert_eq!(
    stop_task(data.path(), "asub", None).await.unwrap_err(),
    StopRefused::RunWorking(agent.to_owned())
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

// A subagent `asub` launched at 2000 whose own record holds `text`; the record's path.
fn recorded(data: &Path, records: &Path, agent: &str, text: &str) -> PathBuf {
  let own = records.join("session-1").join("subagents");
  let record = own.join("agent-asub.jsonl");

  std::fs::create_dir_all(&own).unwrap();
  std::fs::write(&record, text).unwrap();

  let BackgroundLine::Launched(mut launch) = launched("asub", "subagent", 2_000) else {
    unreachable!()
  };

  launch.transcript = Some(records.join("session-1.jsonl").to_string_lossy().into_owned());
  place_with(data, agent, std::process::id() as i32, &[BackgroundLine::Launched(launch)]);

  record
}

fn jsonl(lines: &[serde_json::Value]) -> String {
  lines.iter().map(|line| format!("{line}\n")).collect()
}

fn said(text: &str) -> serde_json::Value {
  json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": text }] } })
}

fn called(id: &str, name: &str, input: serde_json::Value) -> serde_json::Value {
  json!({ "type": "assistant", "message": { "content": [
    { "type": "tool_use", "id": id, "name": name, "input": input },
  ] } })
}

fn answered(id: &str, content: &str) -> serde_json::Value {
  json!({ "type": "user", "message": { "content": [
    { "type": "tool_result", "tool_use_id": id, "content": content, "is_error": false },
  ] } })
}

fn texts(lines: &[RecordLine]) -> Vec<&str> {
  lines.iter().map(|line| line.line.text.as_str()).collect()
}

fn ids(lines: &[RecordLine]) -> Vec<i64> {
  lines.iter().map(|line| line.id).collect()
}

/// a subagent's record is read as the run log's lines: kinds, names, references and states, each at its record
/// line's moment or the launch's, a tool's long text cut, and of the metadata the request alone
#[test]
fn a_subagent_s_record_is_read_as_log_lines() {
  let data = tempfile::tempdir().unwrap();
  let records = tempfile::tempdir().unwrap();
  let long = "x".repeat(3_000);

  recorded(
    data.path(),
    records.path(),
    "lines-kinds",
    &jsonl(&[
      json!({ "type": "user", "message": { "role": "user", "content": "Find the slow test." } }),
      json!({ "type": "assistant", "timestamp": "1970-01-01T00:00:05Z", "message": {
        "id": "m1", "usage": { "input_tokens": 7 }, "content": [
          { "type": "thinking", "thinking": "Timings first." },
          { "type": "text", "text": "Looking." },
          { "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "cargo test" } },
        ] } }),
      answered("t1", &long),
    ]),
  );

  let page = read_lines(data.path(), "asub", None, 500).unwrap();
  let shape: Vec<_> = page
    .lines
    .iter()
    .map(|line| {
      let held = &line.line;

      (
        held.kind,
        held.name.as_deref(),
        held.reference.as_deref(),
        held.state,
        line.at,
        line.truncated,
      )
    })
    .collect();

  assert_eq!(
    shape,
    [
      ("thinking", None, None, None, 5_000, false),
      ("text", None, None, None, 5_000, false),
      ("tool", Some("Bash"), Some("t1"), Some("requested"), 5_000, false),
      ("tool-result", None, Some("t1"), Some("succeeded"), 2_000, true),
    ]
  );
  assert_eq!(page.lines[2].line.text, r#"{"command":"cargo test"}"#);
  assert_eq!(page.lines[3].line.text, long[..2_000]);
  assert_eq!(
    page.lines[0].line.metadata.as_ref().unwrap().stringify(),
    r#"{"request":{"id":"m1","usage":{"input_tokens":7}}}"#
  );
  assert!(page.lines[3].line.metadata.is_none());
  assert!(!page.more);
  assert_eq!(page.found.agent, "lines-kinds");
  assert!(page.found.running);
}

/// a line's id stays as the record grows, and pages before and after an id answer as the agent log's do
#[test]
fn a_record_s_lines_keep_their_ids_and_page_by_them() {
  let data = tempfile::tempdir().unwrap();
  let records = tempfile::tempdir().unwrap();
  let two = json!({ "type": "assistant", "message": { "content": [
    { "type": "text", "text": "two" }, { "type": "text", "text": "three" },
  ] } });
  let record =
    recorded(data.path(), records.path(), "lines-paging", &jsonl(&[said("one"), two, said("four")]));
  let read = |cursor, limit| read_lines(data.path(), "asub", cursor, limit).unwrap();

  let all = read(None, 500);
  let first = ids(&all.lines);

  assert_eq!(texts(&all.lines), ["one", "two", "three", "four"]);
  assert!(first.is_sorted_by(|one, other| one < other), "{first:?}");
  assert_eq!(ids(&read(None, 500).lines), first);

  std::fs::OpenOptions::new()
    .append(true)
    .open(&record)
    .unwrap()
    .write_all(jsonl(&[said("five")]).as_bytes())
    .unwrap();

  assert_eq!(ids(&read(None, 500).lines)[..4], first);

  let last = read(None, 2);

  assert_eq!((texts(&last.lines), last.more), (vec!["four", "five"], true));

  let before = read(Some(Cursor::Before(last.lines[0].id)), 2);

  assert_eq!((texts(&before.lines), before.more), (vec!["two", "three"], true));

  let start = read(Some(Cursor::Before(before.lines[0].id)), 2);

  assert_eq!((texts(&start.lines), start.more), (vec!["one"], false));

  let after = read(Some(Cursor::After(first[0])), 2);

  assert_eq!((texts(&after.lines), after.more), (vec!["two", "three"], true));

  let rest = read(Some(Cursor::After(after.lines[1].id)), 2);

  assert_eq!((texts(&rest.lines), rest.more), (vec!["four", "five"], false));
}

/// a result of a call that read a credential file keeps nothing, on a page that starts past its call too, and so
/// does a result whose call stands before the bytes the read reaches back over
#[test]
fn a_record_s_credential_result_is_blanked() {
  let data = tempfile::tempdir().unwrap();
  let records = tempfile::tempdir().unwrap();
  let call = jsonl(&[called("t1", "Read", json!({ "file_path": "/work/env/service" }))]);
  let result = jsonl(&[answered("t1", "plain-value")]);
  let record = recorded(data.path(), records.path(), "lines-secrets", &format!("{call}{result}"));
  let all = read_lines(data.path(), "asub", None, 500).unwrap();

  assert_eq!(all.lines[1].line.text, MASKED_VALUE);

  let after = read_lines(data.path(), "asub", Some(Cursor::After(all.lines[0].id)), 500).unwrap();

  assert_eq!(texts(&after.lines), [MASKED_VALUE]);

  // The result's line and one long text fill the bound to the byte, so the window starts past the call.
  let bound = BACKGROUND_WORK.lines_bytes as usize;
  let filler = "y".repeat(bound - result.len() - jsonl(&[said("")]).len());
  let tail = format!("{result}{}", jsonl(&[said(&filler)]));

  assert_eq!(tail.len(), bound);
  std::fs::write(&record, format!("{call}{tail}")).unwrap();

  let windowed = read_lines(data.path(), "asub", None, 500).unwrap();

  assert_eq!(windowed.lines.len(), 2);
  assert_eq!(windowed.lines[0].line.kind, "tool-result");
  assert_eq!(windowed.lines[0].line.text, MASKED_VALUE);
  assert_eq!(windowed.lines[0].id, call.len() as i64 * 1024);
}

/// a line still being written is not answered until its newline stands, and keeps the id it then has
#[test]
fn a_half_written_record_line_waits_for_its_end() {
  let data = tempfile::tempdir().unwrap();
  let records = tempfile::tempdir().unwrap();
  let whole = jsonl(&[said("one")]);
  let next = said("two").to_string();
  let record = recorded(data.path(), records.path(), "lines-half", &format!("{whole}{next}"));

  assert_eq!(texts(&read_lines(data.path(), "asub", None, 500).unwrap().lines), ["one"]);

  std::fs::write(&record, format!("{whole}{next}\n")).unwrap();

  let page = read_lines(data.path(), "asub", None, 500).unwrap();

  assert_eq!(texts(&page.lines), ["one", "two"]);
  assert_eq!(page.lines[1].id, whole.len() as i64 * 1024);
}

/// only a subagent keeps a record: a shell is refused as none, an unknown id as not found, and a subagent whose
/// record is gone as having no output
#[test]
fn a_task_with_no_record_is_refused_its_lines() {
  let data = tempfile::tempdir().unwrap();

  place_with(
    data.path(),
    "lines-refused",
    std::process::id() as i32,
    &[launched("bsh", "shell", 2_000), launched("agone", "subagent", 2_000)],
  );

  let refused = |id| read_lines(data.path(), id, None, 500).err();

  assert_eq!(refused("bsh"), Some(LinesRefused::NotSubagent));
  assert_eq!(refused("agone"), Some(LinesRefused::NoOutput));
  assert_eq!(refused("none"), Some(LinesRefused::NotFound));
}

// A read of the running server on its control token, for the account `keyed` where one is named.
async fn get(port: u16, path: &str, keyed: Option<i64>) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth("secret");

  if let Some(account) = keyed {
    request = request.header("owner-key", account.to_string());
  }

  let answer = request.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

/// the lines route answers a subagent's record as a page of the agent log, under the ledger's run of its launch,
/// to the service and to whoever reaches the agent, and refuses any other task or query by its code
#[tokio::test(flavor = "multi_thread")]
async fn the_lines_route_answers_a_subagent_s_record_as_log_lines() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let records = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let own = records.path().join("session-1").join("subagents");
  let program = with_tasks(records.path(), &["bsh"]);
  let subagent = |task: &str, run: Option<&str>| {
    let BackgroundLine::Launched(mut launch) = launched(task, "subagent", 2_000) else {
      unreachable!()
    };

    launch.run = run.map(str::to_owned);
    launch.transcript = Some(records.path().join("session-1.jsonl").to_string_lossy().into_owned());
    BackgroundLine::Launched(launch)
  };

  std::fs::create_dir_all(&own).unwrap();

  for task in ["asub", "afree"] {
    let record =
      jsonl(&[called("t1", "Bash", json!({ "command": "cargo test" })), answered("t1", "passed")]);

    std::fs::write(own.join(format!("agent-{task}.jsonl")), record).unwrap();
  }

  place_with(
    &data,
    "lines-route",
    program.pid,
    &[
      subagent("asub", Some("unit-r")),
      subagent("afree", None),
      launched("bsh", "shell", 2_000),
    ],
  );
  rows::supervisor(scratch.db(), "lines-route", &[("owner_account", 5i64.into())]).await;
  scratch
    .run(
      r#"INSERT INTO "runs" ("id", "agent", "chat_id", "work_unit", "depth", "started_at", "message_id", "round")
         VALUES (31, 'lines-route', -500, 'unit-r', 0, 1000, 77, 'round-1')"#,
      vec![],
    )
    .await;

  let account = relations::Stub::serving(scratch.db(), "chain-token", axum::Router::new()).await;

  account.name_to(&data);

  let server = standing::stand_server(home.path(), &data, &scratch.address(), "secret");
  let port = server.port;
  let (status, page) = get(port, "/background-work/asub/lines", None).await;

  assert_eq!(status, 200, "{page}");
  assert_eq!((&page["hasMore"], &page["hasOlder"]), (&json!(false), &json!(false)));

  let lines = page["items"].as_array().unwrap();
  let first = lines[0]["id"].as_i64().unwrap();

  assert_eq!(
    lines[0],
    json!({
      "id": first, "runId": 31, "roomId": -500, "round": "round-1", "messageId": 77, "jobId": null,
      "stage": null, "agentName": "lines-route", "kind": "tool", "text": r#"{"command":"cargo test"}"#,
      "at": 2000,
      "fields": {
        "run": "unit-r", "chatId": -500, "name": "Bash", "parent": null, "reference": "t1",
        "state": "requested", "truncated": false, "detail": null,
      },
      "metadata": null,
    })
  );
  assert_eq!(
    (&lines[1]["kind"], &lines[1]["fields"]["reference"], &lines[1]["fields"]["state"]),
    (&json!("tool-result"), &json!("t1"), &json!("succeeded"))
  );

  let (status, next) = get(port, &format!("/background-work/asub/lines?after={first}&limit=1"), None).await;

  assert_eq!((status, &next["items"]), (200, &json!([lines[1]])), "{next}");

  let second = lines[1]["id"].as_i64().unwrap();
  let (_, older) = get(port, &format!("/background-work/asub/lines?before={second}"), None).await;

  assert_eq!(older["items"], json!([lines[0]]));

  let (_, newest) = get(port, "/background-work/asub/lines?limit=0", None).await;

  assert_eq!((&newest["items"], &newest["hasMore"]), (&json!([lines[1]]), &json!(true)));

  let (_, unheld) = get(port, "/background-work/afree/lines", None).await;
  let line = &unheld["items"][0];

  assert_eq!(
    (&line["runId"], &line["roomId"], &line["round"], &line["fields"]["run"]),
    (&json!(0), &json!(-500), &Value::Null, &json!("")),
    "{unheld}"
  );

  for query in ["before=x", "after=1.5", "limit=", "before=1&after=2"] {
    let (status, body) = get(port, &format!("/background-work/asub/lines?{query}"), None).await;

    assert_eq!((status, &body["code"]), (400, &json!("bad-request")), "{query}: {body}");
  }

  let (status, body) = get(port, "/background-work/asub/lines", Some(5)).await;

  assert_eq!((status, &body["items"]), (200, &page["items"]), "{body}");

  for (task, keyed, code) in [
    ("asub", Some(8), "not-found"),
    ("bsh", Some(8), "not-found"),
    ("none", Some(5), "not-found"),
    ("none", None, "not-found"),
    ("bsh", None, "no-lines"),
  ] {
    let (status, body) = get(port, &format!("/background-work/{task}/lines"), keyed).await;

    assert_eq!((status, &body["code"]), (404, &json!(code)), "{task} {keyed:?}: {body}");
  }

  std::fs::remove_file(own.join("agent-afree.jsonl")).unwrap();

  let (status, body) = get(port, "/background-work/afree/lines", None).await;

  assert_eq!((status, &body["code"]), (404, &json!("no-output")), "{body}");
}
