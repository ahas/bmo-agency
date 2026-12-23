//! The checks a job runs, kept so a check that fails again over checkouts nobody changed is noticed
//! (docs/agent-control.md, 「A check run again over a checkout that did not change」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobChecks {
  /// The words that make a shell command a check where its output counts nothing, each standing between spaces
  /// of the command line.
  pub check_words: Vec<String>,
  /// How many failed runs of one check, over checkouts that did not change, mark the job.
  pub looping_runs: u64,
  /// How many minutes those runs must span at least.
  pub looping_minutes: i64,
  /// How many last lines of a shell command's answer are read for counts, and how many characters of each.
  pub output_lines: usize,
  pub line_chars: usize,
  /// The seconds a git reading of a checkout may take.
  pub git_seconds: u64,
  /// The notice told to the orderer: `{job}`, `{item}`, `{worker}`, `{command}`, `{runs}`, `{failed}`,
  /// `{since}`, `{changed}` and `{checkouts}`.
  pub looping_order: String,
  /// One checkout of that notice: `{name}`, `{head}` and `{state}`, which is one of the next four.
  pub looping_checkout: String,
  pub looping_clean: String,
  pub looping_dirty: String,
  /// What `{failed}` reads where the run's runner counted nothing.
  pub looping_no_count: String,
  /// The words put into the working send: `{command}`, `{runs}`, `{since}` and `{changed}`.
  pub looping_words: String,
  /// The line the job's log keeps: `{command}`, `{runs}` and `{since}`.
  pub looping_note: String,
  /// The folder a repository's browser tests stand in, as the end of a directory's path.
  pub browser_folder: String,
  /// The file name of the script that stands a console up.
  pub browser_console: String,
  /// The browser tool, and its subcommand that opens a browser.
  pub browser_tool: String,
  pub browser_tool_opens: String,
  /// The parts of a check that run no test.
  pub check_parts_untested: Vec<String>,
  /// How often one send may run one browser file or stand one screen up.
  pub browser_runs: u32,
  /// The job guard's refusals: `{what}` the file, screen or command, `{runs}` the runs a send has.
  pub browser_middle: String,
  pub browser_again: String,
  pub browser_unnamed: String,
  pub browser_old_code: String,
}

crate::part!(pub JOB_CHECKS: JobChecks = "job-checks.toml");
