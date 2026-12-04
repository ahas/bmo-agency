//! One task of a supervisor's background work, stopped or read on its own (docs/api.md, 「background-work」;
//! docs/agent-control.md, 「Background work on a line that carries it apart」): a stop goes through the ending a
//! turn's stop uses, and what a task wrote is read back from the end of its own file.

use std::path::{Path, PathBuf};

use bmo_agency_client::{BackgroundWorkOutput, BackgroundWorkStopped};
use policy::background_work::BACKGROUND_WORK;
use serde_json::Value;

use crate::door::background_end::end_tasks;
use crate::door::place_run::{Launch, read_run};
use crate::lines::place::Place;
use crate::watches::background_work::{
  Came, Task, ending_word, find_task, member, running_tasks, subagent_record,
};

/// Why a stop of one task was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StopRefused {
  /// No place's program runs a task of the id.
  NotFound,
  /// The stop would end the program while agency carries a turn of the agent in it.
  TurnWorking(String),
}

/// What a stop of `target` takes, of the tasks its place's program still runs, and whether it ends the program
/// to reach them: a shell on a place standing on this machine is taken alone; any other task, and any task on a
/// place standing on a node, is reached only by ending the program, which takes every task it runs, oldest first.
pub fn stop_takes(target: &Task, on_node: bool, mut running: Vec<Task>) -> (Vec<Task>, bool) {
  if !on_node && target.launch.kind == "shell" {
    return (vec![target.clone()], false);
  }

  if !running.iter().any(|task| task.launch.task == target.launch.task) {
    running.push(target.clone());
  }

  running.sort_by(|one, other| {
    one
      .launch
      .at
      .cmp(&other.launch.at)
      .then_with(|| one.launch.task.cmp(&other.launch.task))
  });
  (running, true)
}

/// Whether agency carries a turn in the program standing in `place` now: a room turn it marked for that place, or a
/// run of its own the place names still open.
pub fn carries_turn(place: &Place, agent: &str) -> bool {
  let key = place.path.file_name().map(|name| name.to_string_lossy().into_owned());

  crate::turn_marks::of(key.as_deref().unwrap_or(agent)).is_some()
    || read_run(&place.path).is_some_and(|run| !run.person && run.ended_at.is_none())
}

/// One task a place's program still runs stopped, by its id, with whatever its stop cannot leave running; the
/// reason, where the caller gave one, is written to the log.
pub async fn stop_task(
  data_root: &Path,
  id: &str,
  reason: Option<&str>,
) -> Result<BackgroundWorkStopped, StopRefused> {
  let Some(found) = find_task(data_root, id).filter(|found| found.running) else {
    return Err(StopRefused::NotFound);
  };
  let (taken, whole_program) =
    stop_takes(&found.task, found.place.node().is_some(), running_tasks(&found.place));

  if whole_program && carries_turn(&found.place, &found.agent) {
    return Err(StopRefused::TurnWorking(found.agent));
  }

  let ids: Vec<String> = taken.iter().map(|task| task.launch.task.clone()).collect();
  let ended = end_tasks(&found.place, &ids, whole_program).await;

  println!(
    "background work: {}: task {id} stopped ({}): ended {}{}{}",
    found.agent,
    reason.map(str::trim).filter(|reason| !reason.is_empty()).unwrap_or("no reason given"),
    ids.join(", "),
    if ended.program_ended { ", its program ended" } else { "" },
    if ended.left.is_empty() {
      String::new()
    } else {
      format!(", left standing: {:?}", ended.left)
    },
  );

  Ok(BackgroundWorkStopped {
    ended: taken.iter().map(|task| member(task, &ending_word(task, &Came::Stopped))).collect(),
    program_ended: ended.program_ended,
    left: ended.left,
  })
}

/// How much of a task's output a read asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
  /// Its last lines, this many.
  Last(usize),
  /// The whole of it, within the policy's bound.
  All,
}

/// Why a read of one task's output was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutputRefused {
  /// No background record launched a task of the id.
  NotFound,
  /// Its output cannot be reached from here: its place stands on a node, or the file is no longer there.
  NoOutput,
}

/// The folder the programs on this machine write their background shells' output under, the system's temporary
/// folder's `claude-<uid>`.
pub fn programs_temp_root() -> PathBuf {
  // SAFETY: `getuid` reads the process's own user id and cannot fail.
  std::env::temp_dir().join(format!("claude-{}", unsafe { libc::getuid() }))
}

// A name the program gave that stands as one path component of its own.
fn plain(name: &str) -> bool {
  !name.is_empty()
    && name
      .chars()
      .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character))
}

/// The file a background shell's output stands in: `<project>/<session>/tasks/<task>.output` under `temp_root`,
/// whatever folder the program's working directory made its project; none where it is not there.
pub fn shell_output(temp_root: &Path, launch: &Launch) -> Option<PathBuf> {
  let session = launch.session.as_deref().filter(|session| plain(session))?;
  let task = Some(launch.task.as_str()).filter(|task| plain(task))?;

  std::fs::read_dir(temp_root)
    .ok()?
    .flatten()
    .map(|project| project.path().join(session).join("tasks").join(format!("{task}.output")))
    .find(|path| path.is_file())
}

/// What a file holds as lines, the last of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines {
  pub lines: Vec<String>,
  /// Whether earlier lines were left out.
  pub more: bool,
}

/// The last `want` lines a file renders to, oldest first, read back from its end no further than `bytes`: each
/// line of the file rendered as `render` makes it, to none, one or many.
pub fn last_lines(
  path: &Path,
  want: usize,
  bytes: u64,
  render: impl Fn(&[u8]) -> Vec<String>,
) -> std::io::Result<Lines> {
  let file = std::fs::File::open(path)?;
  let mut read = 0u64;
  let mut kept: Vec<String> = vec![];
  let mut more = false;

  'back: for line in rev_lines::RawRevLines::new(file) {
    let line = line?;

    read += line.len() as u64 + 1;

    if read > bytes {
      more = true;
      break;
    }

    for rendered in render(&line).into_iter().rev() {
      if kept.len() == want {
        more = true;
        break 'back;
      }

      kept.push(rendered);
    }
  }

  kept.reverse();
  Ok(Lines { lines: kept, more })
}

// How one line of a task's file is rendered as lines a person reads.
type Render = fn(&[u8]) -> Vec<String>;

/// A shell's output line as it reads.
pub fn text_line(line: &[u8]) -> Vec<String> {
  vec![String::from_utf8_lossy(line).into_owned()]
}

// What a call names first, among the inputs a person reads it by.
const CALL_NAMES: [&str; 8] =
  ["description", "command", "prompt", "file_path", "path", "pattern", "url", "query"];

// One call of a subagent as a line: the tool's name and the first line of what it names first.
fn call_line(block: &Value) -> String {
  let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
  let named = CALL_NAMES.iter().find_map(|key| {
    let said = block.get("input")?.get(key)?.as_str()?;

    said.lines().map(str::trim).find(|line| !line.is_empty())
  });

  match named {
    Some(named) => format!("{name}: {}", crate::text::within(named, BACKGROUND_WORK.output_call_chars)),
    None => name.to_owned(),
  }
}

/// One line of a subagent's own record as lines a person reads: each line of a text its model wrote, and each
/// call it made as one line; anything else renders to none.
pub fn subagent_line(line: &[u8]) -> Vec<String> {
  let Ok(record) = serde_json::from_slice::<Value>(line) else { return vec![] };

  if record.get("type").and_then(Value::as_str) != Some("assistant") {
    return vec![];
  }

  let text = |text: &str| text.lines().map(str::to_owned).collect::<Vec<_>>();

  match record.pointer("/message/content") {
    Some(Value::String(said)) => text(said),
    Some(Value::Array(blocks)) => blocks
      .iter()
      .flat_map(|block| match block.get("type").and_then(Value::as_str) {
        Some("text") => text(block.get("text").and_then(Value::as_str).unwrap_or_default()),
        Some("tool_use") => vec![call_line(block)],
        _ => vec![],
      })
      .collect(),
    _ => vec![],
  }
}

/// What one task a background record launched has written, by its id, as `want` asks: a shell's output file
/// under `temp_root`, or a subagent's own record rendered as lines.
pub fn read_output(
  data_root: &Path,
  temp_root: &Path,
  id: &str,
  want: Want,
) -> Result<BackgroundWorkOutput, OutputRefused> {
  let found = find_task(data_root, id).ok_or(OutputRefused::NotFound)?;

  if found.place.node().is_some() {
    return Err(OutputRefused::NoOutput);
  }

  let launch = &found.task.launch;
  let (path, render): (Option<PathBuf>, Render) = if launch.kind == "subagent" {
    (subagent_record(launch).filter(|path| path.is_file()), subagent_line)
  } else {
    (shell_output(temp_root, launch), text_line)
  };
  let path = path.ok_or(OutputRefused::NoOutput)?;
  let want = match want {
    Want::Last(lines) => lines,
    Want::All => BACKGROUND_WORK.output_all_lines,
  };
  let read =
    last_lines(&path, want, BACKGROUND_WORK.output_bytes, render).map_err(|_| OutputRefused::NoOutput)?;

  Ok(BackgroundWorkOutput {
    task: launch.task.clone(),
    kind: launch.kind.clone(),
    lines: read.lines,
    more: read.more,
    running: found.running,
  })
}
