//! Whether what a hook handed reached the program (docs/agent-control.md, 「What a hook handed is checked in the
//! session record」): each handed context leaves its opening in the place, the next hook finds it among the
//! record's added contexts, and the asks whose text was cut or never came are named back to the brain, the
//! pieces of tool briefs it held left again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use agent_host::disk::publish_bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::behind::{self, Left, session_of};
use super::hook_text::{self, BriefText, Marks};
use super::session_key;
use super::step_recall;
use super::tool_brief::session_name;
use crate::door::record::read_at;
use crate::places::locks::hold_waiting;

// The characters an opening is found by in the record.
const START_CHARS: usize = 300;

// The line a context the program cut opens with in its record.
const CUT_OPENING: &str = "<persisted-output>";

/// The causes a handed context that did not arrive whole is counted under.
pub const CUT_BY_PROGRAM: &str = "cut-by-program";
pub const UNSEEN: &str = "unseen";

/// One context a hook handed: what it is found by, its size, the asks whose memories it held, whether it held
/// the people and the pieces of tool briefs in it, under the session key of its hook.
#[derive(Debug, Deserialize, Serialize)]
struct Handed {
  // The opening of the whole context, which a cut one's preview holds.
  start: String,
  // The opening of what the hook added itself: what stands ahead of it may be the same words every time.
  own: String,
  // A later context was seen while this one was not.
  passed: bool,
  chars: usize,
  key: String,
  hand_keys: Vec<String>,
  people: bool,
  #[serde(default)]
  briefs: Vec<BriefText>,
}

fn folder(place: &Path, session: &str, kind: &str) -> PathBuf {
  place.join("step-recall").join(format!("{}.{kind}", session_name(session)))
}

fn record_of(payload: &Value) -> Option<&Path> {
  payload.get("transcript_path").and_then(Value::as_str).map(Path::new)
}

fn written(file: &Path, bytes: &[u8]) {
  let done = file
    .parent()
    .map_or(Ok(()), std::fs::create_dir_all)
    .and_then(|()| publish_bytes(file, bytes));

  if let Err(why) = done {
    eprintln!("agent-status: {}: {why}", file.display());
  }
}

fn opening(text: &str) -> String {
  text.trim().chars().take(START_CHARS).collect()
}

fn files(folder: &Path) -> Vec<PathBuf> {
  let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
    .into_iter()
    .flatten()
    .flatten()
    .map(|entry| entry.path())
    .collect();

  files.sort();
  files
}

/// Leaves what the hook hands, `context` behind what it already prints, for a later hook to find in the record.
/// A context holding no memories, people or piece of a tool brief is not looked for.
pub fn note(place: &Path, payload: &Value, printed: &str, context: &str, marks: &Marks) {
  let unmarked = marks.hand_keys.is_empty() && !marks.people && marks.briefs.is_empty();

  if payload.get("agent_id").is_some() || unmarked {
    return;
  }

  let session = session_of(payload);
  let whole = if printed.is_empty() { context.to_owned() } else { format!("{printed}\n\n{context}") };
  // Screen news is never written to a file, so the context is found by what stands beside it.
  let own = marks.news.iter().fold(context, |rest, news| match rest.split_once(news.as_str()) {
    Some((before, after)) if after.trim().is_empty() => before,
    Some((_, after)) => after,
    None => rest,
  });
  let start = match (marks.news.is_empty(), printed.is_empty()) {
    (true, _) => opening(&whole),
    (false, true) => opening(own),
    (false, false) => opening(printed),
  };
  let handed = Handed {
    start,
    own: opening(own),
    passed: false,
    chars: hook_text::units(&whole),
    key: session_key::current(place, session),
    hand_keys: marks.hand_keys.clone(),
    people: marks.people,
    briefs: marks.briefs.clone(),
  };
  let folder = folder(place, session, "handed");
  let Ok(_held) = hold_waiting(&folder.join("lock")) else { return };
  let offset = folder.join("at");

  if !offset.exists() {
    let length = record_of(payload)
      .and_then(|record| std::fs::metadata(record).ok())
      .map_or(0, |m| m.len());

    written(&offset, length.to_string().as_bytes());
  }

  let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_nanos();
  let file = folder.join(format!("{at:020}-{}.json", std::process::id()));

  match serde_json::to_vec(&handed) {
    Ok(bytes) => written(&file, &bytes),
    Err(why) => eprintln!("agent-status: {}: {why}", file.display()),
  }
}

// The added contexts the record's lines hold.
fn contexts(lines: &[u8]) -> impl Iterator<Item = String> {
  lines
    .split(|byte| *byte == b'\n')
    .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
    .filter(|line| line["attachment"]["type"] == "hook_additional_context")
    .flat_map(|mut line| match line["attachment"]["content"].take() {
      Value::Array(parts) => parts,
      content => vec![content],
    })
    .filter_map(|content| content.as_str().map(str::to_owned))
}

/// Looks in the session record for what earlier hooks handed. A context the program cut, or one a later context
/// was seen past, did not arrive: it is counted, the names of its asks are kept for the next ask to take back,
/// what the session was told by it is forgotten, and its pieces of tool briefs are left again. The record takes the contexts of calls run at once in no
/// fixed order, so one not seen is given up only where `settled`: at a prompt or a start, no call being under
/// way.
pub fn check(place: &Path, env: &BTreeMap<String, String>, payload: &Value, settled: bool) {
  if payload.get("agent_id").is_some() {
    return;
  }

  let session = session_of(payload);
  let folder = folder(place, session, "handed");

  if !folder.exists() {
    return;
  }

  let Ok(_held) = hold_waiting(&folder.join("lock")) else { return };
  let pending: Vec<(PathBuf, Handed)> = files(&folder)
    .into_iter()
    .filter(|file| file.extension().is_some_and(|extension| extension == "json"))
    .filter_map(|file| {
      let handed = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;

      Some((file, handed))
    })
    .collect();
  let offset = folder.join("at");

  if pending.is_empty() {
    let _ = std::fs::remove_file(offset);
    return;
  }

  let Some(mut record) = record_of(payload).and_then(|record| std::fs::File::open(record).ok()) else {
    return;
  };
  let Ok(length) = record.metadata().map(|metadata| metadata.len()) else { return };
  let from = std::fs::read_to_string(&offset).ok().and_then(|at| at.parse().ok()).unwrap_or(length);
  let bytes = read_at(&mut record, from, length.saturating_sub(from));
  // A line still being written waits for the next read.
  let whole = bytes.iter().rposition(|byte| *byte == b'\n').map_or(0, |end| end + 1);
  // Whether each pending context was seen, and then whether it was cut.
  let mut seen: Vec<Option<bool>> = vec![None; pending.len()];

  for content in contexts(&bytes[..whole]) {
    let cut = content.starts_with(CUT_OPENING);
    let found = pending.iter().enumerate().position(|(at, (_, handed))| {
      seen[at].is_none() && content.contains(if cut { &handed.start } else { &handed.own })
    });

    if let Some(at) = found {
      seen[at] = Some(cut);
    }
  }

  written(&offset, (from + whole as u64).to_string().as_bytes());

  let latest = seen.iter().rposition(Option::is_some);

  let held_key = session_key::current(place, session);

  for (at, (file, mut handed)) in pending.into_iter().enumerate() {
    let passed = handed.passed || latest.is_some_and(|latest| at < latest);
    let cause = match seen[at] {
      Some(true) => Some(CUT_BY_PROGRAM),
      Some(false) => None,
      None if passed && settled => Some(UNSEEN),
      None => {
        if passed && !handed.passed {
          handed.passed = true;

          if let Ok(bytes) = serde_json::to_vec(&handed) {
            written(&file, &bytes);
          }
        }

        continue;
      }
    };

    if let Some(cause) = cause {
      step_recall::left_cut(env, cause, handed.chars);

      for hand_key in &handed.hand_keys {
        missed(place, session, hand_key, &handed.key);
      }

      // What was told under a key since renewed left with that context.
      if handed.key == held_key && (!handed.hand_keys.is_empty() || handed.people) {
        step_recall::forget_told(place, session, handed.people);
      }

      for BriefText { text, brief } in handed.briefs {
        let left = Left {
          key: None,
          hand_key: None,
          text,
          brief: Some(brief),
          news: false,
        };

        behind::say_unleft(behind::leave(place, session, &left));
      }
    }

    let _ = std::fs::remove_file(file);
  }
}

/// Keeps the name of an ask whose memories did not arrive, marked under `key`, for the next ask.
pub fn missed(place: &Path, session: &str, hand_key: &str, key: &str) {
  written(&folder(place, session, "unreached").join(session_name(hand_key)), key.as_bytes());
}

/// The names the next ask hands the brain to take back: those marked under the key the session holds now, any
/// other's marks having left with its context.
pub fn unreached(place: &Path, session: &str) -> Vec<String> {
  let key = session_key::current(place, session);

  files(&folder(place, session, "unreached"))
    .into_iter()
    .filter_map(|file| {
      let held = std::fs::read_to_string(&file).ok()?;

      if held == key {
        return file.file_name()?.to_str().map(str::to_owned);
      }

      let _ = std::fs::remove_file(&file);
      None
    })
    .collect()
}

/// The brain recorded taking these back.
pub fn returned(place: &Path, session: &str, hand_keys: &[String]) {
  let folder = folder(place, session, "unreached");

  for hand_key in hand_keys {
    let _ = std::fs::remove_file(folder.join(session_name(hand_key)));
  }
}
