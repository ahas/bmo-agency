//! The handoff a job's session leaves as the job's work moves to another session (docs/sessions.md, 「The
//! handoff a job's session leaves」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobHandoff {
  /// The send a session going away is asked.
  pub instruction: String,
  /// The handoff ahead of the next session's prompt, with `{handoff}` and `{prompt}`.
  pub opened: String,
  /// The handoff written from the job's record, with `{why}` and `{sections}`.
  pub from_log: String,
  /// The same where the record holds nothing to carry on from, with `{why}`.
  pub from_log_bare: String,
  /// How the log handoff's sections read and how much each holds.
  pub log: Log,
  /// The note's writer.
  pub actor: String,
  /// The `kind` label value that marks a handoff note.
  pub kind: String,
  /// The most answer tokens the handoff ask holds room for on its road.
  pub answer_tokens: i64,
  /// The most new sessions one send opens as the model refuses it for its context's size.
  pub full_sessions_most: usize,
  /// Why a session could not be asked.
  pub why: Why,
}

/// The sections of a handoff written from the job's record: their bounds and their words.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Log {
  /// The most characters the whole handoff holds.
  pub total_chars: usize,
  /// The seconds a git reading of a held checkout may take.
  pub git_seconds: u64,
  pub step_chars: usize,
  pub check_chars: usize,
  pub question_chars: usize,
  pub report_chars: usize,
  pub finding_chars: usize,
  /// The most characters the checkouts' commits and files take together, shared equally among the checkouts.
  pub left_chars: usize,
  /// The commits outside main named under a checkout, and the characters of each.
  pub commits: usize,
  pub commit_chars: usize,
  /// The files outside a commit named under a checkout, and the characters of each.
  pub files: usize,
  pub file_chars: usize,
  /// The background things a wait rests on that are named, and the characters of each.
  pub waits: usize,
  pub wait_chars: usize,
  /// The session's own text lines that stand at the end, the characters of each, and how many of its newest
  /// lines are read to find them.
  pub tail_lines: usize,
  pub tail_chars: usize,
  pub tail_scan: u64,
  /// The section on where the job stood, with `{parts}`, and its parts.
  pub stood: String,
  pub stage: String,
  pub stage_final: String,
  pub round: String,
  pub check: String,
  /// The section on what the job waited on, with `{parts}`, and its lines.
  pub waited: String,
  pub wait: String,
  pub wait_of: String,
  pub wait_since: String,
  pub wait_item: String,
  pub wait_question: String,
  pub wait_confirmation: String,
  pub wait_words: String,
  /// The section on what the checkouts hold, with `{checkouts}`, and its lines.
  pub left: String,
  pub checkout: String,
  pub commit: String,
  pub commits_more: String,
  pub files_line: String,
  pub files_more: String,
  /// The kept shells named, and the characters of each one's command.
  pub kept_runs: usize,
  pub kept_command_chars: usize,
  /// The section on the shells the job left running past its end, with `{runs}`, and its lines: one with
  /// `{command}`, `{pid}`, `{output}` and `{log}`, the last filled from `kept_log` with its own `{log}` where
  /// the command's log is known, else with nothing.
  pub kept: String,
  pub kept_run: String,
  pub kept_log: String,
  /// The section on the job's last report, with `{report}`.
  pub report: String,
  /// The section on what its plan settled, with `{finding}`.
  pub finding: String,
  /// The section on the session's own last words, with `{lines}`, and its lines.
  pub said: String,
  pub said_line: String,
  pub said_repeated: String,
}

/// Why a session could not be asked, as its handoff note says it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Why {
  pub road_stopped: String,
  pub no_answer: String,
  pub stopped_idle: String,
  pub failed: String,
  pub record_gone: String,
  pub no_session: String,
  pub context_full: String,
}

crate::part!(pub JOB_HANDOFF: JobHandoff = "job-handoff.toml");
