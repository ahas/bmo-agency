//! Which jobs stand in the machine's turn (docs/role-agents.md, 「When an agent is busy」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineTurn {
  /// How often the runs resting on their background work and the runs in a shell command are read, in seconds.
  pub read_seconds: u64,
}

crate::part!(pub MACHINE_TURN: MachineTurn = "machine-turn.toml");
