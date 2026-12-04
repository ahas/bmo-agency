//! The requests a program session has waiting in its registration's line, marked while they wait.

use llm_gateway::seat_waits::{SeatWaits, Waiting};

#[test]
fn a_sessions_wait_is_read_while_its_mark_stands_and_gone_once_it_drops() {
  let waits = SeatWaits::default();

  assert_eq!(waits.waiting("session-a"), None);

  let mark = waits.mark("session-a", "model-a", 1_000);

  assert_eq!(
    waits.waiting("session-a"),
    Some(Waiting {
      model: "model-a".to_owned(),
      since: 1_000
    })
  );
  assert_eq!(waits.waiting("session-b"), None);

  drop(mark);
  assert_eq!(waits.waiting("session-a"), None);
}
