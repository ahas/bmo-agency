//! The work a model is tried on before it is given a role (docs/agent-roles.md, 「A role's first road」).

use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleTrials {
  pub request: Request,
  pub judgement: Judgement,
  pub tool: ToolCall,
  pub translation: Translation,
}

/// What every question of a trial asks with.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
  pub temperature: u8,
  pub max_tokens: i64,
  pub seconds: u64,
  /// The most models of one registration tried anew in one pass.
  pub new_models: usize,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Judgement {
  pub system: String,
  /// Said after the system words where the answer's shape is not sent with the request.
  pub shape: String,
  pub scene: String,
  /// How many of the lines must be judged right.
  pub passing: usize,
  pub lines: Vec<Line>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
  pub name: String,
  pub said: String,
  pub verdict: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ToolCall {
  pub system: String,
  pub question: String,
  pub name: String,
  pub description: String,
  pub argument: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Translation {
  pub system: String,
  pub text: String,
  /// Words the translation holds, their case laid aside.
  pub holds: Vec<String>,
}

crate::part!(pub ROLE_TRIALS: RoleTrials = "role-trials.toml");
