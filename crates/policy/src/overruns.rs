//! The kinds of time that may be overrun, their default limits and the words of the warning (docs/api.md,
//! 「settings」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Overruns {
  pub watch: bool,
  pub retell_minutes: u64,
  pub most_tests: usize,
  pub most_commands: usize,
  pub kinds: Vec<Kind>,
  pub words: Words,
  pub bounds: Bounds,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
  pub command_chars: usize,
  pub failed_hours: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kind {
  pub name: String,
  pub source: Source,
  pub minutes: u64,
  #[serde(default)]
  pub words: Vec<String>,
  #[serde(default)]
  pub deploy_stages: Vec<String>,
}

/// What a kind's time is measured from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
  Stage,
  Command,
  Deploy,
  /// The time a stage of a job's pipeline is meant to take, named by the node's key. Passing it warns nobody.
  Target,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
  pub notice: String,
  pub summary: String,
  pub job: String,
  pub unit: String,
  pub over: String,
  pub command: String,
  pub spent: String,
  pub test: String,
  pub failure: String,
  pub returned: String,
  pub deploys: String,
  pub ahead: String,
  pub filed: String,
  pub journal: String,
  pub between: String,
  pub none: String,
}

impl Overruns {
  pub fn kind(&self, name: &str) -> Option<&Kind> {
    self.kinds.iter().find(|kind| kind.name == name)
  }

  /// The first command kind that knows the command line, none where no kind does.
  pub fn command_kind(&self, line: &str) -> Option<&Kind> {
    let line = format!(" {line} ");

    self
      .kinds
      .iter()
      .filter(|kind| kind.source == Source::Command)
      .find(|kind| kind.words.iter().any(|word| line.contains(&format!(" {word} "))))
  }
}

crate::part!(pub OVERRUNS: Overruns = "overruns.toml");
