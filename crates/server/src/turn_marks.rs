//! The room turn each supervisor is carrying now (docs/api.md, 「assignments and jobs」): the room it answers,
//! whether every new message in it is the owner's, and the numbers of the messages it answers, as the receiver
//! marked the turn. An item the agent files while it carries the turn is filed under that room, as the owner's ask
//! where the turn is privileged, and with those messages as the words it was asked in.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// What an agent's turn is about as agency reads it, never as the model writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mark {
  pub chat_id: i64,
  pub privileged: bool,
  /// The messages the turn answers, in the order the receiver numbered them. Empty where it answers none: a turn
  /// opened on nothing said in the room, which files an item with no words of its own.
  pub answers: Vec<i64>,
}

// Each agent's turn now, by the agent, with the run it goes out as.
static CARRIED: LazyLock<Mutex<HashMap<String, (String, Mark)>>> = LazyLock::new(Mutex::default);

fn carried() -> std::sync::MutexGuard<'static, HashMap<String, (String, Mark)>> {
  CARRIED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// An agent's room turn begun as `run`.
pub fn carrying(agent: &str, run: &str, mark: Mark) {
  carried().insert(agent.to_owned(), (run.to_owned(), mark));
}

/// An agent's turn `run` ended; a newer turn of the agent's stands.
pub fn ended(agent: &str, run: &str) {
  let mut carried = carried();

  if carried.get(agent).is_some_and(|(going, _)| going == run) {
    carried.remove(agent);
  }
}

/// The room turn an agent is carrying now, where it carries one.
pub fn of(agent: &str) -> Option<Mark> {
  carried().get(agent).map(|(_, mark)| mark.clone())
}
