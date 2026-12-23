//! Job pipelines.

use super::*;

/// What a pipeline node does (docs of the job pipeline, 「Pipelines」): works, carries out an instruction on the report
/// before it, calls a tool, has the report before it reviewed by the orderer, rules on the work before it, or waits
/// for every branch that leads into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PipelineNodeKind {
  Work,
  Instruction,
  Tool,
  Review,
  Check,
  Join,
}

/// What a pipeline node runs once for each of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PipelineRepeat {
  /// Once for each part the investigation divided the work into.
  Parts,
}

/// When a pipeline's edge is taken: whatever the node's end, or its passed or its failed verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PipelineCondition {
  Always,
  Pass,
  Fail,
}

/// PipelineTool: the tool a `tool` node calls, by its namespace and name as `bmo use` names it, and its input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineTool {
  pub namespace: String,
  pub name: String,
  #[serde(default)]
  pub input: serde_json::Map<String, Value>,
}

/// PipelineAgent: an agent a pipeline node declares in itself, registered with the agency under the pipeline's name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineAgent {
  /// The instructions the agent takes beside its role's.
  pub prompt: String,
  pub provider: String,
  pub model: String,
  #[serde(default)]
  pub effort: Option<String>,
}

/// PipelineNode: one node of a pipeline's graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineNode {
  /// The key the node's labels and the edges name it by.
  pub key: String,
  /// The name the node is shown by.
  pub name: String,
  pub kind: PipelineNodeKind,
  /// The role the node's run holds; empty for a node that takes the seat of the node before it or runs no send.
  #[serde(default)]
  pub agent: String,
  /// The words the node's send works by; empty for a `tool` node.
  #[serde(default)]
  pub instruction: String,
  /// The tool a `tool` node calls.
  #[serde(default)]
  pub tool: Option<PipelineTool>,
  /// What the node runs once for each of; none for a node that runs once.
  #[serde(default)]
  pub repeat: Option<PipelineRepeat>,
  /// Whether the node's work ends in commits; such a node runs beside no other.
  #[serde(default)]
  pub commits: bool,
  /// An agent of the deployment the node's run takes, by its key or label.
  #[serde(default)]
  pub seat: Option<String>,
  /// An agent the node declares in itself; a node names a `seat` or declares one, never both.
  #[serde(default)]
  pub declare: Option<PipelineAgent>,
  /// Whether a `review` node stands aside: work that passes cleanly before it runs on past it, and only a report
  /// that falls short is put to the orderer at it.
  #[serde(default)]
  pub aside: bool,
}

/// PipelineEdge: a way from one node to another, taken when the first ends as `when` says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineEdge {
  pub from: String,
  pub to: String,
  pub when: PipelineCondition,
  /// The most times a `fail` edge may be taken before the failed verdict goes to the supervisor as a question;
  /// every edge of a loop carries one.
  #[serde(default)]
  pub max: Option<i64>,
}

/// PipelineCreate: a pipeline's first definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineCreate {
  pub name: String,
  pub node: Vec<PipelineNode>,
  pub edge: Vec<PipelineEdge>,
}

/// PipelineChange: a pipeline's next definition, which is written as its next version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineChange {
  pub node: Vec<PipelineNode>,
  pub edge: Vec<PipelineEdge>,
}

/// PipelineVersion: one version a pipeline was written as.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineVersion {
  pub version: i64,
  /// `install` for the installation's own, else the caller that wrote it.
  pub written_by: String,
  /// Epoch milliseconds.
  pub written_at: i64,
}

/// PipelineRecord: one version of a pipeline's definition, and every version it was written as.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineRecord {
  pub name: String,
  /// The version `node` and `edge` are.
  pub version: i64,
  /// Whether the pipeline is the one a job runs where its item names none.
  pub default: bool,
  pub node: Vec<PipelineNode>,
  pub edge: Vec<PipelineEdge>,
  pub versions: Vec<PipelineVersion>,
}

/// PipelineSummary: one pipeline's latest version, without its definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSummary {
  pub name: String,
  /// The latest version.
  pub version: i64,
  pub default: bool,
  pub written_by: String,
  /// Epoch milliseconds.
  pub written_at: i64,
}

/// PipelineList: the pipelines that stand, and the name of the one a job runs where its item names none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineList {
  pub default: String,
  pub pipelines: Vec<PipelineSummary>,
}

/// PipelineDefaultChange: the pipeline a job runs where its item names none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineDefaultChange {
  pub name: String,
}

/// OwnedPipelineDefault: the pipeline an owner's jobs run where their items name none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnedPipelineDefault {
  pub name: String,
  /// Whether it is a shared pipeline rather than one of the owner's own.
  pub shared: bool,
}

/// OwnedPipelineList: what one owner's jobs can run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnedPipelineList {
  /// The owner's own choice; null where the owner made none and the shared default runs.
  pub default: Option<OwnedPipelineDefault>,
  /// The owner's own; `default` marks the one the owner chose.
  pub pipelines: Vec<PipelineSummary>,
  /// The shared ones no pipeline of the owner's shares a name with; `default` marks the shared default.
  pub shared: Vec<PipelineSummary>,
}

/// OwnedPipelineRecord: one pipeline as an owner reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnedPipelineRecord {
  /// Whether it is a shared pipeline rather than one of the owner's own; `default` marks the shared default on a
  /// shared one and the owner's choice on the owner's own.
  pub shared: bool,
  #[serde(flatten)]
  pub record: PipelineRecord,
}

/// OwnedPipelineDefaultChange: the pipeline an owner's jobs run where their items name none, the owner's own or a
/// shared one; null takes the choice back. The member is always said.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnedPipelineDefaultChange {
  #[serde(deserialize_with = "Option::deserialize")]
  pub default: Option<String>,
}
