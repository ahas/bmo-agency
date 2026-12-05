//! A session's own record, which its program writes itself under its login home, read again afterwards for
//! secrets (docs/agent-control.md, 「A session's own record is read again」): no reading of agency's sees a
//! line of it as it is written, so a value a shell command printed stands in it until it is read again. A
//! record is read only once it has stood unchanged for a while, so no session in flight is rewritten under its
//! program or under a reader that follows it by its length.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use harness_providers::{Machine, SessionRecordPattern};
use policy::record_secrets::RECORD_SECRETS;

use crate::door::place_run::{redacted_line, rewrite_record};
use crate::door::record_secrets::{Readings, Tally};

/// A login home under the data root and where its provider's program keeps its sessions' records in it.
pub struct LoginHome {
  pub home: PathBuf,
  pub records: SessionRecordPattern,
}

/// Every login home of the machine: each provider's own on the machine, where a run that names none writes, then
/// each under the data root, looked for as deep as the policy names — a folder holding the entry a provider's
/// login home holds, where that provider keeps sessions' records. A home is not looked into for another, no
/// link is followed, and each home is named once.
pub fn login_homes(machine: &Machine) -> Vec<LoginHome> {
  let providers = harness_providers::providers();
  let mut homes: Vec<LoginHome> = providers
    .iter()
    .filter_map(|provider| {
      Some(LoginHome {
        records: provider.session_record_pattern()?,
        home: provider.machine_login_home(machine)?,
      })
    })
    .collect();
  let kinds: Vec<(&str, SessionRecordPattern)> = providers
    .iter()
    .filter_map(|provider| Some((provider.login_home_mark()?, provider.session_record_pattern()?)))
    .collect();
  let mut found = vec![];

  if !kinds.is_empty() {
    look(machine.data_root(), RECORD_SECRETS.login_home_depth, &kinds, &mut found);
  }

  for home in found {
    if !homes.iter().any(|known| known.home == home.home) {
      homes.push(home);
    }
  }

  homes
}

// One folder looked at for being a login home, and its folders in turn while depth is left.
fn look(dir: &Path, depth: usize, kinds: &[(&str, SessionRecordPattern)], homes: &mut Vec<LoginHome>) {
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

/// Which records a reading takes by the moment each was last changed: none changed after `quiet_before`, and,
/// where `changed_after` is named, none changed at or before it.
#[derive(Clone, Copy, Debug)]
pub struct Window {
  pub changed_after: Option<SystemTime>,
  pub quiet_before: SystemTime,
}

impl Window {
  /// The records that have stood unchanged for the policy's quiet while at `now`, changed after `since`.
  pub fn at(now: SystemTime, since: Option<SystemTime>) -> Self {
    Self {
      changed_after: since,
      quiet_before: now - Duration::from_secs(RECORD_SECRETS.session_quiet_minutes * 60),
    }
  }

  fn takes(&self, modified: SystemTime) -> bool {
    modified <= self.quiet_before && self.changed_after.is_none_or(|after| modified > after)
  }
}

/// What one reading of the sessions' records did: how many homes and records it read, how many it rewrote and
/// how many lines it changed, how many unfinished rewrites an ended process left it removed, the runs each
/// source took out, and the records it could not read or write.
#[derive(Debug, Default)]
pub struct Swept {
  pub homes: usize,
  pub read: usize,
  pub rewritten: usize,
  pub changed: usize,
  pub leftovers: usize,
  pub tally: Tally,
  pub faults: Vec<String>,
}

impl Swept {
  /// The reading said in lines: the counts, then the runs by source, and nothing of what was taken out.
  pub fn lines(&self) -> Vec<String> {
    let mut lines = vec![format!(
      "{} session record(s) of {} login home(s) read; {} rewritten, {} line(s) changed",
      self.read, self.homes, self.rewritten, self.changed
    )];

    if self.leftovers > 0 {
      lines.push(format!("  {} unfinished rewrite(s) of an ended process removed", self.leftovers));
    }

    lines.extend(self.tally.lines().into_iter().map(|line| format!("  {line}")));
    lines
  }
}

/// The records of every login home of the machine that `window` takes, read through `readings` and each
/// rewritten where a line changed, the moment it was last changed kept.
pub fn redact_sessions(machine: &Machine, readings: &Readings, window: Window) -> Swept {
  let homes = login_homes(machine);
  let mut swept = Swept {
    homes: homes.len(),
    ..Swept::default()
  };

  for LoginHome { home, records } in &homes {
    let Ok(pattern) = glob::Pattern::new(records.pattern) else {
      swept
        .faults
        .push(format!("{}: the pattern {} does not read", home.display(), records.pattern));
      continue;
    };

    let (paths, leftovers) = matching(home, records.pattern, &pattern);

    for leftover in leftovers {
      match std::fs::remove_file(&leftover) {
        Ok(()) => swept.leftovers += 1,
        Err(why) => swept.faults.push(format!("{}: {why}", leftover.display())),
      }
    }

    for path in paths {
      let taken = std::fs::symlink_metadata(&path)
        .is_ok_and(|meta| meta.is_file() && meta.modified().is_ok_and(|at| window.takes(at)));

      if !taken {
        continue;
      }

      swept.read += 1;

      let tally = &mut swept.tally;

      match rewrite_record(&path, true, &mut |line| {
        redacted_line(line, readings, records.spared_types, tally)
      }) {
        Ok(0) => {}
        Ok(lines) => {
          swept.rewritten += 1;
          swept.changed += lines;
        }
        Err(why) => swept.faults.push(format!("{}: {why}", path.display())),
      }
    }
  }

  swept
}

// Every file under `home` whose path below it the pattern matches, and every
// unfinished rewrite of one that a process no longer running left beside it, a copy of the record's words: the
// walk starts at the pattern's leading plain folders and follows no link.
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

// The settings row holding the moment, in epoch milliseconds, up to which the records were read last: a record
// changed at or before it was read then, or stood unchanged since a reading before.
const SWEPT_THROUGH: &str = "session-records-swept-through";

/// The server's clock over the sessions' records: every policy period the records changed since the last
/// reading and quiet since are read, the saved values read afresh each time, and the moment read through kept
/// in the settings so a restart does not read them all again. The first reading of a store that holds no such
/// moment reads every quiet record.
pub async fn keep(ground: std::sync::Arc<crate::places::Ground>) {
  let period = Duration::from_secs(RECORD_SECRETS.session_sweep_minutes * 60);

  crate::clock::every("session records", period, period, move || {
    let ground = ground.clone();

    async move { sweep_once(&ground).await.map_err(|why| why.detail) }
  })
  .await;
}

async fn sweep_once(ground: &crate::places::Ground) -> Result<(), crate::Refusal> {
  use crate::queue::settings;

  let since = settings::get(&ground.db, SWEPT_THROUGH)
    .await?
    .and_then(|text| text.parse::<u64>().ok())
    .map(|ms| SystemTime::UNIX_EPOCH + Duration::from_millis(ms));
  let window = Window::at(SystemTime::now(), since);
  let data_root = ground.roots.data.clone();
  let swept = tokio::task::spawn_blocking(move || {
    redact_sessions(&Machine::of_process(&data_root), &Readings::read(&data_root), window)
  })
  .await
  .map_err(|why| crate::Refusal::failed(format!("session records: {why}")))?;

  if swept.rewritten > 0 {
    eprintln!("{}", swept.lines().join("\n"));
  }

  for fault in &swept.faults {
    eprintln!("session records: {fault}");
  }

  let through = window
    .quiet_before
    .duration_since(SystemTime::UNIX_EPOCH)
    .unwrap_or_default()
    .as_millis();

  settings::set(&ground.db, SWEPT_THROUGH, &through.to_string()).await
}
