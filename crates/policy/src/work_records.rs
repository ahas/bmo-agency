//! What a turn owes a record for (docs/agent-control.md, 「What a resident send reads」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkRecords {
  /// The calls that move work whatever their arguments.
  pub moves: Vec<String>,
  pub moves_when: Vec<MoveWhen>,
  pub records: Vec<String>,
  /// The openings of a final answer's line that ends a turn with no record, a reason behind.
  pub markers: Vec<String>,
  pub unanswered_calls: usize,
  pub most_holds: usize,
  /// What a hold says, `{moved}` the tools that moved work.
  pub held: String,
}

/// A call that moves work where its argument is one of the values, or is there at all where none are named.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveWhen {
  pub tool: String,
  pub argument: String,
  #[serde(default)]
  pub values: Vec<String>,
}

crate::part!(pub WORK_RECORDS: WorkRecords = "work-records.toml");
