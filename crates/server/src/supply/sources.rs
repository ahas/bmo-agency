//! The sources a run walks (docs/supply.md, 「The sources a run walks」): the order the supply hook answers, which
//! names them — the person's own, their organisation's and the platform's — and which agency walks as it stands. What
//! agency reads here is the units of the person's path, the nearest first, read off the delegation chain's answer
//! for the person, read afresh for every run: organisation supply goes out on them, and the declarations standing
//! for the person are read along them (docs/role-agents.md, 「The agents an account is given」).

use policy::organisation::ORGANISATION;
use serde_json::Value;

use super::organisation_word;
use crate::chain::{self, Subject};
use crate::places::Ground;

/// Whether organisation supply stands open on a resolved answer of the account service's `supply.organisation`:
/// the platform's own word says it is open for the subject — its value, or a rule naming them, their group or a unit
/// on their path — and no link below closes it.
pub fn organisation_open(answer: Option<&Value>) -> bool {
  let Some(answer) = answer else { return false };
  let platform_says = answer["layers"]
    .as_array()
    .into_iter()
    .flatten()
    .any(|layer| layer["link"] == "platform" && layer["value"] == true);

  platform_says && chain::flag(Some(answer), false)
}

/// The units of a resolved subject's path, the nearest first.
pub fn path_units(answer: Option<&Value>) -> Vec<i64> {
  let mut units: Vec<i64> = answer
    .and_then(|answer| answer["path"].as_array())
    .into_iter()
    .flatten()
    .filter_map(|link| link.as_str()?.strip_prefix("unit:")?.parse().ok())
    .collect();

  units.reverse();
  units
}

/// The units whose own supply a person's run may take, where the order names organisation supply: the units of their
/// path, the nearest first; none where it does not.
pub async fn units_for(ground: &Ground, account: i64, order: &[String]) -> Vec<i64> {
  if !order.iter().any(|source| source == organisation_word()) {
    return Vec::new();
  }

  path_for(ground, account).await
}

/// The units of a person's path, the nearest first, as the delegation chain answers them for them now; where the
/// account service does not answer, none, so no unit's grant stands on a path not read now. The supply walk takes
/// its units from this reading.
pub async fn path_for(ground: &Ground, account: i64) -> Vec<i64> {
  path_read(ground, account).await.unwrap_or_else(|why| {
    eprintln!("agency: the path of account {account} was not read: {why}");
    Vec::new()
  })
}

/// The units of a person's path, as `path_for` reads them, or why the account service did not answer them: the
/// declarations standing for the person ask for the path itself, and a narrowing of theirs is never read off a path
/// left unread.
pub async fn path_read(ground: &Ground, account: i64) -> Result<Vec<i64>, String> {
  let service = crate::apps::service(ground);

  chain::resolve(&service, &ORGANISATION.sources.organisation_kind, Subject::Person(account))
    .await
    .map(|answer| path_units(answer.as_ref()))
}

/// The units of a unit's path, itself first and the outermost last, as the delegation chain answers them for it now;
/// where the account service does not answer, the unit alone.
pub async fn unit_path(ground: &Ground, unit: i64) -> Vec<i64> {
  let service = crate::apps::service(ground);
  let mut units =
    match chain::resolve(&service, &ORGANISATION.sources.organisation_kind, Subject::Unit(unit)).await {
      Ok(answer) => path_units(answer.as_ref()),
      Err(why) => {
        eprintln!("agency: the path of unit {unit} was not read: {why}");
        Vec::new()
      }
    };

  if units.first() != Some(&unit) {
    units.retain(|one| *one != unit);
    units.insert(0, unit);
  }

  units
}
