//! The bound a program on this machine is held to before it takes its turn (docs/work-nodes.md, 「When a node
//! drops」): a program can stand and never come to rest and take its words, so the time it goes with its record
//! gaining no line is counted, and the turn ended as the bound passes. A record that grows is a program at work,
//! and each new line begins the count afresh.

use std::time::Duration;

use policy::fill_marks;
use policy::resident_turn::RESIDENT_TURN;
use tokio::time::Instant;

/// One turn's count of how long its program has stood on this machine without taking the turn.
#[derive(Clone, Debug)]
pub struct LocalTake {
  bound: Duration,
  // How many lines the record held at the last look, and since when it has held that many.
  seen: Option<(usize, Instant)>,
}

impl LocalTake {
  pub fn new(bound: Duration) -> Self {
    Self { bound, seen: None }
  }

  /// The count held to the resident turn's policy.
  pub fn of_policy() -> Self {
    Self::new(Duration::from_millis(RESIDENT_TURN.local_take_bound_ms))
  }

  /// One look, with how many lines the record holds at the moment given: why the turn ends once the program has
  /// stood the bound with no line gained.
  pub fn look(&mut self, lines: usize, now: Instant) -> Option<String> {
    let (held, since) = self.seen.get_or_insert((lines, now));

    if *held != lines {
      *held = lines;
      *since = now;
    }

    let stood = now.saturating_duration_since(*since);

    (stood >= self.bound)
      .then(|| fill_marks(&RESIDENT_TURN.local_take_cut, &[("seconds", &stood.as_secs().to_string())]))
  }
}
