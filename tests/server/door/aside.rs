//! Words offered to a run's working send: taken only while its door listens, answered with what became of
//! them, standing until a look takes them or the door stops listening, which refuses them, and carried by a
//! later run of the same send until its session lets the run go.

use agency_server::door::aside;
use agency_server::door::resident::AsideOutcome;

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
