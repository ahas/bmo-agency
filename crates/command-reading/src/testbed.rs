//! A heavy test or build command a job starts outside the testbed, refused with the line that runs it there
//! (docs/live-claude-guard.md, 「The same hook sends a heavy command to the testbed」). Whether a command is
//! heavy is the testbed's answer: its languages claim their own heavy commands, and its `classify` verb reads
//! the line.
//!
//! And the call a job's command is run under, by which the testbed's `call` verb later says whether the runs
//! it asked for ever started (docs/live-claude-guard.md, 「A job looks at a screen once, and once more after a
//! mend」).

use serde::Deserialize;

/// The variable naming the call a testbed run is started under.
const CALL_VARIABLE: &str = "BMO_TESTBED_CALL";

/// Whether a word is a call's id: ASCII letters, digits, `_` and `-`, at least one.
pub fn is_call_id(word: &str) -> bool {
  !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// The line put ahead of a job's command that hands its runs the call's id.
pub fn call_line(id: &str) -> String {
  format!("export {CALL_VARIABLE}={id}")
}

/// Whether a line of a command is the one `call_line` writes.
pub fn is_call_line(line: &str) -> bool {
  line
    .strip_prefix("export ")
    .and_then(|rest| rest.strip_prefix(CALL_VARIABLE))
    .and_then(|rest| rest.strip_prefix('='))
    .is_some_and(is_call_id)
}

/// What the testbed's `call --json` answers (the testbed's `docs/boundary.md`, 「`call`」).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct CallRuns {
  pub calls: Vec<Call>,
}

/// What the testbed says of every id. It cuts an answer past its ceiling to the whole calls from the front of
/// what was asked, so the rest are asked again, a call too large to be answered alone is passed over, and
/// where it cannot be asked the ids left stay unanswered.
pub async fn every_call(ids: &[String], ask: impl AsyncFn(&[String]) -> Option<CallRuns>) -> CallRuns {
  let mut all = CallRuns::default();
  let mut left = ids;

  while !left.is_empty() {
    let Some(answer) = ask(left).await else { break };

    left = &left[answer.calls.len().clamp(1, left.len())..];
    all.calls.extend(answer.calls);
  }

  all
}

/// The runs recorded under one call; none where the testbed knows nothing of it.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Call {
  pub id: String,
  pub runs: Vec<CallRun>,
}

/// One run: its words, the folder they were given in, and where it stands.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct CallRun {
  pub words: Vec<String>,
  pub cwd: String,
  pub state: CallState,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CallState {
  /// Not started, and its process still stands.
  Waiting,
  /// Its command was started, or may have been.
  Started,
  /// Not started, and its process is gone.
  NeverStarted,
}

/// What the testbed's `classify --json` answers for one shell line (the testbed's `docs/boundary.md`,
/// 「classify」).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Classified {
  pub heavy: bool,
  pub language: Option<String>,
  pub command: Option<Vec<String>>,
  pub instead: Option<String>,
  /// Why a Cargo run the line holds would wait on this machine, told to the job beside its command.
  pub stays: Option<String>,
}

/// Why the command may not run as written, with the line that runs it in the testbed, or nothing.
pub fn testbed_refusal(classified: &Classified) -> Option<String> {
  if !classified.heavy {
    return None;
  }

  let words = classified
    .command
    .as_ref()
    .map_or_else(|| "this command".to_owned(), |words| words.join(" "));
  let claims = classified
    .language
    .as_ref()
    .map(|language| format!(" ({language})"))
    .unwrap_or_default();
  let instead = classified.instead.as_deref().unwrap_or("the testbed's own run");

  Some(format!(
    "refused: {words}{claims} is a heavy command, and a job runs a heavy command in the testbed, which waits for the machine's turn. Run instead: {instead} (docs/live-claude-guard.md, 「The same hook sends a heavy command to the testbed」)"
  ))
}
