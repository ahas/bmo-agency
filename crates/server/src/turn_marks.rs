//! The room turn each program of a supervisor is carrying now (docs/api.md, 「assignments and jobs」): the room it
//! answers, whether every new message in it is the owner's, and the numbers of the messages it answers, as the
//! receiver marked the turn. A turn is kept by the place its program stands in, so a room's own program and the
//! supervisor's main program each carry their own and neither turn starting or ending touches the other's
//! (docs/supervisors.md, 「A room with a program of its own」). An item the agent files while it carries the turn
//! is filed under that room, as the owner's ask where the turn is privileged, and with those messages as the words
//! it was asked in.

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

// Each program's turn now, by the key of the place it stands in, with the run it goes out as.
static CARRIED: LazyLock<Mutex<HashMap<String, (String, Mark)>>> = LazyLock::new(Mutex::default);

fn carried() -> std::sync::MutexGuard<'static, HashMap<String, (String, Mark)>> {
  CARRIED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A room turn begun as `run` in the program standing in `place`.
pub fn carrying(place: &str, run: &str, mark: Mark) {
  carried().insert(place.to_owned(), (run.to_owned(), mark));
}

/// The turn `run` of the program standing in `place` ended; a newer turn of that program stands.
pub fn ended(place: &str, run: &str) {
  let mut carried = carried();

  if carried.get(place).is_some_and(|(going, _)| going == run) {
    carried.remove(place);
  }
}

/// The turn `run` of the program standing in `place` is the owner's after all, as a push of words that are
/// all the owner's into a turn opened on none says: its mark reads privileged from now on. A newer turn of
/// that program is left as it stands, and a turn that has ended carries no mark to raise.
pub fn raise(place: &str, run: &str) {
  let mut carried = carried();

  if let Some((carrying, mark)) = carried.get_mut(place)
    && carrying == run
  {
    mark.privileged = true;
  }
}

/// The room turn the program standing in `place` is carrying now, where it carries one.
pub fn of(place: &str) -> Option<Mark> {
  carried().get(place).map(|(_, mark)| mark.clone())
}

/// The room turn the program a call came from is carrying now: the program of a room's own place where the call
/// names one of `agent`'s, none where it names one of another supervisor's, and the agent's main program where it
/// names no place or a place that is no room's own.
pub fn of_caller(agent: &str, place: Option<&str>) -> Option<Mark> {
  match place.and_then(crate::supervisor_turn::own_rooms::place_named) {
    Some((of_agent, _)) if of_agent == agent => of(place.unwrap_or(agent)),
    Some(_) => None,
    None => of(agent),
  }
}
