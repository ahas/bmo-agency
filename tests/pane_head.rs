//! `pane-head` as a pane's loop starts it, against the agent host's answers on a scratch data root
//! (docs/agent-control.md, 「One standing pane per agent」). The answering side runs in this test's
//! process, through the same handler and socket the host serves; the program is a stand-in shell.

use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use agent_host::ask::{Answer, Asks, Request, ask, listen};
use agent_host::identity::{ProcessIdentity, process_stat};
use agent_host::layout::Layout;
use agent_host::scope::{PaneScope, Property};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::support::wait;

const SH: &str = "/bin/sh";

// The head's binary, as Cargo built it for the tests.
fn head_binary() -> &'static str {
  static HEAD: OnceLock<String> = OnceLock::new();

  HEAD.get_or_init(|| crate::support::binary::path("pane-head").to_str().unwrap().to_owned())
}

fn now_ms() -> u64 {
  SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

fn alive(pid: i32) -> bool {
  ProcessIdentity::of(pid).is_some_and(|one| one.alive())
}

fn signal(pid: i32, signal: i32) {
  // SAFETY: a signal to a process this test started.
  unsafe {
    libc::kill(pid, signal);
  }
}

// The command started as the leader of a process group of its own, so the test can end it with whatever
// it started.
fn own_group(command: &mut Command) {
  // SAFETY: setpgid in the child before exec.
  unsafe {
    command.pre_exec(|| {
      libc::setpgid(0, 0);
      Ok(())
    });
  }
}

// A process that stands until it is ended, to hold a place. Its own sleep outlasts every bound the tests
// set, as the stand-in programs' do, so no build or start on a loaded machine outlives the hold; it is killed
// with the thread that started it, so a test binary that dies leaves none behind.
struct Holder(Child);

impl Holder {
  fn new() -> Self {
    let mut sleep = Command::new("sleep");

    sleep.arg("3600");
    // SAFETY: prctl in the child before exec.
    unsafe {
      sleep.pre_exec(|| {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        Ok(())
      });
    }
    Self(sleep.spawn().unwrap())
  }

  fn identity(&self) -> Value {
    serde_json::to_value(ProcessIdentity::of(self.0.id() as i32).unwrap()).unwrap()
  }
}

impl Drop for Holder {
  fn drop(&mut self) {
    let _ = self.0.kill();
    let _ = self.0.wait();
  }
}

// A process the test ends whatever happens, with everything it started where it leads a group of its own.
struct Reaped(Child);

impl Reaped {
  fn pid(&self) -> i32 {
    self.0.id() as i32
  }

  fn running(&mut self) -> bool {
    self.0.try_wait().unwrap().is_none()
  }

  #[track_caller]
  fn ended(&mut self, what: &str) -> ExitStatus {
    let pid = self.pid();

    wait::until(what, || self.0.try_wait().unwrap(), || None, || format!("it is `{}`", cmdline(pid)))
  }

  /// What `holds` answers, waited for while this process runs; a failure says the agent's place too.
  #[track_caller]
  fn until<T>(&mut self, root: &Root, agent: &str, what: &str, holds: impl FnMut() -> Option<T>) -> T {
    let pid = self.pid();

    wait::until(
      what,
      holds,
      || wait::exited(&mut self.0),
      || {
        format!(
          "the process is `{}`; running.json: {}; start-failed.json: {}",
          cmdline(pid),
          root.read(agent, "running.json"),
          root.read(agent, "start-failed.json")
        )
      },
    )
  }
}

impl Drop for Reaped {
  fn drop(&mut self) {
    signal(-self.pid(), libc::SIGKILL);
    let _ = self.0.kill();
    let _ = self.0.wait();
  }
}

struct Root {
  data: TempDir,
  asks: Arc<Mutex<Asks>>,
}

impl Root {
  /// A data root whose host answers on its socket.
  fn new() -> Self {
    let data = tempfile::tempdir().unwrap();
    let layout = Layout::new(data.path());

    fs::create_dir_all(&layout.executions).unwrap();

    let asks = Arc::new(Mutex::new(Asks::new(data.path())));

    listen(&layout.socket(), asks.clone()).unwrap();
    Self { data, asks }
  }

  /// The host's own loop ending followers, as it does every half second.
  fn giving_way(&self) {
    let asks = self.asks.clone();

    thread::spawn(move || {
      loop {
        asks.lock().unwrap().give_way();
        thread::sleep(Duration::from_millis(200));
      }
    });
  }

  fn place(&self, agent: &str) -> PathBuf {
    let place = self.data.path().join("agent-places").join(agent);

    fs::create_dir_all(&place).unwrap();
    place
  }

  fn socket(&self) -> PathBuf {
    Layout::new(self.data.path()).socket()
  }

  fn write(&self, agent: &str, file: &str, value: Value) {
    fs::write(self.place(agent).join(file), value.to_string()).unwrap();
  }

  /// A file of the place, or null where it is not written yet.
  fn read(&self, agent: &str, file: &str) -> Value {
    fs::read(self.place(agent).join(file))
      .ok()
      .and_then(|bytes| serde_json::from_slice(&bytes).ok())
      .unwrap_or(Value::Null)
  }

  fn program(&self, agent: &str, script: &str, more: Value) {
    let mut program = json!({
      "identity": "one",
      "command": { "args": [SH, "-c", script], "cwd": self.data.path(), "env": { "PATH": std::env::var("PATH").unwrap(), "OWN": "program" } },
      "restart": null,
    });

    for (key, value) in more.as_object().unwrap() {
      program[key] = value.clone();
    }

    self.write(agent, "program.json", program);
  }

  /// A live process recorded as holding the agent's program.
  fn held_by(&self, agent: &str, holder: &Holder) {
    let identity = holder.identity();

    self.write(
      agent,
      "running.json",
      json!({ "identity": "one", "pid": identity["pid"], "birth": identity["birth"], "loop": identity, "starts": 1, "startedAt": now_ms(), "recent": [now_ms()] }),
    );
  }

  fn head(&self, agent: &str, pane: &str, more: &[(&str, &str)]) -> Command {
    let mut head = Command::new(head_binary());

    head
      .arg(agent)
      .env("BMO_DATA_DIR", self.data.path())
      .env("HERDR_PANE_ID", pane)
      .env_remove("BMO_HOST_HEAD")
      .envs(more.iter().copied())
      .stdin(Stdio::null());
    head
  }

  fn run(&self, agent: &str, pane: &str, more: &[(&str, &str)]) -> Output {
    run_to_end(self.head(agent, pane, more))
  }

  // A head left standing, leading a group of its own, so the program or the follower it becomes and what
  // that started go with it.
  fn spawn(&self, agent: &str, pane: &str, more: &[(&str, &str)]) -> Reaped {
    let mut head = self.head(agent, pane, more);

    head.stdout(Stdio::null());
    own_group(&mut head);
    Reaped(head.spawn().unwrap())
  }

  fn head_record(&self, agent: &str, pane: &str) -> Option<Value> {
    let path = Layout::new(self.data.path()).heads().join(agent).join(format!("{pane}.json"));

    serde_json::from_slice(&fs::read(path).ok()?).ok()
  }

  fn ask(&self, agent: &str, pid: i32) -> Answer {
    ask(
      &self.socket(),
      &Request::Ask {
        agent: agent.to_owned(),
        pane: None,
        pid,
        host_head: false,
      },
    )
    .unwrap()
  }
}

/// A head run to its end, with what it wrote. A head that does not end fails the test naming what it became,
/// and its group is ended either way, so nothing it left behind holds its streams.
fn run_to_end(mut head: Command) -> Output {
  head.stdout(Stdio::piped()).stderr(Stdio::piped());
  own_group(&mut head);

  let mut head = Reaped(head.spawn().unwrap());
  let status = head.ended("the head to end");

  signal(-head.pid(), libc::SIGKILL);

  let mut stdout = Vec::new();
  let mut stderr = Vec::new();

  head.0.stdout.take().unwrap().read_to_end(&mut stdout).unwrap();
  head.0.stderr.take().unwrap().read_to_end(&mut stderr).unwrap();
  Output {
    status,
    stdout,
    stderr,
  }
}

// The view follower a head started, by its pid and command line. Looked for by every process's parent: the
// `children` file of a running process may leave some out.
fn follower_of(pid: i32) -> Option<(i32, String)> {
  fs::read_dir("/proc")
    .unwrap()
    .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<i32>().ok())
    .filter(|child| process_stat(*child).is_some_and(|stat| stat.ppid == pid))
    .map(|child| (child, cmdline(child)))
    .find(|(_, line)| line.starts_with("tail -n 200 -F "))
}

// Whether a head follows the agent's view.
fn follows(pid: i32) -> bool {
  follower_of(pid).is_some()
}

fn cmdline(pid: i32) -> String {
  fs::read(format!("/proc/{pid}/cmdline"))
    .map(|bytes| String::from_utf8_lossy(&bytes).replace('\0', " "))
    .unwrap_or_default()
}

#[test]
fn the_program_takes_the_heads_own_process_with_the_panes_terminal_over_its_environment() {
  let root = Root::new();
  let said = root.data.path().join("said");

  root.program(
    "chat",
    &format!(
      "echo $$ $TERM $OWN ${{LEAKED:-none}} $HERDR_PANE_ID $HERDR_SOCKET_PATH > {}; sleep 3600",
      said.display()
    ),
    json!({}),
  );

  let mut head = root.spawn(
    "chat",
    "p1",
    &[("TERM", "xterm-test"), ("LEAKED", "pane"), ("HERDR_SOCKET_PATH", "/run/herdr.sock")],
  );

  // The pane's terminal and herdr's variables for the pane are handed on; nothing else of the pane's.
  let text = head.until(&root, "chat", "the program's line", || {
    fs::read_to_string(&said).ok().filter(|text| text.ends_with('\n'))
  });

  assert_eq!(text, format!("{} xterm-test program none p1 /run/herdr.sock\n", head.pid()));

  let running = root.read("chat", "running.json");

  assert_eq!(running["pid"], head.pid());
  assert_eq!(running["loop"]["pid"], head.pid());
  assert_eq!((running["identity"].as_str(), running["starts"].as_u64()), (Some("one"), Some(1)));
  assert_eq!(running["paneId"], "p1");
  assert_eq!(root.head_record("chat", "p1").unwrap()["holds"], "program");
}

#[test]
fn a_program_whose_command_names_an_error_file_writes_its_error_stream_there_and_is_not_handed_the_name() {
  let root = Root::new();
  let errors = root.data.path().join("stderr.log");
  let said = root.data.path().join("said");

  fs::write(&errors, "an earlier start\n").unwrap();
  root.program(
    "chat",
    &format!("echo ${{BMO_PANE_STDERR:-unnamed}} > {}; echo the cause >&2", said.display()),
    json!({ "command": { "args": [SH, "-c", format!("echo ${{BMO_PANE_STDERR:-unnamed}} > {}; echo the cause >&2", said.display())], "cwd": root.data.path(), "env": { "PATH": std::env::var("PATH").unwrap(), "BMO_PANE_STDERR": errors } } }),
  );

  let ended = root.run("chat", "p1", &[]);

  assert!(ended.status.success(), "{ended:?}");
  assert!(String::from_utf8_lossy(&ended.stderr).is_empty(), "{ended:?}");
  assert_eq!(fs::read_to_string(&said).unwrap(), "unnamed\n");
  assert_eq!(fs::read_to_string(&errors).unwrap(), "an earlier start\nthe cause\n");
}

// A program started under a scope a stand-in manager answers as `answer` says: its root, and the words the
// stand-in had written of the call when the head went on.
fn scoped_start(answer: &str, wait_ms: u64) -> (Root, String) {
  let root = Root::new();
  let dir = root.data.path();
  let (asked, said, busctl) = (dir.join("asked"), dir.join("said"), dir.join("busctl"));
  let script = format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {}\n{answer}\n", asked.display());

  fs::write(&busctl, script).unwrap();
  fs::set_permissions(&busctl, fs::Permissions::from_mode(0o755)).unwrap();
  fs::write(dir.join("bus"), "").unwrap();

  let scope = PaneScope {
    prefix: "a-scope-".to_owned(),
    properties: vec![Property::number("CPUWeight", 300), Property::word("Slice", "app.slice")],
    wait_ms,
    poll_ms: 5,
  };
  let path = std::env::var("PATH").unwrap();
  let echo = format!("echo ${{BMO_PANE_SCOPE:-unnamed}} > {}", said.display());

  root.program(
    "chat",
    &echo,
    json!({ "command": { "args": [SH, "-c", echo], "cwd": dir, "env": { "PATH": path, "BMO_PANE_SCOPE": scope.written() } } }),
  );

  let ended = root.run(
    "chat",
    "p1",
    &[
      ("PATH", &format!("{}:{path}", dir.display())),
      ("XDG_RUNTIME_DIR", dir.to_str().unwrap()),
    ],
  );

  assert!(ended.status.success(), "{answer}: {ended:?}");
  assert_eq!(fs::read_to_string(&said).unwrap(), "unnamed\n", "{answer}");

  let asked = fs::read_to_string(&asked).unwrap_or_default();

  (root, asked)
}

// The program's scope is asked for around the head's own process, before it becomes the program; a manager
// that refuses or stays silent leaves the program starting where it stands.
#[test]
fn a_program_named_a_scope_starts_in_it_or_where_it_stands_in_time() {
  for (answer, wait_ms) in [("exit 0", 100), ("exit 1", 3_600_000), ("exec sleep 3600", 100)] {
    // The head ends the stand-in at the scope's deadline, on a busy machine before it has written, so the case
    // runs again under a longer one until the call's words are whole, ending in its last.
    let (root, asked) = [1, 4, 16, 64]
      .into_iter()
      .map(|times| scoped_start(answer, wait_ms * times))
      .find(|(_, asked)| asked.ends_with("\n0\n"))
      .unwrap_or_else(|| panic!("{answer}: the manager's call was never written whole"));
    let words: Vec<&str> = asked.lines().collect();
    let pid = root.read("chat", "running.json")["pid"].to_string();
    let after = |name: &str| words[words.iter().position(|word| *word == name).unwrap() + 2];

    assert!(words.contains(&format!("a-scope-{pid}.scope").as_str()), "{asked}");
    assert_eq!(words[words.iter().position(|word| *word == "PIDs").unwrap() + 3], pid);
    assert_eq!(after("CPUWeight"), "300");
    assert_eq!(after("Slice"), "app.slice");
  }
}

#[test]
fn a_head_record_and_a_start_left_by_a_process_that_is_gone_read_as_absent() {
  let root = Root::new();
  let mut gone = Command::new("true").spawn().unwrap();
  let pid = gone.id() as i32;
  let birth = ProcessIdentity::of(pid).map(|one| one.birth).unwrap_or_default();

  gone.wait().unwrap();
  root.program("chat", "sleep 3600", json!({}));

  let stale = json!({ "pid": pid, "birth": birth, "holds": "program", "paneId": "old", "hostHead": false });
  let heads = Layout::new(root.data.path()).heads().join("chat");

  fs::create_dir_all(&heads).unwrap();
  fs::write(heads.join("old.json"), stale.to_string()).unwrap();
  root.write(
    "chat",
    "running.json",
    json!({ "identity": "one", "pid": pid, "birth": birth, "loop": { "pid": pid, "birth": birth }, "starts": 1, "startedAt": now_ms() }),
  );

  let mut head = root.spawn("chat", "p2", &[]);
  let pid = head.pid();

  head.until(&root, "chat", "the program's start", || {
    (root.read("chat", "running.json")["pid"] == pid).then_some(())
  });
  assert!(root.head_record("chat", "old").is_none());
  assert_eq!(root.read("chat", "running.json")["starts"], 2);
}

#[test]
fn a_program_started_often_waits_its_bound_and_holds_the_place_meanwhile() {
  let root = Root::new();
  let said = root.data.path().join("started");
  let now = now_ms();

  root.program("chat", &format!("touch {}; sleep 3600", said.display()), json!({}));
  root.write(
    "chat",
    "running.json",
    json!({ "identity": "one", "pid": 0, "birth": null, "loop": { "pid": 0, "birth": "" }, "starts": 3, "startedAt": now - 3_000, "recent": [now - 30_000, now - 20_000, now - 10_000] }),
  );

  let began = Instant::now();
  let mut head = root.spawn("chat", "p1", &[]);

  // The head writes its wait the moment it decides on it, however long a loaded machine takes to start it, and
  // the program waits its bound from then: the wait is read as soon as it stands, before the bound has passed.
  let running = head.until(&root, "chat", "the head's wait", || {
    Some(root.read("chat", "running.json")).filter(|running| running["pendingUntil"].is_u64())
  });

  // The program starts when the wait ends. How long the wait is, is read on the monotonic clock below: the wall
  // clock a virtual machine keeps is stepped as its host sets it, so two of its readings are never ordered here.
  assert_eq!(running["pendingUntil"], running["startedAt"], "{running}");
  assert_eq!(running["starts"], 4);
  // Waiting, it holds the place: a second head is shown the view.
  assert!(matches!(root.ask("chat", std::process::id() as i32), Answer::View { .. }));
  head.until(&root, "chat", "the program's start", || said.exists().then_some(()));
  assert!(began.elapsed() >= Duration::from_millis(1_900));
  assert_eq!(root.read("chat", "running.json")["pid"], head.pid());
}

#[test]
fn a_session_is_opened_until_its_record_exists_and_resumed_after() {
  let root = Root::new();
  let opened = root.data.path().join("session.jsonl");
  let restart = json!({ "args": [SH, "-c", "resume"], "cwd": root.data.path(), "env": {} });
  // Each start is a head of its own, whose program has ended by the next one.
  let start = || {
    let head = Holder::new();

    match root.ask("chat", head.0.id() as i32) {
      Answer::Program { args, .. } => args[2].clone(),
      other => panic!("{other:?}"),
    }
  };

  root.program("chat", "open", json!({ "restart": restart, "opened": opened }));

  // The first start opens it; a start after it with no record behind the session opens it again.
  assert_eq!(start(), "open");
  assert_eq!(start(), "open");
  fs::write(&opened, "").unwrap();
  assert_eq!(start(), "resume");
  assert_eq!(root.read("chat", "running.json")["starts"], 3);
}

// "the login a program's command names is readied as it starts: its directory made, its first-run screens passed and
// the program's folder trusted"
#[test]
fn the_login_a_program_names_is_readied_as_it_starts() {
  let root = Root::new();
  let login = root.data.path().join("road-home").join(".claude.json");
  let head = Holder::new();

  root.program(
    "chat",
    "true",
    json!({ "command": { "args": [SH, "-c", "true"], "cwd": root.data.path(), "env": {}, "login_file": login } }),
  );

  assert!(matches!(root.ask("chat", head.0.id() as i32), Answer::Program { .. }));

  let marked: Value = serde_json::from_str(&fs::read_to_string(&login).unwrap()).unwrap();
  let folder = root.data.path().to_str().unwrap();

  assert_eq!(marked["hasCompletedOnboarding"], true);
  assert_eq!(marked["projects"][folder]["hasTrustDialogAccepted"], true);
}

#[test]
fn a_program_that_cannot_start_is_written_down_and_the_head_ends_for_the_loop() {
  let root = Root::new();

  root.write(
    "chat",
    "program.json",
    json!({ "identity": "broken", "command": { "args": ["no-such-program-anywhere"], "cwd": root.data.path(), "env": { "PATH": "/nowhere" } }, "restart": null }),
  );

  let ended = root.run("chat", "p1", &[]);

  assert!(ended.status.success());
  assert!(String::from_utf8_lossy(&ended.stdout).contains("could not be started"));

  let failed = root.read("chat", "start-failed.json");

  assert_eq!(failed["identity"], "broken");
  assert_eq!(failed["reason"], "no-such-program-anywhere: no such executable on PATH=/nowhere");

  let running = root.read("chat", "running.json");

  assert_eq!((running["pid"].as_i64(), running["starts"].as_u64()), (Some(0), Some(1)));
}

#[test]
fn a_program_in_a_loop_rests_with_the_view_until_its_place_changes() {
  let root = Root::new();
  let said = root.data.path().join("started");
  let now = now_ms();

  root.giving_way();
  root.program("chat", &format!("touch {}; sleep 3600", said.display()), json!({}));
  root.write(
    "chat",
    "running.json",
    json!({ "identity": "one", "pid": 0, "birth": null, "loop": { "pid": 0, "birth": "" }, "starts": 6, "startedAt": now - 5_000, "recent": [now - 100_000, now - 80_000, now - 60_000, now - 40_000, now - 20_000, now - 5_000] }),
  );

  // All six stay remembered past the longest wait, so none lapses and ends the loop by itself.
  // The seventh start is not made: the head follows the view, and the place records the rest.
  let mut follower = root.spawn("chat", "p1", &[]);
  let pid = follower.pid();

  follower.until(&root, "chat", "the head to follow the view", || follows(pid).then_some(()));
  assert!(root.read("chat", "running.json")["restingSince"].is_u64());
  assert_eq!(root.read("chat", "running.json")["starts"], 6);

  // Resting, the program stands unheld and no view gives way to it, and a second head is shown the view too.
  thread::sleep(Duration::from_millis(4_000));
  assert!(follows(follower.pid()), "the view gave way to a resting program");
  assert!(matches!(root.ask("chat", std::process::id() as i32), Answer::View { .. }));
  assert!(!said.exists());

  // Another program written into the place ends the rest: the view gives way, and a head starts it at once.
  root.program("chat", &format!("touch {}; sleep 3600", said.display()), json!({ "identity": "two" }));
  follower.ended("the follower to leave the new program its place");

  let mut head = root.spawn("chat", "p1", &[]);

  head.until(&root, "chat", "the new program's start", || said.exists().then_some(()));

  let running = root.read("chat", "running.json");

  assert!(running["restingSince"].is_null() && running["pendingUntil"].is_null(), "{running}");
}

#[test]
fn a_program_whose_needed_file_is_gone_starts_nothing_says_why_and_starts_once_the_file_is_back() {
  let root = Root::new();
  let said = root.data.path().join("started");
  let config = root.data.path().join("chat.mcp.json");

  root.giving_way();
  root.program(
    "chat",
    &format!("touch {}; sleep 3600", said.display()),
    json!({ "needs": [config.clone()] }),
  );

  // Freshly written, the program waits for its file: the head follows the view, nothing is started, and no
  // failure is said yet, since a node's link may still be bringing the file.
  let mut follower = root.spawn("chat", "p1", &[]);
  let pid = follower.pid();

  follower.until(&root, "chat", "the head to follow the view", || follows(pid).then_some(()));
  assert!(root.read("chat", "running.json").is_null());
  assert!(root.read("chat", "start-failed.json").is_null());

  // Written long enough ago, the place says which file keeps it from starting, and the view still stands.
  let program = root.place("chat").join("program.json");

  fs::File::options()
    .write(true)
    .open(&program)
    .unwrap()
    .set_modified(SystemTime::now() - Duration::from_secs(60))
    .unwrap();
  assert!(matches!(root.ask("chat", std::process::id() as i32), Answer::View { .. }));

  let failed = root.read("chat", "start-failed.json");

  assert_eq!(failed["identity"], "one");
  assert_eq!(failed["reason"], format!("{}: a file its command names is not there", config.display()));
  thread::sleep(Duration::from_millis(1_000));
  assert!(follows(follower.pid()), "the view gave way to a program with no file");
  assert!(!said.exists());

  // The file back, the view gives way and a head starts the program.
  fs::write(&config, "{}").unwrap();
  follower.ended("the follower to leave a program whose file is back its place");

  let mut head = root.spawn("chat", "p1", &[]);

  head.until(&root, "chat", "the program's start", || said.exists().then_some(()));
}

#[test]
fn a_program_held_elsewhere_gets_the_view_and_the_view_gives_way_once_it_is_not() {
  let root = Root::new();
  let holder = Holder::new();

  root.giving_way();
  root.program("chat", "sleep 3600", json!({}));
  root.held_by("chat", &holder);

  let mut follower = root.spawn("chat", "p2", &[]);

  let pid = follower.pid();
  let (_, line) = follower.until(&root, "chat", "the head to follow the view", || follower_of(pid));

  assert!(line.ends_with("agent-host/views/chat "), "{line}");
  assert_eq!(root.head_record("chat", "p2").unwrap()["holds"], "view");

  assert!(follower.running(), "the view gave way while the program was held");
  drop(holder);

  // Nobody holds the program now, and the follower ends so its loop can start the program there.
  follower.ended("the follower to leave the program its place");
}

#[test]
fn a_head_opened_for_a_host_beside_the_program_lets_go_and_no_host_is_a_line_and_a_clean_end() {
  let root = Root::new();
  let holder = Holder::new();

  root.program("chat", "sleep 3600", json!({}));
  root.held_by("chat", &holder);

  let let_go = root.run("chat", "p3", &[("BMO_HOST_HEAD", "1")]);

  assert_eq!(let_go.status.code(), Some(3));

  // A host agent's pane, with nothing written, is its view whatever opened it.
  let host = Root::new();
  let mut view = host.spawn("gate", "p4", &[("BMO_HOST_HEAD", "1")]);
  let pid = view.pid();

  view.until(&host, "gate", "the head to follow the view", || follows(pid).then_some(()));

  let nowhere = tempfile::tempdir().unwrap();
  let mut unanswered = Command::new(head_binary());

  unanswered.arg("chat").env("BMO_DATA_DIR", nowhere.path()).stdin(Stdio::null());

  let unanswered = run_to_end(unanswered);

  assert!(unanswered.status.success());
  assert!(String::from_utf8_lossy(&unanswered.stdout).contains("does not answer"));
}

// The pane's loop, as the launcher writes it: a program ended by a signal is started again, and only
// `HEAD_STOPPED` ends the loop.
#[test]
fn the_loop_starts_the_head_again_after_a_signal_and_stops_only_on_head_stopped() {
  let root = Root::new();
  let looped = |more: &[(&str, &str)]| {
    let mut shell = Command::new(SH);

    shell
      .args([
        "-c",
        "while :; do \"$1\" \"$2\"; case $? in 3) exit 0;; esac; sleep 1; done",
        "bmo-head-chat",
        head_binary(),
        "chat",
      ])
      .env("BMO_DATA_DIR", root.data.path())
      .env("HERDR_PANE_ID", "p1")
      .env_remove("BMO_HOST_HEAD")
      .envs(more.iter().copied())
      .stdin(Stdio::null())
      .stdout(Stdio::null());
    own_group(&mut shell);
    Reaped(shell.spawn().unwrap())
  };

  root.program("chat", "sleep 3600", json!({}));

  let mut pane = looped(&[]);

  let first = pane.until(&root, "chat", "the program to stand", || {
    let first = root.read("chat", "running.json")["pid"].as_i64().unwrap_or(0) as i32;
    // A shell that runs one command in its own place, as bash does, leaves the command alone in the process.
    let stands = first > 0
      && ["/bin/sh -c sleep 3600", "sleep 3600"]
        .iter()
        .any(|stood| cmdline(first).starts_with(stood));

    stands.then_some(first)
  });

  signal(first, libc::SIGTERM);

  pane.until(&root, "chat", "the program's second start", || {
    let running = root.read("chat", "running.json");
    let again =
      running["starts"] == 2 && running["pid"] != first && alive(running["pid"].as_i64().unwrap() as i32);

    again.then_some(())
  });
  assert!(pane.running(), "the loop ended on a signal");

  // A head opened for a host beside the program is told to let go, and its loop ends with it.
  let mut beside = looped(&[("BMO_HOST_HEAD", "1"), ("HERDR_PANE_ID", "p9")]);

  assert!(beside.ended("the loop of a head told to let go").success());
  assert!(pane.running());
}

// A follower lets go once it is no longer the host's (docs/agent-control.md): its view file taken from under
// it, or the host's record of its pane dropped, the head ends its follower and itself, so the loop asks again.
#[test]
fn a_follower_whose_view_or_record_is_gone_ends_with_its_follower_for_the_loop_to_ask_again() {
  let root = Root::new();

  for (pane, gone) in [("p5", "view"), ("p6", "record")] {
    let mut head = root.spawn("idle", pane, &[]);

    let pid = head.pid();
    let (follower, _) = head.until(&root, "idle", "the head to follow the view", || follower_of(pid));
    let layout = Layout::new(root.data.path());

    match gone {
      "view" => fs::remove_file(layout.view("idle")).unwrap(),
      _ => fs::remove_dir_all(layout.agent_heads("idle")).unwrap(),
    }

    head.ended(&format!("the head whose {gone} is gone to end"));
    wait::until(
      "the follower to end with its head",
      || (!alive(follower)).then_some(()),
      || None,
      || format!("{gone}: `{}`", cmdline(follower)),
    );
  }
}
