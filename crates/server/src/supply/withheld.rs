//! The models of a provider the delegation chain withholds (docs/supply.md, 「The sources a run walks」): one
//! `provider.<code>.withheld-models` kind for every provider the build carries, a list each link names, read
//! layered so the lists of every link still read add up and none takes back what a link above named. A model no
//! link names stands open.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::chain::Subject;
use crate::places::Ground;

/// The chain kind withholding models of `provider`.
pub fn key(provider: &str) -> String {
  format!("provider.{provider}.withheld-models")
}

/// One link's value of the kind: the models it withholds.
#[derive(Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Withheld {
  pub withheld: Vec<String>,
}

/// Every model withheld on a resolved chain, each with the outermost link naming it.
pub fn of_answer(answer: Option<&Value>) -> BTreeMap<String, String> {
  let mut out = BTreeMap::new();

  for layer in answer.and_then(|answer| answer["layers"].as_array()).into_iter().flatten() {
    let Ok(said) = serde_json::from_value::<Withheld>(layer["value"].clone()) else {
      continue;
    };
    let link = layer["link"].as_str().unwrap_or_default();

    for model in said.withheld {
      out.entry(model).or_insert_with(|| link.to_owned());
    }
  }

  out
}

/// The models of `provider` the chain withholds for `subject`, read afresh; a chain that does not answer is the
/// error.
pub async fn resolved(
  ground: &Ground,
  provider: &str,
  subject: Subject,
) -> Result<BTreeMap<String, String>, String> {
  let answer = crate::chain::resolve(&crate::apps::service(ground), &key(provider), subject).await?;

  Ok(of_answer(answer.as_ref()))
}

/// A link's list judged against the models `listed` holds: each a model it lists, named once, in the listed order.
/// The error names the first model it does not list.
pub fn judged(value: Withheld, listed: &[String]) -> Result<Withheld, String> {
  if let Some(unknown) = value.withheld.iter().find(|model| !listed.contains(model)) {
    return Err(unknown.clone());
  }

  Ok(Withheld {
    withheld: listed.iter().filter(|model| value.withheld.contains(model)).cloned().collect(),
  })
}
