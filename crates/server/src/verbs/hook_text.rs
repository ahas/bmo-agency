//! What one hook adds to a program's context (docs/agent-control.md, 「A hook's added context is kept under the
//! program's limit」): pieces joined in the order handed, each whole or not at all.

use policy::providers::claude_code::CLAUDE_CODE;
use serde::{Deserialize, Serialize};

const SEPARATOR: &str = "\n\n";

/// A text's length as the program's limit counts it.
pub fn units(text: &str) -> usize {
  text.encode_utf16().count()
}

/// The most one hook adds.
pub fn limit() -> usize {
  CLAUDE_CODE.launch.hook_context_chars
}

/// When a piece of a tool brief is handed: the lessons and the tool's own words with the memories, what the
/// call needs of its manuals behind them, and the rest behind everything else.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum Rank {
  Head,
  Needed,
  Later,
}

/// Which piece of a tool brief a text is: the text it is cut from, the section of it, and its rank.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Brief {
  pub book: String,
  pub section: usize,
  pub rank: Rank,
}

/// A piece of a tool brief as a hook handed it.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct BriefText {
  pub text: String,
  pub brief: Brief,
}

/// What the pieces a hook adds hold: the names of the asks that answered their memories, whether people are
/// among them, the pieces of tool briefs, and the screen news.
#[derive(Clone, Debug, Default)]
pub struct Marks {
  pub hand_keys: Vec<String>,
  pub people: bool,
  pub briefs: Vec<BriefText>,
  pub news: Vec<String>,
}

/// The pieces one hook adds.
#[derive(Debug, Default)]
pub struct HookText {
  used: usize,
  pieces: Vec<String>,
  marks: Marks,
}

impl HookText {
  /// Beside `printed` units the hook already adds.
  pub fn after(printed: usize) -> Self {
    Self {
      used: printed,
      ..Self::default()
    }
  }

  fn separator(&self) -> usize {
    if self.used == 0 { 0 } else { units(SEPARATOR) }
  }

  /// The units the next piece may take.
  pub fn room(&self) -> usize {
    limit().saturating_sub(self.used + self.separator())
  }

  /// Whether a piece goes in: one that fits, or one longer than the limit where nothing else is added, since no
  /// later hook could fit it either.
  pub fn takes(&self, piece: &str) -> bool {
    let length = units(piece);

    length <= self.room() || (self.used == 0 && length > limit())
  }

  /// Adds the piece, or hands it back.
  pub fn push(&mut self, piece: String) -> Result<(), String> {
    if !self.takes(&piece) {
      return Err(piece);
    }

    self.used += self.separator() + units(&piece);
    self.pieces.push(piece);

    Ok(())
  }

  /// Adds memories, under the name of the ask that answered them, or hands them back.
  pub fn push_memories(&mut self, piece: String, hand_key: Option<String>) -> Result<(), String> {
    self.push(piece)?;
    self.marks.hand_keys.extend(hand_key);

    Ok(())
  }

  /// Adds screen news, or hands it back.
  pub fn push_news(&mut self, piece: String) -> Result<(), String> {
    self.push(piece.clone())?;
    self.marks.news.push(piece);

    Ok(())
  }

  /// Adds what is told of the people, or hands it back.
  pub fn push_people(&mut self, piece: String) -> Result<(), String> {
    self.push(piece)?;
    self.marks.people = true;

    Ok(())
  }

  /// Adds a piece of a tool brief, or hands it back.
  pub fn push_brief(&mut self, text: String, brief: Brief) -> Result<(), String> {
    self.push(text.clone())?;
    self.marks.briefs.push(BriefText { text, brief });

    Ok(())
  }

  pub fn marks(&self) -> &Marks {
    &self.marks
  }

  pub fn text(self) -> Option<String> {
    (!self.pieces.is_empty()).then(|| self.pieces.join(SEPARATOR))
  }
}
