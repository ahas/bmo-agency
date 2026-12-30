//! What a run leaves running, taken down when the run ends (docs/run-groups.md): a run's processes found
//! by its name inside its window and by its place outside its program's session, killed where they ignore
//! the ask; and the launcher and its reaper leaving nothing of a run behind, whether its program finished,
//! was hung up on or was killed.

use std::ffi::OsString;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use agency_server::door::place_run::{begin_run, end_run, goes_on};
use agency_server::now_ms;
use agent_host::identity::ProcessIdentity;
use run_groups::{
  KeptShell, LAUNCH_VERB, Mark, PLACE_VARIABLE, RUN_NAME, Record, StandingRun, Timing, end_of_standing_run,
  end_record, keep, keep_standing_run, kept_path, record_path, sweep, take_down, ticks_now,
};

use crate::support::binary;

// How long a condition the test waits on may take before the test fails.
const BOUND: Duration = Duration::from_secs(30);

// The open files a launched run may hold at once: well under the number of processes any machine runs, as a
// unit's soft limit is under a busy machine's, so a take-down that held a file for each process it read would
// miss the run's own.
const FEW_FILES: libc::rlim_t = 32;

// A take-down's waits, short: the test's processes end at once on what they are sent.
const SHORT: Timing = Timing {
  grace: Duration::from_millis(300),
  kill_wait: Duration::from_secs(5),
  look: Duration::from_millis(20),
};

fn wait_until(what: &str, mut holds: impl FnMut() -> bool) {
  let deadline = Instant::now() + BOUND;

  while !holds() {
    assert!(Instant::now() < deadline, "{what} did not come within {BOUND:?}");
    std::thread::sleep(Duration::from_millis(20));
  }
}

fn start_tick(pid: u32) -> u64 {
  procfs::process::Process::new(pid as i32)
    .and_then(|process| process.stat())
    .map(|stat| stat.starttime)
    .unwrap()
}

fn runs(pid: u32) -> bool {
  procfs::process::Process::new(pid as i32)
    .and_then(|process| process.stat())
    .is_ok_and(|stat| stat.state != 'Z')
}

// Every process still running whose environment names `value` under `variable`.
fn named(variable: &str, value: &str) -> Vec<i32> {
  let Ok(all) = procfs::process::all_processes() else { return vec![] };

  all
    .flatten()
    .filter(|process| process.stat().is_ok_and(|stat| stat.state != 'Z'))
    .filter(|process| {
      process
        .environ()
        .is_ok_and(|environ| environ.get(&OsString::from(variable)).is_some_and(|named| named == value))
    })
    .map(|process| process.pid)
    .collect()
}

// Takes down everything a test marked, however the test ended, with the children it started reaped.
struct Marked {
  variable: &'static str,
  value: String,
  children: Vec<Child>,
}

impl Marked {
  fn new(variable: &'static str, value: String) -> Self {
    Self {
      variable,
      value,
      children: vec![],
    }
  }

  fn start(&mut self, script: &str, value: &str) -> u32 {
    let child = Command::new("setsid")
      .args(["sh", "-c", script])
      .env(self.variable, value)
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .spawn()
      .unwrap();
    let pid = child.id();

    self.children.push(child);
    pid
  }

  fn reap(&mut self) {
    for child in &mut self.children {
      let _ = child.try_wait();
    }
  }
}

impl Drop for Marked {
  fn drop(&mut self) {
    for pid in named(self.variable, &self.value)
      .into_iter()
      .chain(named(self.variable, &format!("{}-other", self.value)))
    {
      // SAFETY: a signal to a process by its number touches nothing of this process's memory.
      unsafe {
        libc::kill(pid, libc::SIGKILL);
      }
    }

    for child in &mut self.children {
      let _ = child.kill();
      let _ = child.wait();
    }
  }
}

// A name no other test of this run holds, since the tests run at once.
fn unique(what: &str) -> String {
  static TAKEN: AtomicUsize = AtomicUsize::new(0);

  format!("{what}-{}-{}", std::process::id(), TAKEN.fetch_add(1, Ordering::Relaxed))
}

#[test]
fn a_run_is_taken_down_by_its_name_inside_its_window_and_what_ignores_the_ask_is_killed() {
  let name = unique("run-window");
  let mut marked = Marked::new(RUN_NAME, name.clone());
  let other = marked.start("exec sleep 600", &format!("{name}-other"));
  let deaf = marked.start("trap '' TERM; sleep 600 & wait", &name);
  let daemon = marked.start("exec sleep 600", &name);

  wait_until("the deaf shell's sleep", || named(RUN_NAME, &name).len() >= 3);

  let newest = named(RUN_NAME, &name).into_iter().map(|pid| start_tick(pid as u32)).max().unwrap();

  wait_until("a later clock tick", || ticks_now() > newest + 1);

  let later = marked.start("exec sleep 600", &name);
  let until = start_tick(later);

  let taken = take_down(
    &Mark::Run {
      name: name.clone(),
      from: 0,
      until: Some(until),
      group: None,
      spare: Default::default(),
    },
    SHORT,
  );

  marked.reap();

  assert!(taken.found.len() >= 3, "found {:?}", taken.found);
  assert!(!taken.left);
  assert!(!runs(deaf) && !runs(daemon), "the run's own processes still run");
  assert_eq!(named(RUN_NAME, &name), [later as i32], "only the later run's process stands");
  assert!(runs(other), "a process of another name was taken");
}

#[test]
fn a_standing_programs_run_takes_down_only_what_began_since_outside_the_programs_session() {
  let place = unique("/places/standing");
  let mut marked = Marked::new(PLACE_VARIABLE, place.clone());
  let before = marked.start("exec sleep 600", &place);

  wait_until("a later clock tick", || ticks_now() > start_tick(before) + 1);

  let from = ticks_now();
  let program = marked.start("sleep 600 & wait", &place);
  let server = marked.start("exec sleep 600", &place);

  wait_until("the program's own child", || named(PLACE_VARIABLE, &place).len() >= 4);

  let taken = take_down(
    &Mark::Place {
      place: place.clone(),
      from,
      program_session: program as i32,
      spare: Default::default(),
    },
    SHORT,
  );

  marked.reap();

  assert_eq!(taken.found.iter().map(|seen| seen.pid).collect::<Vec<_>>(), [server as i32]);
  assert!(!runs(server));
  assert!(runs(before) && runs(program), "what the run did not start was taken");
  assert_eq!(named(PLACE_VARIABLE, &place).len(), 3, "the program's own child was taken");
}

// A run put into a standing program as the door puts one in: the place's run begun, the program standing in
// a session of its own, and the run recorded with its window open.
struct PutRun {
  data: tempfile::TempDir,
  place: std::path::PathBuf,
  record: std::path::PathBuf,
  marked: Marked,
  program: u32,
}

impl PutRun {
  fn new() -> Self {
    let data = tempfile::tempdir().unwrap();
    let place = data.path().join("agent-places").join(unique("worker"));
    let execution = unique("bmo-execution");
    let mut marked = Marked::new(PLACE_VARIABLE, place.to_string_lossy().into_owned());
    let program = marked.start("sleep 600 & wait", &place.to_string_lossy());

    wait_until("a later clock tick", || ticks_now() > start_tick(program) + 1);
    std::fs::create_dir_all(&place).unwrap();

    let from = ticks_now();

    begin_run(&place, "job-1", "a job", 1_000, Default::default()).unwrap();
    keep_standing_run(
      data.path(),
      &execution,
      "job-1",
      "/checkouts/web",
      ProcessIdentity::of(program as i32).unwrap(),
      StandingRun::new(&place, from, 1_000),
    )
    .unwrap();

    Self {
      record: record_path(data.path(), &execution),
      data,
      place,
      marked,
      program,
    }
  }

  fn read(&self) -> Record {
    Record::read(&self.record).unwrap()
  }
}

#[test]
fn a_standing_programs_run_goes_until_its_place_run_ends_or_moves_on() {
  let run = PutRun::new();

  assert!(run.read().goes(goes_on), "the run's own place run reads as ended");

  begin_run(&run.place, "job-1", "a job", 2_000, Default::default()).unwrap();
  assert!(!run.read().goes(goes_on), "the next run put into the program reads as this one");

  begin_run(&run.place, "job-1", "a job", 1_000, Default::default()).unwrap();
  end_run(&run.place, 3_000).unwrap();
  assert!(!run.read().goes(goes_on), "the ended run reads as going");
}

#[test]
fn a_standing_programs_run_whose_end_was_missed_is_taken_down_from_its_record() {
  let mut run = PutRun::new();
  let place = run.place.to_string_lossy().into_owned();
  let deaf = run.marked.start("trap '' TERM; sleep 600 & wait", &place);
  let server = run.marked.start("exec sleep 600", &place);

  wait_until("the deaf shell's sleep", || named(PLACE_VARIABLE, &place).len() >= 5);
  end_run(&run.place, 3_000).unwrap();

  let record = run.read();

  assert!(!record.goes(goes_on));

  let line = end_record(run.data.path(), &run.record, &record, SHORT);

  run.marked.reap();

  assert!(line.is_some_and(|line| line.contains("run job-1 in /checkouts/web")));
  assert!(!runs(deaf) && !runs(server), "what the run started still runs");
  assert!(runs(run.program), "the standing program was taken with its run");
  assert_eq!(named(PLACE_VARIABLE, &place).len(), 2, "the program's own child was taken");
  assert!(!run.record.exists(), "the record of a run taken down whole was left");
}

// How a launched run's program comes to its end.
#[derive(Clone, Copy, Debug)]
enum Ending {
  Finishes,
  HungUp,
  Killed,
}

// A run launched as a pane launches it: a background process, a daemon that leaves the program's session
// and is re-parented, and one that moves itself out of the run's group as a browser does; then the program
// ends the way the test asks. Nothing of the run is left once its reaper is done, though the launcher, its
// reaper and the run may hold only a few files open.
fn a_launched_run_leaves_nothing(ending: Ending) {
  let data = tempfile::tempdir().unwrap();
  let name = unique("run-launched");
  let mut marked = Marked::new(RUN_NAME, name.clone());
  let record = record_path(data.path(), &unique("bmo-execution"));
  let own_group = std::fs::read_to_string("/proc/self/cgroup")
    .ok()
    .and_then(|line| Some(Path::new("/sys/fs/cgroup").join(line.trim().strip_prefix("0::/")?)))
    .unwrap_or_default();
  let end = match ending {
    Ending::Finishes => "exit 0",
    Ending::HungUp | Ending::Killed => "exec sleep 600",
  };
  let script = format!(
    "sleep 600 & setsid sleep 600 & sh -c 'echo $$ > \"$ESCAPE_TO/cgroup.procs\" 2>/dev/null; exec setsid sleep 600' & {end}"
  );
  let mut launch = Command::new(binary::path("bmo-agency"));

  launch
    .args([LAUNCH_VERB, &name, "--record"])
    .arg(&record)
    .args(["--", "sh", "-c", &script])
    .env(RUN_NAME, &name)
    .env("ESCAPE_TO", &own_group)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());

  // SAFETY: getrlimit and setrlimit are async-signal-safe and touch only the child's own limit.
  unsafe {
    launch.pre_exec(|| {
      let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
      };

      if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) < 0 {
        return Err(std::io::Error::last_os_error());
      }

      limit.rlim_cur = limit.rlim_cur.min(FEW_FILES);

      if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) < 0 {
        return Err(std::io::Error::last_os_error());
      }

      Ok(())
    });
  }

  let mut program = launch.spawn().unwrap();
  let pid = program.id();

  wait_until("the launcher's record with its reaper", || {
    Record::read(&record).is_some_and(|written| written.reaper.is_some())
  });

  let written = Record::read(&record).unwrap();
  let reaper = written.reaper.clone().unwrap();

  assert_eq!(written.program.pid, pid as i32, "the program keeps the launcher's process");
  assert_eq!(written.run, name);

  if !matches!(ending, Ending::Finishes) {
    wait_until("the run's processes", || named(RUN_NAME, &name).len() >= 4);

    let sent = if matches!(ending, Ending::HungUp) { libc::SIGHUP } else { libc::SIGKILL };

    // SAFETY: a signal to the test's own child touches nothing of this process's memory.
    unsafe {
      libc::kill(pid as i32, sent);
    }
  }

  let _ = program.wait();
  marked.children.push(program);

  wait_until("the record removed", || !record.exists());
  wait_until("the reaper gone", || !runs(reaper.pid as u32));

  assert_eq!(named(RUN_NAME, &name), Vec::<i32>::new(), "{ending:?}: the run left processes behind");

  if let Some(group) = &written.group {
    assert!(!group.exists(), "{ending:?}: the run's group was left");
  }

  let log = std::fs::read_to_string(data.path().join("run-groups.log")).unwrap_or_default();

  assert!(log.contains(&format!("run {name} ")), "{ending:?}: no line was written: {log}");
}

#[test]
fn a_run_that_finishes_leaves_nothing_running() {
  a_launched_run_leaves_nothing(Ending::Finishes);
}

#[test]
fn a_run_hung_up_on_as_a_stop_closes_its_pane_leaves_nothing_running() {
  a_launched_run_leaves_nothing(Ending::HungUp);
}

#[test]
fn a_run_whose_program_is_killed_leaves_nothing_running() {
  a_launched_run_leaves_nothing(Ending::Killed);
}

// A shell kept as a job's end keeps it: `pid` its one recorded process.
fn kept_shell(pid: u32, group: Option<PathBuf>, kept_at: i64) -> KeptShell {
  KeptShell {
    job: 1,
    run: "job-1".to_owned(),
    task: "shell-1".to_owned(),
    command: "a build".to_owned(),
    description: None,
    backgrounded_at: 0,
    kept_at,
    processes: vec![ProcessIdentity::of(pid as i32).unwrap()],
    output: "/tasks/shell-1.output".to_owned(),
    log: None,
    cwd: "/checkouts/web".to_owned(),
    group,
  }
}

#[tokio::test]
async fn a_kept_shell_outlives_its_runs_take_down_and_the_sweep_ends_it_past_its_bound() {
  let data = tempfile::tempdir().unwrap();
  let name = unique("run-kept");
  let execution = unique("bmo-execution");
  let mut marked = Marked::new(RUN_NAME, name.clone());
  let record = record_path(data.path(), &execution);
  let said = data.path().join("kept-pid");
  let script = "setsid sh -c 'echo $$ > \"$SAID\"; sleep 600 & wait' & \
    sh -c \"trap '' TERM; exec sleep 600\" & exec sleep 600";
  let mut program = Command::new(binary::path("bmo-agency"))
    .args([LAUNCH_VERB, &name, "--record"])
    .arg(&record)
    .args(["--", "sh", "-c", script])
    .env(RUN_NAME, &name)
    .env("SAID", &said)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .spawn()
    .unwrap();
  let pid = program.id();
  let mut kept = 0;

  wait_until("the kept shell's pid", || {
    kept = std::fs::read_to_string(&said)
      .ok()
      .and_then(|said| said.trim().parse().ok())
      .unwrap_or(0);
    kept > 0
  });
  wait_until("the run's processes", || named(RUN_NAME, &name).len() >= 4);
  wait_until("the launcher's record with its reaper", || {
    Record::read(&record).is_some_and(|written| written.reaper.is_some())
  });

  let written = Record::read(&record).unwrap();
  let reaper = written.reaper.clone().unwrap().pid as u32;
  let group = written.group.clone();

  keep(data.path(), &execution, &[kept_shell(kept, group.clone(), now_ms())]).unwrap();
  end_record(data.path(), &record, &written, SHORT);

  let _ = program.wait();

  marked.children.push(program);
  wait_until("the reaper gone", || !runs(reaper));

  let mut standing = named(RUN_NAME, &name);

  standing.sort_unstable();
  assert!(!runs(pid), "the run's program still runs");
  assert_eq!(standing.len(), 2, "only the kept shell and what it began stand: {standing:?}");
  assert!(standing.contains(&(kept as i32)), "the kept shell was taken");
  assert!(!record.exists(), "the record of a run with nothing but kept work was left");

  if let Some(group) = &group {
    assert!(group.exists(), "the group holding the kept shell was removed");
  }

  assert_eq!(sweep(data.path(), None, goes_on).await, Vec::<String>::new());
  assert!(runs(kept), "a kept shell inside its bound was ended");

  keep(data.path(), &execution, &[kept_shell(kept, group.clone(), 0)]).unwrap();

  let lines = sweep(data.path(), None, goes_on).await;

  assert_eq!(named(RUN_NAME, &name), Vec::<i32>::new(), "the kept shell outran its bound");
  assert!(
    lines.iter().any(|line| line.starts_with("kept run job-1 in /checkouts/web")),
    "{lines:?}"
  );
  assert!(!kept_path(data.path(), &execution).exists());

  if let Some(group) = &group {
    assert!(!group.exists(), "the kept shell's group was left");
  }

  let log = std::fs::read_to_string(data.path().join("run-groups.log")).unwrap();

  assert!(log.contains("kept run job-1 in /checkouts/web"), "{log}");
}

#[tokio::test]
async fn a_record_of_kept_shells_that_have_ended_is_removed_with_its_empty_group() {
  let data = tempfile::tempdir().unwrap();
  let group = data.path().join("group");
  let mut ended = Command::new("true").spawn().unwrap();
  let shell = kept_shell(ended.id(), Some(group.clone()), now_ms());

  ended.wait().unwrap();
  std::fs::create_dir(&group).unwrap();
  keep(data.path(), "bmo-execution-ended", &[shell]).unwrap();

  assert_eq!(sweep(data.path(), None, goes_on).await, Vec::<String>::new());
  assert!(!kept_path(data.path(), "bmo-execution-ended").exists());
  assert!(!group.exists());
}

#[tokio::test]
async fn a_standing_programs_run_end_passes_over_a_kept_shell() {
  let mut run = PutRun::new();
  let place = run.place.to_string_lossy().into_owned();
  let kept = run.marked.start("exec sleep 600", &place);
  let server = run.marked.start("exec sleep 600", &place);

  wait_until("both shells", || named(PLACE_VARIABLE, &place).len() >= 4);
  keep(run.data.path(), "bmo-execution-kept", &[kept_shell(kept, None, now_ms())]).unwrap();

  let execution = run.record.file_stem().unwrap().to_string_lossy().into_owned();
  let from = run.read().standing.unwrap().from;
  let program = Some(run.program as i32);

  end_of_standing_run(run.data.path(), &execution, "job-1", &run.place, from, program).await;
  run.marked.reap();

  assert!(!runs(server), "what the run started still runs");
  assert!(runs(kept), "the kept shell was taken");
  assert!(!run.record.exists());
}

// A run started through the launcher as a pane starts it, answering its exit code and the lines left of it.
fn launched(data: &Path, name: &str, program: &[&str]) -> (Option<i32>, String) {
  let _marked = Marked::new(RUN_NAME, name.to_owned());
  let record = record_path(data, &unique("bmo-execution"));
  let status = Command::new(binary::path("bmo-agency"))
    .args([LAUNCH_VERB, name, "--record"])
    .arg(&record)
    .arg("--")
    .args(program)
    .env(RUN_NAME, name)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status()
    .unwrap();

  wait_until("the record removed", || !record.exists());

  (status.code(), std::fs::read_to_string(data.join("run-groups.log")).unwrap_or_default())
}

#[test]
fn a_program_that_cannot_be_started_leaves_a_line() {
  let data = tempfile::tempdir().unwrap();
  let name = unique("run-missing");
  let (code, log) = launched(data.path(), &name, &["/nowhere/no-such-program"]);

  assert_eq!(code, Some(127));
  assert!(log.contains(&format!("run {name}: starting /nowhere/no-such-program failed:")), "{log}");
}

#[test]
fn a_run_whose_record_cannot_be_written_still_runs_and_leaves_a_line() {
  let data = tempfile::tempdir().unwrap();
  let name = unique("run-unrecorded");

  std::fs::write(data.path().join("run-groups"), "").unwrap();

  let (code, log) = launched(data.path(), &name, &["sh", "-c", "exit 3"]);

  assert_eq!(code, Some(3));
  assert!(log.contains(&format!("run {name}: writing the record failed:")), "{log}");
}

/// takes down what stands in the scopes of its run's commands though nothing names the run, spares what is
/// kept there and leaves another run's scopes alone
#[test]
fn a_run_s_commands_scopes_go_with_it() {
  let user = tempfile::tempdir().unwrap();
  let manager = user.path().join("user@1000.service");
  let execution = unique("bmo-execution");
  let id = execution.strip_prefix("bmo-execution-").unwrap();
  let mut marked = Marked::new(RUN_NAME, unique("scoped"));
  let start = |marked: &mut Marked, scope: String| {
    let pid = marked.start("exec sleep 60", "another-name");
    let folder = manager.join("bmo.slice/bmo-command.slice").join(scope);

    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("cgroup.procs"), format!("{pid}\n")).unwrap();
    pid
  };
  let own = start(&mut marked, format!("bmo-command-{id}-toolu_1.scope"));
  let kept = start(&mut marked, format!("bmo-command-{id}-toolu_2.scope"));
  let others = start(&mut marked, format!("bmo-command-{id}0-toolu_1.scope"));
  let mark = Mark::Run {
    name: marked.value.clone(),
    from: 0,
    until: None,
    group: Some(manager.join("app.slice/herdr.service").join(&execution)),
    spare: [(kept as i32, start_tick(kept))].into_iter().collect(),
  };
  let taken = take_down(&mark, SHORT);

  marked.reap();

  assert!(!taken.left, "{taken:?}");
  assert_eq!(taken.found.iter().map(|seen| seen.pid).collect::<Vec<_>>(), [own as i32]);
  assert!(!runs(own) && runs(kept) && runs(others));

  for pid in [kept, others] {
    // SAFETY: a signal to a process by its number touches nothing of this process's memory.
    unsafe {
      libc::kill(pid as i32, libc::SIGKILL);
    }
  }
}
