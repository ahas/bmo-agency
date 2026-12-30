//! The screen news (docs/agent-control.md, 「The screen news」): once a session calls `bmo/pc`, the hook after each of
//! its calls hands it what changed on the watched screen, and a send's end is held with news not yet told, or leaves
//! one call standing that wakes the room at the next change. A piece of news is told once, so it is asked for only
//! where it can be handed on.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use tokio::process::Command;

use super::agent_status::as_written;
use super::behind::{self, Read, session_of};
use super::hook_text::{HookText, units};
use super::step_recall::{holds_token, nothing_to_ask};
use super::tool_brief::{READ_SECONDS, session_name, tool_named};
use crate::command_reading::shell::{program_of, split, unquoted};
use crate::door::place_run::read_run;

/// The line the news is handed under.
pub const HEAD: &str = "Screen news:";

/// The most one piece of news takes of a hook's context.
pub const NEWS_UNITS: usize = 2_000;

const PC_TOOL: &str = "bmo/pc";
const NEWS_TOOL: &str = "bmo/pc_news";

// The line of a piece of news its changes follow, one a line and the oldest first.
const CHANGES: &str = "Changes:";

const LEFT_OUT: &str = "(older changes left out)";

#[derive(Deserialize)]
struct Told {
  watching: bool,
  text: Option<String>,
}

// What the place keeps of a session's watching: `watched` while the screen may have news, `held` from a stop held
// with news until the next call or prompt, `armed`, the id of the call waiting for the next change, and `ended`
// once the session is over, so a read that finishes late leaves nothing.
fn state_file(place: &Path, session: &str, kind: &str) -> PathBuf {
  place.join("pc-news").join(format!("{}.{kind}", session_name(session)))
}

fn write(file: &Path, text: &str) {
  let written = file
    .parent()
    .map_or(Ok(()), std::fs::create_dir_all)
    .and_then(|()| std::fs::write(file, text));

  if let Err(why) = written {
    eprintln!("agent-status: {}: {why}", file.display());
  }
}

fn watched(place: &Path, session: &str) -> bool {
  state_file(place, session, "watched").exists()
}

/// The session went on to a call or a prompt, so its next stop may be held with news again.
pub(super) fn went_on(place: &Path, session: &str) {
  for kind in ["held", "ended"] {
    let _ = std::fs::remove_file(state_file(place, session, kind));
  }
}

/// The session is over: its watching's marks and the news left for it go.
pub fn ended(place: &Path, session: &str) {
  // A place where no session watched holds nothing of this.
  if !place.join("pc-news").is_dir() {
    return;
  }

  write(&state_file(place, session, "ended"), "");

  for kind in ["watched", "held", "armed"] {
    let _ = std::fs::remove_file(state_file(place, session, kind));
  }

  behind::take_news(place, session);
}

pub(super) fn is_ended(place: &Path, session: &str) -> bool {
  state_file(place, session, "ended").exists()
}

fn clipped(text: &str, most: usize) -> &str {
  let mut used = 0;
  let end = text.char_indices().find(|(_, one)| {
    used += one.len_utf16();
    used > most
  });

  end.map_or(text, |(at, _)| &text[..at])
}

/// A piece of news as a hook hands it: under its line and within `NEWS_UNITS`, the oldest changes left out first.
pub fn told(text: &str) -> String {
  let whole = format!("{HEAD}\n{}", text.trim());

  if units(&whole) <= NEWS_UNITS {
    return whole;
  }

  let lines: Vec<&str> = whole.lines().collect();
  let Some(at) = lines.iter().position(|line| line.trim() == CHANGES) else {
    return clipped(&whole, NEWS_UNITS).to_owned();
  };
  let top = format!("{}\n{LEFT_OUT}", lines[..=at].join("\n"));
  let mut room = NEWS_UNITS.saturating_sub(units(&top));
  let mut newest: Vec<&str> = lines[at + 1..]
    .iter()
    .rev()
    .map_while(|line| {
      room = room.checked_sub(units(line) + 1)?;
      Some(*line)
    })
    .collect();

  newest.push(clipped(&top, NEWS_UNITS));
  newest.reverse();
  newest.join("\n")
}

fn bmo(env: &BTreeMap<String, String>, words: &[&str]) -> Command {
  let mut command = Command::new("bmo");

  command.arg("use").args(words).env_clear().envs(env).kill_on_drop(true);
  command
}

/// The news not yet told, none where there is none or it could not be asked in `bound`. A watching that ended, or a
/// tool host with no such tool, ends the session's asking.
pub(super) async fn read(
  place: &Path,
  session: &str,
  env: &BTreeMap<String, String>,
  bound: Duration,
) -> Option<String> {
  let asked = tokio::time::timeout(bound, bmo(env, &[NEWS_TOOL, "--json", "{}"]).output()).await;
  let output = asked.ok()?.ok()?;
  let watched = state_file(place, session, "watched");

  if !output.status.success() {
    if nothing_to_ask(&String::from_utf8_lossy(&output.stderr), NEWS_TOOL) {
      let _ = std::fs::remove_file(watched);
    }

    return None;
  }

  let Ok(answer) = serde_json::from_slice::<Told>(&output.stdout) else {
    // The news counts as told, and its words stay out of the stream.
    eprintln!("agent-status: {NEWS_TOOL} answered what did not read");
    return None;
  };

  if !answer.watching {
    let _ = std::fs::remove_file(watched);
  }

  answer.text.filter(|text| !text.trim().is_empty()).map(|text| told(&text))
}

// Whether the call was one of the PC tool, by the program's own tools or by `bmo use` in its shell.
fn calls_pc(payload: &Value) -> bool {
  if tool_named(payload).is_some_and(|tool| tool == PC_TOOL) {
    return true;
  }

  let line = payload.pointer("/tool_input/command").and_then(Value::as_str);

  line.is_some_and(|line| {
    split(as_written(line))
      .commands
      .iter()
      .filter_map(|command| program_of(&command.words))
      .any(|run| {
        let words: Vec<String> = run.args.iter().map(|arg| unquoted(arg)).collect();

        run.program == "bmo"
          && words.first().is_some_and(|word| word == "use")
          && words.iter().any(|word| word == PC_TOOL)
          && !words.iter().any(|word| word == "--describe")
      })
  })
}

/// What the hook after a call of the session's own does for its watching: a call of the PC tool begins it, and while
/// it stands the news goes into `context`, or, in a live talk's place, is read `behind` for a later hook.
pub(super) async fn after_call(
  place: &Path,
  payload: &Value,
  env: &BTreeMap<String, String>,
  behind: Option<&Path>,
  context: &mut HookText,
) {
  let session = session_of(payload);

  went_on(place, session);

  if calls_pc(payload) {
    write(&state_file(place, session, "watched"), "");
  }

  // Before this call's read, so what an earlier one left is not overtaken.
  behind::collect_news(place, payload, context);

  if !holds_token(env) || !watched(place, session) {
    return;
  }

  match behind {
    Some(binary) => behind::spawn(binary, place, env, session, Read::News),
    None => {
      if let Some(news) = read(place, session, env, Duration::from_secs(READ_SECONDS)).await {
        // A second piece that no longer fits waits for the next hook.
        if let Err(news) = context.push_news(news) {
          behind::say_unleft(behind::leave_news(place, session, news));
        }
      }
    }
  }
}

/// The news a bot's send is held with at its stop. A send is held again only after a call or a prompt; where there
/// is nothing to hold it with and the screen is still watched, one call is left waiting for the next change.
pub(super) async fn at_stop(
  place: &Path,
  payload: &Value,
  env: &BTreeMap<String, String>,
) -> Option<String> {
  let bots_run = read_run(place).is_some_and(|run| !run.person && run.ended_at.is_none());

  if payload.get("agent_id").is_some() || !bots_run || !holds_token(env) {
    return None;
  }

  let session = session_of(payload);
  let held = state_file(place, session, "held");

  if !held.exists() {
    let mut news = behind::take_news(place, session);

    if news.is_empty() && watched(place, session) {
      news.extend(read(place, session, env, Duration::from_secs(READ_SECONDS)).await);
    }

    if !news.is_empty() {
      write(&held, "");

      return Some(news.join("\n\n"));
    }
  }

  if watched(place, session) {
    arm(place, session, env).await;
  }

  None
}

// What `command` printed as JSON, none where it did not answer in time; an error where it was refused.
async fn answered(mut command: Command) -> Option<Result<Value, ()>> {
  let asked = tokio::time::timeout(Duration::from_secs(READ_SECONDS), command.output()).await;
  let output = asked.ok()?.ok()?;

  if !output.status.success() {
    return Some(Err(()));
  }

  serde_json::from_slice(&output.stdout).ok().map(Ok)
}

// Leaves a call waiting for the next change, whose answer wakes the room, unless the last one is still waiting or
// whether it is could not be asked.
async fn arm(place: &Path, session: &str, env: &BTreeMap<String, String>) {
  let file = state_file(place, session, "armed");

  if let Ok(id) = std::fs::read_to_string(&file) {
    match answered(bmo(env, &["--status", id.trim()])).await {
      Some(Ok(call)) if call["state"] != "running" => {}
      Some(Err(())) => {}
      _ => return,
    }
  }

  let waiting = bmo(env, &[NEWS_TOOL, "--async", "--json", r#"{"next":true}"#]);

  if let Some(Ok(call)) = answered(waiting).await
    && let Some(id) = call["id"].as_str()
  {
    write(&file, id);
  }
}
