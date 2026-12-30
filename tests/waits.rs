//! The shared wait of the tests (`agency_testing::wait`).

use crate::support::wait;

#[test]
fn a_wait_takes_what_a_peer_left_as_it_went_and_fails_at_once_on_what_it_did_not() {
  let gone = || Some("the peer is gone".to_owned());

  assert_eq!(wait::until("an answer", || Some(1), gone, String::new), 1);

  let failed = std::panic::catch_unwind(|| {
    wait::until("an answer", || None::<()>, gone, || "the state then".to_owned())
  });
  let said = failed.unwrap_err().downcast::<String>().unwrap();

  assert_eq!(*said, "the peer is gone, waiting for an answer\nthe state then");
}
