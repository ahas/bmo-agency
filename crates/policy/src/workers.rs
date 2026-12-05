//! What a job worker may be (docs/worker-slots.md).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerRules {
  /// The pattern a worker's name matches.
  pub name_pattern: String,
  /// The longest a worker's label may be, in characters.
  pub label_most: usize,
  /// The longest a worker's preamble may be, in characters.
  pub preamble_most: usize,
  /// The longest a worker's dev server command may be, in characters.
  pub dev_command_most: usize,
  /// How long an idle support checkout stands before it is taken away, in hours.
  pub support_idle_hours: i64,
  /// The repository agency adds and marks for host work where no row holds the mark.
  pub host_repository: String,
  /// The first support worker's number.
  pub first_support_slot: i64,
  /// How many checkouts one job may hold at once, its own and those lent to it.
  pub job_checkouts_most: usize,
  /// How often a launch or a borrowing waiting for a checkout to lend looks again unwoken, in seconds.
  pub loan_look_seconds: u64,
  /// How long a borrowing that waits holds its ask before it answers that it still waits, in seconds.
  pub borrow_wait_seconds: u64,
  /// How long a loan's give-back stands begun before another read takes it up again, in seconds.
  pub loan_return_seconds: i64,
  /// How long the token a repository removal's first call answers stands, in seconds.
  pub removal_confirmation_seconds: i64,
  /// The message of the commit that parks a lent checkout, with `{checkout}` and `{branch}`.
  pub park_message: String,
  /// The longest a fetch of the remote's main stands before a job's branch is cut, in seconds.
  pub branch_fetch_seconds: u64,
  /// The longest the repository's declared setup runs in a fresh job checkout, in seconds.
  pub setup_seconds: u64,
  /// The longest a branch's diff an item's workspace answers, in characters.
  pub workspace_patch_most: usize,
  /// How many of the last lines of a dev server's log an item's workspace answers.
  pub workspace_log_lines: usize,
}

crate::part!(pub WORKERS: WorkerRules = "workers.toml");
