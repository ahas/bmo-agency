//! The machine's processes as a run's marks find them (docs/run-groups.md, 「The record」), and the run's
//! control group.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use agent_host::identity::clock_ticks;
use procfs::process::{Process, Stat};
use procfs::{Current as _, ProcError, ProcResult};

use super::{Mark, PLACE_VARIABLE, RUN_NAME, Spared};
use crate::command_scope;

// Where the unified control-group hierarchy is mounted.
const HIERARCHY: &str = "/sys/fs/cgroup";

/// One process of a run, as it was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
  pub pid: i32,
  pub session: i32,
  /// When it began, in clock ticks since boot.
  pub start: u64,
  /// Resident memory and swap together.
  pub kilobytes: u64,
  /// Its program's name, as the kernel keeps it.
  pub command: String,
}

/// The clock ticks since boot now, as a process's start is counted.
pub fn ticks_now() -> u64 {
  procfs::Uptime::current().map_or(0, |uptime| (uptime.uptime * clock_ticks() as f64) as u64)
}

/// The session a process stands in.
pub fn session_of(pid: i32) -> Option<i32> {
  Process::new(pid).ok()?.stat().ok().map(|stat| stat.session)
}

// One process read: its stat line, where it is not a zombie, and its environment where it can be read.
struct Row {
  stat: Stat,
  environ: Option<HashMap<OsString, OsString>>,
}

// The machine's processes as one look read them, and whether the look read every one it listed.
struct Table {
  rows: Vec<Row>,
  whole: bool,
}

// Whether a reading failed on what the process itself answers, that it is gone or is not this account's to
// read, rather than on what this process lacked to read it: a descriptor, memory.
fn answered<T>(read: &ProcResult<T>) -> bool {
  match read {
    Ok(_) => true,
    Err(fault) => matches!(fault, ProcError::NotFound(_) | ProcError::PermissionDenied(_)),
  }
}

// Each process is read and its handle let go before the next is opened, since a handle holds a descriptor:
// a look holds a few files open however many processes the machine runs.
fn table() -> Table {
  let Ok(all) = procfs::process::all_processes() else {
    return Table {
      rows: vec![],
      whole: false,
    };
  };
  let mut table = Table {
    rows: vec![],
    whole: true,
  };

  for process in all {
    let read = process.and_then(|process| Ok((process.stat()?, process.environ())));

    table.whole &= answered(&read);

    if let Ok((stat, environ)) = read {
      table.whole &= answered(&environ);

      if stat.state != 'Z' {
        table.rows.push(Row {
          stat,
          environ: environ.ok(),
        });
      }
    }
  }

  table
}

fn names(row: &Row, variable: &str, value: &str) -> bool {
  row
    .environ
    .as_ref()
    .and_then(|environ| environ.get(&OsString::from(variable)))
    .is_some_and(|named| named.to_string_lossy().trim_end_matches('/') == value)
}

// Whether a control group was read, or could not be only because it is gone.
fn read_or_gone(read: &std::io::Result<impl Sized>) -> bool {
  read.as_ref().err().is_none_or(|fault| fault.kind() == std::io::ErrorKind::NotFound)
}

/// Every process in a control group and the groups under it, and whether every group could be read; a
/// group already removed holds none.
fn in_group(group: &Path) -> (HashSet<i32>, bool) {
  let mut pids = HashSet::new();
  let mut whole = true;
  let mut dirs = vec![group.to_path_buf()];

  while let Some(dir) = dirs.pop() {
    let procs = std::fs::read_to_string(dir.join("cgroup.procs"));
    let entries = std::fs::read_dir(&dir);

    whole &= read_or_gone(&procs) && read_or_gone(&entries);

    if let Ok(procs) = procs {
      pids.extend(procs.lines().filter_map(|line| line.trim().parse::<i32>().ok()));
    }

    if let Ok(entries) = entries {
      dirs.extend(entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()));
    }
  }

  (pids, whole)
}

fn seen(row: &Row) -> Seen {
  let status = Process::new(row.stat.pid).and_then(|process| process.status()).ok();

  Seen {
    pid: row.stat.pid,
    session: row.stat.session,
    start: row.stat.starttime,
    kilobytes: status.map_or(0, |status| status.vmrss.unwrap_or(0) + status.vmswap.unwrap_or(0)),
    command: row.stat.comm.clone(),
  }
}

/// What one look found of a mark, and whether the look read every process the machine runs.
#[derive(Clone, Debug)]
pub struct Members {
  pub seen: Vec<Seen>,
  pub whole: bool,
  /// Whether a process the mark spares stands in the mark's group.
  pub spares: bool,
}

impl Members {
  /// Whether nothing of the mark stands: a look that could not read every process cannot say so.
  pub fn none_left(&self) -> bool {
    self.whole && self.seen.is_empty()
  }
}

// The kept processes among those read: each one named, every member of its session, that of a named leader
// since gone included, and every process any of those began.
fn kept_among(rows: &[Row], kept: &Spared) -> HashSet<i32> {
  if kept.is_empty() {
    return HashSet::new();
  }

  let present: HashSet<i32> = rows.iter().map(|row| row.stat.pid).collect();
  let named: Vec<&Row> =
    rows.iter().filter(|row| kept.contains(&(row.stat.pid, row.stat.starttime))).collect();
  let sessions: HashMap<i32, u64> = named
    .iter()
    .map(|row| (row.stat.session, 0))
    .chain(kept.iter().filter(|(pid, _)| !present.contains(pid)).copied())
    .filter(|(session, _)| *session > 1)
    .collect();
  let mut among: HashSet<i32> = rows
    .iter()
    .filter(|row| sessions.get(&row.stat.session).is_some_and(|since| row.stat.starttime >= *since))
    .chain(named.iter().copied())
    .map(|row| row.stat.pid)
    .collect();

  loop {
    let began: Vec<i32> = rows
      .iter()
      .filter(|row| among.contains(&row.stat.ppid) && !among.contains(&row.stat.pid))
      .map(|row| row.stat.pid)
      .collect();

    if began.is_empty() {
      return among;
    }

    among.extend(began);
  }
}

// The processes the environment marks inside the window, and every member of a marked process's session
// whose leader is marked or gone, never this process's own session nor the one `apart`.
fn marked_among(
  rows: &[Row],
  own: i32,
  (from, until): (u64, Option<u64>),
  named: impl Fn(&Row) -> bool,
  apart: Option<i32>,
) -> HashSet<i32> {
  let inside =
    |row: &Row| row.stat.starttime >= from && until.is_none_or(|until| row.stat.starttime < until);
  let marked: HashSet<i32> =
    rows.iter().filter(|row| inside(row) && named(row)).map(|row| row.stat.pid).collect();
  let present: HashSet<i32> = rows.iter().map(|row| row.stat.pid).collect();
  let own_session = session_of(own).unwrap_or(0);
  let sessions: HashSet<i32> = rows
    .iter()
    .filter(|row| marked.contains(&row.stat.pid))
    .map(|row| row.stat.session)
    .filter(|session| *session > 1 && *session != own_session && Some(*session) != apart)
    .filter(|session| marked.contains(session) || !present.contains(session))
    .collect();

  rows
    .iter()
    .filter(|row| marked.contains(&row.stat.pid) || (sessions.contains(&row.stat.session) && inside(row)))
    .map(|row| row.stat.pid)
    .collect()
}

// Every process in the scopes of the commands run from the run's control group, and whether every one could be
// read. The slice stands beside the unit the run's group is under, both below the user manager's group, so it
// is found from the group's path alone, whether or not the group still stands.
fn in_command_scopes(group: &Path) -> (HashSet<i32>, bool) {
  let mut pids = HashSet::new();
  let mut whole = true;
  let Some(prefix) = command_scope::run_units(&group.to_string_lossy()) else {
    return (pids, whole);
  };
  let Some(slice) = group
    .ancestors()
    .map(|above| above.join(command_scope::SLICE_PATH))
    .find(|at| at.is_dir())
  else {
    return (pids, whole);
  };
  let entries = std::fs::read_dir(&slice);

  whole &= read_or_gone(&entries);

  for entry in entries.into_iter().flatten().flatten() {
    if entry.file_name().to_string_lossy().starts_with(&prefix) {
      let (scoped, read) = in_group(&entry.path());

      whole &= read;
      pids.extend(scoped);
    }
  }

  (pids, whole)
}

/// Every process the mark finds now, never `own`, never the machine's first process and none the mark
/// spares: the group's and those of its commands' scopes, and those of the run's name, of the place or of the
/// kept shells.
pub fn members(mark: &Mark, own: i32) -> Members {
  let Table { rows, mut whole } = table();
  let grouped = match mark.group() {
    Some(group) => {
      let (grouped, read) = in_group(group);

      whole &= read;
      grouped
    }
    None => HashSet::new(),
  };
  let scoped = match mark.group() {
    Some(group) => {
      let (scoped, read) = in_command_scopes(group);

      whole &= read;
      scoped
    }
    None => HashSet::new(),
  };
  let chosen = match mark {
    Mark::Run {
      name, from, until, ..
    } => marked_among(&rows, own, (*from, *until), |row| names(row, RUN_NAME, name), None),
    Mark::Place {
      place,
      from,
      program_session,
      ..
    } => marked_among(
      &rows,
      own,
      (*from, None),
      |row| names(row, PLACE_VARIABLE, place) && row.stat.session != *program_session,
      Some(*program_session),
    ),
    Mark::Kept { processes, .. } => kept_among(&rows, processes),
  };
  let spared = mark.spare().map(|spare| kept_among(&rows, spare)).unwrap_or_default();
  let found = rows
    .iter()
    .filter(|row| row.stat.pid > 1 && row.stat.pid != own && !spared.contains(&row.stat.pid))
    .filter(|row| [&grouped, &scoped, &chosen].into_iter().any(|found| found.contains(&row.stat.pid)))
    .map(seen)
    .collect();

  Members {
    seen: found,
    whole,
    spares: !spared.is_disjoint(&grouped),
  }
}

/// The control group this process stands in, as a whole path, where the machine has the unified
/// hierarchy.
pub fn own_group() -> Option<PathBuf> {
  let groups = Process::myself().ok()?.cgroups().ok()?;
  let unified = groups
    .0
    .into_iter()
    .find(|group| group.hierarchy == 0 && group.controllers.is_empty())?;
  let path = Path::new(HIERARCHY).join(unified.pathname.trim_start_matches('/'));

  path.join("cgroup.procs").exists().then_some(path)
}

/// A control group of the run's own made under `parent`.
pub fn make_group(parent: &Path, name: &str) -> std::io::Result<PathBuf> {
  if name.is_empty() || name.contains('/') || name.starts_with('.') {
    return Err(std::io::Error::other(format!("{name} cannot name a control group")));
  }

  let group = parent.join(name);

  std::fs::create_dir(&group)?;
  Ok(group)
}

/// This process moved into a control group.
pub fn enter_group(group: &Path) -> std::io::Result<()> {
  std::fs::write(group.join("cgroup.procs"), "0")
}

/// A control group and every group under it removed, the deepest first; a group still holding a process
/// stays.
pub fn remove_group(group: &Path) {
  let mut dirs = vec![];
  let mut open = vec![group.to_path_buf()];

  while let Some(dir) = open.pop() {
    if let Ok(entries) = std::fs::read_dir(&dir) {
      open.extend(entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()));
    }

    dirs.push(dir);
  }

  for dir in dirs.iter().rev() {
    let _ = std::fs::remove_dir(dir);
  }
}
