use std::collections::{BTreeSet, HashMap};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use procfs::process::{FDTarget, Process};
use procfs::{ProcError, ProcResult};
use rustix::io::Errno;

use crate::names::is_session_id;

const SESSION_VARIABLE: &str = "CLAUDE_CODE_SESSION_ID";
const CONFIG_VARIABLE: &str = "CLAUDE_CONFIG_DIR";
const SESSION_FLAGS: [&str; 3] = ["--session-id", "--resume", "-r"];
// What a programs' root has in its path, so only texts that may mention one are held.
const MENTION: &str = "claude-";

/// What the machine's processes say about sessions as one look read them.
#[derive(Clone, Debug, Default)]
pub struct Running {
  /// The sessions a process runs.
  pub sessions: BTreeSet<String>,
  /// The command lines, environment values, working directories and open files that may name a folder.
  pub mentions: Vec<String>,
  /// What the look could not read, where it could not read everything.
  pub unread: Option<String>,
}

// What a read gave: none where the process is gone or is not this account's to read, and the look marked
// incomplete on any other fault.
fn answered<T>(read: ProcResult<T>, running: &mut Running) -> Option<T> {
  match read {
    Ok(value) => Some(value),
    Err(ProcError::NotFound(_) | ProcError::PermissionDenied(_)) => None,
    // A process that ended in the middle of a read.
    Err(ProcError::Io(fault, _)) if fault.raw_os_error() == Some(Errno::SRCH.raw_os_error()) => None,
    Err(fault) => {
      running.unread = Some(fault.to_string());
      None
    }
  }
}

// The command line read as bytes, since an argument need not be text.
fn command_line(pid: i32, running: &mut Running) -> Vec<String> {
  let read = std::fs::read(format!("/proc/{pid}/cmdline")).map_err(ProcError::from);

  answered(read, running)
    .unwrap_or_default()
    .split(|byte| *byte == 0)
    .map(|argument| String::from_utf8_lossy(argument).into_owned())
    .collect()
}

fn mention(running: &mut Running, text: &str) {
  if text.contains(MENTION) {
    running.mentions.push(text.to_owned());
  }
}

fn read_arguments(running: &mut Running, arguments: &[String]) {
  for (at, argument) in arguments.iter().enumerate() {
    mention(running, argument);

    let named = match argument.split_once('=') {
      Some((flag, value)) if SESSION_FLAGS.contains(&flag) => Some(value),
      _ if SESSION_FLAGS.contains(&argument.as_str()) => arguments.get(at + 1).map(String::as_str),
      _ => None,
    };

    // The flags are other programs' too, so only an id counts.
    running.sessions.extend(named.filter(|value| is_session_id(value)).map(str::to_owned));
  }
}

// The session the program's own record of its process names, `sessions/<pid>.json` in its settings folder.
fn recorded_session(config: &Path, pid: i32) -> Result<Option<String>, String> {
  let path = config.join("sessions").join(format!("{pid}.json"));
  let unread = |fault: &dyn std::fmt::Display| format!("{}: {fault}", path.display());
  let bytes = match std::fs::read(&path) {
    Ok(bytes) => bytes,
    Err(fault) => {
      return match fault.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::PermissionDenied => Ok(None),
        _ => Err(unread(&fault)),
      };
    }
  };
  let record: serde_json::Value = serde_json::from_slice(&bytes).map_err(|fault| unread(&fault))?;

  Ok(record.get("sessionId").and_then(serde_json::Value::as_str).map(str::to_owned))
}

fn config_folder(environ: &HashMap<OsString, OsString>) -> Option<PathBuf> {
  let set = |name: &str| environ.get(&OsString::from(name)).filter(|value| !value.is_empty());

  set(CONFIG_VARIABLE)
    .map(PathBuf::from)
    .or_else(|| set("HOME").map(|home| Path::new(home).join(".claude")))
}

fn read_one(process: &Process, running: &mut Running) {
  let pid = process.pid;
  let arguments = command_line(pid, running);

  read_arguments(running, &arguments);

  let cwd = answered(process.cwd(), running);

  if let Some(cwd) = &cwd {
    mention(running, &cwd.to_string_lossy());
  }

  if let Some(environ) = answered(process.environ(), running) {
    for (name, value) in &environ {
      let value = value.to_string_lossy();

      if name == SESSION_VARIABLE && !value.is_empty() {
        running.sessions.insert(value.clone().into_owned());
      }

      mention(running, &value);
    }

    if let Some(config) = config_folder(&environ) {
      let config = cwd.map_or_else(|| config.clone(), |cwd| cwd.join(&config));

      match recorded_session(&config, pid) {
        Ok(session) => running.sessions.extend(session),
        Err(unread) => running.unread = Some(unread),
      }
    }
  }

  if let Some(open) = answered(process.fd(), running) {
    for one in open {
      if let Some(FDTarget::Path(path)) = answered(one, running).map(|one| one.target) {
        mention(running, &path.to_string_lossy());
      }
    }
  }
}

impl Running {
  /// Every process of the machine read, as far as this account may.
  pub fn read() -> Running {
    let mut running = Running::default();

    match procfs::process::all_processes() {
      Ok(all) => {
        for process in all {
          if let Some(process) = answered(process, &mut running) {
            read_one(&process, &mut running);
          }
        }
      }
      Err(fault) => running.unread = Some(fault.to_string()),
    }

    running
  }
}
