//! The login homes of the machine and the session records their providers' programs keep in them, as the passes
//! over those records find them (docs/agent-control.md, 「A session record's digests are mended」, 「A session's
//! own record is read again」).

use std::path::{Path, PathBuf};

use harness_providers::{Machine, SessionRecordForm};

use crate::door::place_run::rewrite_record;

/// A login home and how its provider's program keeps its sessions' records in it.
pub struct LoginHome {
  pub home: PathBuf,
  pub records: SessionRecordForm,
}

/// Every login home of the machine: each provider's own on the machine, where a run that names none writes, then
/// each under the data root, looked for `depth` folders deep — a folder holding the entry a provider's
/// login home holds, where that provider keeps sessions' records. A home is not looked into for another, no
/// link is followed, and each home is named once.
pub fn login_homes(machine: &Machine, depth: usize) -> Vec<LoginHome> {
  let providers = harness_providers::providers();
  let mut homes: Vec<LoginHome> = providers
    .iter()
    .filter_map(|provider| {
      Some(LoginHome {
        records: provider.session_record_form()?,
        home: provider.machine_login_home(machine)?,
      })
    })
    .collect();
  let kinds: Vec<(&str, SessionRecordForm)> = providers
    .iter()
    .filter_map(|provider| Some((provider.login_home_mark()?, provider.session_record_form()?)))
    .collect();
  let mut found = vec![];

  if !kinds.is_empty() {
    look(machine.data_root(), depth, &kinds, &mut found);
  }

  for home in found {
    if !homes.iter().any(|known| known.home == home.home) {
      homes.push(home);
    }
  }

  homes
}

// One folder looked at for being a login home, and its folders in turn while depth is left.
fn look(dir: &Path, depth: usize, kinds: &[(&str, SessionRecordForm)], homes: &mut Vec<LoginHome>) {
  let Ok(entries) = std::fs::read_dir(dir) else {
    return;
  };
  let mut entries: Vec<_> = entries.flatten().collect();

  entries.sort_by_key(std::fs::DirEntry::file_name);

  let marked = kinds
    .iter()
    .find(|(mark, _)| entries.iter().any(|entry| entry.file_name().to_str() == Some(mark)));

  if let Some((_, records)) = marked {
    homes.push(LoginHome {
      home: dir.to_path_buf(),
      records: *records,
    });

    return;
  }

  if depth == 0 {
    return;
  }

  for entry in entries {
    if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
      look(&entry.path(), depth - 1, kinds, homes);
    }
  }
}

/// Each session record under one login home, by its path, and each unfinished rewrite of one that a process no
/// longer running left beside it; a home whose pattern does not read is named in the fault.
pub fn records(LoginHome { home, records }: &LoginHome) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
  let pattern = glob::Pattern::new(records.pattern)
    .map_err(|_| format!("{}: the pattern {} does not read", home.display(), records.pattern))?;

  Ok(matching(home, records.pattern, &pattern))
}

/// Each unfinished rewrite removed, counted into `count`; one that will not go is named in `faults`.
pub fn remove_leftovers(leftovers: Vec<PathBuf>, count: &mut usize, faults: &mut Vec<String>) {
  for leftover in leftovers {
    match std::fs::remove_file(&leftover) {
      Ok(()) => *count += 1,
      Err(why) => faults.push(format!("{}: {why}", leftover.display())),
    }
  }
}

/// How many of a record's lines `change` changes, the record rewritten with them where `write` is asked.
pub fn lines_changed(
  path: &Path,
  write: bool,
  change: &mut dyn FnMut(&[u8]) -> Option<String>,
) -> std::io::Result<usize> {
  if write {
    return rewrite_record(path, true, change);
  }

  use std::io::BufRead as _;

  let mut reader = std::io::BufReader::new(std::fs::File::open(path)?);
  let mut line = Vec::new();
  let mut lines = 0;

  while reader.read_until(b'\n', &mut line)? > 0 {
    lines += usize::from(change(&line).is_some());
    line.clear();
  }

  Ok(lines)
}

// Every file under `home` whose path below it the pattern matches, and every unfinished rewrite of one that a
// process no longer running left beside it, a copy of the record's words: the walk starts at the pattern's
// leading plain folders and follows no link.
fn matching(home: &Path, text: &str, pattern: &glob::Pattern) -> (Vec<PathBuf>, Vec<PathBuf>) {
  let plain: PathBuf = text.split('/').take_while(|part| !part.contains(['*', '?', '[', ']'])).collect();
  let options = glob::MatchOptions {
    require_literal_separator: true,
    ..glob::MatchOptions::new()
  };
  let matches =
    |path: &Path| path.strip_prefix(home).is_ok_and(|below| pattern.matches_path_with(below, options));
  let mut found = vec![];
  let mut leftovers = vec![];
  let mut folders = vec![home.join(plain)];

  while let Some(dir) = folders.pop() {
    let Ok(entries) = std::fs::read_dir(&dir) else {
      continue;
    };

    for entry in entries.flatten() {
      let Ok(kind) = entry.file_type() else {
        continue;
      };
      let path = entry.path();

      if kind.is_dir() {
        folders.push(path);
      } else if kind.is_file() && matches(&path) {
        found.push(path);
      } else if kind.is_file() && rewrite_of_ended(&path).is_some_and(|record| matches(&record)) {
        leftovers.push(path);
      }
    }
  }

  found.sort();

  (found, leftovers)
}

// The record an unfinished rewrite stands beside, where the path is one — the record's name, `.redact.` and the
// id of the process that wrote it — and that process no longer runs.
fn rewrite_of_ended(path: &Path) -> Option<PathBuf> {
  let name = path.file_name()?.to_str()?;
  let (record, process) = name.rsplit_once(".redact.")?;

  (!process.is_empty()
    && process.bytes().all(|byte| byte.is_ascii_digit())
    && !Path::new("/proc").join(process).exists())
  .then(|| path.with_file_name(record))
}
