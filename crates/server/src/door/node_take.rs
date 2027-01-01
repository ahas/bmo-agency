//! The bound a program on a node is held to before it takes its send (docs/work-nodes.md, 「When a node drops」): a
//! program can stand on a node and never come to take its words while the link answers for it as standing, so the
//! time it stands there with the node's link heard is counted, the send's waiting named as the notice passes and
//! the send ended as the bound does. A while the link is not heard is the link's, and counting starts afresh after it.
//! A program on a person's PC whose far end could not listen on a port it reaches home through is named at once and
//! held to a bound of its own, since it can never take its send. A live talk's program is held to the talk's bound,
//! which a link not heard does not stop, since a person is waiting to be answered. A link that stays unheard is
//! held to the bound a send waits for its node.

use std::time::Duration;

use policy::fill_marks;
use policy::resident_run::RESIDENT_RUN;
use tokio::time::Instant;

use crate::person_nodes::unheard_past;

/// How long a node's link has gone unheard in one stretch, held to a bound: what ends a wait on a program whose
/// words are not in yet.
#[derive(Clone, Debug)]
pub struct Unheard {
  node: String,
  bound: Duration,
  from: Option<Instant>,
}

impl Unheard {
  pub fn new(node: &str, bound: Duration) -> Self {
    Self {
      node: node.to_owned(),
      bound,
      from: None,
    }
  }

  pub fn node(&self) -> &str {
    &self.node
  }

  /// One look, with whether the link is heard at the moment given: why the send ends, once the link has gone
  /// unheard for the bound. A link heard starts the count afresh.
  pub fn look(&mut self, heard: bool, now: Instant) -> Option<String> {
    if heard {
      self.from = None;

      return None;
    }

    let from = *self.from.get_or_insert(now);

    (now.saturating_duration_since(from) >= self.bound).then(|| unheard_past(&self.node, self.bound))
  }
}

/// What one look at the bound comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Take {
  /// The program is still within its bound, or was already said to stand past its notice.
  Within,
  /// The program has just stood past its notice: why the send waits, and how long ago the count began.
  Notice { reason: String, stood: Duration },
  /// The program has stood past its bound without taking the send, and why the send ends.
  Overdue(String),
  /// The far end has not listened on a port the program reaches home through for its bound, and why the send ends.
  Unlistened(String),
  /// The far end listens again on the port it was said not to, so the waiting told of it is cleared.
  Cleared,
}

/// One send's count of how long its program has stood on a node without taking the send.
#[derive(Clone, Debug)]
pub struct NodeTake {
  node: String,
  notice: Duration,
  bound: Duration,
  listen_bound: Duration,
  // Whether a while the link is not heard counts toward the bound, as a talk's does.
  through_unheard: bool,
  // Since when the program has stood with the node's link heard; none while it is not.
  from: Option<Instant>,
  noticed: bool,
  // Since when the far end has said it could not listen on a port, and whether that was told.
  refused_from: Option<Instant>,
  refused_told: bool,
}

impl NodeTake {
  pub fn new(node: &str, notice: Duration, bound: Duration, listen_bound: Duration) -> Self {
    Self {
      node: node.to_owned(),
      notice,
      bound,
      listen_bound,
      through_unheard: false,
      from: None,
      noticed: false,
      refused_from: None,
      refused_told: false,
    }
  }

  /// The count for a program on the node named, held to the resident send's policy.
  pub fn of_policy(node: &str) -> Self {
    Self::new(
      node,
      Duration::from_millis(RESIDENT_RUN.node_take_notice_ms),
      Duration::from_millis(RESIDENT_RUN.node_take_bound_ms),
      Duration::from_millis(RESIDENT_RUN.node_listen_bound_ms),
    )
  }

  /// The count for a live talk's program on the node named: the talk's bound, the link heard or not.
  pub fn of_talk(node: &str) -> Self {
    Self {
      bound: Duration::from_millis(RESIDENT_RUN.live_take_bound_ms),
      ..Self::of_policy(node).through_unheard()
    }
  }

  /// The count going on while the node's link is not heard.
  pub fn through_unheard(mut self) -> Self {
    self.through_unheard = true;
    self
  }

  pub fn node(&self) -> &str {
    &self.node
  }

  /// Whether a waiting was told, so it is cleared once the words are taken.
  pub fn noticed(&self) -> bool {
    self.noticed || self.refused_told
  }

  /// One look, with whether the node's link is heard at the moment given and the first port its far end could not
  /// listen on, with why, where there is one.
  pub fn look(&mut self, heard: bool, refused: Option<(u16, &str)>, now: Instant) -> Take {
    if !heard {
      self.refused_from = None;

      if !self.through_unheard {
        self.from = None;

        return Take::Within;
      }

      return self.count(now);
    }

    match refused {
      Some((port, why)) => {
        let stood = now.saturating_duration_since(*self.refused_from.get_or_insert(now));
        let said = |words: &str| {
          fill_marks(words, &[("node", self.node.as_str()), ("port", &port.to_string()), ("why", why)])
        };

        if stood >= self.listen_bound {
          return Take::Unlistened(said(&RESIDENT_RUN.node_listen_cut));
        }

        if !self.refused_told {
          self.refused_told = true;

          return Take::Notice {
            reason: said(&RESIDENT_RUN.node_listen_waiting),
            stood,
          };
        }
      }
      None => {
        self.refused_from = None;

        if std::mem::take(&mut self.refused_told) {
          return Take::Cleared;
        }
      }
    }

    self.count(now)
  }

  // How long the program has stood since the count began, read against the notice and the bound.
  fn count(&mut self, now: Instant) -> Take {
    let stood = now.saturating_duration_since(*self.from.get_or_insert(now));
    let said = |words: &str| {
      fill_marks(words, &[("node", self.node.as_str()), ("seconds", &stood.as_secs().to_string())])
    };

    if stood >= self.bound {
      return Take::Overdue(said(&RESIDENT_RUN.node_take_cut));
    }

    if stood >= self.notice && !self.noticed {
      self.noticed = true;

      return Take::Notice {
        reason: said(&RESIDENT_RUN.node_take_waiting),
        stood,
      };
    }

    Take::Within
  }
}
