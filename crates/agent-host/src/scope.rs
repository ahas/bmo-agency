//! A transient scope of the user's service manager put around a process already running
//! (docs/agent-control.md, 「A command stands in a scope of its own」 and 「A live talk's program stands in a
//! scope of its own」).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// One property of a unit, with the type the manager takes it in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Property {
  name: String,
  kind: String,
  value: String,
}

impl Property {
  pub fn number(name: &str, value: u64) -> Self {
    Self::typed(name, "t", value.to_string())
  }

  pub fn word(name: &str, value: &str) -> Self {
    Self::typed(name, "s", value.to_owned())
  }

  fn typed(name: &str, kind: &str, value: String) -> Self {
    Self {
      name: name.to_owned(),
      kind: kind.to_owned(),
      value,
    }
  }
}

/// The scope a pane's program starts in, named after the process that becomes the program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneScope {
  /// What the unit's name starts with, the process id and `.scope` behind it.
  pub prefix: String,
  pub properties: Vec<Property>,
  /// The longest the call and the move together are waited for.
  pub wait_ms: u64,
  pub poll_ms: u64,
}

impl PaneScope {
  /// The scope as `written` writes it, none where it does not read.
  pub fn read(text: &str) -> Option<Self> {
    serde_json::from_str(text).ok()
  }

  pub fn written(&self) -> String {
    serde_json::to_string(self).expect("a scope of words and numbers is written as JSON")
  }

  /// Moves the process `pid` of this machine's into the scope; one the manager gives no scope goes on where
  /// it stands.
  pub fn enter(&self, pid: u32) {
    let manager = UserManager {
      busctl: Path::new("busctl"),
      proc: Path::new("/proc"),
      runtime: &runtime_dir(),
    };

    manager.enter(
      pid,
      &format!("{}{pid}.scope", self.prefix),
      &self.properties,
      Duration::from_millis(self.wait_ms),
      Duration::from_millis(self.poll_ms),
    );
  }
}

/// The user's runtime directory, where their service manager is reached.
pub fn runtime_dir() -> PathBuf {
  std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty()).map_or_else(
    // SAFETY: getuid reads the process's own user and cannot fail.
    || PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })),
    PathBuf::from,
  )
}

/// Where the user's service manager is asked and its processes are read.
pub struct UserManager<'a> {
  pub busctl: &'a Path,
  pub proc: &'a Path,
  pub runtime: &'a Path,
}

impl UserManager<'_> {
  /// Asks for the scope `unit` around the process `pid` and waits until it stands there, `wait` at most in
  /// all.
  pub fn enter(&self, pid: u32, unit: &str, properties: &[Property], wait: Duration, pause: Duration) {
    if !self.runtime.join("bus").exists() && !self.runtime.join("systemd/private").exists() {
      return;
    }

    let deadline = Instant::now() + wait;

    if !self.ask(&start_call(unit, pid, properties), deadline, pause) {
      return;
    }

    // The manager answers before the move is carried out.
    let cgroup = self.proc.join(pid.to_string()).join("cgroup");
    let scope = format!("/{unit}");
    let moved = || {
      std::fs::read_to_string(&cgroup).is_ok_and(|groups| groups.lines().any(|line| line.ends_with(&scope)))
    };

    while !moved() && Instant::now() < deadline {
      std::thread::sleep(pause);
    }
  }

  // Whether the manager took the call before the deadline; a call still unanswered then is ended.
  fn ask(&self, call: &[String], deadline: Instant, pause: Duration) -> bool {
    let mut command = Command::new(self.busctl);

    command
      .args(call)
      .env("XDG_RUNTIME_DIR", self.runtime)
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
fn start_call(unit: &str, pid: u32, properties: &[Property]) -> Vec<String> {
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

  for Property { name, kind, value } in properties {
    call.extend([name.clone(), kind.clone(), value.clone()]);
  }

  call.push("0".to_owned());
  call
}
