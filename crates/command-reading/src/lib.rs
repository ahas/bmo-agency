//! The reading of a shell command an agent's program is about to run (docs/live-claude-guard.md;
//! docs/agents.md, 「No print mode」): the words it runs, read the way a POSIX shell splits them by a
//! maintained shell parser, the programs it starts, whether one of them is a command the send runs alongside,
//! and whether one of them is the Claude Code CLI or
//! writes into its session records; the shapes the CLI cannot read; the job guard's readings of a job's command; and the hook's input it is
//! handed and the refusal it answers with.

pub mod alongside;
pub mod browser;
pub mod habits;
pub mod job_guard;
pub mod paid_keys;
pub mod reading;
pub mod records;
pub mod removal;
pub mod reviewed;
pub mod saved_values;
pub mod shell;
pub mod testbed;
pub mod unread;
pub mod waits;
pub mod wide_search;
pub mod writes;

use std::path::Path;
use std::time::Duration;

use serde_json::{Map, Value, json};

/// What the Bash tool call around the command asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShellCall {
  /// Whether the call already asked to run in the background: a call that did is never sent there twice, and
  /// never held to the wait one in the foreground is.
  pub background: bool,
  /// What the session's calls of the last window waited together; nothing where its record was not read.
  pub waited: Duration,
}

/// A PreToolUse hook's input as the program hands it.
#[derive(Clone, Debug, PartialEq)]
pub struct HookInput {
  pub tool: String,
  pub command: Option<String>,
  pub path: Option<String>,
  pub call: ShellCall,
  /// The directory the program stood in when it made the call.
  pub cwd: Option<String>,
  /// The session's own record.
  pub transcript: Option<String>,
  /// Whether a subagent of the program made the call, whose calls the session's record does not hold.
  pub subagent: bool,
  /// The id the program names the call by.
  pub tool_use_id: Option<String>,
  pub given: Map<String, Value>,
}

impl HookInput {
  /// The id the call's testbed runs are recorded under: the session record's name and the program's id of the
  /// call; none where either is missing or holds what an id may not.
  pub fn call_id(&self) -> Option<String> {
    let session = Path::new(self.transcript.as_deref()?).file_stem()?.to_str()?;
    let call = self.tool_use_id.as_deref()?;

    (testbed::is_call_id(session) && testbed::is_call_id(call)).then(|| format!("{session}-{call}"))
  }
}

/// The hook's input read, or why it could not be.
pub fn hook_input(text: &str) -> Result<HookInput, String> {
  let parsed: Value = serde_json::from_str(text).map_err(|why| why.to_string())?;
  let given = parsed.get("tool_input").and_then(Value::as_object).cloned().unwrap_or_default();
  let text_of = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_owned);

  Ok(HookInput {
    tool: text_of(parsed.get("tool_name")).unwrap_or_else(|| "Bash".into()),
    command: text_of(given.get("command")),
    path: text_of(given.get("file_path")).or_else(|| text_of(given.get("notebook_path"))),
    call: ShellCall {
      background: given.get("run_in_background") == Some(&Value::Bool(true)),
      waited: Duration::ZERO,
    },
    cwd: text_of(parsed.get("cwd")).filter(|cwd| cwd.starts_with('/')),
    transcript: text_of(parsed.get("transcript_path")),
    subagent: parsed.get("agent_id").is_some(),
    tool_use_id: text_of(parsed.get("tool_use_id")),
    given,
  })
}

/// The answer refusing a call, with the reason the program reads.
pub fn hook_refusal(reason: &str) -> String {
  json!({
    "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason },
  })
  .to_string()
}
