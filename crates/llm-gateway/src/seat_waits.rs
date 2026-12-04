//! The requests a program session has waiting past its registration's most runs at once (docs/own-llm.md, 「The
//! gateway」): for each session that names itself on its request, the model it waits on and since when, held
//! only while the request waits for its place in the line, so a turn can say it waits for the server's
//! concurrency rather than seeming slow.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::Serialize;

/// What a session's request waits on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Waiting {
  /// The registration the request names.
  pub model: String,
  /// When the wait began, in epoch milliseconds.
  pub since: i64,
}

/// The waits of every session whose request stands in its line now.
#[derive(Clone, Default)]
pub struct SeatWaits {
  waiting: Arc<Mutex<HashMap<String, Waiting>>>,
}

impl SeatWaits {
  /// What the session's request waits on, where one waits.
  pub fn waiting(&self, session: &str) -> Option<Waiting> {
    self.waiting.lock().unwrap().get(session).cloned()
  }

  /// The session's request marked as waiting on the model until the mark is dropped.
  pub fn mark(&self, session: &str, model: &str, since: i64) -> Mark {
    self.waiting.lock().unwrap().insert(
      session.to_owned(),
      Waiting {
        model: model.to_owned(),
        since,
      },
    );

    Mark {
      waits: self.clone(),
      session: session.to_owned(),
    }
  }
}

/// A session's wait, ended as it is dropped.
pub struct Mark {
  waits: SeatWaits,
  session: String,
}

impl Drop for Mark {
  fn drop(&mut self) {
    self.waits.waiting.lock().unwrap().remove(&self.session);
  }
}
