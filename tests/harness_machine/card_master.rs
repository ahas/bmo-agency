//! The master of cards as agency reads it (docs/harness-machine.md, 「The master of cards」): a service's standing instances and whether a node of its
//! placement is open.

use harness_machine::card_master::{Demand, standing_in};
use serde_json::json;

fn picture(cards: serde_json::Value) -> serde_json::Value {
  json!({
    "tiers": [{ "name": "bench", "tier": 1 }, { "name": "arena", "tier": 2 }],
    "services": [{
      "serviceName": "arena", "tier": 2, "nodeNames": ["n3", "n4"],
      "instances": [
        { "nodeName": "n3", "address": "http://[::1]:9/v1/chat/completions", "keyFile": "/keys/n3.key", "demands": 1 },
        { "nodeName": "n4", "demands": 0 },
      ],
    }],
    "nodes": [
      { "name": "n3", "link": { "state": "connected" }, "cards": [cards] },
      { "name": "n4", "link": { "state": "lost" }, "cards": [{ "queue": [] }] },
    ],
  })
}

#[test]
fn a_service_is_open_while_a_node_of_its_placement_is_held_by_no_claim_and_no_lower_tier() {
  let open = standing_in(&picture(json!({ "queue": [{ "serviceName": "arena" }] })), "arena").unwrap();

  assert!(open.open);
  assert_eq!(open.instances.len(), 1, "an instance naming no address is no instance callers reach");
  assert_eq!(open.instances[0].node_name, "n3");
  assert_eq!(open.instances[0].key_file.as_deref(), Some("/keys/n3.key"));

  for held in [
    json!({ "claim": { "claimantName": "trainer" }, "queue": [] }),
    json!({ "turn": { "serviceName": "bench" }, "queue": [] }),
    json!({ "queue": [{ "serviceName": "bench" }] }),
  ] {
    assert!(!standing_in(&picture(held.clone()), "arena").unwrap().open, "{held}");
  }

  assert_eq!(standing_in(&picture(json!({})), "arena-coder"), None);
}

#[test]
fn a_demand_holds_its_card_only_while_granted_and_untaken() {
  let read = |value: serde_json::Value| serde_json::from_value::<Demand>(value).unwrap();
  let card = json!([{ "nodeName": "n3", "address": "http://[::1]:9/v1/chat/completions" }]);

  assert_eq!(
    read(json!({ "id": 1, "serviceName": "arena", "cards": card, "state": "granted" }))
      .card()
      .map(|c| c.node_name.as_str()),
    Some("n3")
  );

  let taken =
    read(json!({ "id": 1, "serviceName": "arena", "cards": card, "state": "granted", "taken": "bench" }));

  assert!(taken.card().is_none());
  assert_eq!(taken.waiting_on().as_deref(), Some("The card was taken by bench."));
  assert!(read(json!({ "id": 1, "serviceName": "arena", "state": "lent" })).lent());
}
