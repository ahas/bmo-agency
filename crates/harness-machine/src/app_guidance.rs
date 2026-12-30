//! The pieces of prompt text apps declare to the brain, and the places of agency's own texts they fill
//! (docs/prompt-layers.md). A place is a line `{{app:<part>}}`; a text holding no line for a place it owns
//! takes that place's pieces at its end.

use std::sync::LazyLock;

use policy::chat_line::TalkDuty;
use regex::Regex;
use serde::{Deserialize, Serialize};

/// The places of the chat's page.
pub const PAGE: &[&str] = &["lines", "self", "answering", "rooms", "memory", "tags"];
/// The live talk's rules, which follow the owner's paragraph after the page.
pub const TALK: &str = "talk";
/// The sentences that go on the chat line's tools paragraph.
pub const TOOLS: &str = "tools";
/// What follows the chat line's rulebooks.
pub const DISCIPLINES: &str = "disciplines";
/// The places of a supervisor's frame.
pub const FRAME: &[&str] = &["frame"];
/// The places of the paragraph on what a supervisor can do.
pub const HANDS: &[&str] = &["hands"];
/// The places of the worker line's standing rules.
pub const STANDING: &[&str] = &["reaches", "item", "memory", "language", "session"];
/// The places of the worker's own change rules.
pub const CHANGE: &[&str] = &["asking", "checks", "live"];
/// The places of a role's own change rules.
pub const CLOSE: &[&str] = &["close"];
/// The places of the job's trailer.
pub const ENDING: &[&str] = &["ending"];
/// The place of a role's prompt.
pub const ROLE: &str = "role";

static MARK: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^\{\{app:([a-z0-9-]+)\}\}\s*$").expect("the place mark reads"));

/// One piece as the brain answers it, the line it goes into being the reader's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Piece {
  pub held_by: String,
  pub key: String,
  pub part: String,
  pub order: i64,
  pub when: Vec<String>,
  pub roles: Vec<String>,
  pub text: String,
}

/// The pieces of one line, in the order the brain answers them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Guidance(pub Vec<Piece>);

impl Guidance {
  /// The pieces a run of `role` is given: those held to no role and those held to it.
  pub fn for_role(&self, role: Option<&str>) -> Self {
    let held = |piece: &&Piece| {
      piece.roles.is_empty() || role.is_some_and(|role| piece.roles.iter().any(|one| one == role))
    };

    Self(self.0.iter().filter(held).cloned().collect())
  }

  /// Whether a piece of one of `places` is held to a role.
  pub fn held_to_a_role(&self, places: &[&str]) -> bool {
    self
      .0
      .iter()
      .any(|piece| !piece.roles.is_empty() && places.contains(&piece.part.as_str()))
  }

  fn at<'a>(&'a self, part: &'a str, talk: Option<TalkDuty>) -> impl Iterator<Item = &'a str> {
    let moment = talk.map(|duty| match duty {
      TalkDuty::Apart => "talk-apart",
      TalkDuty::Working => "talk-working",
      TalkDuty::Beside => "talk-beside",
    });

    self
      .0
      .iter()
      .filter(move |piece| {
        piece.part == part
          && (piece.when.is_empty() || moment.is_some_and(|now| piece.when.iter().any(|one| one == now)))
      })
      .map(|piece| piece.text.as_str())
  }

  /// The pieces of one place as one block; none where it has none.
  pub fn block(&self, part: &str, talk: Option<TalkDuty>) -> Option<String> {
    let mut block = String::new();

    for text in self.at(part, talk) {
      join(&mut block, text);
    }

    (!block.is_empty()).then(|| block.trim_end().to_owned())
  }

  /// The pieces of a place that stands inside a paragraph, as its further sentences.
  pub fn sentences(&self, part: &str) -> Option<String> {
    let said: Vec<&str> = self.at(part, None).map(str::trim).collect();

    (!said.is_empty()).then(|| said.join(" "))
  }

  /// A role's prompt with the role's pieces in their place, which stand alone where no prompt does.
  pub fn in_role_prompt(&self, prompt: Option<String>) -> Option<String> {
    match prompt {
      Some(prompt) => Some(self.fill(&prompt, &[ROLE], None)),
      None => self.block(ROLE, None),
    }
  }

  /// `text`, which owns `places`, with every place mark filled: a mark with no piece goes with the blank line
  /// it would leave, and the pieces of an owned place the text marks nowhere follow at its end.
  pub fn fill(&self, text: &str, places: &[&str], talk: Option<TalkDuty>) -> String {
    let mut marked = Vec::new();
    let mut out: Vec<String> = Vec::new();
    let mut lines = text.split('\n').peekable();

    while let Some(line) = lines.next() {
      let Some(part) = MARK.captures(line).and_then(|found| found.get(1)) else {
        out.push(line.to_owned());
        continue;
      };

      marked.push(part.as_str());

      if let Some(block) = self.block(part.as_str(), talk) {
        out.push(block);
      } else if out.last().is_none_or(String::is_empty) {
        if lines.peek().is_some_and(|next| next.is_empty()) {
          lines.next();
        } else if lines.peek().is_none() {
          out.pop();
        }
      }
    }

    let mut filled = out.join("\n");

    for part in places.iter().filter(|part| !marked.contains(part)) {
      if let Some(block) = self.block(part, talk) {
        join(&mut filled, &block);
      }
    }

    filled
  }
}

// `next` after `text`: the next item of a list on the next line, anything else as a paragraph of its own.
fn join(text: &mut String, next: &str) {
  if !text.is_empty() {
    let item = |line: &str| line.starts_with("- ");
    let in_list = text.lines().rev().find(|line| !line.starts_with(' ')).is_some_and(item);

    text.push_str(if text.ends_with('\n') || (in_list && item(next)) { "\n" } else { "\n\n" });
  }

  text.push_str(next);
}
