//! A supervisor's background work (docs/supervisors.md, 「A supervisor's long work」): how often its places are
//! read, how a stop ends it, how its output is read, and the words the room's wake carries.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackgroundWork {
  /// How often every supervisor's place is read.
  pub look_seconds: u64,
  /// How long a stop gives the work it ends after the polite end before killing what stands.
  pub stop_grace_ms: u64,
  /// How long the whole ending on a stop may take.
  pub stop_bound_seconds: u64,
  /// How long after the first stop of its session that leaves a running task out it is taken as dropped, where no
  /// notice of it came.
  pub gone_seconds: u64,
  /// How many of a task's last output lines are read where the call names no count.
  pub output_lines: usize,
  /// The most last lines of a task's output a call may name.
  pub output_most_lines: usize,
  /// How many last lines a read of a task's whole output keeps.
  pub output_all_lines: usize,
  /// How many bytes back from the end of its file a read of a task's output goes at most.
  pub output_bytes: u64,
  /// How many bytes back from the end of a subagent's record a read of its log lines goes at most.
  pub lines_bytes: u64,
  /// How much of what a subagent's call names its output line keeps, in characters.
  pub output_call_chars: usize,
  pub words: BackgroundWords,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackgroundWords {
  /// A held stop's words; `{tasks}`, `{n}` and `{limit}` are filled.
  pub held: String,
  /// The wake once the work ended; `{id}`, `{status}`, `{description}`, `{output}` and `{cuts}` are filled.
  pub ended: String,
  /// The same for a task whose notice names no output file.
  pub ended_unfiled: String,
  /// The wake once the work was lost; `{kind}`, `{description}`, `{why}` and `{cuts}` are filled.
  pub lost: String,
  /// Why it was lost where its program ended or was stood afresh.
  pub program_gone: String,
  /// Why it was lost where a stop ended it: a stop of the send, or of the task alone.
  pub stopped: String,
  /// What a background shell command is called.
  pub shell: String,
  /// What a background subagent is called.
  pub subagent: String,
  /// What an MCP tool moved to the background is called.
  pub mcp_task: String,
  /// One line for each call the clock cut; `{call}`, `{minutes}` and `{why}` are filled.
  pub cut: String,
  /// Why a call was cut for its stall: its processes burned no processor time, began no process and wrote
  /// no output.
  pub stalled: String,
  /// Why a call was cut that wrote nothing and stood idle.
  pub idle: String,
  /// The wake's one line once the work ended; `{description}` is filled.
  pub summary_ended: String,
  /// The wake's one line once the work was lost; `{description}` is filled.
  pub summary_lost: String,
  /// The added context a background task's notice is marked with as the program submits it to itself.
  pub notice_mark: String,
}

crate::part!(pub BACKGROUND_WORK: BackgroundWork = "background-work.toml");
