//! The scope of its own every shell command a session starts stands in (docs/agent-control.md, 「A command
//! stands in a scope of its own」): the line the shell hook puts ahead of a command, and the verb that line
//! runs, which asks the user's service manager for the scope around the command's shell.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use policy::background_memory::BACKGROUND_MEMORY;

/// The verb of agency's binary the shell hook's line runs.
pub const VERB: &str = "command-scope";

/// The slice every command's scope stands in, a unit of `deploy/`.
pub const SLICE: &str = "bmo-command.slice";

/// Where the slice stands below the user manager's own control group.
pub const SLICE_PATH: &str = "bmo.slice/bmo-command.slice";

const UNIT_MARK: &str = "bmo-command-";

/// The start of the name of a run's own control group, its execution's id behind it.
const EXECUTION_MARK: &str = "bmo-execution-";

// Nothing the verb says or comes to reaches the command behind it, whose shell starts with a status of 0
// even where the binary is gone.
const DISCARDED: &str = " >/dev/null 2>&1 || :";

const GIB: u64 = 1024 * 1024 * 1024;

/// The line that runs the verb for the call `id` from the binary `program`; none for an id that could be read
/// as anything but one word of a unit's name.
pub fn line(program: &Path, id: &str) -> Option<String> {
  if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-') {
    return None;
  }

  let program = shlex::try_quote(program.to_str()?).ok()?;

  Some(format!("{program} {VERB} {id}{DISCARDED}"))
}

/// Whether a line of a command is the one `line` writes.
pub fn is_line(line: &str) -> bool {
  line
    .strip_suffix(DISCARDED)
    .and_then(shlex::split)
    .is_some_and(|words| matches!(words.as_slice(), [_, verb, _] if verb == VERB))
}

/// The start of the name of every command's scope of the run whose control group is `group`; none where the
/// group is no run's own.
pub fn run_units(group: &str) -> Option<String> {
  let execution = group.rsplit('/').find_map(|part| part.strip_prefix(EXECUTION_MARK))?;

  Some(format!("{UNIT_MARK}{execution}-"))
}

/// The scope of the call `id`, made from a shell standing in the control groups `cgroup` names.
pub fn unit(cgroup: &str, id: &str) -> String {
  let run = cgroup.lines().find_map(run_units).unwrap_or_else(|| UNIT_MARK.to_owned());

  format!("{run}{id}.scope")
}

/// What the verb asks and reads, handed in so a test can stand in for the manager and the kernel.
pub struct Manager {
  pub busctl: PathBuf,
  pub proc: PathBuf,
  /// The user's runtime directory, where the manager is reached.
  pub runtime: PathBuf,
  /// The longest the call and the move together are waited for.
  pub wait: Duration,
}

impl Manager {
  /// This machine's, for the user this process runs as.
  pub fn here() -> Self {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty()).map_or_else(
      // SAFETY: getuid reads the process's own user and cannot fail.
      || PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })),
      PathBuf::from,
    );

    Self {
      busctl: "busctl".into(),
      proc: "/proc".into(),
      runtime,
      wait: Duration::from_millis(BACKGROUND_MEMORY.command_move_ms),
    }
  }

  /// Moves the shell `pid` into the scope of the call `id`, under a command's limits, and offers it first to
  /// the kernel's OOM killer. A shell the manager gives no scope goes on where it stands.
  pub fn enter(&self, pid: u32, id: &str, description: &str) {
    let process = self.proc.join(pid.to_string());

    // A score that cannot be raised leaves the command as the kernel would have judged it anyway.
    let _ = std::fs::write(process.join("oom_score_adj"), "1000");

    if !self.runtime.join("bus").exists() && !self.runtime.join("systemd/private").exists() {
      return;
    }

    let cgroup = || std::fs::read_to_string(process.join("cgroup")).unwrap_or_default();
    let unit = unit(&cgroup(), id);
    let deadline = Instant::now() + self.wait;
    let pause = Duration::from_millis(BACKGROUND_MEMORY.command_poll_ms);

    if !self.ask(&start_call(&unit, pid, description), deadline, pause) {
      return;
    }

    // The manager answers before the move is carried out.
    let scope = format!("/{unit}");

    while !cgroup().lines().any(|line| line.ends_with(&scope)) && Instant::now() < deadline {
      std::thread::sleep(pause);
    }
  }

  // Whether the manager took the call before the deadline; a call still unanswered then is ended.
  fn ask(&self, call: &[String], deadline: Instant, pause: Duration) -> bool {
    let mut command = Command::new(&self.busctl);

    command
      .args(call)
      .env("XDG_RUNTIME_DIR", &self.runtime)
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null());

    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|address| address == "disabled:") {
      command.env_remove("DBUS_SESSION_BUS_ADDRESS");
    }

    let Ok(mut child) = command.spawn() else { return false };

    loop {
      match child.try_wait() {
        Ok(Some(status)) => return status.success(),
        Ok(None) if Instant::now() < deadline => std::thread::sleep(pause),
        _ => {
          let _ = child.kill();
          let _ = child.wait();

          return false;
        }
      }
    }
  }
}

// The manager's own call that starts a scope around a process already running.
fn start_call(unit: &str, pid: u32, description: &str) -> Vec<String> {
  let properties = [
    ("MemoryMax", "t", (BACKGROUND_MEMORY.command_memory_gb * GIB).to_string()),
    ("MemorySwapMax", "t", (BACKGROUND_MEMORY.command_swap_gb * GIB).to_string()),
    ("OOMPolicy", "s", "kill".to_owned()),
    ("Slice", "s", SLICE.to_owned()),
    // A scope that failed stays, so what ended it can still be read.
    ("CollectMode", "s", "inactive".to_owned()),
    ("Description", "s", description.to_owned()),
  ];
  let mut call: Vec<String> = [
    "--user",
    "call",
    "org.freedesktop.systemd1",
    "/org/freedesktop/systemd1",
    "org.freedesktop.systemd1.Manager",
    "StartTransientUnit",
    "ssa(sv)a(sa(sv))",
  ]
  .map(str::to_owned)
  .to_vec();

  call.extend([unit.to_owned(), "fail".to_owned(), (properties.len() + 1).to_string()]);
  call.extend(["PIDs", "au", "1"].map(str::to_owned));
  call.push(pid.to_string());

  for (name, kind, value) in properties {
    call.extend([name.to_owned(), kind.to_owned(), value]);
  }

  call.push("0".to_owned());
  call
}

/// The verb: the shell that ran it moved into its command's scope, described by the run's name and the
/// folder's.
pub fn run(id: &str) {
  let run = std::env::var(crate::run_groups::RUN_NAME).unwrap_or_default();
  let folder = std::env::current_dir()
    .ok()
    .and_then(|cwd| cwd.file_name().map(|name| name.to_string_lossy().into_owned()))
    .unwrap_or_default();

  Manager::here().enter(std::os::unix::process::parent_id(), id, format!("{run} {folder}").trim());
}
