//! The bounds of the checks run when a coder says the work is done, and the checks a store is seeded with
//! (docs/job-review.md, 「The worker's word that the work is done」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkCheckRules {
  /// The pattern a check's name matches.
  pub name_pattern: String,
  /// The longest a check's name may be, in characters.
  pub name_most: usize,
  /// The longest a check's label may be, in characters.
  pub label_most: usize,
  /// The longest a check's command may be, in characters.
  pub command_most: usize,
  /// The longest the words handed back to a coder may be, in characters.
  pub words_most: usize,
  /// The most seconds a command may be given.
  pub timeout_most: u64,
  /// How many characters of a failed command's output are filled into the words, its end kept.
  pub output_most: usize,
  /// The checks a store is seeded with, each given once by its name.
  #[serde(default)]
  pub seed: Vec<WorkCheckSeed>,
}

/// One check a store is seeded with (docs/store.md, 「Its seeds」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkCheckSeed {
  pub name: String,
  pub label: String,
  /// The shell command, run in a checkout; exit code 0 passes.
  pub command: String,
  /// The words handed back to the coder where the check fails.
  pub words: String,
  /// The repositories it is for; none is every one.
  #[serde(default)]
  pub repositories: Vec<String>,
  /// Whether it runs once a job rather than once for every changed repository.
  #[serde(default)]
  pub once: bool,
  pub enabled: bool,
  pub timeout_seconds: u64,
}

crate::part!(pub WORK_CHECKS: WorkCheckRules = "work-checks.toml");
