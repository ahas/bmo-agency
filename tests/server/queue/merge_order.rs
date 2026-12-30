//! Which of two live items merges after the other (docs/worker-slots.md, 「An item's workspace」).

use std::collections::{BTreeMap, BTreeSet};

use agency_server::queue::merge_order::{later, waits};
use serde_json::json;

use crate::support::peers::{item, stand};

fn order(of: &[(i64, &[i64])]) -> BTreeMap<i64, BTreeSet<i64>> {
  of.iter().map(|(item, waits)| (*item, waits.iter().copied().collect())).collect()
}

#[test]
fn a_wait_named_directly_or_through_a_third_item_sets_the_order_and_a_mutual_one_none() {
  let stacked = BTreeMap::new();

  assert_eq!(later(&order(&[(1, &[2])]), &stacked, [1, 2]), Some(1));
  assert_eq!(later(&order(&[(2, &[3]), (3, &[1])]), &stacked, [1, 2]), Some(2));
  assert_eq!(later(&order(&[(2, &[3])]), &[(3, 1)].into(), [1, 2]), Some(2));
  assert_eq!(later(&order(&[(1, &[2]), (2, &[1])]), &stacked, [1, 2]), None);
}

#[tokio::test]
async fn release_and_unreadable_words_of_a_label_name_no_item_to_wait_for() {
  let (peers, vars) = stand().await;

  for (id, label) in [(1, "release"), (2, "after the other one"), (3, "#1, release, soon")] {
    let labelled = item(id, "open", json!({ "labels": { "merge-after": label } }));

    peers.lock().unwrap().items.insert(id, labelled);
  }

  let read = waits(&vars, &[1, 2, 3].into()).await.unwrap();

  assert_eq!(read, order(&[(1, &[]), (2, &[]), (3, &[1])]));
}
