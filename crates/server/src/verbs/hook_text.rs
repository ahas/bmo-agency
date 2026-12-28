//! What one hook adds to a program's context (docs/agent-control.md, 「A hook's added context is kept under the
//! program's limit」): pieces joined in the order handed, each whole or not at all.

use policy::providers::claude_code::CLAUDE_CODE;

const SEPARATOR: &str = "\n\n";

/// A text's length as the program's limit counts it.
pub fn units(text: &str) -> usize {
  text.encode_utf16().count()
}

/// The most one hook adds.
pub fn limit() -> usize {
  CLAUDE_CODE.launch.hook_context_chars
}

/// What the pieces a hook adds hold: the names of the asks that answered their memories, and whether people are
/// among them.
#[derive(Clone, Debug, Default)]
pub struct Marks {
  pub hand_keys: Vec<String>,
  pub people: bool,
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

  /// Adds what is told of the people, or hands it back.
  pub fn push_people(&mut self, piece: String) -> Result<(), String> {
    self.push(piece)?;
    self.marks.people = true;

    Ok(())
  }

  pub fn marks(&self) -> &Marks {
    &self.marks
  }

  pub fn text(self) -> Option<String> {
    (!self.pieces.is_empty()).then(|| self.pieces.join(SEPARATOR))
  }
}
