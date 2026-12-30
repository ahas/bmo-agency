//! The idle share counts the time a command waited for a processor, so a busy machine cuts no working one, while
//! the stall rule does not (docs/agent-control.md, 「A run's tool calls are held to a clock」).

use std::os::unix::process::CommandExt as _;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use agency_server::door::tool_clock::{
  BackgroundCall, BackgroundClock, BackgroundCut, Owns, ProcessorWait, ToolClock,
};
use agency_server::now_ms;
use policy::tool_clock::TOOL_CLOCK;

const PATIENCE: Duration = Duration::from_secs(30);
const SPINNING: &str = "while :; do :; done";

// A process group of the test's own, killed with everything under it when the test lets it go.
struct Group(Child);

impl Group {
  fn spawn(program: &str, args: &[&str]) -> Self {
    Self(
      Command::new(program)
        .args(args)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap(),
    )
  }

  fn pid(&self) -> i32 {
    i32::try_from(self.0.id()).unwrap()
  }
}

impl Drop for Group {
  fn drop(&mut self) {
    // SAFETY: a signal sent to the process group this test started.
    unsafe {
      libc::kill(-self.pid(), libc::SIGKILL);
    }

    let _ = self.0.wait();
  }
}

fn a_processor() -> String {
  // SAFETY: an all-zero set is an empty one, which the call fills for this process within the size it is told.
  let mut allowed: libc::cpu_set_t = unsafe { std::mem::zeroed() };
  let read = unsafe { libc::sched_getaffinity(0, std::mem::size_of_val(&allowed), &raw mut allowed) };

  assert_eq!(read, 0, "{}", std::io::Error::last_os_error());

  (0..libc::CPU_SETSIZE as usize)
    // SAFETY: every number below the set's size stands inside it.
    .find(|&one| unsafe { libc::CPU_ISSET(one, &allowed) })
    .expect("a processor to run on")
    .to_string()
}

fn crowd(processor: &str) -> Vec<Group> {
  (0..20)
    .map(|_| Group::spawn("taskset", &["-c", processor, "sh", "-c", SPINNING]))
    .collect()
}

// A program whose one command is `script`, run by `shell`, and that command as the clock is handed it.
fn running(shell: &str, script: &str) -> (Group, BackgroundCall) {
  let line = format!("{shell} '{script}' & wait");
  let program = Group::spawn("sh", &["-c", &line]);
  let call = BackgroundCall {
    id: script.to_owned(),
    command: script.to_owned(),
    owns: Owns::Command {
      command: script.to_owned(),
      started_at: now_ms(),
    },
    started_at: now_ms(),
  };

  (program, call)
}

fn clock(stall_ms: i64, window_ms: i64) -> BackgroundClock {
  let mut clock = ToolClock {
    min_ms: 0,
    stall_ms,
    look_ms: 0,
    ..ToolClock::from(&TOOL_CLOCK.call)
  };

  clock.silent.window_ms = window_ms;
  clock.silent.idle_cpu_percent = 30;

  BackgroundClock::new(clock)
}

async fn looked(clock: &mut BackgroundClock, program: &Group, call: &BackgroundCall) -> Vec<BackgroundCut> {
  clock.look(program.pid(), std::slice::from_ref(call), now_ms()).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_starved_of_a_processor_is_not_cut_as_idle_and_a_sleeping_one_is() {
  let processor = a_processor();
  let _crowd = crowd(&processor);
  let (spinning, spin) = running(&format!("taskset -c {processor} sh -c"), SPINNING);
  let (sleeping, sleep) = running("sh -c", "sleep 600; :");
  let mut over_spinner = clock(i64::MAX / 4, 1_000);
  let mut over_sleeper = clock(i64::MAX / 4, 1_000);
  let mut sleeper_cuts = Vec::new();
  let began = Instant::now();

  // Several windows of the spinner, and as long past them as the sleeper's cut takes.
  while began.elapsed() < Duration::from_secs(4) || sleeper_cuts.is_empty() {
    assert!(began.elapsed() < PATIENCE, "the sleeping command is cut");
    assert_eq!(looked(&mut over_spinner, &spinning, &spin).await, Vec::new());
    sleeper_cuts.extend(looked(&mut over_sleeper, &sleeping, &sleep).await);
    tokio::time::sleep(Duration::from_millis(100)).await;
  }

  assert!(!sleeper_cuts[0].stalled, "cut for standing idle");
}

// How long the program's one child has waited for a processor; none before it has a child or once it is gone.
fn child_waited_ns(program: &Group) -> Option<u64> {
  let pid = program.pid();
  let children = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).ok()?;
  let child = children.split_whitespace().next()?;
  let line = std::fs::read_to_string(format!("/proc/{child}/schedstat")).ok()?;

  line.split_whitespace().nth(1)?.parse().ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stuck_command_that_only_wakes_now_and_then_is_still_cut_for_its_stall() {
  let processor = a_processor();
  let _crowd = crowd(&processor);
  let (program, call) =
    running(&format!("taskset -c {processor} perl -e"), "select(undef, undef, undef, 0.1) while 1");
  let mut over = clock(3_000, i64::MAX / 4);
  let mut waits = Vec::new();
  let began = Instant::now();
  let cut = loop {
    assert!(began.elapsed() < PATIENCE, "the stuck command is cut");
    waits.extend(child_waited_ns(&program));

    if let Some(cut) = looked(&mut over, &program, &call).await.pop() {
      break cut;
    }

    tokio::time::sleep(Duration::from_millis(100)).await;
  };

  assert!(cut.stalled);
  assert!(
    waits.last() > waits.first(),
    "it waited for the crowded processor while it stood: {waits:?}"
  );
}

// The wait counted across one silent window of looks 10 seconds apart, the waits growing by 3 percent of each
// span and `ready` saying at which looks a thread stood ready to run; and the idle share of that window.
fn counted(ready: impl Fn(i64) -> bool) -> (i64, i64) {
  let span_ms = 10_000;
  let window_ms = i64::try_from(TOOL_CLOCK.call.silent.window_seconds).unwrap() * 1_000;
  let idle_ms = window_ms * i64::try_from(TOOL_CLOCK.call.silent.idle_cpu_percent).unwrap() / 100;
  let mut wait = ProcessorWait::default();
  let first = wait.add_ms(0, 0, ready(0));
  let last = (1..=window_ms / span_ms)
    .map(|look| wait.add_ms(look * span_ms, 300_000_000, ready(look)))
    .last()
    .unwrap();

  (last - first, idle_ms)
}

#[test]
fn a_command_ready_look_after_look_is_not_idle_however_little_its_counted_wait_grew() {
  let (waited_ms, idle_ms) = counted(|_| true);

  assert!(waited_ms > idle_ms, "{waited_ms} ms counted, {idle_ms} ms is idle");
}

#[test]
fn a_command_ready_at_one_look_alone_each_time_counts_only_what_its_wait_grew() {
  let (waited_ms, idle_ms) = counted(|look| look % 2 == 0);

  assert!(waited_ms < idle_ms, "{waited_ms} ms counted, {idle_ms} ms is idle");
}
