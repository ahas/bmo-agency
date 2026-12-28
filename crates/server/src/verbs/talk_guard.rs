//! A live talk answers before it looks anything up (docs/agent-control.md): the hooks of the talk's place keep
//! whether words asking for an answer still have none, and refuse the first other tool called over them.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use policy::door_words::DOOR_WORDS;
use regex::Regex;
use serde_json::Value;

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
  let asked = bytes[..whole]
    .split(|byte| *byte == b'\n')
    .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
    .any(|line| taken_words(&line).is_some_and(|words| asks(&words)));

  written(&file, &(from + whole as u64).to_string());

  if asked {
    written(&owed(place), "");
  }
}

/// A submitted prompt: an answer is owed where its words ask for one.
pub fn heard(place: &Path, payload: &Value) {
  passed(place, payload);

  if payload.get("prompt").and_then(Value::as_str).is_some_and(asks) {
    written(&owed(place), "");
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
  let shell_answer = (name == "Bash")
    .then(|| payload.pointer("/tool_input/command").and_then(Value::as_str))
    .flatten()
    .and_then(answer_in);

  shell_answer.or_else(|| tool_named(payload)).or_else(|| Some(name.to_owned()))
}

fn answer_in(command: &str) -> Option<String> {
  split(command)
    .commands
    .iter()
    .filter_map(|command| program_of(&command.words))
    .find_map(|run| {
      let mut args = run.args.iter().map(|arg| unquoted(arg));
      let used = run.program == "bmo" && args.next().is_some_and(|word| word == "use");

      used
        .then(|| args.next())
        .flatten()
        .map(|tool| tool.to_string())
        .filter(|tool| DOOR_WORDS.talk_guard.speaks.contains(tool))
    })
}

/// What a call is refused with before it runs, or nothing. A call that answers aloud settles what is owed; the
/// first other call over owed words is refused, and that once for them.
pub fn before_call(place: &Path, payload: &Value) -> Option<String> {
  take_new(place, payload);

  let speaks = called(payload).is_some_and(|tool| DOOR_WORDS.talk_guard.speaks.contains(&tool));
  // Removing is the claim: of two calls at once only one finds it.
  let was_owed = std::fs::remove_file(owed(place)).is_ok();

  (was_owed && !speaks).then(|| DOOR_WORDS.talk_guard.refused.clone())
}
