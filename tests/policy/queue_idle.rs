use crate::support::wording::assert_no_instruction;
use policy::queue_idle::*;

#[test]
fn the_queue_is_looked_at_each_minute_and_the_take_on_its_own_shorter_clock() {
  assert!(
    QUEUE_IDLE.check_seconds > 0
      && QUEUE_IDLE.take_seconds > 0
      && QUEUE_IDLE.take_seconds <= QUEUE_IDLE.check_seconds,
    "the take moves on a clock no longer than the minute pass's, so a seat that freed asks within seconds"
  );
  assert!(
    QUEUE_IDLE.ask_again_seconds > 0,
    "an ask the supervisor has not answered is told again on a span of its own, not every look"
  );
  assert_eq!(
    QUEUE_IDLE.ask_choices,
    ["start".to_owned(), "wait".to_owned()],
    "an ask offers the two answers and nothing beside them"
  );
}

#[test]
fn an_ask_s_order_a_running_job_s_line_and_a_draft_s_carry_their_marks_and_a_bounded_brief() {
  assert!(QUEUE_IDLE.draft_brief_lines > 0 && QUEUE_IDLE.draft_brief_chars > 0);

  for (order, marks) in [
    (
      &QUEUE_IDLE.ask_order,
      &[
        "{agent}",
        "{role}",
        "{provider}",
        "{model}",
        "{place}",
        "{item}",
        "{title}",
        "{priority}",
        "{position}",
        "{orderer}",
        "{repository}",
        "{running}",
        "{work_order}",
        "{limit}",
        "{waiting}",
        "{asked}",
      ][..],
    ),
    (&QUEUE_IDLE.ask_running_job, &["{job}", "{agent}", "{state}"][..]),
    (
      &QUEUE_IDLE.draft_order,
      &["{item}", "{title}", "{raised_by}", "{repository}", "{brief}"][..],
    ),
  ] {
    for mark in marks {
      assert!(order.contains(mark), "{mark} in {order}");
    }

    assert_no_instruction(order);
  }
}
