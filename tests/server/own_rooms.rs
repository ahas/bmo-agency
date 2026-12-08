//! A room with a program of its own (docs/supervisors.md, 「A room with a program of its own」): its session id
//! names the room apart from the supervisor's main sessions, its place is keyed apart from the main one and
//! holds a lock of its own, and a room that moves between the two marks its session row and stands where it
//! moved to.

use std::collections::HashMap;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::herdr_backend::{id_of, scope_of};
use agency_server::places::Ground;
use agency_server::places::locks::{agent_lock_path, try_hold};
use agency_server::supervisor_turn::own_rooms::{
  Lane, held_rooms, mark, moved_to, place_key, place_named, places_of, room_place, supervisor_of,
};
use agency_server::supervisor_turn::sessions::open_generation;
use agent_session::{Scope, SessionId};

use crate::support::scratch::Scratch;

fn ground(scratch: &Scratch, data: &std::path::Path) -> Ground {
  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let machine = harness_providers::Machine::with_env(
    [
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("HOME".to_owned(), data.to_string_lossy().into_owned()),
    ],
    data.to_path_buf(),
  );

  Ground::new(&service, &machine, None)
}

#[test]
fn a_rooms_own_session_reads_back_as_its_own_scope_and_a_plain_room_does_not() {
  let own = id_of("supervisor-a", &Scope::OwnRoom("7".into())).unwrap();

  assert_eq!(own, SessionId("supervisor-a@own-7".into()));
  assert_eq!(scope_of(&own), ("supervisor-a".to_owned(), Scope::OwnRoom("7".into())));
  assert_eq!(
    scope_of(&SessionId("supervisor-a@-1001".into())),
    ("supervisor-a".to_owned(), Scope::Room("-1001".into()))
  );
}

#[test]
fn a_rooms_own_place_names_its_supervisor_and_room_and_no_other_name_reads_as_one() {
  let key = place_key("supervisor-a", "-1001");

  assert_eq!(key, "own--1001_supervisor-a");
  assert_eq!(place_named(&key), Some(("supervisor-a", "-1001")));
  assert_eq!(supervisor_of(&key), "supervisor-a");
  assert_eq!(supervisor_of("supervisor-a"), "supervisor-a");

  for other in ["supervisor-a", "own-7", "checkout_own-7_a", "own-x_supervisor-a"] {
    assert_eq!(place_named(other), None, "{other}");
  }
}

// Two programs of one supervisor stand at once: the room's own place keeps a lock of its own, so a turn holding
// the main program's lock never holds a turn of that room, and the supervisor's places are listed from disk.
#[test]
fn a_rooms_own_program_takes_a_lock_the_main_program_does_not_hold() {
  let data = tempfile::tempdir().unwrap();
  let own = place_key("supervisor-a", "7");
  let main_held = try_hold(&agent_lock_path(data.path(), "supervisor-a")).expect("the main lock is free");

  assert!(try_hold(&agent_lock_path(data.path(), &own)).is_some());
  assert!(try_hold(&agent_lock_path(data.path(), "supervisor-a")).is_none());
  drop(main_held);

  let places = agency_server::lines::place::places_dir(data.path());

  for name in [own.as_str(), "supervisor-b", &place_key("supervisor-b", "8")] {
    std::fs::create_dir_all(places.join(name)).unwrap();
  }

  assert_eq!(places_of(data.path(), "supervisor-a"), vec!["supervisor-a".to_owned(), own]);
}

#[tokio::test]
async fn a_room_that_comes_to_keep_a_program_of_its_own_is_marked_and_stands_in_its_own_place() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, data.path());
  let db = scratch.db();

  // A room with no session yet stands where its turn says and marks nothing.
  assert_eq!(moved_to(&ground, "supervisor-a", 7, true).await, place_key("supervisor-a", "7"));
  assert_eq!(room_place(db, "supervisor-a", 7).await.unwrap(), "supervisor-a");

  open_generation(db, "supervisor-a", 7).await.unwrap();
  mark(db, "supervisor-a", 7, true).await.unwrap();
  assert_eq!(room_place(db, "supervisor-a", 7).await.unwrap(), place_key("supervisor-a", "7"));

  // The room going back to the main program is marked so, and its handover stands there.
  assert_eq!(moved_to(&ground, "supervisor-a", 7, false).await, "supervisor-a");
  assert_eq!(room_place(db, "supervisor-a", 7).await.unwrap(), "supervisor-a");
}

#[tokio::test]
async fn a_rooms_own_lane_keeps_its_session_and_its_road_apart_from_another_rooms() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let seven = Lane::Own {
    agent: "supervisor-a",
    chat_id: 7,
  };
  let eight = Lane::Own {
    agent: "supervisor-a",
    chat_id: 8,
  };

  assert_eq!(seven.session(), "supervisor-a@own-7");
  assert_eq!(seven.place(), place_key("supervisor-a", "7"));
  assert_eq!(seven.reset_room(), Some(7));
  assert_eq!(seven.held(db).await.unwrap(), None);

  seven.keep(db, Some(("harness-7", 7))).await.unwrap();
  seven.note_answer(db, "provider-a", Some("model-a"), Some("high")).await.unwrap();
  seven.mark_system(db, "hash-7").await.unwrap();

  assert_eq!(seven.held(db).await.unwrap().as_deref(), Some("harness-7"));
  assert_eq!(seven.last_mode(db).await.unwrap().as_deref(), Some("provider-a"));
  assert_eq!(seven.last_answered(db).await, Some(("provider-a".to_owned(), "model-a".to_owned())));
  assert_eq!(seven.system_hash(db).await.unwrap().as_deref(), Some("hash-7"));
  assert_eq!(eight.held(db).await.unwrap(), None);
  assert_eq!(held_rooms(db, "supervisor-a").await, vec![7]);

  // Letting the session go keeps the row's road but holds no session any more.
  seven.keep(db, None).await.unwrap();
  assert_eq!(seven.held(db).await.unwrap(), None);
  assert!(held_rooms(db, "supervisor-a").await.is_empty());
}
