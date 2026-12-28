//! The calls of a turn that moved work and those that recorded it, and whether the turn may end
//! (docs/agent-control.md, 「What a resident send reads」). The hook after each call writes them into the
//! place's `work-records.jsonl`, a time, a kind and a tool's name alone; the stop hook reads only that file.

use std::path::{Path, PathBuf};

use clap::Parser;
use harness_providers::toolbook;
use policy::work_records::WORK_RECORDS;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::agent_status::as_written;
use super::tool_brief::tool_named;
use crate::command_reading::shell::{program_of, shell_script, split, unquoted, value};
use crate::door::place_run::{append, last_bound, notice_submitted, read_hooks, read_run};
use crate::lines::place::FAILURE_KIND;

// How far a command's substitutions and shell scripts are read into.
const DEEPEST: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Kind {
  Moved,
  Recorded,
  RecordFailed,
  Held,
}

#[derive(Debug, Serialize, Deserialize)]
struct Line {
  at: i64,
  kind: Kind,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  tool: Option<String>,
}

/// The event a turn let go unrecorded is told to agency's server with.
pub const UNRECORDED_EVENT: &str = "turn.unrecorded";

/// The line agency's journal takes of an event of that kind.
pub fn journal_line(data: &Value) -> String {
  let said = |of: Option<&Value>| {
    of.and_then(Value::as_str)
      .unwrap_or("-")
      .chars()
      .filter(|one| !one.is_control())
      .collect::<String>()
  };
  let since = data
    .get("since")
    .and_then(Value::as_i64)
    .and_then(chrono::DateTime::from_timestamp_millis)
    .map_or_else(|| "-".to_owned(), |at| at.to_rfc3339());
  let tools = data
    .get("tools")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .map(|tool| said(Some(tool)))
    .collect::<Vec<_>>()
    .join(", ");

  format!(
    "agency: warning: {} was let go after {} holds with no record of the turn begun {since}, which moved work by {tools}",
    said(data.get("agent")),
    WORK_RECORDS.most_holds
  )
}

/// A turn let go after the most holds it is given, with no record of what it moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unrecorded {
  pub since: i64,
  pub tools: Vec<String>,
}

/// What a stop is told of its turn's records.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
  Free,
  Hold(String),
  LetGo(Unrecorded),
}

pub fn records_file(place: &Path) -> PathBuf {
  place.join("work-records.jsonl")
}

// When the turn going in the place began: a bot's run at its start or its latest send's end, else a background
// notice the program handed itself. None for a person's send, which owes no record.
fn turn_started(place: &Path) -> Option<i64> {
  match read_run(place).filter(|run| run.ended_at.is_none()) {
    Some(run) if run.person => None,
    Some(run) => Some(
      read_hooks(place, run.started_at)
        .iter()
        .rev()
        .find(|hook| hook.ends_send())
        .map_or(run.started_at, |hook| hook.at),
    ),
    None => last_bound(place)
      .filter(|hook| hook.kind == "submit" && notice_submitted(&hook.payload))
      .map(|hook| hook.at),
  }
}

/// Writes down what a call the program made moved or recorded; a call that did neither, a subagent's and one of
/// a person's send write nothing.
pub fn note_call(place: &Path, payload: &Value, at: i64) {
  if payload.get("agent_id").is_some() {
    return;
  }

  let failed = payload.get("hook_event_name").and_then(Value::as_str) == Some("PostToolUseFailure");
  let noted: Vec<(Kind, String)> = calls_of(payload)
    .into_iter()
    .filter_map(|(tool, arguments)| {
      if WORK_RECORDS.records.contains(&tool) {
        Some((if failed { Kind::RecordFailed } else { Kind::Recorded }, tool))
      } else {
        (!failed && moves(&tool, &arguments)).then_some((Kind::Moved, tool))
      }
    })
    .collect();

  if noted.is_empty() || turn_started(place).is_none() {
    return;
  }

  for (kind, tool) in noted {
    if let Err(why) = write(
      place,
      &Line {
        at,
        kind,
        tool: Some(tool),
      },
    ) {
      eprintln!("agent-status: {why}");
    }
  }
}

fn write(place: &Path, line: &Line) -> std::io::Result<()> {
  append(&records_file(place), &serde_json::to_value(line).map_err(std::io::Error::other)?)
}

fn moves(tool: &str, arguments: &Map<String, Value>) -> bool {
  WORK_RECORDS.moves.iter().any(|named| named == tool)
    || WORK_RECORDS.moves_when.iter().any(|when| {
      when.tool == tool
        && arguments.get(&when.argument).is_some_and(|given| {
          when.values.is_empty()
            || given.as_str().is_some_and(|given| when.values.iter().any(|v| v == given))
        })
    })
}

// The tools a call reached with their arguments: an MCP tool, the one a toolbook proxy was handed, or each
// `bmo use` of a shell command.
fn calls_of(payload: &Value) -> Vec<(String, Map<String, Value>)> {
  let Some(name) = payload.get("tool_name").and_then(Value::as_str) else {
    return vec![];
  };
  let input = payload.get("tool_input");
  let object = |of: Option<&Value>| of.and_then(Value::as_object).cloned().unwrap_or_default();

  if name == "Bash" {
    let mut calls = vec![];

    if let Some(command) = input.and_then(|input| input.get("command")).and_then(Value::as_str) {
      shell_calls(as_written(command), 0, &mut calls);
    }

    return calls;
  }

  let proxied = input
    .and_then(|input| input.get("tool"))
    .and_then(Value::as_str)
    .filter(|inner| toolbook::reached(name, inner).is_some());

  match proxied {
    Some(inner) => vec![(inner.to_owned(), object(input.and_then(|input| input.get("arguments"))))],
    None => tool_named(payload).map(|tool| (tool, object(input))).into_iter().collect(),
  }
}

// The options of `bmo use`, so its tool is found wherever it stands among them.
#[derive(Parser)]
#[command(no_binary_name = true)]
struct Use {
  tool: Option<String>,
  #[arg(long)]
  describe: bool,
  #[arg(long)]
  raw: bool,
  #[arg(long)]
  sync: bool,
  #[arg(long = "async")]
  later: bool,
  #[arg(long, allow_hyphen_values = true)]
  arg: Vec<String>,
  #[arg(long, allow_hyphen_values = true)]
  json: Option<String>,
  #[arg(long, allow_hyphen_values = true)]
  memory: Option<String>,
  #[arg(long, allow_hyphen_values = true)]
  room: Option<String>,
  #[arg(long, allow_hyphen_values = true)]
  agent: Option<String>,
}

// A shell word with its quoting off. Text in one pair of double quotes keeps what a shell escapes there.
fn word(written: &str) -> String {
  let double = written.len() >= 2 && written.starts_with('"') && written.ends_with('"');

  if double { unquoted(written) } else { value(written) }
}

fn shell_calls(command: &str, depth: usize, calls: &mut Vec<(String, Map<String, Value>)>) {
  if depth > DEEPEST {
    return;
  }

  let read = split(command);

  for run in read.commands.iter().filter_map(|command| program_of(&command.words)) {
    if let Some(script) = shell_script(&run) {
      shell_calls(&script, depth + 1, calls);
    }

    let mut args = run.args.iter().map(|arg| word(arg));

    if run.program != "bmo" || args.next().is_none_or(|verb| verb != "use") {
      continue;
    }

    // A help or an option that calls no tool does not parse.
    let Ok(used) = Use::try_parse_from(args) else { continue };
    let Some(tool) = used.tool.filter(|_| !used.describe) else { continue };
    let mut arguments = used
      .json
      .and_then(|json| serde_json::from_str::<Map<_, _>>(&json).ok())
      .unwrap_or_default();

    for pair in &used.arg {
      if let Some((key, given)) = pair.split_once('=') {
        arguments.insert(key.to_owned(), json!(given));
      }
    }

    calls.push((tool, arguments));
  }

  for inner in &read.inner {
    shell_calls(&inner.text, depth + 1, calls);
  }
}

// Whether a line of the answer opens with a marker and gives a reason behind it.
fn says_why(answer: &str) -> bool {
  answer.lines().any(|line| {
    WORK_RECORDS.markers.iter().any(|marker| {
      line
        .trim()
        .strip_prefix(marker.as_str())
        .is_some_and(|reason| !reason.trim().is_empty())
    })
  })
}

/// Whether the turn may end at this stop, writing down the hold where it is held. `answer` is asked the turn's
/// final answer from the moment the turn began. A file that cannot be read or written holds nothing.
pub fn judge(place: &Path, at: i64, answer: impl FnOnce(i64) -> String) -> Verdict {
  let Some(since) = turn_started(place) else { return Verdict::Free };
  let Ok(text) = std::fs::read_to_string(records_file(place)) else {
    return Verdict::Free;
  };
  let lines: Vec<Line> = text
    .lines()
    .filter_map(|line| serde_json::from_str::<Line>(line).ok())
    .filter(|line| line.at >= since)
    .collect();
  let mut tools: Vec<String> = vec![];

  for tool in lines
    .iter()
    .filter(|line| line.kind == Kind::Moved)
    .filter_map(|line| line.tool.as_ref())
  {
    if !tools.contains(tool) {
      tools.push(tool.clone());
    }
  }

  if tools.is_empty() || lines.iter().any(|line| line.kind == Kind::Recorded) || says_why(&answer(since)) {
    return Verdict::Free;
  }

  let unanswered = lines
    .iter()
    .skip_while(|line| line.kind != Kind::Held)
    .filter(|line| line.kind == Kind::RecordFailed)
    .count();

  if unanswered >= WORK_RECORDS.unanswered_calls {
    return Verdict::Free;
  }

  if lines.iter().filter(|line| line.kind == Kind::Held).count() >= WORK_RECORDS.most_holds {
    return Verdict::LetGo(Unrecorded { since, tools });
  }

  let held = Line {
    at,
    kind: Kind::Held,
    tool: None,
  };

  match write(place, &held) {
    Ok(()) => Verdict::Hold(policy::fill_marks(&WORK_RECORDS.held, &[("moved", &tools.join(", "))])),
    Err(why) => {
      eprintln!("agent-status: {why}");

      Verdict::Free
    }
  }
}

/// Empties the record at a send's end that is let through.
pub fn clear(place: &Path, kind: &str) {
  if kind != "stop" && kind != FAILURE_KIND {
    return;
  }

  if let Err(why) = std::fs::remove_file(records_file(place))
    && why.kind() != std::io::ErrorKind::NotFound
  {
    eprintln!("agent-status: {why}");
  }
}
