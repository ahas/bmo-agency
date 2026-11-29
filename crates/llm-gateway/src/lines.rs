//! A registration's most runs at once as a line at the front (docs/own-llm.md, 「The gateway」): a model request
//! naming a registration that holds a most is sent on while fewer than that many of its requests are in hand,
//! and otherwise waits, with no clock of its own, until one ends. The most is told on every beat, so a lowered
//! one holds back the next request and cuts none in hand, and a raised one lets the waiting ones go at once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;

#[derive(Default)]
struct Counts {
  /// Each registration's most, by its name, as the registry last read.
  most: HashMap<String, usize>,
  /// Each registration's requests in hand now.
  in_hand: HashMap<String, usize>,
}

/// The registrations' lines.
#[derive(Default)]
pub struct Lines {
  counts: Mutex<Counts>,
  /// Told each time a request in hand ends or the mosts change, for the requests waiting.
  freed: Notify,
}

/// A request's place among its registration's requests in hand, given back when it is dropped.
pub struct Pass {
  lines: Arc<Lines>,
  name: String,
}

impl Drop for Pass {
  fn drop(&mut self) {
    {
      let mut counts = self.lines.counts.lock().unwrap();

      if let Some(in_hand) = counts.in_hand.get_mut(&self.name) {
        *in_hand = in_hand.saturating_sub(1);
      }
    }
    self.lines.freed.notify_waiters();
  }
}

impl Lines {
  /// Each registration's most runs at once, by its name, as the registry now reads; one it leaves out has none.
  pub fn know(&self, most: HashMap<String, usize>) {
    self.counts.lock().unwrap().most = most;
    self.freed.notify_waiters();
  }

  /// The registration a model name stands on and holds a most: the name's own, else, for `<name>@<node>`,
  /// its registration's.
  fn line_of(counts: &Counts, model: &str) -> Option<String> {
    if counts.most.contains_key(model) {
      return Some(model.to_owned());
    }

    let (name, _) = model.rsplit_once('@')?;

    counts.most.contains_key(name).then(|| name.to_owned())
  }

  /// A place for one request naming `model`, waited for while its registration's most stand in hand; none at
  /// once where the name stands on no registration holding a most.
  pub async fn enter(self: &Arc<Self>, model: &str) -> Option<Pass> {
    loop {
      // Asked to be told before the count is read, so an end between the two is never missed.
      let freed = self.freed.notified();
      {
        let mut counts = self.counts.lock().unwrap();
        let name = Lines::line_of(&counts, model)?;
        let most = counts.most.get(&name).copied().unwrap_or(usize::MAX);
        let in_hand = counts.in_hand.entry(name.clone()).or_default();

        if *in_hand < most {
          *in_hand += 1;
          return Some(Pass {
            lines: Arc::clone(self),
            name,
          });
        }
      }
      freed.await;
    }
  }

  /// How many requests on a registration are in hand now.
  pub fn in_hand(&self, name: &str) -> usize {
    self.counts.lock().unwrap().in_hand.get(name).copied().unwrap_or_default()
  }
}
