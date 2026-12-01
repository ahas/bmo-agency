//! Whether a supervisor's standing program went stale under the model its order names or under its
//! registration, asked as a registration's addresses or a pin's words change (docs/supervisors.md, 「Where a
//! supervisor's turn runs」). A stale program is never signalled and never stood again: its sessions are
//! replaced through their handoff while the supervisor is quiet, and a program on the model its order names
//! and on an address its registration holds is left standing.

use store::all;

use super::Ground;
use crate::control::registry;
use crate::lines::place::Place;

/// Whether a supervisor's standing program went stale under its registered model or its registration: a program
/// on another model than its order names on the registry's provider now, or on an address its registration no
/// longer holds. Such a supervisor's road moved, and its sessions are replaced through their handoff, never by
/// signalling the program (docs/supervisors.md, 「Where a supervisor's turn runs」). A program on the pin's model
/// and an address it holds is left as it stands.
pub async fn stale_supervisor(ground: &Ground, agent: &str) -> bool {
  let place = Place::of(&ground.roots.data, agent);
  let Some(program) = place.program() else { return false };
  let Some(model) = program
    .command
    .args
    .windows(2)
    .find_map(|pair| (pair[0] == "--model").then(|| pair[1].clone()))
  else {
    return false;
  };
  let pin: Option<String> = crate::order::supervisor_entry(&ground.db, agent, "registered")
    .await
    .ok()
    .map(|entry| entry.model)
    .filter(|pin| !pin.trim().is_empty());
  let Some(pin) = pin else { return false };
  let (name, node) =
    model.split_once('@').map_or((model.as_str(), None), |(name, node)| (name, Some(node)));
  let held = registry::registration(&ground.db, &pin).await.ok().flatten();
  let address_held = node.is_none_or(|node| held.as_ref().is_some_and(|held| held.holds_node(node)));

  name != pin || !address_held
}

/// Every supervisor whose standing program went stale under its pin, as a registration changes.
pub async fn stale_supervisors(ground: &Ground) -> Vec<String> {
  let Ok(rows) = all(&ground.db, r#"SELECT "name" FROM "supervisors""#, vec![]).await else {
    return vec![];
  };
  let mut stale = vec![];

  for name in rows.iter().filter_map(|row| row.try_get::<String>("", "name").ok()) {
    if stale_supervisor(ground, &name).await {
      stale.push(name);
    }
  }

  stale
}
