//! How long a shell command waits (docs/live-claude-guard.md, 「The same hook refuses the shell habits that stall
//! a job」): its plain sleeps, what it may wait on a condition, and how far apart it looks. A length or a count
//! the text does not give is infinite.

use std::collections::HashMap;
use std::time::Duration;

use policy::shell_waits::SHELL_WAITS;
use policy::stage_time::STAGE_TIME;
use serde_json::Value;

use super::reading::expand_assigned;
use super::shell::{Run, program_of, seconds_of, shell_script, split, substitutions, unquoted};

/// What one command waits, in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Waits {
  /// The sleeps outside any wait on a condition, added up.
  pub slept: f64,
  /// The most its waits on a condition may hold it.
  pub watched: f64,
  /// The part of `watched` a waiting verb holds.
  pub verb: f64,
  /// The longest sleep between two looks of a loop that waits on a condition.
  pub interval: f64,
  /// The plain sleeps standing before the last reading of a background task's output.
  pub slept_before_output: f64,
}

impl Waits {
  /// The most the command may wait, plain sleeps and waits on a condition together.
  pub fn most(&self) -> f64 {
    self.slept + self.watched
  }
}

/// A Bash call of a session's record that has been answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastCall {
  /// The call's own id in the record.
  pub id: String,
  pub command: String,
  pub background: bool,
  pub called_ms: i64,
  pub answered_ms: i64,
}

impl PastCall {
  /// What the call can have waited: no more than its command may, and no longer than it took to answer, so a
  /// refused call and one moved to the background come to next to nothing.
  pub fn waited(&self) -> Duration {
    if self.background {
      return Duration::ZERO;
    }

    let took = Duration::from_millis(self.answered_ms.saturating_sub(self.called_ms).max(0) as u64);

    Duration::try_from_secs_f64(waits_of(&self.command).most()).map_or(took, |most| most.min(took))
  }
}

/// The answered Bash calls of these lines of a session's record, in the order they were answered.
pub fn past_calls(records: &[Value]) -> Vec<PastCall> {
  let mut open: HashMap<&str, PastCall> = HashMap::new();
  let mut answered = vec![];

  for record in records {
    let at = record
      .get("timestamp")
      .and_then(Value::as_str)
      .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok());
    let blocks = record.pointer("/message/content").and_then(Value::as_array);
    let (Some(at), Some(blocks)) = (at.map(|at| at.timestamp_millis()), blocks) else {
      continue;
    };

    for block in blocks {
      let text = |key: &str| block.get(key).and_then(Value::as_str);

      match text("type") {
        Some("tool_use") if text("name") == Some("Bash") => {
          let command = block.pointer("/input/command").and_then(Value::as_str);

          if let (Some(id), Some(command)) = (text("id"), command) {
            open.insert(
              id,
              PastCall {
                id: id.to_owned(),
                command: command.to_owned(),
                background: block.pointer("/input/run_in_background") == Some(&Value::Bool(true)),
                called_ms: at,
                answered_ms: at,
              },
            );
          }
        }
        Some("tool_result") => {
          if let Some(call) = text("tool_use_id").and_then(|id| open.remove(id)) {
            answered.push(PastCall {
              answered_ms: at,
              ..call
            });
          }
        }
        _ => {}
      }
    }
  }

  answered
}

/// What the calls answered at or after `since_ms` waited together.
pub fn waited_since(records: &[Value], since_ms: i64) -> Duration {
  past_calls(records)
    .iter()
    .filter(|call| call.answered_ms >= since_ms)
    .map(PastCall::waited)
    .sum()
}

// The words of the shell's grammar that may stand before a loop's own word.
const OPENERS: [&str; 7] = ["do", "then", "else", "elif", "if", "!", "{"];

// A loop being read, or a command a `timeout` bounds, with what one turn of it waits.
struct Frame {
  // A `while` or `until` loop, which waits on a condition; a `for` does once a `break` stands in it.
  watches: bool,
  breaks: bool,
  turns: f64,
  // The most the whole of it may wait.
  cap: f64,
  turn: Waits,
  reads_output: bool,
}

impl Frame {
  fn new(watches: bool, turns: f64, cap: f64) -> Frame {
    Frame {
      watches,
      breaks: false,
      turns,
      cap,
      turn: Waits::default(),
      reads_output: false,
    }
  }
}

// So that a loop without end that waits nothing comes to nothing rather than to no number.
fn times(turns: f64, seconds: f64) -> f64 {
  if seconds == 0.0 { 0.0 } else { turns * seconds }
}

// The loop or bounded command at the top of the stack ended: what it waits goes to the one around it.
fn close(stack: &mut Vec<Frame>) {
  let Some(done) = stack.pop() else {
    return;
  };
  let Some(around) = stack.last_mut() else {
    return;
  };
  let turn = done.turn;
  let whole = |seconds: f64| times(done.turns, seconds).min(done.cap);

  around.turn.interval = around.turn.interval.max(turn.interval.min(done.cap));

  if done.watches || done.breaks {
    around.turn.watched += whole(turn.slept + turn.watched);
    around.turn.verb += whole(turn.verb);
    around.turn.interval = around.turn.interval.max(turn.slept.min(done.cap));
  } else {
    around.turn.slept += whole(turn.slept);
    around.turn.watched += whole(turn.watched);
    around.turn.verb += whole(turn.verb);
  }

  if done.reads_output {
    around.reads_output = true;
    around.turn.slept_before_output = around.turn.slept;
  }
}

// How many numbers `seq` prints for these arguments.
fn seq_turns(args: &[String]) -> f64 {
  let mut numbers = vec![];
  let mut words = args.iter().map(|arg| unquoted(arg));

  while let Some(word) = words.next() {
    match word.parse::<f64>() {
      Ok(number) => numbers.push(number),
      Err(_) if word == "-s" || word == "-f" => {
        words.next();
      }
      Err(_) if word.starts_with('-') => {}
      Err(_) => return f64::INFINITY,
    }
  }

  let (first, step, last) = match numbers[..] {
    [last] => (1.0, 1.0, last),
    [first, last] => (first, 1.0, last),
    [first, step, last] => (first, step, last),
    _ => return f64::INFINITY,
  };

  (((last - first) / step).floor() + 1.0).max(0.0)
}

// How many turns one word of a `for` loop's list stands for.
fn word_turns(word: &str) -> f64 {
  if let Some(range) = word.strip_prefix('{').and_then(|rest| rest.strip_suffix('}'))
    && range.contains("..")
  {
    let numbers: Result<Vec<i64>, _> = range.split("..").map(str::parse).collect();

    return match numbers.as_deref() {
      Ok(&[from, to]) => (from.abs_diff(to) + 1) as f64,
      Ok(&[from, to, step]) => (from.abs_diff(to) / step.unsigned_abs().max(1) + 1) as f64,
      _ => f64::INFINITY,
    };
  }

  if let [only] = &substitutions(word)[..]
    && let [command] = &split(&only.text).commands[..]
    && let Some(run) = program_of(&command.words)
    && run.program == "seq"
  {
    return seq_turns(&run.args);
  }

  // A list the shell makes as it runs.
  if word.contains(['$', '`']) || super::habits::unquoted_glob(word) {
    return f64::INFINITY;
  }

  1.0
}

// The turns of a `for` loop by its words from `for` on.
fn for_turns(words: &[String]) -> f64 {
  // `for ((…))`, which the split leaves bare.
  if words.len() == 1 {
    return f64::INFINITY;
  }

  words.iter().position(|word| word == "in").map_or(1.0, |at| {
    words[at + 1..].iter().map(|word| word_turns(word.trim_end_matches(';'))).sum()
  })
}

fn sleep_length(args: &[String]) -> f64 {
  if args.iter().any(|arg| arg == "--help" || arg == "--version") {
    return 0.0;
  }

  args.iter().map(|arg| seconds_of(&unquoted(arg)).unwrap_or(f64::INFINITY)).sum()
}

// The most a waiting verb may hold the call, or nothing where this run is none.
fn verb_wait(run: &Run) -> Option<f64> {
  let args: Vec<String> = run.args.iter().map(|arg| unquoted(arg)).collect();
  let waits = STAGE_TIME.wait_words.iter().any(|words| {
    let mut words = words.split_whitespace();

    words.next() == Some(run.program.as_str())
      && words.enumerate().all(|(at, word)| args.get(at).is_some_and(|arg| arg == word))
  });

  if !waits || args.iter().any(|arg| arg == "--help" || arg == "-h") {
    return None;
  }

  let named = args.iter().enumerate().find_map(|(at, arg)| match arg.strip_prefix("--timeout") {
    Some("") => Some(args.get(at + 1).map_or("", String::as_str)),
    Some(attached) => attached.strip_prefix('='),
    None => None,
  });

  Some(named.map_or(SHELL_WAITS.unnamed_wait_seconds as f64, |seconds| {
    seconds.parse().unwrap_or(f64::INFINITY)
  }))
}

fn names_task_output(word: &str) -> bool {
  let word = unquoted(word);

  word.contains("/tasks/") && word.ends_with(".output")
}

fn walk(text: &str, stack: &mut Vec<Frame>, depth: usize) {
  if depth > 3 {
    return;
  }

  let outside = stack.len();

  for command in split(text).commands {
    let opening = command.words.iter().take_while(|word| OPENERS.contains(&word.as_str())).count();
    let words = &command.words[opening..];
    let head = words.first().map_or("", String::as_str);

    match head {
      "while" | "until" => stack.push(Frame::new(true, f64::INFINITY, f64::INFINITY)),
      "for" => stack.push(Frame::new(false, for_turns(words), f64::INFINITY)),
      "select" => stack.push(Frame::new(false, 1.0, f64::INFINITY)),
      "done" if stack.len() > outside => close(stack),
      _ => {}
    }

    for substitution in command.words.iter().flat_map(|word| substitutions(word)) {
      walk(&substitution.text, stack, depth + 1);
    }

    let run = program_of(words);
    let Some(frame) = stack.last_mut() else {
      return;
    };
    let reads = command.inputs.iter().any(|word| names_task_output(word))
      || run.as_ref().is_some_and(|run| run.args.iter().any(|word| names_task_output(word)));

    if reads {
      frame.reads_output = true;
      frame.turn.slept_before_output = frame.turn.slept;
    }

    let Some(run) = run else {
      continue;
    };
    let cap = run.timeout.map_or(f64::INFINITY, |limit| limit.as_secs_f64());

    if run.program == "break" {
      // A `break` leaves the innermost loop.
      frame.breaks = true;
    } else if run.program == "sleep" {
      frame.turn.slept += sleep_length(&run.args).min(cap);
    } else if let Some(wait) = verb_wait(&run) {
      frame.turn.watched += wait.min(cap);
      frame.turn.verb += wait.min(cap);
    } else if let Some(script) = shell_script(&run).or_else(|| {
      (run.program == "eval")
        .then(|| run.args.iter().map(|arg| unquoted(arg)).collect::<Vec<_>>().join(" "))
    }) {
      stack.push(Frame::new(false, 1.0, cap));
      walk(&script, stack, depth + 1);
      close(stack);
    }
  }

  while stack.len() > outside {
    close(stack);
  }
}

/// What this command waits, the variables it assigns itself put in.
pub fn waits_of(command: &str) -> Waits {
  let mut stack = vec![Frame::new(false, 1.0, f64::INFINITY)];

  walk(&expand_assigned(command), &mut stack, 0);
  stack.pop().map(|frame| frame.turn).unwrap_or_default()
}
