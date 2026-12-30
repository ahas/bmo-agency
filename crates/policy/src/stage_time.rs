//! The numbers and words a job's time on a stage is counted and told with (docs/agent-control.md, 「A stage that
//! runs long is told while it runs」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageTime {
  /// The seconds between two readings, and the most one reading counts.
  pub read_seconds: u64,
  pub read_cap_seconds: u64,
  /// The worked minutes a stage is told at: these two, then every `every_minutes` past the second.
  pub first_minutes: u64,
  pub second_minutes: u64,
  pub every_minutes: u64,
  /// How many times its target a stage takes before it is far over it.
  pub far_over: u64,
  pub longest_runs: usize,
  pub command_chars: usize,
  /// The days an ended job's time record and named files are kept.
  pub ended_keep_days: u64,
  /// The seconds a reading of the testbed's line may take.
  pub testbed_seconds: u64,
  /// The words that mark a standing command, each standing between spaces of the command line. Wait words are
  /// read before any check word, uncounted words only where no check or merge word stands.
  pub wait_words: Vec<String>,
  pub uncounted_words: Vec<String>,
  pub merge_words: Vec<String>,
  /// Check words beside `job_checks`'s own.
  pub more_check_words: Vec<String>,
  /// The notice: `{job}`, `{item}`, `{stage}`, `{minutes}`, `{model}`, `{checks}`, `{queue}`, `{other}`,
  /// `{step_waits}`, `{longest}` and `{running}`.
  pub notice: String,
  /// One run of the notice: `{command}` and `{minutes}`.
  pub run: String,
  pub between: String,
  pub no_run: String,
}

crate::part!(pub STAGE_TIME: StageTime = "stage-time.toml");
