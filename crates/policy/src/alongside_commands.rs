//! The shell commands a turn runs alongside itself (docs/agent-control.md, 「A command runs alongside the
//! turn」): the words a command is known by, and the words of the verbs beside it that answer at once.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlongsideCommands {
  /// Each command known to run for minutes, as the words its program and its arguments stand in a line.
  pub alongside: Vec<String>,
  /// Each command that answers at once, read before the rest: it is left in the foreground.
  pub at_once: Vec<String>,
}

crate::part!(pub ALONGSIDE_COMMANDS: AlongsideCommands = "alongside-commands.toml");
