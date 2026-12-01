//! The saved values of this machine's data root, which no job may print into its session
//! (docs/live-claude-guard.md, 「The same hook refuses a command that prints a saved value」): the two
//! folders a saved secret stands in, in every spelling a command names them by, the programs whose answer
//! is the text of what they read, and the readings that answer with a name, a count or one field alone.
//!
//! It is a reading of the command's text, as the other job-guard readings are: it follows the variables the
//! command assigns itself, the runners it stands behind and the text it hands to a shell or to `eval`. What
//! a script of the job's own does with a file is outside it.

use regex::Regex;

use super::reading::{Run, expand_assigned, program_of, read_command, shortly};
use super::records::{IN_PLACE_EDITORS, INNER_TEXT_DEPTH, in_place_flag, spellings};
use super::shell;
use super::writes::{BOUNDARY, Standing, handed_text, relative_path, resolved, within};

/// The folders under the data root where a saved secret stands: the console saves each secret as a file
/// under `env/`, and the runner writes each token it hands a program under `secrets/`.
const FOLDERS: [&str; 2] = ["env", "secrets"];

/// A program whose answer is the text of the files it is named.
const PRINTERS: &[&str] = &[
  "cat",
  "bat",
  "head",
  "cut",
  "tail",
  "tac",
  "nl",
  "od",
  "xxd",
  "hexdump",
  "strings",
  "base64",
  "less",
  "more",
  "pg",
  "view",
  "most",
  "jq",
  "yq",
  "tomlq",
  "sort",
  "uniq",
  "rev",
  "fold",
  "fmt",
  "diff",
  "colordiff",
  "awk",
  "sed",
];

/// A program that answers with the lines it matched, unless it is told to answer with names or counts.
const SEARCHERS: &[&str] = &["grep", "egrep", "fgrep", "ugrep", "rg", "ag", "ack"];

// The searcher's letters and long words that ask for file names, counts or nothing back.
const QUIET_LETTERS: [char; 4] = ['l', 'L', 'c', 'q'];
const QUIET_WORDS: [&str; 4] = ["--count", "--count-matches", "--quiet", "--silent"];

/// The data root of the machine a command runs on, as the runner's own code finds it.
fn own_data_root(home: &str) -> String {
  format!("{}/.local/share/bmo/data", home.trim_end_matches('/'))
}

/// The folders a saved secret stands in, in every spelling a command may name them by: as they stand,
/// under the home as `~`, `$HOME` and `${HOME}`, and under the word the runner names the data root in,
/// which counts wherever the command holds it.
pub struct SavedValues {
  roots: Vec<String>,
  spelled: Regex,
}

impl SavedValues {
  pub fn of(home: &str) -> Self {
    let root = own_data_root(home);
    let roots: Vec<String> = if home.is_empty() {
      vec![]
    } else {
      FOLDERS.iter().map(|folder| format!("{root}/{folder}")).collect()
    };
    let mut as_written: Vec<String> = vec![];

    for folder in roots.iter().flat_map(|folder| spellings(folder, home)) {
      if !as_written.contains(&folder) {
        as_written.push(folder);
      }
    }

    let body = FOLDERS
      .map(|folder| format!(r"BMO_DATA_DIR\}}*/{folder}{BOUNDARY}").to_owned())
      .into_iter()
      .chain(as_written.iter().map(|spelling| format!("{}{BOUNDARY}", regex::escape(spelling))))
      .collect::<Vec<_>>()
      .join("|");

    Self {
      roots,
      spelled: Regex::new(&body).expect("a saved-value folder pattern"),
    }
  }

  // Whether a word names a path leading into one of the folders.
  fn names(&self, word: &str) -> bool {
    self.spelled.is_match(word)
  }

  // Whether a relative word, read from the directory `at`, lands inside one of them.
  fn names_from(&self, word: &str, at: &str) -> bool {
    self.roots.iter().any(|root| within(&resolved(at, word), root))
  }
}

/// Why this command would print a saved value where the session reads it, or nothing. `home` is the home
/// the command's paths are spelled under, and `cwd` the directory the shell stands in, where the hook was
/// handed one.
pub fn print_refusal(command: &str, home: &str, cwd: Option<&str>) -> Option<String> {
  let saved = SavedValues::of(home);

  // A relative word lands in one of the folders only after a `cd` into it, which names one in the text.
  if !saved.spelled.is_match(command) {
    return None;
  }

  let standing = Standing {
    at: cwd.map(str::to_owned),
    home: home.to_owned(),
  };

  refusal_at(command, &saved, &standing, 0)
}

fn refusal_at(original: &str, saved: &SavedValues, standing: &Standing, depth: usize) -> Option<String> {
  let command = expand_assigned(original);
  let read = read_command(&command);
  let mut standing = standing.clone();
  // Whether the shell stands inside one of the folders, after a `cd` into it.
  let mut inside = false;

  for segment in &read.commands {
    let at = standing.at.clone();
    let names = |word: &String| {
      let bare = shell::unquoted(word);

      saved.names(&bare)
        || (inside && relative_path(&bare))
        || at.as_deref().is_some_and(|at| relative_path(&bare) && saved.names_from(&bare, at))
    };

    let Some(run) = program_of(&segment.words) else {
      continue;
    };
    let program = run.program.as_str();

    if program == "cd" || program == "pushd" {
      inside |= run.args.iter().any(|arg| saved.names(&shell::unquoted(arg)));
      standing.at = standing.after_cd(&run.args);
      continue;
    }

    if let Some(refused) = printed(program, &run, &names) {
      return Some(refused);
    }

    if depth < INNER_TEXT_DEPTH
      && let Some(inner) = handed_text(&run)
      && let Some(refused) = refusal_at(&inner, saved, &standing, depth + 1)
    {
      return Some(refused);
    }
  }

  None
}

// Why this program, run with these words, would print what it is named the file of, or nothing.
fn printed(program: &str, run: &Run, names: &impl Fn(&String) -> bool) -> Option<String> {
  let word = shell::unquoted(run.args.iter().find(|arg| names(arg))?);

  if SEARCHERS.contains(&program) {
    return answers_with_names(run).then(|| refusal(program, &word, "prints the lines it matched"));
  }

  if !PRINTERS.contains(&program) {
    return None;
  }

  // An editor rewriting the file in place changes it and prints nothing, and `cut` at its first field
  // alone answers with a saved file's keys, which is how a saved secret is looked up by name.
  if IN_PLACE_EDITORS.contains(&program) && run.args.iter().any(|arg| in_place_flag(arg)) {
    return None;
  }

  if program == "cut" && keys_alone(&run.args) {
    return None;
  }

  Some(refusal(program, &word, "prints what it reads"))
}

// Whether a searcher was told to answer with file names, counts or nothing.
fn answers_with_names(run: &Run) -> bool {
  !run.args.iter().any(|arg| {
    let word = shell::unquoted(arg);

    QUIET_WORDS.contains(&word.as_str())
      || word.starts_with("--count")
      || word.starts_with("--files-with")
      || word.starts_with("--quiet")
      || (word.starts_with('-')
        && !word.starts_with("--")
        && word.chars().skip(1).any(|letter| QUIET_LETTERS.contains(&letter)))
  })
}

// Whether a `cut` is asked for its first field alone: the keys of a `NAME=VALUE` file, and nothing of its
// values.
fn keys_alone(args: &[String]) -> bool {
  let mut fields: Vec<String> = vec![];
  let mut at = 0;

  while at < args.len() {
    let word = shell::unquoted(&args[at]);

    if !word.starts_with('-') {
      break;
    }

    // The value `-f` takes: attached after the letter, or the next word where the letter ends the flag.
    let asked = if let Some(attached) = word.strip_prefix("--fields=") {
      Some((attached.to_owned(), false))
    } else if word == "--fields" {
      args.get(at + 1).map(|next| (shell::unquoted(next), true))
    } else if !word.starts_with("--") && word.contains('f') {
      match word.rsplit_once('f') {
        Some((_, "")) => args.get(at + 1).map(|next| (shell::unquoted(next), true)),
        Some((_, rest)) => Some((rest.to_owned(), false)),
        None => None,
      }
    } else {
      None
    };

    if let Some((field, took_next)) = asked {
      fields.push(field);
      at += usize::from(took_next);
    }

    at += 1;
  }

  !fields.is_empty() && fields.iter().all(|field| field == "1")
}

fn refusal(program: &str, word: &str, said: &str) -> String {
  format!(
    "refused: {program} {said}, and {} stands where this machine's saved secrets do: a value printed into a job's session is written into its record and read again by every turn after it. Ask for the name instead — ls, find, a searcher with -l or -c — or the file's keys alone with `cut -s -d= -f1`, or read the file in a program of your own that prints only the key, port or path you need and never the value (docs/live-claude-guard.md, 「The same hook refuses a command that prints a saved value」).",
    shortly(word)
  )
}
