//! Where a live talk's answer time goes, up to the program taking the words (docs/run-records.md, 「A live
//! talk's times」): each hook leaves its own times in the place, and the door puts them beside when it was
//! handed the words and when the record shows them taken, as one `time` line of the run log.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::door::record::taken_at;

/// The hooks a time is kept of: the submit hook, the hooks before and after a call, and a read one of them went
/// on without.
pub const SUBMIT: &str = "submit";
pub const BEFORE: &str = "before";
pub const CALL: &str = "call";
pub const BEHIND: &str = "behind";

/// One hook's times: when it began, how long it ran, and of that how long reading the checkout's origin and
/// waiting on the brain took.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookTime {
  pub hook: String,
  pub at: i64,
  pub ms: i64,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub git_ms: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub recall_ms: Option<i64>,
  /// The tool a call's hook ran around, and whether the hook before it refused it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub tool: Option<String>,
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub refused: bool,
}

impl HookTime {
  /// The times of a hook that began at `at` and ends now.
  pub fn new(hook: &str, at: i64) -> Self {
    Self {
      hook: hook.to_owned(),
      at,
      ms: crate::now_ms() - at,
      ..Self::default()
    }
  }
}

fn file(place: &Path) -> PathBuf {
  place.join("talk-times.jsonl")
}

/// A hook's times left in the place for the door.
pub fn note(place: &Path, time: &HookTime) {
  let written = serde_json::to_string(time).map_err(std::io::Error::other).and_then(|line| {
    std::fs::OpenOptions::new()
      .create(true)
      .append(true)
      .open(file(place))?
      .write_all(format!("{line}\n").as_bytes())
  });

  if let Err(why) = written {
    eprintln!("agent-status: {}: {why}", file(place).display());
  }
}

// The times left in the place since they were last taken.
fn drain(place: &Path) -> Vec<HookTime> {
  let taken = file(place).with_extension("taken");

  if std::fs::rename(file(place), &taken).is_err() {
    return Vec::new();
  }

  let text = std::fs::read_to_string(&taken).unwrap_or_default();
  let _ = std::fs::remove_file(&taken);

  text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

// Words handed to the door whose line is still to be written.
struct Word {
  messages: Vec<i64>,
  received_at: i64,
  // Where the record stood as the words went in; none for the send's prompt, read off where its lines begin.
  from: Option<usize>,
}

/// The door's side of a live talk's times.
#[derive(Default)]
pub struct TalkTimes {
  words: Vec<Word>,
  hooks: Vec<HookTime>,
  // The record's line the last word was taken in at, which no later word's is.
  taken: Option<usize>,
  // The messages and the receipt of the last line written, which a hook's time told later goes under.
  last: Option<(Vec<i64>, i64)>,
}

impl TalkTimes {
  /// Words handed to the door. Words carrying no room message get no line, and still take their place in the
  /// record.
  pub fn word(&mut self, messages: Vec<i64>, received_at: i64, from: Option<usize>) {
    self.words.push(Word {
      messages,
      received_at,
      from,
    });
  }

  /// The lines now due: one for each word the record shows taken, and one for the times told after its line
  /// was written — a submit hook's, which the program runs once it has taken the prompt, and a read's.
  pub fn lines(&mut self, place: &Path, records: &[Value], sent_from: Option<usize>) -> Vec<String> {
    if self.words.is_empty() && self.last.is_none() {
      return Vec::new();
    }

    self.hooks.extend(drain(place));

    let mut lines = Vec::new();

    self.words.retain(|word| {
      let next = self.taken.map_or(0, |taken| taken + 1);
      let Some((taken, entered)) =
        word.from.or(sent_from).and_then(|from| taken_at(records, from.max(next)))
      else {
        return true;
      };

      self.taken = Some(taken);

      if word.messages.is_empty() {
        return false;
      }

      let (own, rest): (Vec<HookTime>, Vec<HookTime>) = std::mem::take(&mut self.hooks)
        .into_iter()
        .partition(|time| time.at >= word.received_at && time.at <= entered);

      self.hooks = rest;
      self.last = Some((word.messages.clone(), word.received_at));
      lines.push(
        json!({
          "messages": word.messages, "receivedAt": word.received_at, "enteredAt": entered, "hooks": own,
        })
        .to_string(),
      );
      false
    });

    if let Some((messages, received_at)) = &self.last {
      // A time from after a word still waiting was handed over is that word's.
      let waiting = self.words.iter().map(|word| word.received_at).min().unwrap_or(i64::MAX);
      let (late, rest): (Vec<HookTime>, Vec<HookTime>) = std::mem::take(&mut self.hooks)
        .into_iter()
        .partition(|time| time.at >= *received_at && time.at < waiting);

      self.hooks = rest.into_iter().filter(|time| time.at >= waiting).collect();

      if !late.is_empty() {
        lines.push(json!({ "messages": messages, "hooks": late }).to_string());
      }
    }

    lines
  }
}
