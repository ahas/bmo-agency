//! What a job's command would spend on a paid key without a permit (docs/live-claude-guard.md, 「What it refuses
//! of a paid key」): a paid key's file under `env/` handed to a program that could call with it, the gateway's own
//! key or a call key with a paid model, and Claude Code started on `ANTHROPIC_API_KEY`.
//!
//! It is a reading of the text of what runs: the command, its inline code, the heredocs fed to a program and the
//! scripts handed to one. A name put together by code, a compiled program and a call inside a test runner are
//! outside it.

use std::sync::LazyLock;

use policy::fill_marks;
use policy::paid_calls::PAID_CALLS;
use regex::Regex;

use super::browser::{script_text, unwrapped};
use super::reading::{Reading, Run, Segment, expand_assigned, program_of, read_command};
use super::records::INNER_TEXT_DEPTH;
use super::shell::{self, SHELLS};
use super::writes::{Standing, handed_text};

/// A paid key's file under `env/`, with the gateway's paid models it pays for where it names them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaidKey {
  pub file: String,
  pub models: Vec<String>,
}

const KEY_VARIABLE: &str = "ANTHROPIC_API_KEY";

// The programs that call a model with what their own words name, beside the shells, the interpreters and a script
// run by its own path.
const CALLERS: [&str; 6] = ["curl", "wget", "http", "https", "xh", "claude"];

// The programs that take a script file as their first plain word.
const INTERPRETERS: &[&str] = &["node", "bun", "deno", "tsx", "ruby", "perl", "uv"];

// The builtins whose words set a variable.
const SETTERS: [&str; 4] = ["export", "declare", "typeset", "local"];

// The words after which an interpreter runs no script file.
const INLINE: [&str; 4] = ["-c", "-e", "-m", "--eval"];

static GATEWAY_KEY: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"llm-gateway-calls|llm-gateway\.key").expect("the gateway key pattern"));

// A program's own code setting the key variable to something.
static KEY_SET_IN_CODE: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r#"ANTHROPIC_API_KEY["']?\]?\s*[=:]\s*["']?[^\s"'=,})]"#).expect("the key setting pattern")
});

// A program's own code naming Claude Code as something to run.
static CLAUDE_IN_CODE: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r#"(?:^|[\s"'/\[(;&|])claude(?:["'\s]|$)"#).expect("the claude pattern"));

/// What a command's run would be judged by: the text of everything in it that could call a model, and whether it
/// starts Claude Code on a key.
#[derive(Debug, Default)]
pub struct Judged {
  text: String,
  keyed_claude: bool,
}

impl Judged {
  /// Whether the paid keys are worth asking for.
  pub fn may_spend(&self) -> bool {
    self.keyed_claude || self.text.contains("env") || self.text.contains("llm-gateway")
  }
}

/// The command read, from the directory `standing` has the shell in.
pub fn judged(command: &str, standing: &Standing) -> Judged {
  let mut judged = Judged::default();

  judged.commands(command, standing, 0);

  judged
}

// The value a word sets the key variable to, where it sets it.
fn key_value(word: &str) -> Option<&str> {
  word.strip_prefix(KEY_VARIABLE)?.strip_prefix('=')
}

fn is_interpreter(program: &str) -> bool {
  program.starts_with("python") || INTERPRETERS.contains(&program)
}

fn is_shell(program: &str) -> bool {
  SHELLS.contains(&program) || matches!(program, "source" | "." | "eval")
}

// The words that may name the script an interpreter or a shell is handed, before any code given inline, then what
// its input is redirected from. The first that reads as a file is the script, as a runner's own words stand before it.
fn script_words<'a>(run: &'a Run, segment: &'a Segment) -> impl Iterator<Item = &'a String> {
  run
    .args
    .iter()
    .take_while(|arg| !INLINE.contains(&arg.as_str()))
    .filter(|arg| !arg.starts_with('-'))
    .chain(&segment.inputs)
}

// A path with the home it is spelled under written out.
fn at_home(word: &str, home: &str) -> String {
  let bare = shell::unquoted(word);
  let below = ["~/", "$HOME/", "${HOME}/"].iter().find_map(|prefix| bare.strip_prefix(prefix));

  match below {
    Some(below) if !home.is_empty() => format!("{}/{below}", home.trim_end_matches('/')),
    _ => bare,
  }
}

impl Judged {
  fn add(&mut self, text: &str) {
    self.text.push_str(text);
    self.text.push('\n');
  }

  // A program's own code, or the words handed to a terminal, which may start Claude Code itself.
  fn code(&mut self, text: &str) {
    self.keyed_claude |= KEY_SET_IN_CODE.is_match(text) && CLAUDE_IN_CODE.is_match(text);
    self.add(text);
  }

  fn commands(&mut self, text: &str, standing: &Standing, depth: usize) {
    let command = expand_assigned(text);
    let read = read_command(&command);
    let runs: Vec<Option<Run>> =
      read.commands.iter().map(|segment| program_of(&segment.words).map(unwrapped)).collect();

    // A line that runs nothing able to call spends nothing, whatever it names.
    if !runs.iter().flatten().any(|run| calls(run)) {
      return;
    }

    let mut standing = standing.clone();
    let mut assigned = false;
    let mut exported = false;

    for (segment, run) in read.commands.iter().zip(runs) {
      let Some(run) = run else {
        // Assignments and bare redirections, which hand a key's file to what runs after them.
        assigned |= segment.words.iter().any(|word| key_value(word).is_some_and(|value| !value.is_empty()));
        self.add(&segment.words.join(" "));
        self.add(&segment.inputs.join(" "));
        continue;
      };
      let program = run.program.as_str();

      // What a run's input is redirected from reaches whatever the line calls with.
      self.add(&segment.inputs.join(" "));

      if program == "cd" || program == "pushd" {
        standing.at = standing.after_cd(&run.args);
      } else if program == "unset" {
        if run.args.iter().any(|arg| arg == KEY_VARIABLE) {
          (assigned, exported) = (false, false);
        }
      } else if SETTERS.contains(&program) {
        for word in &run.args {
          match key_value(word) {
            Some(value) => exported = !value.is_empty(),
            None => exported |= word == KEY_VARIABLE && assigned,
          }
        }
        self.add(&segment.words.join(" "));
      } else {
        self.run(&run, segment, &read, &standing, exported, depth);
      }
    }
  }

  fn run(
    &mut self,
    run: &Run,
    segment: &Segment,
    read: &Reading,
    standing: &Standing,
    exported: bool,
    depth: usize,
  ) {
    let program = run.program.as_str();
    let words = segment.words.join(" ");

    if program == "claude" {
      let given = segment
        .words
        .iter()
        .take_while(|word| **word != run.word)
        .filter_map(|word| key_value(word))
        .last();

      self.keyed_claude |= given.map_or(exported, |value| !value.is_empty());
    }

    if depth >= INNER_TEXT_DEPTH {
      return;
    }

    if let Some(inner) = handed_text(run) {
      self.commands(&inner, standing, depth + 1);
      return;
    }

    let script =
      |word: &String| script_text(&at_home(word, &standing.home), standing.at.as_deref(), &read.heredocs);
    // The heredocs on a line that runs this program.
    let fed = read.heredocs.iter().filter(|held| held.opener.contains(&run.word));

    if is_shell(program) {
      self.add(&words);
      match script_words(run, segment).find_map(script) {
        Some(text) => self.commands(&text, standing, depth + 1),
        None => {
          for held in fed {
            self.commands(&held.text, standing, depth + 1);
          }
        }
      }
    } else if is_interpreter(program) {
      self.code(&words);
      if let Some(text) = script_words(run, segment).find_map(script) {
        self.code(&text);
      }
      for held in fed {
        self.code(&held.text);
      }
    } else if program == "herdr" {
      self.code(&words);
    } else if CALLERS.contains(&program) {
      self.add(&words);
      for held in fed {
        self.add(&held.text);
      }
    } else if run.word.contains('/')
      && let Some(text) = script(&run.word)
    {
      // A script run by its own path, read as what its first line says runs it.
      let first = text.lines().next().unwrap_or_default();

      if run.word.ends_with(".sh") || first.starts_with("#!") && first.ends_with("sh") {
        self.add(&words);
        self.commands(&text, standing, depth + 1);
      } else if first.starts_with("#!") {
        self.add(&words);
        self.code(&text);
      }
    }
  }
}

// Whether the program could call a model.
fn calls(run: &Run) -> bool {
  let program = run.program.as_str();

  is_interpreter(program)
    || is_shell(program)
    || program == "herdr"
    || CALLERS.contains(&program)
    || run.word.contains('/')
}

// A key's file as a text names it under `env/`, whole or joined from its parts.
fn names_key(text: &str, file: &str) -> bool {
  let pattern = format!(
    r#"(?:^|[^A-Za-z0-9_-])env(?:/|["']\s*[,/+]\s*["']/?){}(?:$|[^A-Za-z0-9_.-])"#,
    regex::escape(file)
  );

  Regex::new(&pattern).is_ok_and(|pattern| pattern.is_match(text))
}

// A model as a text names it, by its own name or with the key mark the gateway serves it under.
fn names_model(text: &str, model: &str) -> bool {
  let pattern = format!(r"(?:^|[^A-Za-z0-9_.-]){}(?:$|[^A-Za-z0-9_.-])", regex::escape(model));

  Regex::new(&pattern).is_ok_and(|pattern| pattern.is_match(text))
}

/// Why the job may not run what was judged, or nothing. No opening lets it through.
pub fn paid_key_refusal(judged: &Judged, keys: &[PaidKey]) -> Option<String> {
  let words = &PAID_CALLS.guard;

  if judged.keyed_claude {
    return Some(words.keyed_cli.clone());
  }

  if let Some(key) = keys.iter().find(|key| names_key(&judged.text, &key.file)) {
    let model = key.models.first().map_or("<model>", String::as_str);

    return Some(fill_marks(&words.key_file, &[("key", &key.file), ("model", model)]));
  }

  if !GATEWAY_KEY.is_match(&judged.text) {
    return None;
  }

  keys
    .iter()
    .flat_map(|key| &key.models)
    .find(|model| names_model(&judged.text, model))
    .map(|model| fill_marks(&words.gateway_key, &[("model", model)]))
}
