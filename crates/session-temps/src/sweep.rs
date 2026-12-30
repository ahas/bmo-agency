use std::collections::{BTreeMap, HashSet};
use std::ffi::{CStr, CString};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustix::fs::{AtFlags, CWD};
use rustix::io::Errno;
use serde::{Deserialize, Serialize};

use crate::names::{folder_name, is_folder_name, is_project, is_root_name, is_session_id, mentioned};
use crate::processes::Running;
use crate::walk::{self, Measure};

/// What a pass judges by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
  /// How long a folder stays past the latest change in it.
  pub keep_secs: u64,
  /// The size past which a folder is named.
  pub large_bytes: u64,
  /// The sessions whose folders stay whatever their age.
  pub keep: Vec<String>,
}

/// Folders counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
  pub folders: u64,
  pub bytes: u64,
}

impl Tally {
  fn add(&mut self, bytes: u64) {
    self.folders += 1;
    self.bytes += bytes;
  }
}

/// Why a folder stayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
  /// Its session is one the caller keeps.
  Listed,
  /// A process runs its session.
  Running,
  /// A process names the folder, stands in it or holds a file of it.
  Referenced,
  /// Something else is mounted in it.
  Mounted,
  /// Not all of it could be read.
  Unread,
  /// Something in it changed within the kept period.
  Recent,
  /// No running session's folder was found by its computed name, so no name under `s/` is trusted.
  NamesUnconfirmed,
  /// The pass removed nothing.
  Held,
  /// Its removal failed.
  Failed,
}

/// Why a pass removed nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Held {
  /// The processes were not all read.
  ProcessesUnread,
  /// The caller keeps no session while sessions run.
  KeepListEmpty,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
  pub path: String,
  pub why: String,
}

/// A folder past the size the rules name, removed or kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Large {
  pub path: String,
  pub bytes: u64,
  pub kept: Option<Why>,
}

/// What a pass came to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
  pub removed: Tally,
  pub kept: Tally,
  pub held: Option<Held>,
  pub names_unconfirmed: bool,
  pub failures: Vec<Failure>,
  pub large: Vec<Large>,
}

impl Report {
  fn failed(&mut self, path: &Path, why: impl ToString) {
    self.failures.push(Failure {
      path: path.display().to_string(),
      why: why.to_string(),
    });
  }
}

// One session's folder as the scan found it.
struct Folder {
  root: PathBuf,
  // `s` or the project's folder.
  parent: CString,
  name: CString,
  // The name its session has under `s/`, which both of a session's folders share.
  session: String,
  under_s: bool,
  identity: (u64, u64),
  bytes: u64,
  newest: i64,
  fault: Option<Errno>,
}

impl Folder {
  fn path(&self) -> PathBuf {
    path_of(&self.root, &[&self.parent, &self.name])
  }
}

// A project's folder found empty and past the kept period.
struct Bare {
  root: PathBuf,
  name: CString,
}

#[derive(Default)]
struct Found {
  roots: Vec<PathBuf>,
  folders: Vec<Folder>,
  bare: Vec<Bare>,
}

fn path_of(root: &Path, names: &[&CStr]) -> PathBuf {
  names
    .iter()
    .fold(root.to_path_buf(), |path, name| path.join(name.to_string_lossy().as_ref()))
}

// A programs' root: a real folder of this account's.
fn open_root(path: &Path) -> Result<Option<OwnedFd>, Errno> {
  let uid = rustix::process::getuid().as_raw();

  // Looked at before it is opened: another account's root refuses the open.
  match rustix::fs::statat(CWD, path, AtFlags::SYMLINK_NOFOLLOW) {
    Ok(stat) if walk::is_folder(&stat) && stat.st_uid == uid => {}
    Ok(_) | Err(Errno::NOENT) => return Ok(None),
    Err(fault) => return Err(fault),
  }

  let folder = match walk::open(path) {
    Ok(folder) => folder,
    // A link or a file under a root's name is no root.
    Err(Errno::LOOP | Errno::NOTDIR | Errno::NOENT) => return Ok(None),
    Err(fault) => return Err(fault),
  };
  let owned = rustix::fs::fstat(&folder)?.st_uid == uid;

  Ok(owned.then_some(folder))
}

// The folders directly in `folder`, links left out.
fn folders_in(folder: BorrowedFd, path: &Path, report: &mut Report) -> Vec<CString> {
  let mut names = walk::names(folder).unwrap_or_else(|fault| {
    report.failed(path, fault);
    vec![]
  });

  names.retain(|name| walk::stat_in(folder, name).is_ok_and(|stat| walk::is_folder(&stat)));
  names
}

impl Found {
  fn folder(&mut self, root: &Path, parent: (&CStr, BorrowedFd), name: CString, session: String) {
    let mut measure = Measure::default();
    let mut identity = (0, 0);

    match walk::open_in(parent.1, &name)
      .and_then(|folder| rustix::fs::fstat(&folder).map(|stat| (folder, stat)))
    {
      Ok((folder, stat)) => {
        identity = (stat.st_dev, stat.st_ino);
        measure.walk(folder.as_fd());
      }
      Err(fault) => measure.fault = Some(fault),
    }

    self.folders.push(Folder {
      root: root.to_path_buf(),
      parent: parent.0.to_owned(),
      name,
      session,
      under_s: parent.0 == c"s",
      identity,
      bytes: measure.bytes,
      newest: measure.newest,
      fault: measure.fault,
    });
  }

  fn root(&mut self, root: &Path, folder: BorrowedFd, expired: impl Fn(i64) -> bool, report: &mut Report) {
    for parent in folders_in(folder, root, report) {
      let Ok(said) = parent.to_str() else { continue };
      let under_s = said == "s";

      if !under_s && !is_project(said) {
        continue;
      }

      let path = path_of(root, &[&parent]);
      let inner = match walk::open_in(folder, &parent) {
        Ok(inner) => inner,
        Err(fault) => {
          report.failed(&path, fault);
          continue;
        }
      };

      // Judged before anything is removed from it.
      if !under_s
        && walk::names(inner.as_fd()).is_ok_and(|names| names.is_empty())
        && rustix::fs::fstat(&inner).is_ok_and(|stat| expired(walk::changed(&stat)))
      {
        self.bare.push(Bare {
          root: root.to_path_buf(),
          name: parent.clone(),
        });
        continue;
      }

      for name in folders_in(inner.as_fd(), &path, report) {
        let session = match name.to_str() {
          Ok(one) if under_s && is_folder_name(one) => one.to_owned(),
          Ok(one) if !under_s && is_session_id(one) => folder_name(one),
          _ => continue,
        };

        self.folder(root, (&parent, inner.as_fd()), name, session);
      }
    }
  }

  fn scan(base: &Path, expired: impl Fn(i64) -> bool + Copy, report: &mut Report) -> Found {
    let mut found = Found::default();
    let entries = match std::fs::read_dir(base).and_then(|entries| entries.collect::<Result<Vec<_>, _>>()) {
      Ok(entries) => entries,
      Err(fault) => {
        report.failed(base, fault);
        return found;
      }
    };

    for entry in entries {
      if !entry.file_name().to_str().is_some_and(is_root_name) {
        continue;
      }

      let root = entry.path();

      match open_root(&root) {
        Ok(Some(folder)) => {
          found.root(&root, folder.as_fd(), expired, report);
          found.roots.push(root);
        }
        Ok(None) => {}
        Err(fault) => report.failed(&root, fault),
      }
    }

    found
  }
}

// The sessions, each by its folder's name, that something says stand.
struct Standing {
  listed: HashSet<String>,
  running: HashSet<String>,
  referenced: HashSet<String>,
}

impl Standing {
  fn of(rules: &Rules, running: &Running, roots: &[PathBuf]) -> Standing {
    // A working directory and an open file are resolved paths; a command line need not be.
    let spellings: Vec<PathBuf> = roots
      .iter()
      .flat_map(|root| [Some(root.clone()), root.canonicalize().ok().filter(|real| real != root)])
      .flatten()
      .collect();

    Standing {
      listed: rules.keep.iter().map(|session| folder_name(session)).collect(),
      running: running.sessions.iter().map(|session| folder_name(session)).collect(),
      referenced: running
        .mentions
        .iter()
        .flat_map(|text| spellings.iter().flat_map(|root| mentioned(text, root)))
        .collect(),
    }
  }

  fn why(&self, session: &str) -> Option<Why> {
    [
      (&self.listed, Why::Listed),
      (&self.running, Why::Running),
      (&self.referenced, Why::Referenced),
    ]
    .into_iter()
    .find(|(sessions, _)| sessions.contains(session))
    .map(|(_, why)| why)
  }
}

// The folder removed, where it still is the one that was measured.
fn remove(folder: &Folder) -> Result<(), Errno> {
  let Some(root) = open_root(&folder.root)? else { return Err(Errno::NOTDIR) };
  let parent = walk::open_in(root.as_fd(), &folder.parent)?;
  let inner = walk::open_in(parent.as_fd(), &folder.name)?;
  let stat = rustix::fs::fstat(&inner)?;

  if (stat.st_dev, stat.st_ino) != folder.identity {
    return Err(Errno::STALE);
  }

  walk::empty(inner.as_fd())?;
  rustix::fs::unlinkat(&parent, &folder.name, AtFlags::REMOVEDIR)
}

fn remove_bare(bare: &Bare) -> Result<(), Errno> {
  let Some(root) = open_root(&bare.root)? else { return Ok(()) };

  match rustix::fs::unlinkat(&root, &bare.name, AtFlags::REMOVEDIR) {
    // Something came into it meanwhile.
    Err(Errno::NOTEMPTY | Errno::NOENT) => Ok(()),
    other => other,
  }
}

/// One pass over the programs' roots in the temporary folder `base`: every session's folder measured, then
/// `look` asked for the running processes, then each folder past the kept period that nothing holds removed.
pub fn sweep(base: &Path, rules: &Rules, now: SystemTime, look: impl FnOnce() -> Running) -> Report {
  let now = now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs();
  // A change after `now` is within the period however short.
  let expired = |newest: i64| {
    u64::try_from(newest)
      .is_ok_and(|newest| now.checked_sub(newest).is_some_and(|age| age >= rules.keep_secs))
  };
  let mut report = Report::default();
  let found = Found::scan(base, expired, &mut report);
  let running = look();
  let standing = Standing::of(rules, &running, &found.roots);

  report.held = match &running.unread {
    Some(unread) => {
      report.failed(Path::new("/proc"), unread);
      Some(Held::ProcessesUnread)
    }
    None => (rules.keep.is_empty() && !running.sessions.is_empty()).then_some(Held::KeepListEmpty),
  };
  report.names_unconfirmed = !standing.running.is_empty()
    && !found
      .folders
      .iter()
      .any(|folder| folder.under_s && standing.running.contains(&folder.session));

  // A session's two folders are judged together: the later of their changes, and either's fault.
  let mut newest: BTreeMap<&str, i64> = BTreeMap::new();
  let mut unread: HashSet<&str> = HashSet::new();

  for folder in &found.folders {
    let of_session = newest.entry(&folder.session).or_default();

    *of_session = (*of_session).max(folder.newest);

    if folder.fault.is_some() {
      unread.insert(&folder.session);
    }
  }

  for folder in &found.folders {
    let path = folder.path();
    let session = folder.session.as_str();
    let mut kept = standing
      .why(session)
      .or((folder.fault == Some(Errno::XDEV)).then_some(Why::Mounted))
      .or(unread.contains(session).then_some(Why::Unread))
      .or((!expired(newest[session])).then_some(Why::Recent))
      .or((folder.under_s && report.names_unconfirmed).then_some(Why::NamesUnconfirmed))
      .or(report.held.map(|_| Why::Held));

    if let Some(fault) = folder.fault {
      report.failed(&path, fault);
    }

    if kept.is_none()
      && let Err(fault) = remove(folder)
    {
      report.failed(&path, fault);
      kept = Some(Why::Failed);
    }

    match kept {
      Some(_) => report.kept.add(folder.bytes),
      None => report.removed.add(folder.bytes),
    }

    if folder.bytes > rules.large_bytes {
      report.large.push(Large {
        path: path.display().to_string(),
        bytes: folder.bytes,
        kept,
      });
    }
  }

  if report.held.is_none() {
    for bare in &found.bare {
      if let Err(fault) = remove_bare(bare) {
        report.failed(&path_of(&bare.root, &[&bare.name]), fault);
      }
    }
  }

  report
}
