//! The orderer of an item (docs/agent-control.md, 「An item's change is told to its orderer」): its own room,
//! else its parent's up the chain — the `raisedBy` field before the `raised-by` label — else the owner's
//! private room, where the chain reaches no room, a parent the job service no longer holds, an item already
//! passed or the policy's depth, with the supervisor whose voice a notice of it takes.

use agency_server::outbox::Receiver;
use agency_server::queue::orderer::{
  JobService, Orderer, ordered_by_of, orderer_of_job, parent_of, room_of,
};
use agency_server::supervisors;
use policy::job_notices::JOB_NOTICES;
use serde_json::json;
use tool_call::account_service::{AccountService, Mode};

use crate::support::peers::{item, stand};
use crate::support::rows::supervisor;

#[test]
fn the_field_names_the_parent_before_the_label() {
  assert_eq!(parent_of(&json!({ "raisedBy": 7, "labels": { "raised-by": "8" } })), Some(7));
  assert_eq!(parent_of(&json!({ "raisedBy": null, "labels": { "raised-by": "#8" } })), Some(8));
  assert_eq!(parent_of(&json!({ "labels": { "raised-by": 9 } })), Some(9));
  assert_eq!(parent_of(&json!({ "raisedBy": 0 })), None);
  assert_eq!(room_of(&json!({ "roomId": 5, "scope": "-7" })), Some(5));
  assert_eq!(room_of(&json!({ "scope": "-7" })), Some(-7));
  assert_eq!(room_of(&json!({ "scope": "" })), None);
  assert_eq!(
    ordered_by_of(&json!({ "labels": { "ordered-by": "supervisor-a" } })),
    Some("supervisor-a".to_owned()),
    "the supervisor the label names"
  );
  assert_eq!(
    ordered_by_of(&json!({ "labels": { "ordered-by": "  " } })),
    None,
    "a blank name names none"
  );
  assert_eq!(ordered_by_of(&json!({ "labels": {} })), None, "an item filed without the label");
  assert_eq!(ordered_by_of(&json!({})), None, "an item with no labels at all");
}

#[tokio::test]
async fn the_orderer_is_found_up_the_chain_or_is_the_owner_s_private_room() {
  let (peers, vars) = stand().await;
  let service = JobService::of(&vars).unwrap();

  {
    let mut held = peers.lock().unwrap();

    // 1 asked in a room by its requester and ordered by a supervisor; 2 raised by 1 through the field, its
    // label naming 9, which names a room of its own; 3 raised by 2 through the label; 4 and 5 raise each
    // other; 6's parent is gone.
    held.items.insert(
      1,
      item(
        1,
        "done",
        json!({
          "scope": "-100",
          "requesterName": "agent-a",
          "labels": { "ordered-by": "supervisor-a" },
        }),
      ),
    );
    held
      .items
      .insert(2, item(2, "done", json!({ "raisedBy": 1, "labels": { "raised-by": "9" } })));
    held.items.insert(9, item(9, "done", json!({ "scope": "-900" })));
    held.items.insert(3, item(3, "done", json!({ "labels": { "raised-by": "2" } })));
    held.items.insert(4, item(4, "done", json!({ "raisedBy": 5 })));
    held.items.insert(5, item(5, "done", json!({ "raisedBy": 4 })));
  }

  let own = service.orderer_of(&json!({ "id": 10, "scope": "-50" })).await.unwrap();
  let parent = service.orderer_of(&json!({ "id": 11, "raisedBy": 1 })).await.unwrap();
  let grandparent = service.orderer_of(&json!({ "id": 12, "raisedBy": 3 })).await.unwrap();
  let field_first = service.orderer_of(&json!({ "id": 13, "raisedBy": 2 })).await.unwrap();
  let cycle = service.orderer_of(&json!({ "id": 14, "raisedBy": 4 })).await.unwrap();
  let gone = service
    .orderer_of(&json!({
      "id": 15,
      "raisedBy": 6,
      "requesterName": "agent-b",
      "labels": { "ordered-by": "supervisor-b" },
    }))
    .await
    .unwrap();
  let none = service.orderer_of(&json!({ "id": 16 })).await.unwrap();

  assert_eq!(own.room, Some(-50), "its own room");
  assert_eq!(own.ordered_by, None, "an item naming no supervisor is spoken by the room");
  assert_eq!(
    parent,
    Orderer {
      room: Some(-100),
      requester: Some("agent-a".to_owned()),
      ordered_by: Some("supervisor-a".to_owned()),
      scope_room: false,
    },
    "its parent's room, its requester and the supervisor that ordered it"
  );
  assert_eq!(grandparent.room, Some(-100), "its grandparent's, up the chain");
  assert_eq!(field_first.room, Some(-100), "the raisedBy field, not the label");
  assert_eq!(cycle.room, None, "a chain going round ends in the owner's private room");
  assert_eq!(
    gone,
    Orderer {
      room: None,
      requester: Some("agent-b".to_owned()),
      ordered_by: Some("supervisor-b".to_owned()),
      scope_room: false,
    },
    "a parent the job service answers 404 for: the item's own requester and ordering supervisor"
  );
  assert_eq!(none, Orderer::default(), "no room and no parent");

  let (missing, orderer) = service.orderer_of_id(99).await.unwrap();

  assert_eq!((missing, orderer), (None, Orderer::default()), "an item the service no longer holds");
}

#[tokio::test]
async fn a_room_bound_to_the_item_s_scope_is_marked_as_such() {
  let (peers, vars) = stand().await;
  let service = JobService::of(&vars).unwrap();
  let bound = json!({ "scope": "project:x", "roomId": -200 });

  peers.lock().unwrap().items.insert(1, item(1, "done", bound));

  let own = service
    .orderer_of(&json!({ "id": 10, "scope": "project:x", "roomId": -200 }))
    .await
    .unwrap();
  let parent = service.orderer_of(&json!({ "id": 11, "raisedBy": 1 })).await.unwrap();
  let numbered = service.orderer_of(&json!({ "id": 12, "scope": "-50" })).await.unwrap();
  let job = orderer_of_job(&vars, &json!({ "id": 5, "itemId": 1, "roomId": -300 })).await;
  let launched = orderer_of_job(&vars, &json!({ "id": 6, "itemId": 99, "roomId": -300 })).await;

  let placed = json!({ "scope": "project:x", "roomId": -200, "labels": { "asked-in": "-400" } });
  let unseen = json!({ "scope": "project:x", "roomId": -200, "labels": { "told-in": "-400" } });
  let asked = service.orderer_of(&placed).await.unwrap();
  let told = service.orderer_of(&unseen).await.unwrap();

  peers.lock().unwrap().items.insert(2, item(2, "done", placed));
  peers.lock().unwrap().items.insert(3, item(3, "done", unseen));

  let asked_job = orderer_of_job(&vars, &json!({ "id": 7, "itemId": 2, "roomId": -300 })).await;
  let told_job = orderer_of_job(&vars, &json!({ "id": 8, "itemId": 3, "roomId": -300 })).await;

  peers.lock().unwrap().items.insert(4, item(4, "done", json!({})));

  let roomless = orderer_of_job(&vars, &json!({ "id": 9, "itemId": 4, "roomId": -300 })).await;

  assert_eq!(
    (asked.room, asked.scope_room),
    (Some(-200), true),
    "its own room, wherever it was asked"
  );
  assert_eq!((asked_job.room, asked_job.scope_room), (Some(-200), true), "its job's end too");
  assert_eq!((told.room, told.scope_room), (Some(-400), false), "the room it is to be told in");
  assert_eq!((told_job.room, told_job.scope_room), (Some(-400), false), "its job's end too");
  assert_eq!((own.room, own.scope_room), (Some(-200), true), "its own bound room");
  assert_eq!((parent.room, parent.scope_room), (Some(-200), true), "its parent's bound room");
  assert_eq!(
    (numbered.room, numbered.scope_room),
    (Some(-50), false),
    "a scope that is a room number"
  );
  assert_eq!(
    (job.room, job.scope_room),
    (Some(-200), true),
    "a job's item's bound room over its launch"
  );
  assert_eq!(
    (launched.room, launched.scope_room),
    (Some(-300), false),
    "the room a job was launched for"
  );
  assert_eq!(roomless.room, None, "an item of no room is not told where its job was launched");
}

#[tokio::test]
async fn a_job_whose_item_was_not_read_keeps_the_supervisor_that_ordered_it() {
  let (peers, vars) = stand().await;
  let job = json!({ "id": 5, "itemId": 1, "roomId": -300, "orderedBy": "supervisor-a" });

  let missing = orderer_of_job(&vars, &job).await;

  peers.lock().unwrap().failing.insert("/items/1".to_owned());

  let unread = orderer_of_job(&vars, &job).await;

  for orderer in [missing, unread] {
    assert_eq!((orderer.room, orderer.ordered_by.as_deref()), (Some(-300), Some("supervisor-a")));
  }
}

#[tokio::test]
async fn a_job_s_orderer_stands_in_only_where_its_item_names_none() {
  let (peers, vars) = stand().await;

  {
    let mut held = peers.lock().unwrap();

    held
      .items
      .insert(1, item(1, "done", json!({ "roomId": -200, "requesterName": "agent-a" })));
    held.items.insert(
      2,
      item(2, "done", json!({ "roomId": -200, "labels": { "ordered-by": "supervisor-b" } })),
    );
  }

  let job = |item: i64| json!({ "id": 5, "itemId": item, "roomId": -300, "orderedBy": "supervisor-a" });
  let unnamed = orderer_of_job(&vars, &job(1)).await;
  let labelled = orderer_of_job(&vars, &job(2)).await;

  assert_eq!((unnamed.room, unnamed.ordered_by.as_deref()), (Some(-200), Some("supervisor-a")));
  assert_eq!((labelled.room, labelled.ordered_by.as_deref()), (Some(-200), Some("supervisor-b")));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_s_supervisor_is_the_named_one_only_where_it_is_that_account_s() {
  let scratch = crate::support::scratch::Scratch::new().await;
  let db = scratch.db();

  supervisor(db, "aaa", &[("owner_account", 7i64.into()), ("bound_room_id", (-5i64).into())]).await;
  supervisor(db, "beta", &[("owner_account", 7i64.into())]).await;
  supervisor(db, "room-voice", &[("owner_account", 7i64.into()), ("bound_room_id", (-6i64).into())]).await;
  supervisor(db, "other", &[("owner_account", 8i64.into())]).await;

  let of = async |account, name| {
    supervisors::of_account(db, account, name)
      .await
      .unwrap()
      .map(|supervisor| supervisor.name)
  };

  assert_eq!(of(7, Some("room-voice")).await.as_deref(), Some("room-voice"), "its own, of one room");
  assert_eq!(of(7, Some("other")).await.as_deref(), Some("beta"), "another account's is never taken");
  assert_eq!(of(9, Some("other")).await, None, "an account with no supervisor");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_is_told_in_its_private_room_by_its_first_supervisor() {
  let scratch = crate::support::scratch::Scratch::new().await;
  let (peers, vars) = stand().await;
  let receiver = Receiver::of(&vars).unwrap();
  let db = scratch.db();

  supervisor(db, "beta", &[("owner_account", 7i64.into())]).await;
  supervisor(db, "alpha", &[("owner_account", 7i64.into())]).await;
  // First by name, but of one room: never the account's voice.
  supervisor(db, "aaa", &[("owner_account", 7i64.into()), ("bound_room_id", (-5i64).into())]).await;
  peers.lock().unwrap().private_rooms.extend([(7, -700), (8, -800)]);

  let seven = Orderer::of_account(db, &receiver, 7).await.unwrap().unwrap();

  assert_eq!((seven.room, seven.ordered_by.as_deref()), (Some(-700), Some("alpha")));
  assert_eq!(Orderer::of_account(db, &receiver, 8).await, Ok(None), "no supervisor");
  assert_eq!(Orderer::of_account(db, &receiver, 9).await, Ok(None), "no private room");
}

#[tokio::test]
async fn a_project_is_told_in_its_room_by_that_room_s_voice() {
  let (peers, vars) = stand().await;
  let receiver = Receiver::of(&vars).unwrap();
  let service = AccountService {
    address: vars["BMO_RECEIVER_URL"].clone(),
    token: "web-token".to_owned(),
    key: None,
    mode: Mode::Console,
  };
  let told = async |place| Orderer::of_project(&service, &receiver, place, 7).await;

  {
    let mut held = peers.lock().unwrap();

    held.owners.insert("project:3".to_owned(), json!({ "room": "-300", "archived": false }));
    held.owners.insert("project:4".to_owned(), json!({ "room": "-400", "archived": true }));
    held.voices.insert(-300, "project-voice".to_owned());
  }

  let open = told("project-3").await.unwrap().unwrap();

  assert_eq!(
    (open.room, open.ordered_by.as_deref(), open.scope_room),
    (Some(-300), Some("project-voice"), true)
  );
  assert_eq!(told("project-4").await, Ok(None), "an archived project");
  assert_eq!(told("project-5").await, Ok(None), "a project with no record");

  peers.lock().unwrap().failing.insert("/owners/project:3".to_owned());

  assert!(told("project-3").await.is_err(), "the account service was not read");
}

#[tokio::test]
async fn a_chain_deeper_than_the_policy_s_depth_ends_in_the_owner_s_private_room() {
  let (peers, vars) = stand().await;
  let service = JobService::of(&vars).unwrap();
  let depth = JOB_NOTICES.orderer_depth as i64;

  {
    let mut held = peers.lock().unwrap();

    // 1 holds the room; 2 .. depth + 2 each raised by the one before.
    held.items.insert(1, item(1, "done", json!({ "scope": "-100" })));

    for id in 2..=depth + 2 {
      held.items.insert(id, item(id, "done", json!({ "raisedBy": id - 1 })));
    }
  }

  let within = service.orderer_of(&json!({ "id": 1000, "raisedBy": depth })).await.unwrap();
  let beyond = service.orderer_of(&json!({ "id": 1001, "raisedBy": depth + 2 })).await.unwrap();

  assert_eq!(within.room, Some(-100), "{depth} items up is within the depth");
  assert_eq!(beyond.room, None, "deeper than the depth");

  let reads = peers
    .lock()
    .unwrap()
    .calls
    .iter()
    .filter(|call| call.path.starts_with("/items/"))
    .count();

  assert_eq!(reads as i64, depth + depth, "the deeper chain stops after the depth's reads");
}

#[tokio::test]
async fn every_page_of_a_list_is_gathered_in_order() {
  use axum::extract::Query;
  use std::collections::HashMap;

  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let app = axum::Router::new().route(
    "/items",
    axum::routing::get(|Query(query): Query<HashMap<String, String>>| async move {
      let after: i64 = query.get("after").and_then(|after| after.parse().ok()).unwrap_or(0);
      let upto = (after + 2).min(5);
      let items: Vec<_> = (after + 1..=upto).map(|id| json!({ "id": id })).collect();

      axum::Json(json!({ "items": items, "more": upto < 5 }))
    }),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let vars = [
    ("BMO_JOB_URL".to_owned(), address),
    ("BMO_JOB_TOKEN".to_owned(), "job-token".to_owned()),
    ("BMO_JOB_CHAT_TOKEN".to_owned(), "supervisors-token".to_owned()),
  ]
  .into();
  let service = JobService::of(&vars).unwrap();
  let ids: Vec<i64> = service
    .every_page("/items", &[])
    .await
    .unwrap()
    .iter()
    .map(|item| item["id"].as_i64().unwrap())
    .collect();

  assert_eq!(ids, vec![1, 2, 3, 4, 5]);
}
