//! A session's own record, which its program writes itself under its login home, read again afterwards for
//! secrets (docs/agent-control.md, 「A session's own record is read again」): no reading of agency's sees a line
//! of it as it is written, so a value a shell command printed stands in it until it is read again. Only the
//! fields the provider names as ones a secret may stand in are read, and only for the saved values and the
//! secret shapes with a fixed beginning of their own, so the program's digests and ids stand. A reading counts
//! alone unless the policy turns rewriting on, and a record is read only once it has stood unchanged for a
//! while, so no session in flight is rewritten under its program or under a reader that follows it by length.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use harness_providers::{Machine, SessionRecordForm};
use policy::record_secrets::RECORD_SECRETS;
use serde_json::Value;

use crate::door::login_homes::{login_homes, records};
use crate::door::place_run::rewrite_record;
use crate::door::record_secrets::{Readings, Source, Tally};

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

/// The runs a reading found, by the field they stand in and the source that took them.
pub type Runs = BTreeMap<(&'static str, Source), usize>;

/// What one reading of the sessions' records found and did: the homes and records it read, how many records
/// and lines hold a run to take out and how many records it rewrote, the runs it found in the fields it may
/// rewrite and those in a line named by a digest of its content, which it never rewrites, the unfinished
/// rewrites of an ended process it removed, and the records it could not read or write.
#[derive(Debug, Default)]
pub struct Swept {
  pub homes: usize,
  pub read: usize,
  pub records: usize,
  pub lines: usize,
  pub rewritten: usize,
  pub runs: Runs,
  pub left: Runs,
  pub leftovers: usize,
  pub faults: Vec<String>,
}

impl Swept {
  /// The reading said in lines: its counts alone, by field and source, and nothing of what a record holds.
  pub fn lines(&self, write: bool) -> Vec<String> {
    let mut lines = vec![format!(
      "{} session record(s) of {} login home(s) read; {} hold a secret in {} line(s), {} rewritten",
      self.read, self.homes, self.records, self.lines, self.rewritten
    )];

    for ((field, source), runs) in &self.runs {
      lines.push(format!("  {field}, {source}: {runs}"));
    }

    for ((field, source), runs) in &self.left {
      lines.push(format!("  {field} of a line named by its digest, left as it stands, {source}: {runs}"));
    }

    if self.leftovers > 0 {
      lines.push(format!("  {} unfinished rewrite(s) of an ended process removed", self.leftovers));
    }

    if !write {
      lines.push("counted only; the policy's session_rewrite rewrites the records".to_owned());
    }

    lines
  }
}

/// The records of every login home of the machine that `window` takes, read through `readings` in the fields
/// their provider names, and, where `write` is asked, each rewritten where a line changed, the moment it was last
/// changed kept; without it nothing is written or removed.
pub fn read_sessions(machine: &Machine, readings: &Readings, window: Window, write: bool) -> Swept {
  let homes = login_homes(machine, RECORD_SECRETS.login_home_depth);
  let mut swept = Swept {
    homes: homes.len(),
    ..Swept::default()
  };

  for login_home in &homes {
    let (paths, leftovers) = match records(login_home) {
      Ok(found) => found,
      Err(fault) => {
        swept.faults.push(fault);
        continue;
      }
    };

    if write {
      for leftover in leftovers {
        match std::fs::remove_file(&leftover) {
          Ok(()) => swept.leftovers += 1,
          Err(why) => swept.faults.push(format!("{}: {why}", leftover.display())),
        }
      }
    }

    for path in paths {
      let taken = std::fs::symlink_metadata(&path)
        .is_ok_and(|meta| meta.is_file() && meta.modified().is_ok_and(|at| window.takes(at)));

      if !taken {
        continue;
      }

      swept.read += 1;

      match read_record(&path, &login_home.records, readings, write, &mut swept) {
        Ok(0) => {}
        Ok(lines) => {
          swept.records += 1;
          swept.lines += lines;
          swept.rewritten += usize::from(write);
        }
        Err(why) => swept.faults.push(format!("{}: {why}", path.display())),
      }
    }
  }

  swept
}

// One record's lines read, counted into `swept`, and the record rewritten where `write` is asked; answers how
// many lines hold a run it may take out.
fn read_record(
  path: &Path,
  form: &SessionRecordForm,
  readings: &Readings,
  write: bool,
  swept: &mut Swept,
) -> std::io::Result<usize> {
  let mut change = |line: &[u8]| read_line(line, form, readings, &mut swept.runs, &mut swept.left);

  if write {
    return rewrite_record(path, true, &mut change);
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

/// One line of a session record as the session reading leaves it, its line end kept, or none where it stands
/// as it is: each string the provider names as one a secret may stand in is read, its runs counted into `runs`
/// by field and source. A line named by a digest of its content is never changed, since its digest would no
/// longer be its content's, and its runs are counted into `left`; a line that is no JSON stands as it is.
pub fn read_line(
  line: &[u8],
  form: &SessionRecordForm,
  readings: &Readings,
  runs: &mut Runs,
  left: &mut Runs,
) -> Option<String> {
  let words = std::str::from_utf8(line).ok()?;
  let body = words.strip_suffix('\n').unwrap_or(words);
  let end = &words[body.len()..];
  let mut record: Value = serde_json::from_str(body).ok()?;
  let digested = (form.line_digest)(body).is_some();
  let counted = if digested { left } else { runs };
  let mut changed = false;

  (form.line_secrets)(&mut record, &mut |field, text| {
    let mut tally = Tally::default();

    if let Cow::Owned(replaced) = readings.session_text_tallied(text, &mut tally) {
      *text = replaced;
      changed = true;
    }

    for (source, found) in tally.each() {
      *counted.entry((field, source.clone())).or_default() += found;
    }
  });

  (changed && !digested).then(|| format!("{record}{end}"))
}

// The settings row holding the moment, in epoch milliseconds, up to which a rewriting reading read the records
// last: a record changed at or before it was read then, or stood unchanged since a reading before.
const READ_THROUGH: &str = "session-record-secrets-read-through";

/// The server's clock over the sessions' records: every policy period the records changed since the last
/// reading and quiet since are read, the saved values read afresh each time. A counting reading keeps the moment
/// it read through in this process alone, so it counts every quiet record again after a restart and a reading
/// that rewrites, once the policy turns it on, starts from every record; a rewriting one keeps it in the
/// settings, so a restart does not read them all again.
pub async fn keep(ground: Arc<crate::places::Ground>) {
  let period = Duration::from_secs(RECORD_SECRETS.session_sweep_minutes * 60);
  let counted_through: Arc<Mutex<Option<SystemTime>>> = Arc::default();

  crate::clock::every("session record secrets", period, period, move || {
    let ground = ground.clone();
    let counted_through = counted_through.clone();

    async move { sweep_once(&ground, &counted_through).await.map_err(|why| why.detail) }
  })
  .await;
}

async fn sweep_once(
  ground: &crate::places::Ground,
  counted_through: &Mutex<Option<SystemTime>>,
) -> Result<(), crate::Refusal> {
  use crate::queue::settings;

  let write = RECORD_SECRETS.session_rewrite;
  let since = if write {
    settings::get(&ground.db, READ_THROUGH)
      .await?
      .and_then(|text| text.parse::<u64>().ok())
      .map(|ms| SystemTime::UNIX_EPOCH + Duration::from_millis(ms))
  } else {
    *counted_through.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
  };
  let window = Window::at(SystemTime::now(), since);
  let data_root = ground.roots.data.clone();
  let swept = tokio::task::spawn_blocking(move || {
    read_sessions(&Machine::of_process(&data_root), &Readings::read(&data_root), window, write)
  })
  .await
  .map_err(|why| crate::Refusal::failed(format!("session record secrets: {why}")))?;

  if swept.read > 0 {
    eprintln!("{}", swept.lines(write).join("\n"));
  }

  for fault in &swept.faults {
    eprintln!("session record secrets: {fault}");
  }

  if !write {
    *counted_through.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(window.quiet_before);

    return Ok(());
  }

  let through = window
    .quiet_before
    .duration_since(SystemTime::UNIX_EPOCH)
    .unwrap_or_default()
    .as_millis();

  settings::set(&ground.db, READ_THROUGH, &through.to_string()).await
}
