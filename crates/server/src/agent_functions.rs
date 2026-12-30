//! The agent picked for each feature (docs/agent-roles.md, 「A feature's agent」): one settings row a feature,
//! holding an agent's name or that the feature is off; with no row, the feature's role is asked.

use policy::roles::Function;
use sea_orm::ConnectionTrait;

use crate::Refusal;
use crate::queue::settings;

// The word a row holds for a feature switched off.
const OFF: &str = "off";

/// What is picked for a feature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
  Default,
  Off,
  Agent(String),
}

impl Choice {
  /// The choice as a row and the routes write it: none for the default.
  pub fn word(&self) -> Option<&str> {
    match self {
      Self::Default => None,
      Self::Off => Some(OFF),
      Self::Agent(name) => Some(name),
    }
  }

  pub fn of(word: Option<&str>) -> Self {
    match word {
      None => Self::Default,
      Some(OFF) => Self::Off,
      Some(name) => Self::Agent(name.to_owned()),
    }
  }
}

fn row(function: &Function) -> String {
  format!("agent_function:{}", function.name)
}

pub async fn chosen(db: &impl ConnectionTrait, function: &Function) -> Result<Choice, Refusal> {
  Ok(Choice::of(settings::get(db, &row(function)).await?.as_deref()))
}

pub async fn choose(
  db: &impl ConnectionTrait,
  function: &Function,
  choice: &Choice,
) -> Result<(), Refusal> {
  match choice.word() {
    Some(word) => settings::set(db, &row(function), word).await,
    None => settings::forget(db, &row(function)).await,
  }
}

/// Where a person picks a feature's agent, said after why it rests.
pub const WHERE_PICKED: &str =
  "An administrator picks its agent in the console, under Agent policy, agents by feature.";
