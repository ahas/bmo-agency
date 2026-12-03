//! Which jobs stand in the machine's turn (docs/role-agents.md, 「When an agent is busy」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineTurn {
  /// How often the runs resting on their background work and the runs in a shell command are read, in seconds.
  pub read_seconds: u64,
  /// How long the commands a turn holds open must have been running before the wait they stand for is answered,
  /// in seconds (docs/api.md, 「item states」).
  pub command_wait_seconds: u64,
}

crate::part!(pub MACHINE_TURN: MachineTurn = "machine-turn.toml");
