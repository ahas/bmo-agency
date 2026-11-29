//! A registration's line at the front (docs/own-llm.md, 「The gateway」): every model request naming a
//! registration stands in it, by the registration's own name or pinned to one of its nodes, so a run's subagents
//! count in it as its own requests do. A registration that holds a most is sent a request while fewer than that
//! many of its requests are in hand, the waiting ones going in the order they came, with no clock of their own;
//! one that holds none is sent every request at once. The most is told on every beat, so a lowered one holds back
//! the next request and cuts none in hand, and a raised one lets the waiting ones go at once. A request its
//! engine answered busy gives its place back and stands at the end of the line again.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::Notify;

#[derive(Default)]
struct Counts {
  /// Each registration by its name, with its most as the registry last read, none where it holds no number.
  most: HashMap<String, Option<usize>>,
  /// Each registration's requests in hand now.
  in_hand: HashMap<String, usize>,
  /// Each registration's waiting requests by their tickets, the first come first.
  waiting: HashMap<String, VecDeque<u64>>,
  /// The ticket the next request to stand in a line takes.
  next_ticket: u64,
}

impl Counts {
  fn leave(&mut self, name: &str, ticket: u64) {
    if let Some(waiting) = self.waiting.get_mut(name) {
      waiting.retain(|held| *held != ticket);
    }
  }
}

/// The registrations' lines.
#[derive(Default)]
pub struct Lines {
  counts: Mutex<Counts>,
  /// Told each time a request in hand ends, a waiting one leaves or the mosts change, for the requests waiting.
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

// A request's place among its registration's waiting ones, left when its caller goes before its turn comes.
struct Waiting<'a> {
  lines: &'a Lines,
  name: String,
  ticket: u64,
  let_in: bool,
}

impl Drop for Waiting<'_> {
  fn drop(&mut self) {
    if self.let_in {
      return;
    }
    self.lines.counts.lock().unwrap().leave(&self.name, self.ticket);
    self.lines.freed.notify_waiters();
  }
}

impl Lines {
  /// Every registration by its name, with its most runs at once as the registry now reads, none where it holds
  /// no number; a name it leaves out stands on no registration.
  pub fn know(&self, registrations: HashMap<String, Option<usize>>) {
    self.counts.lock().unwrap().most = registrations;
    self.freed.notify_waiters();
  }

  /// The registration a model name stands on: the name's own, else, for `<name>@<node>`, its registration's.
  fn line_of(counts: &Counts, model: &str) -> Option<String> {
    if counts.most.contains_key(model) {
      return Some(model.to_owned());
    }

    let (name, _) = model.rsplit_once('@')?;

    counts.most.contains_key(name).then(|| name.to_owned())
  }

  /// A place for one request naming `model`, waited for in the order the requests came while its registration's
  /// most stand in hand; none at once where the name stands on no registration.
  pub async fn enter(self: &Arc<Self>, model: &str) -> Option<Pass> {
    let mut waiting = {
      let mut counts = self.counts.lock().unwrap();
      let name = Lines::line_of(&counts, model)?;
      let ticket = counts.next_ticket;

      counts.next_ticket += 1;
      counts.waiting.entry(name.clone()).or_default().push_back(ticket);
      Waiting {
        lines: self,
        name,
        ticket,
        let_in: false,
      }
    };

    loop {
      // Asked to be told before the count is read, so an end between the two is never missed.
      let freed = self.freed.notified();
      {
        let mut counts = self.counts.lock().unwrap();
        let most = counts.most.get(&waiting.name).copied().flatten().unwrap_or(usize::MAX);
        let in_hand = counts.in_hand.get(&waiting.name).copied().unwrap_or_default();
        let first = counts
          .waiting
          .get(&waiting.name)
          .and_then(VecDeque::front)
          .is_none_or(|ticket| *ticket == waiting.ticket);

        if first && in_hand < most {
          counts.leave(&waiting.name, waiting.ticket);
          *counts.in_hand.entry(waiting.name.clone()).or_default() += 1;
          waiting.let_in = true;
          drop(counts);
          // The next in the line looks again whether its own turn has come.
          self.freed.notify_waiters();
          return Some(Pass {
            lines: Arc::clone(self),
            name: waiting.name.clone(),
          });
        }
      }
      freed.await;
    }
  }

  /// The wait of a request its engine answered busy, before it stands in its line again: until a request in hand
  /// ends or the mosts change, or at most `wait`.
  pub async fn after_busy(&self, wait: Duration) {
    let freed = self.freed.notified();

    tokio::select! {
      () = freed => {}
      () = tokio::time::sleep(wait) => {}
    }
  }

  /// How many requests on a registration are in hand now.
  pub fn in_hand(&self, name: &str) -> usize {
    self.counts.lock().unwrap().in_hand.get(name).copied().unwrap_or_default()
  }

  /// How many requests on a registration wait their turn now.
  pub fn waiting(&self, name: &str) -> usize {
    self.counts.lock().unwrap().waiting.get(name).map_or(0, VecDeque::len)
  }
}
