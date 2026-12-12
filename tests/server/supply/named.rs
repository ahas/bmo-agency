//! A road naming one credential (docs/supply.md, 「A road naming a credential」): a person's run on a road naming a
//! key of their own goes out on their own supply and on that key alone, sent under the key's own member name, and
//! never on another source; where the person's order does not hold the key's source, the run takes none, saying
//! which credential and which source.

use agency_server::supply::{Choice, Source, choose, personal_member};
use policy::fill_marks;
use policy::supply::SUPPLY;
use serde_json::json;

use agency_server::supply::Asked;

use super::{Consumer, PERSON, asked};
use crate::support::grounds::ground_on;
use crate::support::scratch::Scratch;

// The id of a key of the person's own for a road.
async fn own_key(scratch: &Scratch, road: &str, secret: &str) -> i64 {
  store::one(
    scratch.db(),
    r#"INSERT INTO "personal_supply" ("owner_account", "road", "secret", "place", "added_at")
       VALUES ($1, $2, $3, 1, 0) RETURNING "id""#,
    vec![PERSON.into(), road.into(), secret.into()],
  )
  .await
  .unwrap()
  .unwrap()
  .try_get("", "id")
  .unwrap()
}

fn naming(reference: &'static str) -> Asked<'static> {
  Asked {
    credential: Some(reference),
    ..asked(Some(PERSON), "deepseek")
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_naming_a_persons_own_key_goes_out_on_their_own_supply_under_that_key_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  crate::support::grounds::standalone(&home.path().join("data"));
  let ground = ground_on(scratch.db().clone(), home.path());
  let consumer = Consumer::stand().await;

  own_key(&scratch, "deepseek", "first").await;
  let second = own_key(&scratch, "deepseek", "second").await;
  let reference: &'static str = Box::leak(format!("key:{second}").into_boxed_str());

  consumer.register(&ground);
  consumer.answers("order", json!({ "sources": ["plan", "personal"] }));

  let Choice::Go(chosen) = choose(&ground, &naming(reference)).await.unwrap() else {
    panic!("the run was due to go out on the named key");
  };
  let machine = harness_providers::Machine::of_process(home.path().join("data"));

  assert_eq!(
    (&chosen.source, chosen.order.as_slice(), chosen.key),
    (&Source::Personal, ["personal".to_owned()].as_slice(), Some(second)),
    "the word the order names first is passed over: the road names the person's own key"
  );
  assert_eq!(
    personal_member(Some(&chosen), &machine, "flash"),
    Some(format!("flash@k{second}")),
    "the run is sent under the named key's own member, never under the person's first key"
  );
  assert_eq!(consumer.ops(), ["order"], "nothing is reserved");
  consumer.down().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_naming_a_key_whose_source_the_order_does_not_hold_takes_no_run() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  crate::support::grounds::standalone(&home.path().join("data"));
  let ground = ground_on(scratch.db().clone(), home.path());
  let consumer = Consumer::stand().await;
  let id = own_key(&scratch, "deepseek", "mine").await;
  let reference: &'static str = Box::leak(format!("key:{id}").into_boxed_str());

  consumer.register(&ground);
  // The person's organisation keeps them off their own accounts: the order names no source of theirs.
  consumer.answers("order", json!({ "sources": ["plan"] }));

  let Choice::Closed(closed) = choose(&ground, &naming(reference)).await.unwrap() else {
    panic!("a key of a source the order does not hold carries no run");
  };

  assert_eq!(closed.source, "personal");
  assert_eq!(
    closed.reason,
    fill_marks(&SUPPLY.words.credential_closed, &[("credential", reference), ("source", "personal")])
  );
  assert_eq!(consumer.ops(), ["order"], "nothing else stands in for the named key");
  consumer.down().await;
}
