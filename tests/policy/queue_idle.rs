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
fn an_ask_s_line_the_question_it_puts_and_every_queue_line_carry_their_marks_and_no_instruction() {
  assert!(QUEUE_IDLE.run_answer_seconds > 0);

  for (order, marks) in [
    (&QUEUE_IDLE.ask_order, &["{agent}", "{role}", "{model}", "{item}", "{asked}"][..]),
    (
      &QUEUE_IDLE.ask_stage_order,
      &["{agent}", "{role}", "{model}", "{item}", "{key}", "{asked}"][..],
    ),
    (&QUEUE_IDLE.ask_refused_order, &["{agent}", "{item}", "{said}"][..]),
    (&QUEUE_IDLE.draft_order, &["{item}", "{raised_by}", "{repository}"][..]),
    (&QUEUE_IDLE.agents_unused_order, &["{agents}", "{items}"][..]),
    (&QUEUE_IDLE.agents_unused_agent, &["{count}", "{role}", "{model}"][..]),
    (&QUEUE_IDLE.agents_unused_item, &["{item}", "{minutes}"][..]),
    (&QUEUE_IDLE.take_failed_order, &["{items}"][..]),
    (&QUEUE_IDLE.take_failed_item, &["{item}", "{why}"][..]),
    (&QUEUE_IDLE.room_order, &["{item}", "{minutes}", "{why}"][..]),
    (&QUEUE_IDLE.same_files_held, &["{item}", "{files}"][..]),
    (&QUEUE_IDLE.same_files_told_order, &["{item}", "{minutes}", "{why}"][..]),
  ] {
    for mark in marks {
      assert!(order.contains(mark), "{mark} in {order}");
    }

    assert!(!order.contains('\n'), "one line: {order}");
    assert_no_instruction(order);
  }

  // The question the ask puts to the supervisor carries what the supervisor decides on; it is a question, not a
  // notice, and is read by its number.
  for mark in ["{agent}", "{item}", "{title}", "{running}", "{waiting}", "{asked}"] {
    assert!(QUEUE_IDLE.ask_question.contains(mark), "{mark}");
  }

  for mark in ["{agent}", "{role}", "{model}", "{item}", "{key}", "{asked}", "{goes}"] {
    assert!(QUEUE_IDLE.ask_stage_question.contains(mark), "{mark}");
  }

  assert!(!QUEUE_IDLE.ask_stage_held.is_empty() && !QUEUE_IDLE.ask_stage_held.contains('\n'));
  assert!(QUEUE_IDLE.ask_stage_busy.contains("{busy}") && !QUEUE_IDLE.ask_stage_busy.contains('\n'));

  assert!(QUEUE_IDLE.ask_running_job.contains("{job}"));

  for mark in &QUEUE_IDLE.same_files_generated_marks {
    assert!(regex::Regex::new(mark).is_ok(), "{mark}");
  }
}
