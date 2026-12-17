//! The shape of the gates a send passes, as the gate declares them for a chat send (docs/api.md, 「gate
//! kinds」). Agency keeps no order of its own; the gate's declaration is its.

use serde::Deserialize;

/// A gate's place in a step: the gate, the condition its step runs under where it runs in some sends
/// only, and whether it is one of the gates that pick a send's reference.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
  pub key: String,
  #[serde(default)]
  pub condition: Option<String>,
  #[serde(default)]
  pub reference: bool,
}

/// One step of a send part: the gates the send starts together and waits on together.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
  pub places: Vec<Place>,
}

/// The gates one kind of send passes, in the two parts a send has.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendGates {
  pub pre: Vec<Step>,
  pub post: Vec<Step>,
}

impl SendGates {
  /// Every gate the send passes, once, in the first part it stands in and in the send's order, with
  /// that part's name.
  pub fn gates(&self) -> Vec<(&'static str, &str)> {
    let mut seen = std::collections::HashSet::new();

    [("pre", &self.pre), ("post", &self.post)]
      .into_iter()
      .flat_map(|(part, steps)| {
        steps.iter().flat_map(|step| &step.places).map(move |place| (part, place.key.as_str()))
      })
      .filter(|(_, key)| seen.insert(*key))
      .collect()
  }
}
