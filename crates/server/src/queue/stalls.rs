//! Why one server's own looks at the queue could not run.

use policy::queue_idle::QUEUE_IDLE;

/// Why the take's look has not run whole at all: the moment it began, and what the last look that could not run
/// said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stall {
  /// The moment this cause first stopped a look, in epoch milliseconds.
  since: i64,
  /// What the last look that could not run said.
  said: String,
}

impl Stall {
  /// What the last look that could not run said, the sentence the owner is told once the stop has stood.
  pub fn said(&self) -> &str {
    &self.said
  }
}

/// Where one server's own looks keep their failure, beside the front that runs them. A look that could not run
/// cannot write the settings rows an item's failure stands in, since the store is often the thing it could not
/// reach, so the sentence of the whole look has nowhere else to stand (docs/agent-control.md, 「A take that cannot
/// work an item says so」).
#[derive(Debug, Default)]
pub struct Stalls(std::sync::Mutex<Option<Stall>>);

impl Stalls {
  /// What one look came to. A look that ran lets the stall go. One that could not keeps the moment the cause
  /// first stopped a look while the sentence is the same, and starts the span again where the cause changed.
  pub fn noted(&self, outcome: &Result<(), String>, now: i64) {
    let mut held = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    match outcome {
      Ok(()) => *held = None,
      Err(why) if held.as_ref().is_some_and(|stall| stall.said == *why) => {}
      Err(why) => {
        *held = Some(Stall {
          since: now,
          said: why.clone(),
        })
      }
    }
  }

  /// The stall as it stands, whether or not it has stood long enough to be told.
  pub fn held(&self) -> Option<Stall> {
    self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
  }

  /// What the owner is told of a look that has stood stopped for `take_stall_seconds`: the sentence of the cause,
  /// so the next step names what to mend. None where a look has run, or where the stop is young enough that one
  /// restart of what the queue reads tells nobody.
  pub fn told(&self, now: i64) -> Option<String> {
    self
      .held()
      .filter(|stall| now - stall.since >= QUEUE_IDLE.take_stall_seconds.saturating_mul(1000))
      .map(|stall| stall.said)
  }
}
