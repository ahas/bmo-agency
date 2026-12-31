//! Words a person said aloud: how an agent is handed them marked, and how a record keeps none of them.

use std::borrow::Cow;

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
