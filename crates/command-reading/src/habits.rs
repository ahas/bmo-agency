//! The shell habits that cost a job its work, refused before the command runs (docs/live-claude-guard.md,
//! 「The same hook refuses the shell habits that stall a job」).
//!
//! Each of these is a command that runs and then never ends, answers nothing, or never runs at all, in the
//! shell a job is given: every call is a fresh `zsh -c` whose standard input the hook closes, whose command
//! line holds the command's own text, and which refuses a glob that matches nothing. The refusal names what
//! the command would have done and the way to write it. Heredoc bodies are the text they are.

use std::collections::HashSet;

use policy::shell_waits::SHELL_WAITS;

use super::ShellCall;
use super::shell::{Command, closing_in, program_of, shell_script, split, unquoted};
use super::waits::{Waits, waits_of};

const DOC: &str =
  "(docs/live-claude-guard.md, 「The same hook refuses the shell habits that stall a job」)";

// The options a program knows: short ones that take a value, attached or as the next word, and long ones
// by how many words they take when none is attached with `=`.
struct Options {
  short: &'static str,
  long: &'static [(&'static str, usize)],
}

const NONE: Options = Options {
  short: "",
  long: &[],
};

// A command's arguments read against the options its program knows: which options stood, and the operands
// left once every option has taken its values.
struct Read {
  seen: HashSet<String>,
  operands: Vec<String>,
}

impl Read {
  fn any(&self, names: &[&str]) -> bool {
    names.iter().any(|name| self.seen.contains(*name))
  }
}

fn read_args(args: &[String], options: &Options) -> Read {
  let mut read = Read {
    seen: HashSet::new(),
    operands: vec![],
  };
  let words: Vec<String> = args.iter().map(|arg| unquoted(arg)).collect();
  let mut at = 0;

  while at < words.len() {
    let word = &words[at];

    if word == "--" {
      read.operands.extend(words[at + 1..].iter().cloned());
      break;
    }

    if let Some(long) = word.strip_prefix("--") {
      let (name, attached) = match long.split_once('=') {
        Some((name, _)) => (name, true),
        None => (long, false),
      };

      read.seen.insert(format!("--{name}"));

      if !attached {
        at += options.long.iter().find(|(known, _)| *known == name).map_or(0, |(_, takes)| *takes);
      }
    } else if word.len() > 1 && word.starts_with('-') {
      let letters: Vec<char> = word[1..].chars().collect();

      for (letter, ch) in letters.iter().enumerate() {
        read.seen.insert(format!("-{ch}"));

        if options.short.contains(*ch) {
          if letter == letters.len() - 1 {
            at += 1;
          }

          break;
        }
      }
    } else {
      read.operands.push(word.clone());
    }

    at += 1;
  }

  read
}

fn only_stdin(files: &[String]) -> bool {
  files.iter().all(|file| file == "-")
}

const EZA: Options = Options {
  short: "LIstw",
  long: &[
    ("level", 1),
    ("ignore-glob", 1),
    ("sort", 1),
    ("time", 1),
    ("color", 1),
    ("colour", 1),
    ("time-style", 1),
    ("width", 1),
  ],
};

// Python reads a program from its standard input unless it is named a script, `-c` or `-m`, which end its own
// options.
fn python_reads(args: &[String]) -> bool {
  let mut at = 0;

  while at < args.len() {
    let word = unquoted(&args[at]);
    let cluster = word
      .strip_prefix('-')
      .filter(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_alphabetic()));

    if cluster.is_some_and(|letters| letters.contains(['c', 'm'])) {
      return false;
    }

    if word == "-W" || word == "-X" {
      at += 1;
    } else if word == "-" {
      return true;
    } else if !word.starts_with('-') {
      return false;
    }

    at += 1;
  }

  true
}

// Whether a program run with these arguments reads its standard input, by the program's own rules.
fn reads_stdin(program: &str, args: &[String]) -> bool {
  match program {
    // `ls` is eza on this machine, and eza handed no path with a standard input that is not a terminal reads
    // the names it should list from there.
    "ls" | "eza" => read_args(args, &EZA).operands.is_empty(),
    "cat" | "wc" => only_stdin(&read_args(args, &NONE).operands),
    "head" => only_stdin(
      &read_args(
        args,
        &Options {
          short: "nc",
          long: &[("lines", 1), ("bytes", 1)],
        },
      )
      .operands,
    ),
    "tail" => only_stdin(
      &read_args(
        args,
        &Options {
          short: "ncs",
          long: &[("lines", 1), ("bytes", 1), ("sleep-interval", 1), ("pid", 1)],
        },
      )
      .operands,
    ),
    "sort" => only_stdin(
      &read_args(
        args,
        &Options {
          short: "ktoST",
          long: &[("key", 1), ("field-separator", 1), ("output", 1), ("buffer-size", 1)],
        },
      )
      .operands,
    ),
    "grep" => {
      let read = read_args(
        args,
        &Options {
          short: "efmABCdD",
          long: &[
            ("regexp", 1),
            ("file", 1),
            ("max-count", 1),
            ("after-context", 1),
            ("before-context", 1),
            ("context", 1),
          ],
        },
      );
      let files = if read.any(&["-e", "-f", "--regexp", "--file"]) {
        &read.operands[..]
      } else {
        read.operands.get(1..).unwrap_or_default()
      };

      !read.any(&["-r", "-R", "--recursive", "--dereference-recursive"]) && only_stdin(files)
    }
    "sed" => {
      let read = read_args(
        args,
        &Options {
          short: "efl",
          long: &[("expression", 1), ("file", 1), ("line-length", 1)],
        },
      );
      let files = if read.any(&["-e", "-f", "--expression", "--file"]) {
        &read.operands[..]
      } else {
        read.operands.get(1..).unwrap_or_default()
      };

      only_stdin(files)
    }
    "jq" => {
      let read = read_args(
        args,
        &Options {
          short: "fL",
          long: &[
            ("arg", 2),
            ("argjson", 2),
            ("slurpfile", 2),
            ("rawfile", 2),
            ("indent", 1),
            ("from-file", 1),
          ],
        },
      );
      let files = if read.any(&["-f", "--from-file"]) {
        &read.operands[..]
      } else {
        read.operands.get(1..).unwrap_or_default()
      };

      !read.any(&["-n", "--null-input"]) && only_stdin(files)
    }
    "python" | "python3" => python_reads(args),
    "tr" => true,
    "xargs" => !read_args(
      args,
      &Options {
        short: "aEdILnPs",
        long: &[],
      },
    )
    .any(&["-a", "--arg-file"]),
    _ => false,
  }
}

fn stdin_refusal(program: &str) -> String {
  let fix = if program == "ls" || program == "eza" {
    "Name the path — ls -la ."
  } else {
    "Name the file it reads, or feed it through a pipe or a redirect."
  };

  format!(
    "refused: {program} here is named nothing to read, so it reads its standard input, and a job's standard input is closed: it would answer nothing, which reads as an answer that found nothing. {fix} {DOC}"
  )
}

// `pkill -f` and `pgrep -f` match whole command lines, and the pattern stands in the command line of the
// very shell running them. A listing shows those lines and is how to look.
fn full_match_refusal(program: &str, args: &[String]) -> Option<String> {
  if program != "pkill" && program != "pgrep" {
    return None;
  }

  let read = read_args(
    args,
    &Options {
      short: "PgGstuUFn",
      long: &[
        ("signal", 1),
        ("parent", 1),
        ("pgroup", 1),
        ("group", 1),
        ("session", 1),
        ("terminal", 1),
        ("euid", 1),
        ("uid", 1),
        ("pidfile", 1),
        ("ns", 1),
        ("nslist", 1),
      ],
    },
  );

  if !read.any(&["-f", "--full"])
    || (program == "pgrep" && read.any(&["-a", "-l", "--list-full", "--list-name"]))
  {
    return None;
  }

  let harm = if program == "pkill" {
    "so it kills that shell and loses every command after it."
  } else {
    "so it always finds that shell, and a test or a wait built on it never falls."
  };

  Some(format!(
    "refused: {program} -f matches whole command lines, and the pattern stands in the command line of the shell running this very call, {harm} Look first with pgrep -af <pattern> and kill the pids that are not $$; keep the pid you started and ask about it with kill -0 $pid; or stop the thing by its systemd unit. {DOC}"
  ))
}

/// `git push` onto the main branch or every branch at once: a job's commits reach main through its close alone,
/// which the examination permits first (the job service's `docs/cli.md`, `bmo job close`); a step's commits stay
/// on its own branch. The subcommand is read as a subcommand — the first word that is neither a git option nor the
/// value of one that takes a value — so a command that only carries the word `push` somewhere else is no push, and
/// the close's own push runs inside `bmo job close`, which is no git call this reads.
fn main_push_refusal(program: &str, args: &[String]) -> Option<String> {
  if program != "git" {
    return None;
  }

  let mut at = 0;

  while at < args.len() {
    let word = args[at].as_str();

    if matches!(word, "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" | "--exec-path") {
      at += 2;
      continue;
    }

    if word.starts_with('-') {
      at += 1;
      continue;
    }

    break;
  }

  if args.get(at).map(String::as_str) != Some("push") {
    return None;
  }

  let rest = &args[at + 1..];
  let every = rest.iter().any(|arg| matches!(arg.as_str(), "--all" | "--mirror"));
  let onto_main = rest.iter().map(String::as_str).filter(|arg| !arg.starts_with('-')).skip(1).any(|spec| {
    let target = spec.trim_start_matches('+').rsplit(':').next().unwrap_or_default();

    matches!(target.trim_start_matches("refs/heads/"), "main" | "master")
  });

  (every || onto_main).then(|| {
    format!(
      "refused: this push puts commits onto main without the close's check. A job's commits reach main through bmo job close alone, which checks them first; push a step's commits to the job's own branch, or leave them for the close. {DOC}"
    )
  })
}

/// `rg` given `-r` among other short flags (`-rn`, `-nr`, `-ri`): grep's habit of asking for recursion, where for
/// `rg` the flag is `--replace` and takes the next letters or the next word as the replacement, so every match is
/// printed rewritten and the search answers wrong.
fn replace_refusal(program: &str, args: &[String]) -> Option<String> {
  if program != "rg" {
    return None;
  }

  let cluster = args.iter().take_while(|arg| arg.as_str() != "--").find(|arg| {
    !arg.starts_with("--") && arg.starts_with('-') && arg.len() > 2 && arg[1..].contains('r')
  })?;
  let kept: String = cluster[1..].chars().filter(|flag| *flag != 'r').collect();
  let written = if kept.is_empty() { String::new() } else { format!(" -{kept}") };

  Some(format!(
    "refused: rg {cluster} reads -r as --replace, not as recursion, so every match comes back rewritten and the search answers wrong. rg searches directories recursively by itself: write rg{written} <pattern> <path>. {DOC}"
  ))
}

// Every word after an option that takes a pattern, and every `--option=value` word, is a pattern the command
// expands for itself; left unquoted, zsh expands it first, and refuses the whole command where it matches
// nothing.
const PATTERN_OPTIONS: [&str; 13] = [
  "-name",
  "-iname",
  "-path",
  "-ipath",
  "-wholename",
  "-iwholename",
  "-lname",
  "-ilname",
  "--glob",
  "--iglob",
  "--include",
  "--exclude",
  "--exclude-dir",
];

/// Whether a word holds a glob character outside quotes and expansions.
pub fn unquoted_glob(word: &str) -> bool {
  let chars: Vec<(usize, char)> = word.char_indices().collect();
  let mut at = 0;

  while at < chars.len() {
    let (byte, ch) = chars[at];
    let skip_to = |end: usize| chars.iter().position(|(place, _)| *place >= end).unwrap_or(chars.len());

    match ch {
      '\\' => at += 1,
      '\'' | '"' => at = word[byte + 1..].find(ch).map_or(chars.len(), |end| skip_to(byte + 1 + end)),
      '$' if matches!(chars.get(at + 1), Some((_, '{' | '('))) => {
        let open = chars[at + 1].1;
        let close = if open == '{' { '}' } else { ')' };

        at = skip_to(closing_in(word, chars[at + 1].0, open, close));
      }
      '*' | '?' | '[' => return true,
      _ => {}
    }

    at += 1;
  }

  false
}

fn pattern_refusal(program: &str, args: &[String]) -> Option<String> {
  for (at, word) in args.iter().enumerate() {
    let option = if at > 0 { unquoted(&args[at - 1]) } else { String::new() };
    let valued = word
      .strip_prefix("--")
      .and_then(|rest| rest.split_once('='))
      .filter(|(name, _)| {
        name.starts_with(|ch: char| ch.is_ascii_alphabetic())
          && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
      })
      .map(|(name, value)| (format!("--{name}="), value.to_owned()));
    let pattern = match &valued {
      Some((_, value)) => Some(value.clone()),
      None if PATTERN_OPTIONS.contains(&option.as_str()) || (program == "rg" && option == "-g") => {
        Some(word.clone())
      }
      None => None,
    };

    if let Some(pattern) = pattern.filter(|pattern| unquoted_glob(pattern)) {
      let fix = match &valued {
        Some((prefix, _)) => format!("Quote it: {prefix}'{}'.", unquoted(&pattern)),
        None => format!("Quote it: '{}'.", unquoted(&pattern)),
      };

      return Some(format!(
        "refused: {word} is a pattern the command expands for itself, left unquoted, so zsh expands it first and, where it matches nothing, refuses the whole command without running it — and a && chain ends there. {fix} {DOC}"
      ));
    }
  }

  None
}

// What a refused wait is to be written as instead.
const INSTEAD: &str = "Instead: (1) for a run's result, do other work, or write one line naming what you wait on and end your send, and its notice wakes the job in this same run; (2) for a line a run prints before it ends, such as a server's address, run bmo wait log <file> --for '<text>' with run_in_background; (3) for a process that gives no notice, run bmo wait process <pid> with run_in_background.";

fn wait_refusal() -> String {
  format!(
    "refused: a while or until loop that sleeps is a wait on a condition that may never fall — a file that never grows, a pattern that matches the waiter, a process already gone — and the loop is moved to the background at the cut while it goes on waiting, so the job's round never closes over it. {INSTEAD} {DOC}"
  )
}

// The seconds a call waits, as a refusal says them.
fn said(seconds: f64) -> String {
  if seconds.is_finite() {
    format!("about {} s", seconds.round())
  } else {
    "a length the guard cannot read (write it as a number)".to_owned()
  }
}

// Short waits repeated: what the calls of the last window waited, this one's most counted with them.
fn total_refused(waits: &Waits, call: ShellCall) -> Option<String> {
  let total = SHELL_WAITS.recent_total_seconds;
  let waited = call.waited.as_secs_f64();
  let most = waits.most();

  (!call.background && most > 0.0 && waited + most > total as f64).then(|| {
    format!(
      "this session's calls waited about {} s in the last {} s, and with the {} s this one may wait that passes {total} s",
      waited.round(),
      SHELL_WAITS.recent_window_seconds,
      most.round()
    )
  })
}

// A call in the background holds nothing up, so it is held to one thing: sleeping and then reading what a run
// wrote, which is a wait on the run.
fn long_wait_refusal(command: &str, call: ShellCall) -> Option<String> {
  let waits = waits_of(command);
  let plain = SHELL_WAITS.slept_seconds;
  let watched = SHELL_WAITS.watched_seconds;
  let interval = SHELL_WAITS.interval_seconds;
  let what = if call.background {
    (waits.slept_before_output > plain as f64).then(|| {
      format!(
        "this call sleeps {} and then reads a task's output, which is a wait on the run that writes it",
        said(waits.slept_before_output)
      )
    })
  } else if waits.slept > plain as f64 {
    Some(format!(
      "this call sleeps {}, and the sleeps of one call may come to {plain} s",
      said(waits.slept)
    ))
  } else if waits.watched > watched as f64 {
    Some(format!(
      "this call may wait {} on a condition, and one call may wait {watched} s (name bmo wait --timeout {watched} or less for a short wait)",
      said(waits.watched)
    ))
  } else {
    (waits.interval > interval as f64).then(|| {
      format!(
        "this wait sleeps {} between two looks and so answers that much late; the interval may be {interval} s",
        said(waits.interval)
      )
    })
  };

  what
    .or_else(|| total_refused(&waits, call))
    .map(|what| format!("refused: {what}. {INSTEAD} {DOC}"))
}

fn soft_timeout_refusal() -> String {
  format!(
    "refused: a timeout that only asks its program to end leaves a program that ignores the ask running past it, and the call waiting on it with no end. Name the kill that follows the ask: timeout -k 10 <secs> <command>, which kills the program ten seconds after the ask. {DOC}"
  )
}

fn read_habits(text: &str, bounded: bool, depth: usize) -> Option<String> {
  if depth > 3 {
    return None;
  }

  let read = split(text);
  let mut loops: Vec<String> = vec![];
  let mut waits = false;
  let mut sleeps = false;

  for command in &read.commands {
    let Command {
      words, stdin_given, ..
    } = command;
    let head = words.first().map_or("", String::as_str);

    if matches!(head, "while" | "until" | "for" | "select") {
      loops.push(head.to_owned());
      waits |= head == "while" || head == "until";
    }

    // A loop fed from elsewhere hands its input to the commands inside it.
    let fed = *stdin_given || loops.iter().any(|kind| kind == "while" || kind == "until");

    if head == "done" {
      loops.pop();
    }

    let Some(run) = program_of(words) else {
      continue;
    };

    if run.soft_timeout {
      return Some(soft_timeout_refusal());
    }

    if !fed && reads_stdin(&run.program, &run.args) {
      return Some(stdin_refusal(&run.program));
    }

    if let Some(refused) = full_match_refusal(&run.program, &run.args)
      .or_else(|| pattern_refusal(&run.program, &run.args))
      .or_else(|| replace_refusal(&run.program, &run.args))
      .or_else(|| main_push_refusal(&run.program, &run.args))
    {
      return Some(refused);
    }

    sleeps |= run.program == "sleep";

    let script = shell_script(&run).or_else(|| {
      (run.program == "eval")
        .then(|| run.args.iter().map(|arg| unquoted(arg)).collect::<Vec<_>>().join(" "))
    });

    if let Some(within) = script.and_then(|script| {
      read_habits(&script, bounded || run.runners.iter().any(|runner| runner == "timeout"), depth + 1)
    }) {
      return Some(within);
    }
  }

  if waits && sleeps && !bounded {
    return Some(wait_refusal());
  }

  read.inner.iter().find_map(|inner| read_habits(&inner.text, bounded, depth + 1))
}

/// Why this call may not run as written, or nothing.
pub fn habit_refusal(command: &str, call: ShellCall) -> Option<String> {
  read_habits(command, false, 0).or_else(|| long_wait_refusal(command, call))
}
