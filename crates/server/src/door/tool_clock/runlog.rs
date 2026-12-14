//! What a round resting on its own background work reads of that work's log (docs/agent-control.md, 「A command
//! the round rests on is held to the same clock」). A command the program moved into its background rarely writes
//! what it really does to the file the program keeps for the task: a runner put under the testbed writes a log of
//! its own, and the task's file is left with the few bytes the wrapper echoed. So the watch reads the files the
//! command's own tree holds open for writing and takes the one that holds the most, which is the log a person has
//! to open to judge the run, falling back to the command's output file where its tree writes no regular file.
//!
//! Of that log it keeps the moment it last grew, its last lines, and what the runner counted. The counts are read
//! off the summary lines the lab's runners print, which are this system's own output rather than a general format
//! any library reads. Three shapes are known, each measured on the logs this machine holds:
//!
//! - Cargo's `test result: ok. 2228 passed; 0 failed;`, one line per test target of a workspace run.
//! - Bun's and Node's `5 pass` and `1 fail`, each standing on a line of its own.
//! - The testbed's suite line `95 files: 95 ok, 0 failed`, which counts the files a suite ran.
//!
//! A log holds the lines of a runner it wrapped beside its own, so the counts are summed over one shape only: the
//! shape whose last line stands furthest down the log, which is the runner the log ends under. Where a log holds
//! no line of any of these shapes the watch says nothing about counts: a run that prints none is no run with
//! nothing failing.

use std::collections::BTreeMap;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

use super::written_files;

/// How much of a log's end is read for its counts and its last lines.
const TAIL_BYTES: u64 = 262_144;

/// What a runner counted, summed over the summary lines of its own shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
  pub passed: u64,
  pub failed: u64,
}

impl Counts {
  /// Where its lines were read but nothing had been counted yet: a runner that printed its header and has yet to
  /// answer a case.
  pub fn untouched(&self) -> bool {
    self.passed == 0 && self.failed == 0
  }
}

/// What the watch read of one command's log: the path a person opens, the moment it was last seen growing, the
/// last lines it holds, and what the runner counted where it prints counts.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogRead {
  pub path: String,
  pub grew_at: i64,
  pub lines: Vec<String>,
  pub counts: Option<Counts>,
}

/// One summary shape: what it counted and how far down the log its last line stood.
#[derive(Default)]
struct Shape {
  passed: u64,
  failed: u64,
  last: usize,
  seen: bool,
}

/// The log of one command, kept between looks so the moment it last grew is read from the watching rather than
/// asked of the file again: each file the command's tree was seen writing, with the size it stood at and the
/// moment it last grew.
#[derive(Clone, Debug, Default)]
pub struct LogWatch {
  files: BTreeMap<String, (u64, i64)>,
}

impl LogWatch {
  /// The command's processes read at `now`: which of the files they hold open for writing is its log, the moment
  /// that was last seen growing, what its last `lines` hold (each cut at `chars`) and what the runner counted.
  /// `fallback` is the file the program keeps for the task, which stands as the log where the tree writes no
  /// regular file of its own. None where nothing of a log can be read.
  pub fn read(
    &mut self,
    pids: &[i32],
    fallback: Option<&str>,
    now: i64,
    lines: usize,
    chars: usize,
  ) -> Option<LogRead> {
    for path in pids.iter().flat_map(|pid| written_files(*pid)) {
      let Ok(meta) = std::fs::metadata(&path) else { continue };
      let size = meta.len();

      match self.files.get(&path) {
        // A file met for the first time stands where the machine last saw it written.
        None => {
          let wrote = meta.modified().ok().and_then(|when| when.duration_since(UNIX_EPOCH).ok());
          let wrote = wrote.map_or(now, |since| i64::try_from(since.as_millis()).unwrap_or(now));

          self.files.insert(path, (size, wrote));
        }
        Some((was, _)) if size > *was => {
          self.files.insert(path, (size, now));
        }
        Some(_) => {}
      }
    }

    // The log is what its tree writes most: a runner's own log outgrows the bytes a wrapper left in the task's
    // file, and the largest is the file that holds the run's answers.
    let (path, size, grew_at) = self
      .files
      .iter()
      .max_by_key(|(path, (size, grew))| (*size, *grew, path.len()))
      .map(|(path, (size, grew))| (path.clone(), *size, *grew))
      .or_else(|| fallback.map(|path| (path.to_owned(), 0, now)))?;

    if size == 0 {
      return None;
    }

    let read = tail(path.as_str(), TAIL_BYTES, chars);
    let counts = counts_in(&read);
    let keep = read.len().saturating_sub(lines);

    Some(LogRead {
      path,
      grew_at,
      lines: read.into_iter().skip(keep).collect(),
      counts: counts.filter(|counts| !counts.untouched()),
    })
  }
}

impl LogWatch {
  /// What the runner counted in the command's log as it stands now, read of the file its tree was seen writing
  /// most, else of `fallback`: for a run that has ended, whose processes no read can find any more. None where no
  /// log is known or it holds no summary.
  pub fn last_counts(&self, fallback: Option<&str>, chars: usize) -> Option<Counts> {
    let path = self
      .files
      .iter()
      .max_by_key(|(path, (size, grew))| (*size, *grew, path.len()))
      .map(|(path, _)| path.as_str())
      .or(fallback)?;

    counts_in(&tail(path, TAIL_BYTES, chars)).filter(|counts| !counts.untouched())
  }
}

/// The last `bytes` of a log as its lines, oldest first: each trimmed, its control characters taken out and cut at
/// `chars`, empty lines let go; none where the file cannot be read.
pub(super) fn tail(path: impl AsRef<Path>, bytes: u64, chars: usize) -> Vec<String> {
  let Ok(mut file) = std::fs::File::open(path) else { return vec![] };
  let Ok(meta) = file.metadata() else { return vec![] };
  let mut read = vec![];

  if file.seek(SeekFrom::Start(meta.len().saturating_sub(bytes))).is_err()
    || file.read_to_end(&mut read).is_err()
  {
    return vec![];
  }

  let text = String::from_utf8_lossy(&read);

  text
    .lines()
    .map(|line| line.trim().chars().filter(|one| !one.is_control()).take(chars).collect::<String>())
    .filter(|line| !line.is_empty())
    .collect()
}

/// What the runner counted, summed over the lines of the one shape whose last line stands furthest down. None
/// where the log holds no line of any known shape.
pub fn counts_in(lines: &[String]) -> Option<Counts> {
  let (mut cargo, mut total, mut files) = (Shape::default(), Shape::default(), Shape::default());

  for (at, line) in lines.iter().enumerate() {
    // Cargo: `test result: ok. 2228 passed; 0 failed; 0 ignored; ...`, one line per test target.
    if let Some(rest) = after("test result:", line) {
      if let Some(passed) = before("passed;", rest) {
        cargo.passed += passed;
        cargo.failed += before("failed;", rest).unwrap_or_default();
        cargo.last = at;
        cargo.seen = true;
      }

      continue;
    }

    // Bun's and Node's summaries: a count standing alone with the word for what it counts.
    let words: Vec<&str> = line.split_whitespace().collect();

    if words.len() == 2
      && let Some(how) = words[0].parse::<u64>().ok()
    {
      match words[1] {
        "pass" | "passes" => {
          total.passed += how;
          total.last = at;
          total.seen = true;
        }
        "fail" | "fails" | "failed" => {
          total.failed += how;
          total.last = at;
          total.seen = true;
        }
        _ => {}
      }

      continue;
    }

    // The testbed's suite line: `95 files: 95 ok, 0 failed`.
    if line.ends_with("failed")
      && line.contains("files:")
      && let Some(passed) = before("ok,", line)
    {
      files.passed += passed;
      files.failed += before("failed", line).unwrap_or_default();
      files.last = at;
      files.seen = true;
    }
  }

  let best = [cargo, total, files].into_iter().filter(|one| one.seen).max_by_key(|one| one.last)?;

  Some(Counts {
    passed: best.passed,
    failed: best.failed,
  })
}

// The text standing after the last `word` in a line, none where the line holds it not at all. The last stand is
// what is read, so a mark of any kind before the words of the line changes nothing.
fn after<'l>(word: &str, line: &'l str) -> Option<&'l str> {
  let at = line.rfind(word)?;

  Some(&line[at + word.len()..])
}

// The number standing before `word` in a line: the word's first stand, and the last figure before it.
fn before(word: &str, line: &str) -> Option<u64> {
  let at = line.find(word)?;

  line[..at].split_whitespace().last()?.parse().ok()
}
