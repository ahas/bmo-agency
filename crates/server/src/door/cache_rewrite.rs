//! A send whose first request wrote much of its session's cache again, told with why as far as the session's
//! record shows it (docs/run-records.md, 「Agent log」).

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use policy::door_words::DOOR_WORDS;
use policy::resident_run::RESIDENT_RUN;
use serde_json::Value;

use super::record::{each_line, model_answered, stamp_ms};
use crate::worker_session::warmth::{lifetime_ms, warm};

// The kind of request whose shape is the conversation's own, not a subagent's or a side request's.
const MAIN_REQUEST: &str = "repl_main_thread";

/// One large rewrite: when the answer to it was written, what the request read and wrote of the cache, how long
/// after the answer before it the request went out, and why.
#[derive(Debug, PartialEq, Eq)]
pub struct Rewrite {
  pub at: String,
  pub read: i64,
  pub written: i64,
  pub gap_seconds: i64,
  pub why: String,
}

impl Rewrite {
  /// The line a log keeps of it.
  pub fn line(&self, session: &str, run: &str) -> String {
    DOOR_WORDS
      .notes
      .cache_rewrite
      .replace("{at}", &self.at)
      .replace("{session}", session)
      .replace("{run}", run)
      .replace("{written}", &self.written.to_string())
      .replace("{read}", &self.read.to_string())
      .replace("{gap}", &self.gap_seconds.to_string())
      .replace("{why}", &self.why)
  }
}

// The answer before the one judged, and the shape its request went out in.
struct Before {
  at_ms: i64,
  shape: Option<String>,
}

// What the record holds up to the answer judged.
#[derive(Default)]
struct History {
  shapes: HashMap<String, Value>,
  // The shape and the moment of the last request of the conversation.
  asked: Option<(String, Option<i64>)>,
  before: Option<Before>,
  compacted: bool,
  reached: bool,
}

impl History {
  fn take(&mut self, record: Value, judged: &Value) {
    if self.reached {
      return;
    }

    match record["type"].as_str() {
      Some("api-request-shape") => {
        let shape = match &record["shape"] {
          Value::String(written) => serde_json::from_str(written).ok(),
          shape => Some(shape.clone()),
        };

        if let (Some(hash), Some(shape)) = (record["shapeHash"].as_str(), shape) {
          self.shapes.insert(hash.to_owned(), shape);
        }
      }
      Some("api-request") if record["querySource"] == MAIN_REQUEST => {
        self.asked = record["shapeHash"].as_str().map(|hash| (hash.to_owned(), stamp_ms(&record)));
      }
      Some("system") if record["subtype"] == "compact_boundary" => self.compacted = true,
      _ if model_answered(&record) => {
        if record["requestId"] == judged["requestId"] {
          self.reached = true;
        } else if let Some(at_ms) = stamp_ms(&record) {
          self.before = Some(Before {
            at_ms,
            shape: self.asked.as_ref().map(|(hash, _)| hash.clone()),
          });
          self.compacted = false;
        }
      }
      _ => {}
    }
  }
}

/// The rewrite the first answer at or after `from` tells of, over the lines a send holds and the record at
/// `path` they were read from: none while no answer stands there, and `Some(None)` once one does that is no
/// rewrite to tell — the session's first, one after a compaction, or one that wrote less than it read or than
/// the bound.
pub fn judge(lines: &[Value], from: usize, path: &Path, provider: &str) -> Option<Option<Rewrite>> {
  let answer = lines.get(from..)?.iter().find(|line| model_answered(line))?;
  let usage = &answer["message"]["usage"];
  let read = usage["cache_read_input_tokens"].as_i64().unwrap_or(0);
  let written = usage["cache_creation_input_tokens"].as_i64().unwrap_or(0);

  if written <= read || written <= RESIDENT_RUN.cache_rewrite_tokens {
    return Some(None);
  }

  Some(rewrite(answer, path, provider, read, written))
}

fn rewrite(answer: &Value, path: &Path, provider: &str, read: i64, written: i64) -> Option<Rewrite> {
  let mut history = History::default();

  each_line(path, |_, record| history.take(record, answer));

  let before = history.before.as_ref().filter(|_| !history.compacted)?;
  let asked_at = history.asked.as_ref().and_then(|(_, at)| *at).or_else(|| stamp_ms(answer))?;
  let shape_of = |hash: &String| history.shapes.get(hash);
  let shapes = (
    before.shape.as_ref().and_then(shape_of),
    history.asked.as_ref().and_then(|(hash, _)| shape_of(hash)),
  );
  let expired = answer["message"]["model"]
    .as_str()
    .and_then(|model| lifetime_ms(provider, model))
    .is_some_and(|lifetime| !warm(before.at_ms, asked_at, lifetime));

  Some(Rewrite {
    at: answer["timestamp"].as_str()?.to_owned(),
    read,
    written,
    gap_seconds: (asked_at - before.at_ms) / 1000,
    why: why(shapes, expired),
  })
}

// The first cause that holds: the cache's age, the tools listed, the system prompt, the tools' definitions or
// order. A cache past its lifetime is written again whatever else changed.
fn why(shapes: (Option<&Value>, Option<&Value>), expired: bool) -> String {
  let notes = &DOOR_WORDS.notes;

  if expired {
    return notes.cache_expired.clone();
  }

  if let (Some(before), Some(now)) = shapes {
    let (held, listed) = (tool_names(before), tool_names(now));
    let changes = listed
      .difference(&held)
      .map(|name| format!("+{name}"))
      .chain(held.difference(&listed).map(|name| format!("-{name}")))
      .collect::<Vec<_>>();

    if !changes.is_empty() {
      return notes.rewrite_tools.replace("{changes}", &changes.join(", "));
    }

    if before["system"] != now["system"] {
      return notes.rewrite_prompt.clone();
    }

    if before["tools"] != now["tools"] {
      return notes.rewrite_definitions.clone();
    }
  }

  notes.rewrite_unknown.clone()
}

fn tool_names(shape: &Value) -> BTreeSet<&str> {
  shape["tools"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|tool| tool["name"].as_str().or_else(|| tool["type"].as_str()))
    .collect()
}
