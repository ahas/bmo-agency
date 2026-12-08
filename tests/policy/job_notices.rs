use crate::support::wording::assert_no_instruction;
use policy::job_notices::*;

#[test]
fn the_orderer_chain_is_bounded_and_every_order_carries_its_data_and_no_instruction() {
  assert!(JOB_NOTICES.orderer_depth > 0);
  assert!(!JOB_NOTICES.any_worker.is_empty());
  assert_eq!(JOB_NOTICES.wait_until.keys().collect::<Vec<_>>(), ["done", "live"]);
  assert_eq!(JOB_NOTICES.wait_outcome.keys().collect::<Vec<_>>(), ["met", "unreachable", "waiting"]);

  for (order, marks) in [
    (&JOB_NOTICES.paused_order, &["{item}", "{title}", "{queue}"][..]),
    (&JOB_NOTICES.unlaunchable_order, &["{item}", "{title}", "{assignee}"][..]),
    (&JOB_NOTICES.agent_order, &["{item}", "{title}", "{label}", "{why}"][..]),
    (&JOB_NOTICES.role_order, &["{item}", "{title}", "{label}", "{roles}"][..]),
    (
      &JOB_NOTICES.moved_order,
      &["{item}", "{title}", "{state}", "{merged}", "{job}", "{worker}"][..],
    ),
    (&JOB_NOTICES.closed_order, &["{item}", "{title}", "{by}"][..]),
    (&JOB_NOTICES.wait_ended_order, &["{item}", "{title}", "{reason}", "{waited}"][..]),
    (&JOB_NOTICES.waited_moment, &["{item}", "{until}", "{outcome}"][..]),
    (&JOB_NOTICES.question_order, &["{question}", "{item}", "{text}", "{choices}"][..]),
    (&JOB_NOTICES.waiting_order, &["{item}", "{worker}", "{why}"][..]),
    (&JOB_NOTICES.close_order, &["{item}", "{lease}"][..]),
    (
      &JOB_NOTICES.stalled_order,
      &["{job}", "{item}", "{worker}", "{minutes}", "{since}", "{waiting}"][..],
    ),
    (&JOB_NOTICES.stalled_call, &["{tool}", "{lines}"][..]),
    (
      &JOB_NOTICES.question_due_order,
      &["{question}", "{item}", "{asker}", "{text}", "{choices}"][..],
    ),
    (&JOB_NOTICES.question_settled_order, &["{question}", "{item}", "{answer}", "{why}"][..]),
    (&JOB_NOTICES.question_settled_item, &["{item}"][..]),
    (&JOB_NOTICES.failed_order, &["{job}", "{item}", "{worker}", "{outcome}", "{room}"][..]),
  ] {
    for mark in marks {
      assert!(order.contains(mark), "{mark} in {order}");
    }

    assert_no_instruction(order);
  }
}

// "Only a notice that asks the orderer something about the queue carries it ... A kind the policy names nothing
// carries none" (docs/agent-control.md, 「The queue's standing, and which notices carry it」): the kinds listed are
// notice kinds that say their next step, so a misspelling cannot silently take a standing away, and what the
// standing says is said with its marks.
#[test]
fn the_kinds_that_carry_the_standing_are_notice_kinds_that_say_their_next_step() {
  for kind in &JOB_NOTICES.catalogue.carries {
    assert!(
      JOB_NOTICES.next.contains_key(kind),
      "{kind} carries the standing and says no next step: its kind is misspelled or gone"
    );
  }

  assert!(JOB_NOTICES.catalogue.fresh_seconds > 0 && JOB_NOTICES.catalogue.run_seconds > 0);

  for (line, marks) in [
    (&JOB_NOTICES.catalogue.heading, &["{at}"][..]),
    (&JOB_NOTICES.catalogue.changed_heading, &["{at}"][..]),
    (&JOB_NOTICES.catalogue.left_out, &["{n}"]),
    (&JOB_NOTICES.catalogue.let_wait_count, &["{n}"]),
    (&JOB_NOTICES.catalogue.waiting_item, &["{item}", "{title}", "{why}"]),
    (&JOB_NOTICES.catalogue.held_item, &["{item}", "{title}", "{reason}", "{waits}"]),
    (&JOB_NOTICES.catalogue.held_waits, &["{waited}"]),
  ] {
    for mark in marks {
      assert!(line.contains(mark), "{mark} in {line}");
    }

    assert_no_instruction(line);
  }

  assert!(
    JOB_NOTICES
      .next
      .get("machine-room-returned")
      .is_some_and(|next| !next.contains("standing")),
    "a machine's room is told with no standing, so its next step names none: {:?}",
    JOB_NOTICES.next.get("machine-room-returned")
  );
}

#[test]
fn the_outbox_sends_often_waits_longer_after_each_failure_and_retells_a_standing_notice() {
  assert!(JOB_NOTICES.send_seconds > 0 && JOB_NOTICES.answer_seconds > 0);
  assert!(
    0 < JOB_NOTICES.retry_first_seconds
      && JOB_NOTICES.retry_first_seconds <= JOB_NOTICES.retry_most_seconds
  );
  assert!(JOB_NOTICES.retell_seconds >= JOB_NOTICES.send_seconds);
  assert!(
    JOB_NOTICES.owe_grace_seconds > JOB_NOTICES.answer_seconds,
    "a change's own path is given longer than one try to owe its notice"
  );
}

// Every kind told while a job waits on a run of its own carries the check of that run, and says what is no answer
// (docs/agent-control.md, 「Every queue notice says its next step」): a reader who has only the notice has to be
// sent to the log, since a run can grow it while failing every case.
#[test]
fn a_notice_about_work_running_in_the_background_says_to_check_that_work() {
  for kind in ["job-stalled", "job-woken", "job-run-failing"] {
    let next = JOB_NOTICES
      .next
      .get(kind)
      .unwrap_or_else(|| panic!("{kind} is told of a waiting job and says no next step"));

    assert!(next.starts_with("Next: "), "{kind}: {next}");

    for said in ["log", "fail", "alive"] {
      assert!(next.contains(said), "{kind} says no {said}: {next}");
    }
  }
}
