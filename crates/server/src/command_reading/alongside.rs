//! The shell commands a turn runs alongside itself (docs/agent-control.md, 「A command runs alongside the
//! turn」; docs/live-claude-guard.md, 「The same hook sends the commands that run alongside into the
//! background」): whether the command an agent is about to run is one the hook sends into the background as it
//! is written, by the words the owner's list in `policy/alongside-commands.toml` holds.

use policy::alongside_commands::ALONGSIDE_COMMANDS;

use super::shell::{program_of, shell_script, split, unquoted};

/// How deep into a command's own scripts and substitutions the reading goes, as the shell habits read it.
const DEEPEST: usize = 3;

/// Whether this shell line names a command that runs alongside the turn that started it: one command of it, or
/// of a script or a substitution it starts, holds the words of one of the list's entries, and holds none of the
/// entries that answer at once.
pub fn runs_alongside(line: &str) -> bool {
  named(line, 0)
}

fn named(line: &str, depth: usize) -> bool {
  if depth > DEEPEST {
    return false;
  }

  let read = split(line);

  for command in &read.commands {
    let Some(run) = program_of(&command.words) else {
      continue;
    };

    // The command's own words, its options dropped: the program, past any runner and any assignment, then the
    // words after it.
    let words: Vec<String> = std::iter::once(run.program.clone())
      .chain(run.args.iter().map(|arg| unquoted(arg)))
      .filter(|word| !word.starts_with('-'))
      .collect();

    if holds_one(&words) {
      return true;
    }

    if let Some(script) = shell_script(&run)
      && named(&script, depth + 1)
    {
      return true;
    }
  }

  read.inner.iter().any(|inner| named(&inner.text, depth + 1))
}

// Whether the words of one command hold an entry of the list that runs alongside, and none of the entries that
// answer at once.
fn holds_one(words: &[String]) -> bool {
  ALONGSIDE_COMMANDS.alongside.iter().any(|entry| holds(entry, words))
    && !ALONGSIDE_COMMANDS.at_once.iter().any(|entry| holds(entry, words))
}

// Whether the entry's words stand among the command's words in that order, not necessarily together: each is
// looked for after the one before it was found. An entry naming no word holds nothing.
fn holds(entry: &str, words: &[String]) -> bool {
  let mut at = 0;
  let mut named = 0;

  for part in entry.split_whitespace() {
    named += 1;
    let Some(found) = words[at..].iter().position(|word| word == part) else {
      return false;
    };

    at += found + 1;
  }

  named > 0
}
