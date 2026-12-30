//! What a job's command looks at a screen with, and what a send may look at (docs/live-claude-guard.md, 「A job
//! looks at a screen once, and once more after a mend」). It is judged by the program each simple command runs,
//! never by the text, so reading, searching or committing a browser file is no look. The testbed's run verb, a
//! shell's `-c` text, a heredoc fed to a shell and a script file handed to one are looked through.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use policy::job_checks::JOB_CHECKS;

use serde::{Deserialize, Serialize};

use super::reading::{Run, expand_assigned, program_of, read_command, shortly};
use super::records::INNER_TEXT_DEPTH;
use super::shell::{Heredoc, SHELLS, unquoted};
use super::testbed::{CallRun, CallRuns, CallState};
use super::writes::{Standing, handed_text, resolved, within};

/// A test runner's options that take the next word as their value, so it names no file.
const RUNNER_OPTIONS_WITH_VALUE: [&str; 8] =
  ["-t", "--test-name-pattern", "--timeout", "--project", "-c", "--config", "-g", "--grep"];

/// The most of a script file the reading takes.
const SCRIPT_BYTES: u64 = 64 * 1024;

/// One thing a command does that a send's mark judges.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
  /// A browser test file run, or a screen stood up: what it is counted as, and the directory or file it runs
  /// from where the reading knows it.
  Screen {
    counts: Option<String>,
    what: String,
    at: Option<String>,
  },
  /// A browser test run whose files the reading cannot name.
  Unnamed(String),
  /// A copy of older code made, and the commit it stands up where the reading can tell it.
  OldCode { what: String, stands: Option<Stood> },
  /// Older files put back into the checkout.
  Restore(String),
  /// A check run, and whether it runs the browser files with the rest.
  Check { what: String, browser: bool },
}

/// A commit a command stands up, by the name it gives it, and the folder its git reads that name in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stood {
  pub folder: String,
  pub commit: String,
}

impl Look {
  pub fn standing_at(&self) -> Option<&str> {
    match self {
      Self::Screen { at, .. } => at.as_deref(),
      _ => None,
    }
  }
}

/// What the command looks at, in order. A restore stands only beside a check of the same command.
pub fn looks(command: &str, standing: &Standing) -> Vec<Look> {
  let mut reader = Reader {
    looks: Vec::new(),
    checks: false,
  };

  reader.read(command, standing, 0);

  if !reader.checks {
    reader.looks.retain(|look| !matches!(look, Look::Restore(_)));
  }

  reader.looks
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct BrowserMark {
  /// The part the send carries out and how many the plan holds; none for a send of no part.
  pub part: Option<(u32, u32)>,
  /// How often the send has run each browser file and stood each screen up, in commands that name no call.
  #[serde(default)]
  pub runs: BTreeMap<String, u32>,
  /// The same for the commands that do, by the call, so a look whose run never started can be given back.
  #[serde(default)]
  pub calls: BTreeMap<String, Counts>,
}

/// How often each thing was looked at.
pub type Counts = BTreeMap<String, u32>;

/// The looks of each call that count for nothing, their runs having never started.
pub type GivenBack = BTreeMap<String, Counts>;

impl BrowserMark {
  /// Whether parts still follow this send's, so the screen is not its to look at.
  pub fn middle(&self) -> bool {
    self.part.is_some_and(|(part, parts)| part < parts)
  }

  pub fn run_count(&self, what: &str) -> u32 {
    let of = |counts: &Counts| counts.get(what).copied().unwrap_or(0);

    of(&self.runs) + self.calls.values().map(of).sum::<u32>()
  }

  /// The mark as it counts once `back` is given back.
  pub fn less(&self, back: &GivenBack) -> Self {
    let mut left = self.clone();

    for (call, counts) in &mut left.calls {
      for (what, count) in counts {
        let given = back.get(call).and_then(|given| given.get(what)).copied().unwrap_or(0);

        *count = count.saturating_sub(given);
      }
    }

    left
  }

  /// One run more of each thing in `ran` under the call, or the first of them already run `limit` times, in
  /// which case nothing is counted.
  pub fn take(
    &mut self,
    call: Option<&str>,
    ran: &[String],
    back: &GivenBack,
    limit: u32,
  ) -> Option<String> {
    let mut left = self.less(back);

    for what in ran {
      if left.run_count(what) >= limit {
        return Some(what.clone());
      }

      *left.runs.entry(what.clone()).or_default() += 1;
    }

    let counts = match call {
      Some(call) => self.calls.entry(call.to_owned()).or_default(),
      None => &mut self.runs,
    };

    for what in ran {
      *counts.entry(what.clone()).or_default() += 1;
    }

    None
  }
}

/// What the looks count as, or why the send may not take one. `own` is the checkouts the job works in; where
/// none is known, no place is outside them. A job whose item is a `review` may stand up the code under review and
/// look at it where it stands.
pub fn verdict(
  looks: &[Look],
  mark: &BrowserMark,
  own: &[String],
  reviewed: impl Fn(&str, &str) -> bool,
) -> Result<Vec<String>, String> {
  let policy = &*JOB_CHECKS;
  let mut ran: Vec<String> = Vec::new();

  for look in looks {
    match look {
      Look::OldCode {
        stands: Some(stood),
        ..
      } if reviewed(&stood.folder, &stood.commit) => {}
      Look::OldCode { what, .. } | Look::Restore(what) => {
        return Err(refused(&policy.browser_old_code, what));
      }
      Look::Check { what, browser } if *browser && mark.middle() => {
        return Err(refused(&policy.browser_middle, what));
      }
      Look::Check { .. } => {}
      Look::Screen { what, .. } | Look::Unnamed(what) if mark.middle() => {
        return Err(refused(&policy.browser_middle, what));
      }
      Look::Unnamed(what) => return Err(refused(&policy.browser_unnamed, what)),
      Look::Screen { counts, what, at } => {
        if let Some(at) = at
          && !own.is_empty()
          && !own.iter().any(|root| within(at, root))
          && !reviewed(&folder_of(at), "HEAD")
        {
          return Err(refused(&policy.browser_old_code, what));
        }

        if let Some(counts) = counts {
          let before = mark.run_count(counts) + ran.iter().filter(|held| *held == counts).count() as u32;

          if before >= policy.browser_runs {
            return Err(again_refusal(counts));
          }

          ran.push(counts.clone());
        }
      }
    }
  }

  Ok(ran)
}

/// What a refusal of a look already taken as often as a send may says.
pub fn again_refusal(what: &str) -> String {
  refused(&JOB_CHECKS.browser_again, what)
}

fn refused(sentence: &str, what: &str) -> String {
  sentence.replace("{what}", what).replace("{runs}", &JOB_CHECKS.browser_runs.to_string())
}

/// The looks the mark's calls were counted for whose runs the testbed says never started: for each look of a
/// call, one for each such run, and never one that a started or still waiting run of the call may stand for. A
/// call the answer says nothing of gives nothing back.
pub fn given_back(mark: &BrowserMark, answer: &CallRuns, home: &str) -> GivenBack {
  let mut back = GivenBack::new();

  for call in &answer.calls {
    let Some(counted) = mark.calls.get(&call.id) else { continue };
    let never = run_looks(&call.runs, home, |state| state == CallState::NeverStarted);
    let may_run = run_looks(&call.runs, home, |state| state != CallState::NeverStarted);
    let given: Counts = counted
      .iter()
      .filter_map(|(what, count)| {
        let unrun = count.saturating_sub(may_run.get(what).copied().unwrap_or(0));
        let given = never.get(what).copied().unwrap_or(0).min(unrun);

        (given > 0).then(|| (what.clone(), given))
      })
      .collect();

    back.insert(call.id.clone(), given);
  }

  back
}

// What the runs in a state look at, read from each one's words as a command given in its folder.
fn run_looks(runs: &[CallRun], home: &str, of: impl Fn(CallState) -> bool) -> Counts {
  let mut counted = BTreeMap::new();

  for run in runs.iter().filter(|run| of(run.state)) {
    let Ok(line) = shlex::try_join(run.words.iter().map(String::as_str)) else {
      continue;
    };
    let standing = Standing {
      at: Some(run.cwd.clone()),
      home: home.to_owned(),
    };

    for look in looks(&line, &standing) {
      if let Look::Screen {
        counts: Some(what), ..
      } = look
      {
        *counted.entry(what).or_default() += 1;
      }
    }
  }

  counted
}

struct Reader {
  looks: Vec<Look>,
  checks: bool,
}

impl Reader {
  fn read(&mut self, text: &str, standing: &Standing, depth: usize) {
    let command = expand_assigned(text);
    let read = read_command(&command);
    let mut standing = standing.clone();
    let mut loops = 0usize;

    for segment in &read.commands {
      match segment.words.first().map(String::as_str) {
        Some("for" | "while" | "until" | "select") => loops += 1,
        Some("done") => loops = loops.saturating_sub(1),
        _ => {}
      }

      let Some(run) = program_of(&segment.words) else {
        continue;
      };

      if run.program == "cd" || run.program == "pushd" {
        standing.at = standing.after_cd(&run.args);
        continue;
      }

      let before = self.looks.len();

      self.run(run, &command, &read.heredocs, &standing, depth);

      // A run in a loop runs any number of times, so it cannot be counted.
      if loops > 0 {
        for look in &mut self.looks[before..] {
          if let Look::Screen {
            counts: Some(_),
            what,
            ..
          } = look
          {
            *look = Look::Unnamed(std::mem::take(what));
          }
        }
      }
    }
  }

  fn run(&mut self, run: Run, command: &str, heredocs: &[Heredoc], standing: &Standing, depth: usize) {
    let policy = &*JOB_CHECKS;
    let run = unwrapped(run);
    let program = run.program.as_str();
    let line = format!(" {program} {} ", run.args.join(" "));
    let what = shortly(&line);

    if program == "git" {
      self.git(&run.args, standing, what);
      return;
    }

    self.checks |= policy.check_words.iter().any(|word| line.contains(&format!(" {word} ")));

    if matches!(program, "bmo" | "bmo-testbed") && run.args.first().is_some_and(|arg| arg == "check") {
      let rest = &run.args[1..];
      let untested = rest.iter().any(|arg| arg == "--help" || policy.check_parts_untested.contains(arg));

      if !untested {
        self.checks = true;
        self.looks.push(Look::Check {
          what,
          browser: !rest.iter().any(|arg| arg == "--leave-browser"),
        });
      }

      return;
    }

    // The suite's verbs run every browser file of the repository.
    if matches!(program, "bmo" | "bmo-testbed") {
      let verb = run.args.iter().find(|arg| *arg != "test");

      if verb.is_some_and(|verb| verb == "suite" || verb == "full")
        && !run.args.iter().any(|arg| arg == "--help")
      {
        self.checks = true;
        self.looks.push(Look::Screen {
          counts: Some("test suite".to_owned()),
          what,
          at: None,
        });
        return;
      }
    }

    if program == policy.browser_tool {
      let opens = run.args.contains(&policy.browser_tool_opens);

      self.looks.push(Look::Screen {
        counts: opens.then(|| format!("{program} {}", policy.browser_tool_opens)),
        what,
        at: None,
      });
      return;
    }

    if let Some((dir, args)) = test_run(program, &run.args, standing) {
      // Playwright's runner runs nothing but browser tests, so a bare run of it is every one of them.
      self.tests(&args, dir.as_deref(), program == "playwright", command, what);
      return;
    }

    if matches!(program, "bun" | "node" | "tsx")
      && let Some(script) = run.args.iter().find(|arg| !arg.starts_with('-') && *arg != "run")
    {
      if basename(script) == policy.browser_console {
        self.checks = true;
        self.looks.push(Look::Screen {
          counts: Some(policy.browser_console.clone()),
          what,
          at: placed(script, standing.at.as_deref()),
        });
        return;
      }

      // A browser file run as a script, without the test runner.
      if under(script, &policy.browser_folder).is_some() {
        self.checks = true;
        self.tests(std::slice::from_ref(script), standing.at.as_deref(), false, command, what);
        return;
      }
    }

    if depth >= INNER_TEXT_DEPTH {
      return;
    }

    if let Some(inner) = handed_text(&run) {
      self.read(&inner, standing, depth + 1);
      return;
    }

    let shell = SHELLS.contains(&program);
    let script = if shell || matches!(program, "source" | ".") {
      run.args.iter().find(|arg| !arg.starts_with('-'))
    } else {
      run.word.contains('/').then_some(&run.word).filter(|word| word.ends_with(".sh"))
    };

    match script {
      Some(script) => {
        if let Some(text) = script_text(script, standing.at.as_deref(), heredocs) {
          self.read(&text, standing, depth + 1);
        }
      }
      None if shell => {
        for held in heredocs {
          self.read(&held.text, standing, depth + 1);
        }
      }
      None => {}
    }
  }

  // A run of a test runner: the browser files its words name, or that it names them in no way the guard reads.
  fn tests(&mut self, args: &[String], dir: Option<&str>, all_browser: bool, command: &str, what: String) {
    let folder = JOB_CHECKS.browser_folder.as_str();
    let mut paths = Vec::new();
    let mut skip = false;

    for arg in args {
      if skip {
        skip = false;
      } else if arg.starts_with('-') {
        skip = RUNNER_OPTIONS_WITH_VALUE.contains(&arg.as_str());
      } else {
        paths.push(arg);
      }
    }

    // A bare run from inside the folder, or from above it, runs every file there.
    let holds = |dir: &str| under(dir, folder).is_some() || folder_below(dir, folder).is_some();

    if paths.is_empty() && (all_browser || dir.is_some_and(holds)) {
      self.looks.push(Look::Unnamed(what));
      return;
    }

    for path in paths {
      let unread = path.contains(['$', '*', '?', '[', '{', '`']);
      let at = placed(path, dir);
      let full = at.as_deref().unwrap_or(path);

      match under(full, folder) {
        Some(rest) if !unread && rest.contains('.') => self.looks.push(Look::Screen {
          counts: Some(format!("{folder}/{rest}")),
          what: what.clone(),
          at,
        }),
        Some(_) => self.looks.push(Look::Unnamed(what.clone())),
        None if unread && (all_browser || command.contains(folder)) => {
          self.looks.push(Look::Unnamed(what.clone()));
        }
        // A folder above the browser files, or a bare word a runner filters file names by.
        None
          if folder_below(full, folder).is_some()
            || (!Path::new(full).exists() && dir.is_some_and(|dir| names_one(dir, folder, path))) =>
        {
          self.looks.push(Look::Unnamed(what.clone()));
        }
        None if all_browser => self.looks.push(Look::Screen {
          counts: Some(path.clone()),
          what: what.clone(),
          at,
        }),
        None => {}
      }
    }
  }

  fn git(&mut self, args: &[String], standing: &Standing, what: String) {
    let mut at = 0;
    let mut folder = standing.at.clone();
    // An option that may point git at another repository leaves the folder unknown.
    let mut read_here = true;

    while at < args.len() && args[at].starts_with('-') {
      match args[at].as_str() {
        "-C" => {
          folder = args.get(at + 1).and_then(|to| placed(&unquoted(to), folder.as_deref()));
          at += 2;
        }
        "-c" => at += 2,
        option => {
          read_here &= option == "--no-pager";
          at += 1;
        }
      }
    }

    let Some(verb) = args.get(at) else { return };
    let rest = &args[at + 1..];
    let plain = |words: &[String]| words.iter().filter(|word| !word.starts_with('-')).count();

    match verb.as_str() {
      "archive" => self.looks.push(Look::OldCode { what, stands: None }),
      "worktree" if rest.first().is_some_and(|word| word == "add") => {
        let stands = folder
          .filter(|_| read_here)
          .zip(added_commit(&rest[1..]))
          .map(|(folder, commit)| Stood { folder, commit });

        self.looks.push(Look::OldCode { what, stands });
      }
      // A commit stands before `--`, or before the paths where the line writes no `--`.
      "checkout" => {
        let from_commit = match rest.iter().position(|word| word == "--") {
          Some(end) => plain(&rest[..end]) > 0,
          None => plain(rest) > 1 && !rest.iter().any(|word| word == "-b" || word == "-B"),
        };

        if from_commit {
          self.looks.push(Look::Restore(what));
        }
      }
      "restore" if rest.iter().any(|word| word.starts_with("-s") || word.starts_with("--source")) => {
        self.looks.push(Look::Restore(what));
      }
      _ => {}
    }
  }
}

// The commit `git worktree add` names after its path; none where it names none, or more than those two words
// are left, so an option read wrong never has another word judged.
fn added_commit(args: &[String]) -> Option<String> {
  let mut words = Vec::new();
  let mut left = args.iter();

  while let Some(arg) = left.next() {
    if ["-b", "-B", "--reason"].contains(&arg.as_str()) {
      left.next();
    } else if !arg.starts_with('-') {
      words.push(arg);
    }
  }

  match words[..] {
    [_, commit] => Some(unquoted(commit)),
    _ => None,
  }
}

// The folder a screen run from `at` stands in: itself, or the one holding the file it names.
fn folder_of(at: &str) -> String {
  match Path::new(at).parent() {
    Some(parent) if Path::new(at).is_file() => parent.to_string_lossy().into_owned(),
    _ => at.to_owned(),
  }
}

// The command behind the testbed's run verb or a package runner.
pub(super) fn unwrapped(mut run: Run) -> Run {
  loop {
    let skip = match run.program.as_str() {
      "bmo-testbed" if run.args.first().is_some_and(|arg| arg == "run") => {
        run.args.iter().position(|arg| arg == "--").map(|end| end + 1)
      }
      "bunx" | "npx" => run.args.iter().position(|arg| !arg.starts_with('-')),
      _ => None,
    };
    let Some(inner) = skip.and_then(|skip| program_of(&run.args[skip..])) else {
      return run;
    };

    run = inner;
  }
}

// Where a test runner runs and the words that name its files, where the program is one.
fn test_run(program: &str, args: &[String], standing: &Standing) -> Option<(Option<String>, Vec<String>)> {
  let mut dir = standing.at.clone();
  let mut words = Vec::new();
  let mut left = args.iter();

  while let Some(arg) = left.next() {
    if arg == "--cwd" {
      dir = left.next().and_then(|to| placed(to, standing.at.as_deref()));
    } else if let Some(to) = arg.strip_prefix("--cwd=") {
      dir = placed(to, standing.at.as_deref());
    } else {
      words.push(arg.clone());
    }
  }

  let first = words.iter().position(|word| !word.starts_with('-'));
  let subcommand = first.map(|at| words[at].as_str());
  let files = match (program, subcommand) {
    // A package script is read only for the browser files its words name.
    ("bun", Some("run")) | ("npm" | "pnpm" | "yarn", Some("run" | "test")) => {
      let named: Vec<String> = words
        .into_iter()
        .skip(first? + 1)
        .filter(|word| under(word, &JOB_CHECKS.browser_folder).is_some_and(|rest| !rest.is_empty()))
        .collect();

      // A file run as a script is the script reading's.
      if named.is_empty()
        || (program == "bun" && named.len() == 1 && !args.iter().any(|arg| arg.starts_with("test")))
      {
        return None;
      }

      named
    }
    ("bun" | "playwright", Some("test")) => words.split_off(first? + 1),
    ("vitest" | "jest", Some("run")) => words.split_off(first? + 1),
    ("vitest" | "jest", _) => words,
    _ => return None,
  };

  Some((dir, files))
}

// The browser folder a directory holds, where it stands on this machine: `tests/browser` below it, or `browser`
// below a `tests` folder.
fn folder_below(at: &str, folder: &str) -> Option<PathBuf> {
  let at = Path::new(at);
  let held = match folder.rsplit_once('/') {
    Some((parent, leaf)) if at.ends_with(parent) => at.join(leaf),
    _ => at.join(folder),
  };

  held.is_dir().then_some(held)
}

// Whether a word is part of the path of a browser file standing below the directory.
fn names_one(dir: &str, folder: &str, word: &str) -> bool {
  folder_below(dir, folder)
    .and_then(|held| std::fs::read_dir(held).ok())
    .is_some_and(|files| {
      files
        .flatten()
        .any(|file| format!("{folder}/{}", file.file_name().to_string_lossy()).contains(word))
    })
}

// A path as the shell would read it from the directory, where that can be told.
fn placed(word: &str, at: Option<&str>) -> Option<String> {
  if word.starts_with('/') {
    Some(resolved("/", word))
  } else if word.starts_with(['~', '$']) {
    None
  } else {
    at.map(|at| resolved(at, word))
  }
}

// What follows the folder in a path that lies in it or is it.
fn under<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
  let path = path.strip_prefix("./").unwrap_or(path).trim_end_matches('/');
  let rest = match path.strip_prefix(folder) {
    Some(rest) => rest,
    None => &path[path.find(&format!("/{folder}"))? + folder.len() + 1..],
  };

  match rest.strip_prefix('/') {
    Some(rest) => Some(rest),
    None => rest.is_empty().then_some(""),
  }
}

fn basename(word: &str) -> &str {
  word.rsplit('/').next().unwrap_or(word)
}

// The text of a script handed to a shell: what a heredoc of the same command writes into it, else the file as
// it stands.
pub(super) fn script_text(word: &str, at: Option<&str>, heredocs: &[Heredoc]) -> Option<String> {
  if let Some(written) =
    heredocs.iter().find(|held| held.opener.contains('>') && held.opener.contains(word))
  {
    return Some(written.text.clone());
  }

  let path = placed(word, at)?;
  let size = std::fs::metadata(&path).ok().filter(|held| held.is_file())?.len();

  (size <= SCRIPT_BYTES).then(|| std::fs::read_to_string(&path).ok()).flatten()
}
