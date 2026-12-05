//! The digests an earlier pass of agency's took out of the sessions' own records, mended (docs/agent-control.md,
//! 「A session record's digests are mended」): a program names lines of its record by digests of what they
//! carry, which that pass read as tokens and wrote as `[redacted]`, or computed another way than the program
//! does. Where the line's content gives the digest back it is set back, and nothing else of the record changes.
//! A record is mended only once it has stood unchanged for a while, so no session in flight is rewritten under
//! its program.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use harness_providers::{Machine, RecordDigest, SessionRecordDigests};
use policy::record_digests::RECORD_DIGESTS;
use serde_json::Value;

use crate::door::place_run::rewrite_record;
use crate::text::REDACTED;

/// A login home and where its provider's program keeps its sessions' records in it.
pub struct LoginHome {
  pub home: PathBuf,
  pub records: SessionRecordDigests,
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
        records: provider.session_record_digests()?,
        home: provider.machine_login_home(machine)?,
      })
    })
    .collect();
  let kinds: Vec<(&str, SessionRecordDigests)> = providers
    .iter()
    .filter_map(|provider| Some((provider.login_home_mark()?, provider.session_record_digests()?)))
    .collect();
  let mut found = vec![];

  if !kinds.is_empty() {
    look(machine.data_root(), RECORD_DIGESTS.login_home_depth, &kinds, &mut found);
  }

  for home in found {
    if !homes.iter().any(|known| known.home == home.home) {
      homes.push(home);
    }
  }

  homes
}

// One folder looked at for being a login home, and its folders in turn while depth is left.
fn look(dir: &Path, depth: usize, kinds: &[(&str, SessionRecordDigests)], homes: &mut Vec<LoginHome>) {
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

/// What one pass over the sessions' records found and did: the homes and records it read, the records it passed
/// over as still in flight, the digests it set back from `[redacted]` and the ones it mended from an earlier
/// pass's mistaken digest, each by the field it stands in, the digests it could not place in their line's words,
/// how many records held one to mend and how many it rewrote, the unfinished rewrites of an ended process it
/// removed, and the records it could not read or write.
#[derive(Debug, Default)]
pub struct Mended {
  pub homes: usize,
  pub read: usize,
  pub in_flight: usize,
  pub set_back: BTreeMap<&'static str, usize>,
  pub mistaken: BTreeMap<&'static str, usize>,
  pub unplaced: usize,
  pub records: usize,
  pub rewritten: usize,
  pub leftovers: usize,
  pub faults: Vec<String>,
}

impl Mended {
  /// The pass said in lines: its counts alone, nothing of what a record holds.
  pub fn lines(&self, write: bool) -> Vec<String> {
    let mut lines = vec![format!(
      "{} session record(s) of {} login home(s) read, {} passed over as in flight; {} hold a digest to mend, {} \
       rewritten",
      self.read, self.homes, self.in_flight, self.records, self.rewritten
    )];

    for (field, count) in &self.set_back {
      lines.push(format!("  {field} set back from {REDACTED}: {count}"));
    }

    for (field, count) in &self.mistaken {
      lines.push(format!("  {field} mended from a mistaken digest: {count}"));
    }

    if self.unplaced > 0 {
      lines.push(format!("  digests not placed in their line's words, left: {}", self.unplaced));
    }

    if self.leftovers > 0 {
      lines.push(format!("  {} unfinished rewrite(s) of an ended process removed", self.leftovers));
    }

    if !write {
      lines.push("counted only; --write rewrites the records".to_owned());
    }

    lines
  }
}

/// The records of every login home of the machine that have stood unchanged since `quiet_before`, each read for
/// the digests to mend and, where `write` is asked, rewritten with them set back, the moment it was last changed
/// kept; without it nothing is written or removed.
pub fn mend_digests(machine: &Machine, quiet_before: SystemTime, write: bool) -> Mended {
  let homes = login_homes(machine);
  let mut mended = Mended {
    homes: homes.len(),
    ..Mended::default()
  };

  for LoginHome { home, records } in &homes {
    let Ok(pattern) = glob::Pattern::new(records.pattern) else {
      mended
        .faults
        .push(format!("{}: the pattern {} does not read", home.display(), records.pattern));
      continue;
    };
    let (paths, leftovers) = matching(home, records.pattern, &pattern);

    if write {
      for leftover in leftovers {
        match std::fs::remove_file(&leftover) {
          Ok(()) => mended.leftovers += 1,
          Err(why) => mended.faults.push(format!("{}: {why}", leftover.display())),
        }
      }
    }

    for path in paths {
      let Ok(meta) = std::fs::symlink_metadata(&path) else {
        continue;
      };

      if !meta.is_file() {
        continue;
      }

      mended.read += 1;

      if !meta.modified().is_ok_and(|at| at <= quiet_before) {
        mended.in_flight += 1;
        continue;
      }

      match mend_record(&path, records, write, &mut mended) {
        Ok(0) => {}
        Ok(_) => {
          mended.records += 1;
          mended.rewritten += usize::from(write);
        }
        Err(why) => mended.faults.push(format!("{}: {why}", path.display())),
      }
    }
  }

  mended
}

/// The moment before which a record has stood unchanged for the policy's quiet while at `now`.
pub fn quiet_before(now: SystemTime) -> SystemTime {
  now - Duration::from_secs(RECORD_DIGESTS.quiet_minutes * 60)
}

// One record's lines read for digests to mend, counted into `mended`, and the record rewritten with them where
// `write` is asked; answers how many lines held one.
fn mend_record(
  path: &Path,
  records: &SessionRecordDigests,
  write: bool,
  mended: &mut Mended,
) -> std::io::Result<usize> {
  let mut mend = |line: &[u8]| -> Option<String> {
    let words = std::str::from_utf8(line).ok()?;
    let digest = (records.line_digest)(words)?;
    let kind = mend_kind(&digest)?;
    let Some(placed) = placed(words, &digest) else {
      mended.unplaced += 1;
      return None;
    };

    *match kind {
      Kind::SetBack => mended.set_back.entry(digest.field),
      Kind::Mistaken => mended.mistaken.entry(digest.field),
    }
    .or_default() += 1;

    Some(placed)
  };

  if write {
    return rewrite_record(path, true, &mut mend);
  }

  use std::io::BufRead as _;

  let mut reader = std::io::BufReader::new(std::fs::File::open(path)?);
  let mut line = Vec::new();
  let mut lines = 0;

  while reader.read_until(b'\n', &mut line)? > 0 {
    lines += usize::from(mend(&line).is_some());
    line.clear();
  }

  Ok(lines)
}

enum Kind {
  SetBack,
  Mistaken,
}

// Why a line's digest is mended, where it is: written as `[redacted]`, or as the digest an earlier pass computed
// another way than the program does.
fn mend_kind(digest: &RecordDigest) -> Option<Kind> {
  let written = digest.written.as_str()?;

  if written == digest.digest {
    None
  } else if written == REDACTED {
    Some(Kind::SetBack)
  } else if digest.mistaken.as_deref() == Some(written) {
    Some(Kind::Mistaken)
  } else {
    None
  }
}

// The line's words with its digest's value replaced where it stands, every other byte as it was: each place the
// field's name and its written value stand side by side is tried, and the one whose line then reads as the line
// with that field alone set to the digest is taken. None where no place reads so, as where the line was written
// with spaces a compact line has not.
fn placed(words: &str, digest: &RecordDigest) -> Option<String> {
  let mut expected: Value = serde_json::from_str(words).ok()?;

  *expected.get_mut(digest.field)? = Value::String(digest.digest.clone());

  let written = format!("{}:{}", Value::String(digest.field.to_owned()), digest.written);
  let digest_words =
    format!("{}:{}", Value::String(digest.field.to_owned()), Value::String(digest.digest.clone()));

  words.match_indices(&written).find_map(|(at, _)| {
    let candidate = format!("{}{digest_words}{}", &words[..at], &words[at + written.len()..]);

    (serde_json::from_str::<Value>(&candidate).ok()? == expected).then_some(candidate)
  })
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
