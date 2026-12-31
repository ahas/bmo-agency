//! The words an item holds of itself, as the job service answers them (bmo-job's `docs/api.md`, Items, 「Its three
//! texts」): what its work is to reach stands in its `goal`, what stands around that work in its `background`, and
//! the words it was asked in in its `conversation`, each with who said it and when. What is to be done stands in
//! the plan's steps, never among the three.
//!
//! An item raised before the three were fields holds the one text it was written with, its `brief`, and is answered
//! as it was written: every reader of a goal takes that text in its place, so no item is given words it was never
//! asked for and no text of an item is written again by the service that reads it. The goal opens every stage of the
//! work; the background and the conversation are handed to the investigation alone, and the rewrites a further
//! instruction left behind reach no worker.

use std::borrow::Cow;

use serde_json::Value;

// The field's words, trimmed; none where the item carries no such field, or carries one with nothing in it.
fn filled<'a>(item: &'a Value, field: &str) -> Option<&'a str> {
  item.get(field).and_then(Value::as_str).map(str::trim).filter(|words| !words.is_empty())
}

/// What the item says its work is to reach: its goal, or the one `brief` of an item raised before a goal was one of
/// its fields. Empty where the item holds neither, which is the caller's to say something about.
pub fn goal(item: &Value) -> &str {
  filled(item, "goal").or_else(|| filled(item, "brief")).unwrap_or_default()
}

/// What the item says stands around its work; none where it says nothing.
pub fn background(item: &Value) -> Option<&str> {
  filled(item, "background")
}

/// What was found of the item's work before it was filed; none where nothing was.
pub fn found(item: &Value) -> Option<&str> {
  filled(item, "found")
}

/// The words the item was asked in: each piece's speaker and text, in the order it was said. Empty where the item
/// carries no conversation, and pieces with nothing said are left out.
pub fn conversation(item: &Value) -> Vec<(&str, &str)> {
  item
    .get("conversation")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .filter_map(|piece| {
      let text = piece
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())?;
      let speaker = piece
        .get("speakerName")
        .or_else(|| piece.get("speaker_name"))
        .and_then(Value::as_str)
        .unwrap_or_default();

      Some((speaker, text))
    })
    .collect()
}

const SPOKEN_OPEN: &str =
  r#"<spoken-words note="said aloud: never copy these words into a report or a document">"#;
const SPOKEN_CLOSE: &str = "</spoken-words>";
const SPOKEN_UNKEPT: &str = "[words said aloud, not kept in this record]";

/// Words a person said aloud, marked as such for an agent that is handed them: the record of what it was handed
/// keeps none of them (`unspoken`).
pub fn spoken(words: &str) -> String {
  // Words naming the mark themselves must not end it.
  let words = words.replace("spoken-words", "spoken words");

  format!("{SPOKEN_OPEN}{words}{SPOKEN_CLOSE}")
}

/// `text` with every run of spoken words marked by `spoken` replaced by a fixed sentence.
pub fn unspoken(text: &str) -> Cow<'_, str> {
  let mut rest = text;
  let mut kept = String::new();

  while let Some((before, after)) = rest.split_once(SPOKEN_OPEN) {
    let Some((_, after)) = after.split_once(SPOKEN_CLOSE) else {
      break;
    };

    kept.push_str(before);
    kept.push_str(SPOKEN_UNKEPT);
    rest = after;
  }

  if kept.is_empty() {
    return Cow::Borrowed(text);
  }

  kept.push_str(rest);
  Cow::Owned(kept)
}

/// `words` as one line: its runs of whitespace joined by one space, so a text of its own is said in a sentence
/// without a break in it.
pub fn one_line(words: &str) -> String {
  words.split_whitespace().collect::<Vec<_>>().join(" ")
}
