//! What a session is told of a command of its own that was ended for memory (docs/agent-control.md, 「A session
//! is told of a command ended for memory」): after the call where it ran in the foreground, and at its task's
//! notice where it ran in the background.

use std::collections::BTreeMap;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use policy::background_memory::BACKGROUND_MEMORY;
use regex::Regex;
use serde_json::Value;

use super::agent_status::as_written;
use crate::command_scope::{Ceiling, Ended, ended_for_memory};
use crate::door::record::{is_notice, may_hold_notice, task_notice};

// The manager records why a scope ended a moment after its command did.
const JUDGED_WITHIN: Duration = Duration::from_secs(2);

// How much of the end of a session's record is read for a notice the program took in mid-turn.
const TAIL: u64 = 256 * 1024;

// The longest command named in the words.
const COMMAND_CHARS: usize = 300;

// A shell killed whole is told as 1 by the program, one that saw its own program killed as 137.
static FAILED_CALL: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^Exit code (1|137)\b").expect("a pattern"));
static FAILED_TASK: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"exit code (1|137)\)?\s*$").expect("a pattern"));

fn words(ended: &Ended, command: &str) -> String {
  let policy = &*BACKGROUND_MEMORY;
  let said = &policy.command_ended;
  let (template, program) = match &ended.cause {
    Some((program, Ceiling::Own)) => (&said.own, program.as_str()),
    Some((program, Ceiling::Shared)) => (&said.shared, program.as_str()),
    Some((program, Ceiling::Machine)) => (&said.machine, program.as_str()),
    None => (&said.unread, ""),
  };

  template
    .replace("{limit}", &policy.command_memory_gb.to_string())
    .replace("{swap}", &policy.command_swap_gb.to_string())
    .replace("{program}", program)
    // Last, so nothing inside the command is read as a mark.
    .replace("{command}", crate::text::within(&crate::text::one_line(command), COMMAND_CHARS))
}

// The command of the call `id`, as the session's record holds it.
fn recorded_command(record: &Path, id: &str) -> Option<String> {
  let text = std::fs::read_to_string(record).ok()?;

  text.lines().filter(|line| line.contains(id)).find_map(|line| {
    let line: Value = serde_json::from_str(line).ok()?;
    let block = line
      .pointer("/message/content")?
      .as_array()?
      .iter()
      .find(|block| block["type"] == "tool_use" && block["id"] == id)?;

    block.pointer("/input/command")?.as_str().map(str::to_owned)
  })
}

// What a notice's task is told, where it failed as a command ended for memory does and the manager ended it so.
async fn of_notice(
  prompt: &str,
  record: Option<&Path>,
  env: &BTreeMap<String, String>,
  wait: Duration,
) -> Option<String> {
  let notice = task_notice(prompt)?;
  let call = notice.call?;

  if !FAILED_TASK.is_match(notice.summary.as_deref()?) {
    return None;
  }

  let ended = ended_for_memory(&call, env, wait).await?;
  let command = record.and_then(|record| recorded_command(record, &call)).unwrap_or_default();

  Some(words(&ended, as_written(&command)))
}

fn record_of(payload: &Value) -> Option<&Path> {
  payload.get("transcript_path").and_then(Value::as_str).map(Path::new)
}

/// What a background task's notice submitted to the session is told.
pub async fn at_notice(payload: &Value, env: &BTreeMap<String, String>) -> Option<String> {
  let prompt = payload.get("prompt").and_then(Value::as_str)?;

  of_notice(prompt, record_of(payload), env, JUDGED_WITHIN).await
}

// The notices queued at the end of the session's record, which a working program takes in with no submit.
fn queued_notices(record: &Path) -> Vec<String> {
  let mut text = Vec::new();
  let read = std::fs::File::open(record).and_then(|mut file| {
    let length = file.metadata()?.len();

    file.seek(SeekFrom::Start(length.saturating_sub(TAIL)))?;
    file.read_to_end(&mut text)
  });

  if read.is_err() {
    return vec![];
  }

  text
    .split(|byte| *byte == b'\n')
    .filter_map(|line| std::str::from_utf8(line).ok())
    .filter(|line| may_hold_notice(line))
    .filter_map(|line| serde_json::from_str::<Value>(line).ok())
    .filter(|line| line["type"] == "queue-operation" && line["operation"] == "enqueue")
    .filter_map(|line| line["content"].as_str().map(str::to_owned))
    .filter(|content| is_notice(content))
    .collect()
}

/// What is told after a call: of the call itself where it was a shell command ended for memory, and of every
/// such background command whose notice the program took in since. A scope is cleared as it is told, so
/// nothing is told twice.
pub async fn after_call(payload: &Value, env: &BTreeMap<String, String>) -> Option<String> {
  if payload.get("is_interrupt").and_then(Value::as_bool) == Some(true) {
    return None;
  }

  let text = |pointer: &str| payload.pointer(pointer).and_then(Value::as_str);
  let mut told = Vec::new();

  if text("/tool_name") == Some("Bash")
    && text("/error").is_some_and(|error| FAILED_CALL.is_match(error))
    && let Some(call) = text("/tool_use_id")
    && let Some(ended) = ended_for_memory(call, env, JUDGED_WITHIN).await
  {
    told.push(words(&ended, as_written(text("/tool_input/command").unwrap_or_default())));
  }

  // A subagent's call hears nothing of the main conversation's tasks.
  if payload.get("agent_id").is_none()
    && let Some(record) = record_of(payload)
  {
    for notice in queued_notices(record) {
      // Long since judged, so it is looked at once.
      told.extend(of_notice(&notice, Some(record), env, Duration::ZERO).await);
    }
  }

  (!told.is_empty()).then(|| told.join("\n"))
}
