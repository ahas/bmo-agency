//! The stop's guard (docs/sessions.md, 「A restart hands the session over」): a thread outside the server's async
//! runtime that hears the stop's signal itself and ends the process once the stop's deadline has passed, whatever
//! the runtime is doing, and that reports the runtime stalled, with every thread's stack, where the beat the
//! runtime gives has not come for the stall span. Nothing it does goes through the runtime, so a runtime that no
//! longer turns neither keeps the process from ending nor goes unreported.

use std::io::{ErrorKind, PipeReader, PipeWriter, Read};
use std::os::fd::AsRawFd;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use policy::drain::DRAIN;

// How long the stacks' dump may take before it is cut, and how often the guard looks at it meanwhile.
const DUMP_BOUND: Duration = Duration::from_secs(60);
const DUMP_LOOK: Duration = Duration::from_millis(200);

/// How often the runtime gives its beat in the server.
pub const BEAT: Duration = Duration::from_secs(1);

/// The spans the guard keeps.
#[derive(Clone, Copy, Debug)]
pub struct Spans {
  /// How long after the stop's signal the process is ended.
  pub deadline: Duration,
  /// How long the runtime may go without its beat before it is reported stalled.
  pub stall: Duration,
  /// How often the guard looks, signal or none.
  pub look: Duration,
}

impl Spans {
  /// The spans `policy/drain.toml` sets, looked at every second.
  pub fn of_policy() -> Self {
    Self {
      deadline: Duration::from_secs(DRAIN.stop_deadline_seconds),
      stall: Duration::from_secs(DRAIN.stall_seconds),
      look: Duration::from_secs(1),
    }
  }
}

/// The count the runtime raises while it turns.
#[derive(Clone, Default)]
pub struct Beat(Arc<AtomicU64>);

impl Beat {
  /// One beat given.
  pub fn give(&self) {
    self.0.fetch_add(1, Ordering::Relaxed);
  }

  /// The beats given so far.
  pub fn count(&self) -> u64 {
    self.0.load(Ordering::Relaxed)
  }

  /// A beat given every `span` by a task of the runtime this is called on, for as long as it turns.
  pub fn keep(&self, span: Duration) {
    let beat = self.clone();

    tokio::spawn(async move {
      let mut every = tokio::time::interval(span);

      loop {
        every.tick().await;
        beat.give();
      }
    });
  }
}

/// What the guard has the process do at a look.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
  /// No beat has come for the span named: the runtime is reported stalled.
  Stalled(Duration),
  /// A beat came again after a stall of the span named.
  TurnedAgain(Duration),
  /// The stop's deadline has passed: the process is ended.
  Deadline,
}

/// What the guard knows between its looks.
pub struct Guard {
  spans: Spans,
  beats: u64,
  beat_at: Instant,
  stalled: bool,
  stop_at: Option<Instant>,
}

impl Guard {
  /// A guard that has seen no stop and takes the runtime as turning from `now`.
  pub fn new(spans: Spans, now: Instant) -> Self {
    Self {
      spans,
      beats: 0,
      beat_at: now,
      stalled: false,
      stop_at: None,
    }
  }

  /// The stop's signal heard at `now`; a later one keeps the first one's deadline.
  pub fn stop_asked(&mut self, now: Instant) {
    self.stop_at.get_or_insert(now);
  }

  /// What is to be done at `now`, the runtime having given `beats` beats so far.
  pub fn look(&mut self, now: Instant, beats: u64) -> Vec<Step> {
    let mut steps = Vec::new();
    let quiet = now.saturating_duration_since(self.beat_at);

    if beats != self.beats {
      if self.stalled {
        steps.push(Step::TurnedAgain(quiet));
      }

      (self.beats, self.beat_at, self.stalled) = (beats, now, false);
    } else if !self.stalled && quiet >= self.spans.stall {
      self.stalled = true;
      steps.push(Step::Stalled(quiet));
    }

    if self.stop_at.is_some_and(|at| now.saturating_duration_since(at) >= self.spans.deadline) {
      steps.push(Step::Deadline);
    }

    steps
  }
}

/// The stop's signal as the guard hears it: a pipe a signal handler writes one byte into, which writing into is
/// safe inside a handler.
pub struct Bell {
  reader: PipeReader,
  rope: Rope,
}

/// What rings a bell, from anywhere: a signal handler, another thread.
#[derive(Clone)]
pub struct Rope(Arc<PipeWriter>);

impl Rope {
  /// The bell rung; a pipe already full has been rung, so the ring is dropped rather than waited on.
  pub fn ring(&self) {
    // SAFETY: write of one byte from a live buffer into a descriptor the rope keeps open.
    unsafe {
      libc::write(self.0.as_raw_fd(), [1u8].as_ptr().cast(), 1);
    }
  }
}

impl Bell {
  /// A bell nobody has rung.
  pub fn new() -> std::io::Result<Self> {
    let (reader, writer) = std::io::pipe()?;

    // A full pipe has been rung already, so a ring that finds it full is dropped rather than waited on.
    // SAFETY: fcntl on a descriptor this owns touches no memory.
    unsafe {
      let flags = libc::fcntl(writer.as_raw_fd(), libc::F_GETFL);

      libc::fcntl(writer.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK);
    }

    Ok(Self {
      reader,
      rope: Rope(Arc::new(writer)),
    })
  }

  /// What rings this bell.
  pub fn rope(&self) -> Rope {
    self.rope.clone()
  }

  /// The bell rung on the process's `SIGTERM` and `SIGINT`, beside whatever else listens for them.
  pub fn on_stop_signals(&self) -> std::io::Result<()> {
    for signal in [libc::SIGTERM, libc::SIGINT] {
      let rope = self.rope();

      // SAFETY: the action only writes one byte into a pipe, which is async-signal-safe.
      unsafe { signal_hook_registry::register(signal, move || rope.ring()) }?;
    }

    Ok(())
  }

  // Whether the bell was rung within `span`, every ring so far taken out of it.
  fn rung_within(&mut self, span: Duration) -> bool {
    let mut asked = libc::pollfd {
      fd: self.reader.as_raw_fd(),
      events: libc::POLLIN,
      revents: 0,
    };
    let millis = libc::c_int::try_from(span.as_millis()).unwrap_or(libc::c_int::MAX);

    // SAFETY: poll reads and writes the one pollfd handed to it.
    let ready = unsafe { libc::poll(&raw mut asked, 1, millis) };

    if ready <= 0 || asked.revents & libc::POLLIN == 0 {
      return false;
    }

    let mut rings = [0u8; 64];

    match self.reader.read(&mut rings) {
      Ok(read) => read > 0,
      Err(why) => why.kind() == ErrorKind::Interrupted,
    }
  }
}

/// The guard started on a thread of its own: at every look it reads whether `bell` was rung and how many
/// beats `beat` holds, and hands each step to `act`. Its watch ends once `act` has been handed the deadline,
/// which in the server ends the process.
pub fn start(
  spans: Spans,
  beat: Beat,
  mut bell: Bell,
  mut act: impl FnMut(Step) + Send + 'static,
) -> std::io::Result<JoinHandle<()>> {
  std::thread::Builder::new().name("stop-guard".into()).spawn(move || {
    let mut guard = Guard::new(spans, Instant::now());

    loop {
      if bell.rung_within(spans.look) {
        guard.stop_asked(Instant::now());
      }

      for step in guard.look(Instant::now(), beat.count()) {
        let ends = step == Step::Deadline;

        act(step);

        if ends {
          return;
        }
      }
    }
  })
}

/// What the server does at each step: a stall and a runtime turning again written to its log, the stall with
/// every thread's stack, and the deadline ending the process.
pub fn act(step: Step) {
  match step {
    Step::Stalled(quiet) => {
      say(&format!(
        "agency: the runtime has not turned for {}s; every thread's stack follows",
        quiet.as_secs()
      ));
      dump_stacks();
    }
    Step::TurnedAgain(quiet) => {
      say(&format!("agency: the runtime turns again after {}s", quiet.as_secs()));
    }
    Step::Deadline => {
      say("agency: the stop's deadline passed before the drain ended; the process ends here");

      // SAFETY: _exit ends the process at once and takes no lock a stalled thread could hold.
      unsafe { libc::_exit(1) };
    }
  }
}

// A line written straight to the error stream, through no lock a stalled thread could hold.
fn say(line: &str) {
  let line = format!("{line}\n");

  // SAFETY: write from a live buffer of the length handed.
  unsafe {
    libc::write(libc::STDERR_FILENO, line.as_ptr().cast(), line.len());
  }
}

// Every thread's stack written to the log by gdb attached to this process for that one dump, on a thread of its
// own so the guard goes on looking meanwhile. The process lets a process of its own user trace it only while
// the dump runs.
fn dump_stacks() {
  let spawned = std::thread::Builder::new().name("stack-dump".into()).spawn(|| {
    let pid = std::process::id().to_string();

    // SAFETY: prctl with these arguments sets a flag of this process and touches no memory.
    unsafe { libc::prctl(libc::PR_SET_PTRACER, libc::PR_SET_PTRACER_ANY, 0, 0, 0) };

    let gdb = Command::new("gdb")
      .args(["-p", &pid, "-batch", "-nx", "-ex", "thread apply all bt"])
      .stdin(Stdio::null())
      .spawn();

    match gdb {
      Ok(mut gdb) => {
        let began = Instant::now();

        while matches!(gdb.try_wait(), Ok(None)) {
          if began.elapsed() > DUMP_BOUND {
            say("agency: the stacks' dump ran past its bound and is cut");
            let _ = gdb.kill();
            let _ = gdb.wait();
            break;
          }

          std::thread::sleep(DUMP_LOOK);
        }
      }
      Err(why) => say(&format!("agency: the threads' stacks could not be taken: gdb: {why}")),
    }

    // SAFETY: as above, taking the permission back.
    unsafe { libc::prctl(libc::PR_SET_PTRACER, 0, 0, 0, 0) };
  });

  if let Err(why) = spawned {
    say(&format!("agency: the threads' stacks could not be taken: {why}"));
  }
}
