//! Whether overruns are watched and the time each kind may take (docs/api.md, 「settings」): two settings rows,
//! read from the store at each use, the policy's standing where a row says nothing that can be read.

use std::collections::{BTreeMap, BTreeSet};

use policy::overruns::OVERRUNS;
use sea_orm::ConnectionTrait;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::queue::settings;

pub const WATCH_ROW: &str = "overrun_watch";
pub const LIMITS_ROW: &str = "overrun_limits";

/// The words refusing a value the limits do not take.
pub const LIMITS_REFUSAL: &str = "The overrun limits are a list naming each kind once, its minutes and each \
   repository's minutes whole numbers of at least 1, or null for the policy's.";

/// What a repository's name may start with and is compared without.
const REPOSITORY_PREFIX: &str = "bmo-";

fn bare(repository: &str) -> &str {
  repository.strip_prefix(REPOSITORY_PREFIX).unwrap_or(repository)
}

pub async fn watch(db: &impl ConnectionTrait) -> bool {
  match settings::get(db, WATCH_ROW).await.ok().flatten().as_deref() {
    Some("true") => true,
    Some("false") => false,
    _ => OVERRUNS.watch,
  }
}

// What the owner says of one kind.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct KindLimit {
  kind: String,
  #[serde(default)]
  minutes: Option<u64>,
  #[serde(default)]
  repositories: BTreeMap<String, u64>,
  // Answered by a read, so a caller may hand a read list back.
  #[serde(default, rename = "defaultMinutes", skip_serializing)]
  _default_minutes: Option<IgnoredAny>,
}

impl KindLimit {
  fn takes(&self) -> bool {
    let mut names = BTreeSet::new();

    OVERRUNS.kind(&self.kind).is_some()
      && self.minutes != Some(0)
      && self.repositories.iter().all(|(repository, minutes)| {
        *minutes > 0 && !bare(repository).is_empty() && names.insert(bare(repository))
      })
  }
}

/// The limits the owner set, over the policy's.
#[derive(Default)]
pub struct Limits(Vec<KindLimit>);

impl Limits {
  /// The limits a written value names, none where the value is not one the setting takes.
  pub fn read_from(value: &Value) -> Option<Limits> {
    let listed = Vec::<KindLimit>::deserialize(value).ok()?;
    let mut kinds = BTreeSet::new();
    let takes = listed.iter().all(|limit| limit.takes() && kinds.insert(limit.kind.as_str()));

    takes.then_some(Limits(listed))
  }

  pub async fn in_force(db: &impl ConnectionTrait) -> Limits {
    let held = settings::get(db, LIMITS_ROW).await.ok().flatten();

    held.map(|text| Limits::stored(&text)).unwrap_or_default()
  }

  /// The limits a stored row holds, a kind the policy no longer names left out; none where it cannot be read.
  pub fn stored(text: &str) -> Limits {
    let mut listed: Vec<Value> = serde_json::from_str(text).unwrap_or_default();

    listed.retain(|limit| limit["kind"].as_str().is_some_and(|kind| OVERRUNS.kind(kind).is_some()));

    Limits::read_from(&Value::Array(listed)).unwrap_or_default()
  }

  /// The minutes a kind may take on a repository: the repository's, else the kind's, else the policy's; none
  /// for a kind the policy does not name.
  pub fn minutes(&self, kind: &str, repository: Option<&str>) -> Option<u64> {
    let default = OVERRUNS.kind(kind)?.minutes;
    let Some(limit) = self.0.iter().find(|limit| limit.kind == kind) else {
      return Some(default);
    };
    let own = repository.and_then(|asked| {
      limit
        .repositories
        .iter()
        .find(|(named, _)| bare(named) == bare(asked))
        .map(|(_, minutes)| *minutes)
    });

    Some(own.or(limit.minutes).unwrap_or(default))
  }

  /// Every kind of the policy in its order, with its default and what the owner set.
  pub fn view(&self) -> Value {
    OVERRUNS
      .kinds
      .iter()
      .map(|kind| {
        let limit = self.0.iter().find(|limit| limit.kind == kind.name);

        json!({
          "kind": kind.name,
          "defaultMinutes": kind.minutes,
          "minutes": limit.and_then(|limit| limit.minutes),
          "repositories": limit.map(|limit| limit.repositories.clone()).unwrap_or_default(),
        })
      })
      .collect()
  }

  /// The limits written as the row, replacing what it held.
  pub async fn write(&self, db: &impl ConnectionTrait) -> Result<(), String> {
    let text = serde_json::to_string(&self.0).map_err(|why| why.to_string())?;

    settings::set(db, LIMITS_ROW, &text).await.map_err(|why| why.detail)
  }
}
