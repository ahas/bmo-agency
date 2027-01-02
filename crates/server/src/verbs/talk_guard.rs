//! A live talk answers before it looks anything up (docs/agent-control.md): the hooks of the talk's place keep
//! whether words asking for an answer still have none, and refuse the first other tool called over them.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use clap::{Arg, ArgAction, Command};
use policy::door_words::DOOR_WORDS;
use regex::Regex;
use serde_json::{Value, json};

use super::behind::session_of;
use super::tool_brief::{session_name, tool_named};
use crate::command_reading::shell::{program_of, split, unquoted};
use crate::door::record::{read_at, taken_words};
use crate::supervisor_run::own_rooms::live_place_room;

// A line's head, every bracket run up to its words.
static HEAD: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^(?:\[[^\]\n]*\])+: ?").expect("a line head pattern"));

/// Whether a hook's call is one of a live talk's own session: a subagent's answers nobody.
pub fn answers(place: &Path, payload: &Value) -> bool {
  payload.get("agent_id").is_none()
    && place.file_name().and_then(|name| name.to_str()).and_then(live_place_room).is_some()
}

fn folder(place: &Path) -> PathBuf {
  place.join("talk-guard")
}

// Standing while words that ask for an answer have none.
fn owed(place: &Path) -> PathBuf {
  folder(place).join("owed")
}

// How far a session's record was read for words taken mid-send.
fn read_file(place: &Path, payload: &Value) -> PathBuf {
  folder(place).join(format!("{}.read", session_name(session_of(payload))))
}

/// What a line says behind its head.
pub(super) fn said(line: &str) -> &str {
  HEAD.find(line).map_or(line, |head| &line[head.end()..])
}

fn asks(words: &str) -> bool {
  let said = &DOOR_WORDS.talk_guard;

  words.lines().any(|line| {
    HEAD.find(line).is_some_and(|head| {
      let (head, rest) = line.split_at(head.end());

      (head.contains(&said.part) && !head.contains(&said.unfinished))
        || said.asks.iter().any(|opening| rest.starts_with(opening))
    })
  })
}

// Whether the words carry the talk's line saying their first words were said aloud.
fn answered(words: &str) -> bool {
  let opening = &DOOR_WORDS.talk_guard.said;

  words.lines().any(|line| line.starts_with(opening) || said(line).starts_with(opening))
}

// What the words leave of the debt: settled by first words said aloud for them, else owed where they ask.
fn weighed(place: &Path, words: &str) {
  if answered(words) {
    let _ = std::fs::remove_file(owed(place));
  } else if asks(words) {
    written(&owed(place), "");
  }
}

/// Whether a prompt's words are all said and wait for an answer: its last line that asks or is a part said.
pub(crate) fn waits(words: &str) -> bool {
  let said = &DOOR_WORDS.talk_guard;

  words
    .lines()
    .rev()
    .find(|line| asks(line) || HEAD.find(line).is_some_and(|head| head.as_str().contains(&said.part)))
    .is_some_and(asks)
}

fn written(file: &Path, text: &str) {
  let done = file
    .parent()
    .map_or(Ok(()), std::fs::create_dir_all)
    .and_then(|()| std::fs::write(file, text));

  if let Err(why) = done {
    eprintln!("agent-status: {}: {why}", file.display());
  }
}

fn record(payload: &Value) -> Option<std::fs::File> {
  std::fs::File::open(payload.get("transcript_path").and_then(Value::as_str)?).ok()
}

// The record read up to where it stands, so nothing in it is read again.
fn passed(place: &Path, payload: &Value) {
  if let Some(length) = record(payload).and_then(|record| record.metadata().ok()).map(|data| data.len()) {
    written(&read_file(place, payload), &length.to_string());
  }
}

// The words the program took since the record was last read: a working one takes them with no submit hook.
fn take_new(place: &Path, payload: &Value) {
  let Some(mut record) = record(payload) else { return };
  let Ok(length) = record.metadata().map(|data| data.len()) else { return };
  let file = read_file(place, payload);
  let Some(from) = std::fs::read_to_string(&file).ok().and_then(|text| text.parse::<u64>().ok()) else {
    written(&file, &length.to_string());
    return;
  };
  let bytes = read_at(&mut record, from, length.saturating_sub(from));
  // A line still being written waits for the next read.
  let whole = bytes.iter().rposition(|byte| *byte == b'\n').map_or(0, |end| end + 1);
  // In the order they were taken, so a question after first words said aloud is owed again.
  for line in bytes[..whole]
    .split(|byte| *byte == b'\n')
    .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
  {
    if let Some(words) = taken_words(&line) {
      weighed(place, &words);
    }
  }

  written(&file, &(from + whole as u64).to_string());
}

/// A submitted prompt: an answer is owed where its words ask for one and none was said aloud for them.
pub fn heard(place: &Path, payload: &Value) {
  passed(place, payload);

  if let Some(words) = payload.get("prompt").and_then(Value::as_str) {
    weighed(place, words);
  }
}

/// A send's end, after which nothing is owed for what it took.
pub fn ended(place: &Path, payload: &Value) {
  let _ = std::fs::remove_file(owed(place));

  passed(place, payload);
}

/// The tool a call names: an answer made through the shell by the tool it calls, and every other call by its MCP
/// tool or the program's own name for it.
pub fn called(payload: &Value) -> Option<String> {
  let name = payload.get("tool_name").and_then(Value::as_str)?;
  let shell_answer = shell_command(payload).and_then(answer_in).map(|(tool, _)| tool);

  shell_answer.or_else(|| tool_named(payload)).or_else(|| Some(name.to_owned()))
}

fn shell_command(payload: &Value) -> Option<&str> {
  (payload.get("tool_name").and_then(Value::as_str) == Some("Bash"))
    .then(|| payload.pointer("/tool_input/command").and_then(Value::as_str))
    .flatten()
}

// The call a shell line makes that answers or decides on held lines, with its arguments: a spoken one first.
fn answer_in(command: &str) -> Option<(String, Value)> {
  let said = &DOOR_WORDS.talk_guard;
  let calls: Vec<(String, Value)> = split(command)
    .commands
    .iter()
    .filter_map(|command| program_of(&command.words))
    .filter(|run| run.program == "bmo")
    .filter_map(|run| used(run.args.iter().map(|arg| unquoted(arg).to_string())))
    .collect();
  let spoken = calls.iter().position(|(tool, _)| said.speaks.contains(tool));
  let held = calls.iter().position(|(tool, _)| *tool == said.holds);

  spoken.or(held).and_then(|at| calls.into_iter().nth(at))
}

// The tool and arguments of a `bmo use` line, its program's words behind it.
fn used(words: impl Iterator<Item = String>) -> Option<(String, Value)> {
  let found = Command::new("bmo")
    .no_binary_name(true)
    .ignore_errors(true)
    .subcommand(
      Command::new("use")
        .ignore_errors(true)
        .arg(Arg::new("tool"))
        .arg(Arg::new("json").long("json"))
        .arg(Arg::new("arg").long("arg").action(ArgAction::Append)),
    )
    .try_get_matches_from(words)
    .ok()?;
  let used = found.subcommand_matches("use")?;
  let tool = used.get_one::<String>("tool")?.clone();
  let mut input = used
    .get_one::<String>("json")
    .and_then(|text| serde_json::from_str::<Value>(text).ok())
    .filter(Value::is_object)
    .unwrap_or_else(|| json!({}));

  for (key, value) in used
    .get_many::<String>("arg")
    .into_iter()
    .flatten()
    .filter_map(|arg| arg.split_once('='))
  {
    input[key] = json!(value);
  }

  Some((tool, input))
}

/// Whether a call of the program's says a line aloud.
pub(crate) fn speaks(name: &str, input: &Value) -> bool {
  called(&json!({ "tool_name": name, "tool_input": input }))
    .is_some_and(|tool| DOOR_WORDS.talk_guard.speaks.contains(&tool))
}

// Whether a call decides on held lines without keeping them, which says nothing to him.
fn lets_go(payload: &Value) -> bool {
  let said = &DOOR_WORDS.talk_guard;
  let input = shell_command(payload)
    .and_then(answer_in)
    .map(|(_, input)| input)
    .or_else(|| payload.get("tool_input").cloned());

  input.is_none_or(|input| input.get("act").and_then(Value::as_str) != Some(said.keeps.as_str()))
}

/// What a call is refused with before it runs, or nothing. A call that answers aloud, or keeps the held lines that
/// then sound, settles what is owed; the first other call over owed words is refused, and that once for them. A
/// call that only lets held lines go runs and leaves the answer owed.
pub fn before_call(place: &Path, payload: &Value) -> Option<String> {
  take_new(place, payload);

  let said = &DOOR_WORDS.talk_guard;
  let tool = called(payload);
  let holds = tool.as_ref() == Some(&said.holds);

  if holds && lets_go(payload) {
    return None;
  }

  let answers = holds || tool.is_some_and(|tool| said.speaks.contains(&tool));
  // Removing is the claim: of two calls at once only one finds it.
  let was_owed = std::fs::remove_file(owed(place)).is_ok();

  (was_owed && !answers).then(|| said.refused.clone())
}
