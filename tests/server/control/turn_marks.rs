//! The room turn an agent's program carries, asked of the front by a caller outside its process.

use bmo_agency_client::{AgencyClient, ClientFailure, TurnMark};

use agency_server::supervisor_turn::own_rooms::place_key;
use agency_server::turn_marks::{self, Mark};

use crate::support::access::{self, TOKEN};
use crate::support::scratch::Scratch;

// The status and code a refused call answered.
fn refused<T: std::fmt::Debug>(answer: Result<T, ClientFailure>) -> (u16, String) {
  match answer {
    Err(ClientFailure::Answered {
      status,
      answer: Some(body),
    }) => (status, body.code),
    other => panic!("a refusal was due: {other:?}"),
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_s_mark_is_read_at_the_place_the_calling_program_stands_in() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = access::ground(&scratch, home.path()).await;
  let port = access::front(ground).await;
  let client = AgencyClient::new(&format!("http://127.0.0.1:{port}"), TOKEN).unwrap();
  let room = place_key("marked-over-http", "-100");

  turn_marks::carrying(
    &room,
    "chat:-100:1",
    Mark {
      chat_id: -100,
      privileged: true,
      answers: vec![7, 9],
    },
  );

  assert_eq!(
    client.get_turn_mark("marked-over-http", Some(&room)).await.unwrap(),
    TurnMark {
      chat_id: -100,
      privileged: true,
      answers: vec![7, 9],
    }
  );

  // The main program carries none of the room's, and another supervisor reads none at its place.
  let none = (409, "no-turn".to_owned());

  assert_eq!(refused(client.get_turn_mark("marked-over-http", None).await), none);
  assert_eq!(refused(client.get_turn_mark("another", Some(&room)).await), none);

  turn_marks::ended(&room, "chat:-100:1");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mark_is_raised_only_for_the_run_it_carries() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = access::ground(&scratch, home.path()).await;
  let port = access::front(ground).await;
  let client = AgencyClient::new(&format!("http://127.0.0.1:{port}"), TOKEN).unwrap();
  let room = place_key("marked-raised", "-100");

  turn_marks::carrying(
    &room,
    "chat:-100:2",
    Mark {
      chat_id: -100,
      privileged: false,
      answers: vec![11],
    },
  );

  // A raise named for an earlier turn of the same program leaves the turn going now as it stands.
  turn_marks::raise(&room, "chat:-100:1");

  assert_eq!(
    client.get_turn_mark("marked-raised", Some(&room)).await.unwrap(),
    TurnMark {
      chat_id: -100,
      privileged: false,
      answers: vec![11],
    }
  );

  turn_marks::raise(&room, "chat:-100:2");

  assert_eq!(
    client.get_turn_mark("marked-raised", Some(&room)).await.unwrap(),
    TurnMark {
      chat_id: -100,
      privileged: true,
      answers: vec![11],
    }
  );

  turn_marks::ended(&room, "chat:-100:2");
}
