//! Executions on the agent host, overtime, stop marks and background work.

use super::*;

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum OvertimeRequestVerdict {
  #[serde(rename = "granted")]
  Granted,
  #[serde(rename = "refused")]
  Refused,
  #[serde(rename = "None")]
  None,
}

/// Execution:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Execution {
  pub id: i64,
  pub run_id: i64,
  pub command: String,
  pub state: String,
  pub cancelled: bool,
}

/// OvertimeRequest:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OvertimeRequest {
  pub id: i64,
  pub run_id: i64,
  pub minutes: i64,
  pub why: String,
  pub verdict: Option<OvertimeRequestVerdict>,
  /// epoch milliseconds
  pub closed_at: Option<i64>,
}

/// StopMark:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StopMark {
  pub job_id: i64,
  pub reason: String,
  /// epoch milliseconds
  pub at: i64,
}

/// ExecutionPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionPage {
  pub items: Vec<Execution>,
  pub more: bool,
}

/// BackgroundWork: one task a supervisor's program still runs in its own background after the send that launched it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWork {
  pub task: String,
  pub kind: String,
  pub description: String,
  pub command: Option<String>,
  pub room_id: Option<i64>,
  pub agent_name: Option<String>,
  /// The run whose program launched it, which is how a consumer ties the task to the job it belongs to.
  pub run_name: Option<String>,
  pub launched_at: i64,
  pub status: String,
}

/// BackgroundWorkPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkPage {
  pub items: Vec<BackgroundWork>,
  pub more: bool,
}

/// BackgroundWorkStopAsk: a stop of one task of a supervisor's background work, and why, for the server's log.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkStopAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reason: Option<String>,
}

/// BackgroundWorkStopped: what a stop of one task took: every task it ended, whether it ended the place's program
/// to reach them, and the processes still standing once its bound passed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkStopped {
  pub ended: Vec<BackgroundWork>,
  pub program_ended: bool,
  pub left: Vec<i32>,
}

/// BackgroundWorkOutput: what one task of a supervisor's background work has written, as lines, oldest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkOutput {
  pub task: String,
  pub kind: String,
  pub lines: Vec<String>,
  pub more: bool,
  pub running: bool,
}

/// OvertimeRequestPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OvertimeRequestPage {
  pub items: Vec<OvertimeRequest>,
  pub more: bool,
}

/// A run's runner as a launch names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProgramAsk {
  pub program: String,
  pub args: Vec<String>,
  pub cwd: String,
  pub environment: std::collections::BTreeMap<String, String>,
}

/// The body that launches a run's runner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionLaunch {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub run_id: Option<i64>,
  pub title: String,
  pub agent: String,
  pub command: ProgramAsk,
}

/// The body that cancels an execution where `cancelled` is true, and takes the cancel back where it is not.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cancelled: Option<bool>,
}

/// What a change of an execution came to: whether it was cancelled, or else the names whose cancellations
/// were taken back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionChanged {
  pub id: String,
  pub state: String,
  pub cancelled: bool,
  pub dropped: Vec<String>,
}

/// The body that answers an overtime request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OvertimeAnswer {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ask: Option<i64>,
  pub verdict: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub minutes: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub why: Option<String>,
}

/// The body that marks a job to stop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StopMarkAsk {
  pub reason: String,
}
