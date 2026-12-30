//! The shapes Claude Code cannot read and stops on a confirmation before (docs/live-claude-guard.md, 「The
//! same hook refuses a supervisor's command the CLI cannot read」): zsh's own expansions, and `$$` before a
//! bracket anywhere in the command.

use std::sync::LazyLock;

use regex::Regex;

use super::reading::shortly;
use super::shell::{closing_in, split};

const DEPTH: usize = 4;

static PID_BRACKET: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"\$\$[({\[]").expect("a dollar pair pattern"));

// Read from the text after `${`.
static ZSH_ONLY: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r#"^(?:[($"`]|#\$\{|\w+\[\(|\w+(?:\[[^\]]*\])?(?::[#|]|(?::[A-Za-z][^:}]*){3}))"#)
    .expect("a zsh expansion pattern")
});

/// Why the CLI could not read this command, or nothing.
pub fn unread_refusal(command: &str) -> Option<String> {
  if let Some(found) = PID_BRACKET.find(command) {
    return Some(refusal(found.as_str(), "`$$` before a bracket, quoted or not"));
  }

  in_commands(command, 0)
}

fn refusal(piece: &str, what: &str) -> String {
  format!(
    "refused: {piece} is {what}, which Claude Code cannot read and stops on a confirmation before, with nobody to answer it. Rewrite it in plain shell: split lines with `while IFS= read -r line`, cut a path with `dirname` and `basename`, and write a script body that holds `$$` before a bracket into a file with the Write tool. Where the command removes something, name the path outright or guard it as \"${{S:?}}\". (docs/live-claude-guard.md, 「The same hook refuses a supervisor's command the CLI cannot read」)"
  )
}

fn in_commands(text: &str, depth: usize) -> Option<String> {
  if depth > DEPTH {
    return None;
  }

  let read = split(text);

  read
    .commands
    .iter()
    .flat_map(|command| command.words.iter().chain(&command.redirects).chain(&command.inputs))
    .find_map(|word| in_word(word, false, depth))
    .or_else(|| {
      read
        .heredocs
        .iter()
        .filter(|held| !held.quoted)
        .find_map(|held| in_word(&held.text, true, depth))
    })
}

// Walked by hand: the shell parser's word reading is a bash one and answers nothing for a word it cannot read,
// which is what a zsh expansion may be. In a heredoc's body the quotes are plain characters.
fn in_word(word: &str, heredoc: bool, depth: usize) -> Option<String> {
  let mut double = false;
  let mut at = 0;

  while let Some(ch) = word[at..].chars().next() {
    let rest = &word[at + ch.len_utf8()..];
    let mut next = at + ch.len_utf8();
    let bare = !double && !heredoc;

    match ch {
      '\\' => next += rest.chars().next().map_or(0, char::len_utf8),
      '"' if !heredoc => double = !double,
      '\'' if bare => next += rest.find('\'').map_or(rest.len(), |close| close + 1),
      '$' if bare && rest.starts_with('\'') => next += past_ansi_quote(rest),
      '$' if rest.starts_with('{') && ZSH_ONLY.is_match(&rest[1..]) => {
        let close = closing_in(word, at + 1, '{', '}');
        let piece = word.get(at..=close).unwrap_or(&word[at..]);

        return Some(refusal(&shortly(piece), "an expansion of zsh's alone"));
      }
      '$' if rest.starts_with('(') => {
        if let Some(close) = substitution_end(&rest[1..]) {
          if let Some(refused) = in_commands(&rest[1..=close], depth + 1) {
            return Some(refused);
          }

          next += close + 2;
        }
      }
      '`' => {
        if let Some(close) = rest.find('`') {
          if let Some(refused) = in_commands(&rest[..close], depth + 1) {
            return Some(refused);
          }

          next += close + 1;
        }
      }
      _ => {}
    }

    at = next;
  }

  None
}

// The length of a `$'…'` string from its opening quote.
fn past_ansi_quote(text: &str) -> usize {
  let mut chars = text.char_indices().skip(1);

  while let Some((at, ch)) = chars.next() {
    match ch {
      '\\' => {
        chars.next();
      }
      '\'' => return at + 1,
      _ => {}
    }
  }

  text.len()
}

// Where the `)` closing a substitution stands in the text after its `$(`: the first one before which the
// tokenizer reads a whole text with every bracket paired.
fn substitution_end(text: &str) -> Option<usize> {
  text.match_indices(')').map(|(at, _)| at).find(|&at| {
    brush_parser::tokenize_str(&text[..at]).is_ok_and(|tokens| {
      let count = |wanted: &str| {
        tokens
          .iter()
          .filter(|token| matches!(token, brush_parser::Token::Operator(op, _) if op == wanted))
          .count()
      };

      count("(") == count(")")
    })
  })
}
