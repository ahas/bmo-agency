//! The step an idle agent's notice recommends and its decision (docs/agent-control.md, 「A notice's recommendation is
//! answered with a decision」): one open row an item and an agent, a decision or a launch writing its outcome, one
//! past its due time counted as ignored and one no longer recommended lapsed, and the counts by outcome.

use std::collections::BTreeSet;

use agency_server::queue::recommendations::{decided, launched, open_for, summary, swept, told};

use crate::support::scratch::Scratch;

#[tokio::test]
async fn a_recommendation_is_decided_launched_ignored_or_lapsed_and_counted() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  told(db, 1, "coder-a", Some(-5), 1_000, 600).await.unwrap();
  told(db, 1, "coder-a", Some(-5), 1_200, 600).await.unwrap();
  assert_eq!(
    open_for(db, 1).await.unwrap().unwrap()["toldAt"],
    1_000,
    "one open row stands for the pair"
  );

  let row = decided(db, 1, "defer", None, Some("bmo"), Some("waits for the owner"), 1_100)
    .await
    .unwrap()
    .unwrap();

  assert_eq!(
    (row["outcome"].as_str(), row["decidedAgent"].as_str()),
    (Some("defer"), Some("coder-a"))
  );
  assert!(open_for(db, 1).await.unwrap().is_none());

  told(db, 2, "coder-a", None, 2_000, 600).await.unwrap();
  launched(db, 2, Some("coder-b"), Some("bmo"), 2_100).await.unwrap();
  told(db, 3, "coder-a", None, 3_000, 600).await.unwrap();
  told(db, 4, "coder-b", None, 3_200, 600).await.unwrap();

  let standing = BTreeSet::from([(3, "coder-a".to_owned())]);

  assert_eq!(
    swept(db, &standing, 3_700).await.unwrap(),
    1,
    "the one still recommended is past its due time"
  );

  let counted = summary(db, 0, 10).await.unwrap();

  assert_eq!(counted["counts"]["defer"], 1);
  assert_eq!(counted["counts"]["other"], 1, "launched on another agent");
  assert_eq!(counted["counts"]["ignored"], 1);
  assert_eq!(counted["counts"]["lapsed"], 1, "no longer recommended");
  assert_eq!(counted["counts"]["open"], 0);
  assert_eq!(counted["rows"][0]["item"], 4, "newest first");
}
