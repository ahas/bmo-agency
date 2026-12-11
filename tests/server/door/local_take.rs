//! The bound a program on this machine is held to before it takes its turn (docs/work-nodes.md, 「When a node
//! drops」), looked at on moments given rather than waited out.

use std::time::Duration;

use agency_server::door::local_take::LocalTake;
use tokio::time::Instant;

const BOUND: Duration = Duration::from_secs(300);

#[test]
fn a_program_is_waited_on_within_its_bound_and_the_turn_ends_as_the_bound_passes() {
  let mut take = LocalTake::new(BOUND);
  let start = Instant::now();

  assert_eq!(take.look(0, start), None);
  assert_eq!(take.look(0, start + Duration::from_secs(299)), None);

  let why = take.look(0, start + BOUND).expect("the bound ends the turn");

  assert!(why.contains("300 seconds"), "{why}");
}

#[test]
fn a_record_that_gains_a_line_is_a_program_at_work_and_the_count_begins_again() {
  let mut take = LocalTake::new(BOUND);
  let start = Instant::now();

  assert_eq!(take.look(3, start), None);
  assert_eq!(take.look(3, start + Duration::from_secs(200)), None);
  assert_eq!(take.look(4, start + Duration::from_secs(290)), None);
  assert_eq!(take.look(4, start + Duration::from_secs(589)), None);
  assert!(take.look(4, start + Duration::from_secs(590)).is_some());
}

#[test]
fn a_record_read_again_from_its_start_counts_as_gaining_too() {
  let mut take = LocalTake::new(BOUND);
  let start = Instant::now();

  assert_eq!(take.look(9, start), None);
  assert_eq!(take.look(2, start + Duration::from_secs(250)), None);
  assert_eq!(take.look(2, start + Duration::from_secs(549)), None);
  assert!(take.look(2, start + Duration::from_secs(550)).is_some());
}
