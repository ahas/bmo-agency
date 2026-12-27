//! Words offered to a run's working send: taken only while its door listens, answered with what became of
//! them, standing until a look takes them or the door stops listening, which refuses them, and carried by a
//! later run of the same send until its session lets the run go.

use std::io::Write as _;

use agency_server::door::aside;
use agency_server::door::resident::AsideOutcome;
use serde_json::json;

#[tokio::test]
async fn an_offer_is_taken_while_the_door_listens_and_answered_with_its_outcome() {
  assert!(
    aside::offer("aside-unheard", "words", vec![], false).is_none(),
    "no door listens for the run"
  );

  let listening = aside::listen("aside-heard");
  let offer = aside::offer("aside-heard", "more words", vec![], false).unwrap();
  let taken = listening.take().unwrap();

  assert_eq!(taken.words, "more words");

  listening.said(taken, AsideOutcome::Delivered);

  assert_eq!(offer.answer.await.unwrap(), AsideOutcome::Delivered);
  assert_eq!(aside::carried("aside-heard", "the send"), "the send\n\nmore words");

  drop(listening);
  assert_eq!(aside::carried("aside-heard", "the send"), "the send\n\nmore words", "kept for a rerun");
  aside::forget("aside-heard");
  assert_eq!(aside::carried("aside-heard", "the send"), "the send");
}

#[tokio::test]
async fn an_offer_no_look_took_stands_until_the_door_stops_and_is_refused_then() {
  let listening = aside::listen("aside-untaken");
  let first = aside::offer("aside-untaken", "first", vec![], false).unwrap();
  let second = aside::offer("aside-untaken", "second", vec![], false).unwrap();

  drop(listening);

  assert_eq!(first.answer.await.unwrap(), AsideOutcome::Refused);
  assert_eq!(second.answer.await.unwrap(), AsideOutcome::Refused);
  assert!(aside::offer("aside-untaken", "third", vec![], false).is_none());
}

#[tokio::test]
async fn an_offer_made_while_the_send_is_prepared_waits_for_its_door() {
  let holding = aside::hold("aside-prepared");
  let early = aside::offer("aside-prepared", "early", vec![], false).unwrap();

  assert!(!aside::listens("aside-prepared"));

  let listening = aside::listen("aside-prepared");
  let taken = listening.take().unwrap();

  assert_eq!(taken.words, "early");
  listening.said(taken, AsideOutcome::Delivered);
  assert_eq!(early.answer.await.unwrap(), AsideOutcome::Delivered);

  drop(listening);

  let between = aside::offer("aside-prepared", "between doors", vec![], false).unwrap();
  let again = aside::listen("aside-prepared");

  assert_eq!(again.take().map(|offered| offered.words).as_deref(), Some("between doors"));
  drop((again, between, holding));
}

#[tokio::test]
async fn an_offer_no_door_came_for_is_refused_as_the_send_lets_go() {
  let holding = aside::hold("aside-no-door");
  let offer = aside::offer("aside-no-door", "words", vec![], false).unwrap();

  drop(holding);

  assert_eq!(offer.answer.await.unwrap(), AsideOutcome::Refused);
  assert!(aside::offer("aside-no-door", "later", vec![], false).is_none());
}

#[test]
fn a_word_is_unread_while_its_own_queue_line_stands() {
  let home = tempfile::tempdir().unwrap();
  let record = home.path().join("record.jsonl");
  let write = |operation: &str| {
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&record).unwrap();

    writeln!(file, "{}", json!({ "type": "queue-operation", "operation": operation })).unwrap();
  };
  let listening = aside::listen("aside-unread");
  let put = |message: i64, went_in: bool| {
    let typing = listening.typing(&[message], &record);

    listening.typed(typing, went_in);
  };

  put(1, true);
  put(2, false);
  put(3, true);
  assert_eq!(aside::unread("aside-unread"), [0i64; 0], "no queue line is written yet");

  write("enqueue");
  assert_eq!(
    aside::unread("aside-unread"),
    [3],
    "the first went straight in and the second never went in"
  );

  put(4, true);
  write("enqueue");
  write("dequeue");
  assert_eq!(aside::unread("aside-unread"), [4]);

  drop(listening);

  let _again = aside::listen("aside-unread");

  assert_eq!(
    aside::unread("aside-unread"),
    [0i64; 0],
    "a run started again holds none of them queued"
  );
}
