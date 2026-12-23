//! The times of a word put into a working program to be read at once, logged as one line (docs/agent-control.md,
//! 「Words that arrive while a send is working」).

use serde_json::Value;
use tokio::time::Instant;

use super::record::{Notices, sends_owed, word_taken_after_ms, word_written_down};

/// `offeredMs` from the offer to the keys, `queuedMs` from the keys to the record holding the word, `takenMs`
/// from then to the program reading it, by the record's own stamps. A time the record never showed is logged as
/// `-`, once the word is let go.
pub struct WordTiming {
  run: String,
  offered_ms: u128,
  typed: Instant,
  at: usize,
  queued_ms: Option<u128>,
  taken_ms: Option<i64>,
}

impl WordTiming {
  pub fn new(run: &str, offered: Instant, typed: Instant) -> Self {
    Self {
      run: run.to_owned(),
      offered_ms: typed.duration_since(offered).as_millis(),
      typed,
      at: 0,
      queued_ms: None,
      taken_ms: None,
    }
  }

  /// The record holds the word past `at`.
  pub fn seen(&mut self, at: usize) {
    self.at = at;
    self.queued_ms = Some(self.typed.elapsed().as_millis());
  }

  /// Whether the record shows the word read, which ends what there is to time.
  pub fn taken(&mut self, records: &[Value]) -> bool {
    let since = records.get(self.at..).unwrap_or_default();

    if self.queued_ms.is_none()
      || !word_written_down(records, self.at)
      || sends_owed(since, Notices::Apart).queued > 0
    {
      return false;
    }

    self.taken_ms = Some(word_taken_after_ms(since));

    true
  }
}

/// Lets go of each held word the record now shows read, which logs it.
pub fn note_taken(held: &mut Vec<WordTiming>, records: &[Value]) {
  held.retain_mut(|timing| !timing.taken(records));
}

impl Drop for WordTiming {
  fn drop(&mut self) {
    let said = |time: Option<String>| time.unwrap_or_else(|| "-".to_owned());

    println!(
      "{}: word read at once: offeredMs={} queuedMs={} takenMs={}",
      self.run,
      self.offered_ms,
      said(self.queued_ms.map(|ms| ms.to_string())),
      said(self.taken_ms.map(|ms| ms.to_string())),
    );
  }
}
