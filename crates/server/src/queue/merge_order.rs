//! The set merge order of live items (docs/worker-slots.md, 「An item's workspace」): what each item's
//! `merge-after` label names, and which of two items merges after the other, read from those labels and from the
//! branches stacked on one another.

use std::collections::{BTreeMap, BTreeSet};

use super::orderer::JobService;

/// The label of an item naming what its merge waits for.
pub const LABEL: &str = "merge-after";

const RELEASE: &str = "release";

/// One part of a `merge-after` label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
  /// That item's change merged.
  Item(i64),
  /// The supervisor taking the label off.
  Release,
  /// Words that name no condition.
  Unreadable(String),
}

/// The parts a label holds; a label with none is one that names no condition.
pub fn parts(label: &str) -> Vec<Part> {
  let parts: Vec<Part> =
    label.split(',').map(str::trim).filter(|word| !word.is_empty()).map(part).collect();

  match parts.is_empty() {
    true => vec![Part::Unreadable(format!("\"{label}\""))],
    false => parts,
  }
}

fn part(word: &str) -> Part {
  if word == RELEASE {
    return Part::Release;
  }

  word
    .strip_prefix('#')
    .filter(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
    .and_then(|number| number.parse().ok())
    .filter(|number| *number > 0)
    .map_or_else(|| Part::Unreadable(word.to_owned()), Part::Item)
}

/// The items each of `items` waits for, as its label names them, read from the job service at once. None where the
/// deployment names no job service.
pub async fn waits(
  vars: &BTreeMap<String, String>,
  items: &BTreeSet<i64>,
) -> Result<BTreeMap<i64, BTreeSet<i64>>, String> {
  let Some(service) = JobService::of(vars) else { return Ok(BTreeMap::new()) };
  let ids = items.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
  let read = service.every_page("/items", &[("ids", &ids)]).await?;

  Ok(
    read
      .iter()
      .filter_map(|item| {
        let named = parts(item["labels"][LABEL].as_str()?).into_iter().filter_map(|part| match part {
          Part::Item(other) => Some(other),
          Part::Release | Part::Unreadable(_) => None,
        });

        Some((item["id"].as_i64()?, named.collect()))
      })
      .collect(),
  )
}

/// Which of two items merges after the other: an item merges after those it `waits` for and the one its branch is
/// `stacked` on, followed through the items between them. None where neither or each waits for the other.
pub fn later(
  waits: &BTreeMap<i64, BTreeSet<i64>>,
  stacked: &BTreeMap<i64, i64>,
  [one, two]: [i64; 2],
) -> Option<i64> {
  let after = |from: i64, to: i64| {
    let mut seen = BTreeSet::new();
    let mut next = vec![from];

    while let Some(item) = next.pop() {
      for under in waits.get(&item).into_iter().flatten().chain(stacked.get(&item)) {
        if *under == to {
          return true;
        }

        if seen.insert(*under) {
          next.push(*under);
        }
      }
    }

    false
  };

  match (after(one, two), after(two, one)) {
    (true, false) => Some(one),
    (false, true) => Some(two),
    _ => None,
  }
}
