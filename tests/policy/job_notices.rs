use crate::support::wording::assert_no_instruction;
use policy::job_notices::*;

#[test]
fn the_orderer_chain_is_bounded_and_every_order_is_one_line_of_data_and_no_instruction() {
  assert!(JOB_NOTICES.orderer_depth > 0);
  assert!(!JOB_NOTICES.any_worker.is_empty());
  assert!(JOB_NOTICES.deploy_hold_seconds > 0 && JOB_NOTICES.close_wait_seconds > 0);
  assert_eq!(JOB_NOTICES.wait_until.keys().collect::<Vec<_>>(), ["done", "live"]);
  assert_eq!(JOB_NOTICES.wait_outcome.keys().collect::<Vec<_>>(), ["met", "unreachable", "waiting"]);

  for (order, marks) in [
    (&JOB_NOTICES.paused_order, &["{item}", "{queue}"][..]),
    (&JOB_NOTICES.unlaunchable_order, &["{item}", "{assignee}"][..]),
    (&JOB_NOTICES.agent_order, &["{item}", "{label}", "{why}"][..]),
    (&JOB_NOTICES.role_order, &["{item}", "{label}", "{roles}"][..]),
    (&JOB_NOTICES.moved_order, &["{item}", "{state}", "{merged}", "{job}", "{worker}"][..]),
    (&JOB_NOTICES.closed_order, &["{item}"][..]),
    (&JOB_NOTICES.after_work_order, &["{item}", "{memories}"][..]),
    (&JOB_NOTICES.after_work_memory, &["{id}", "{text}"][..]),
    (&JOB_NOTICES.after_work_unread, &["{item}"][..]),
    (&JOB_NOTICES.opened_order, &["{item}", "{verb}"][..]),
    (&JOB_NOTICES.overlap_order, &["{item}", "{other}", "{repository}", "{files}"][..]),
    (&JOB_NOTICES.main_clash_order, &["{item}", "{repository}", "{files}"][..]),
    (&JOB_NOTICES.wait_ended_order, &["{item}", "{reason}", "{waited}"][..]),
    (&JOB_NOTICES.waited_moment, &["{item}", "{until}", "{outcome}"][..]),
    (&JOB_NOTICES.question_order, &["{question}", "{item}"][..]),
    (&JOB_NOTICES.waiting_order, &["{item}", "{why}"][..]),
    (&JOB_NOTICES.waiting_again_order, &["{item}", "{minutes}", "{why}"][..]),
    (&JOB_NOTICES.waiting_long_order, &["{item}", "{minutes}", "{why}"][..]),
    (&JOB_NOTICES.close_order, &["{item}", "{lease}"][..]),
    (&JOB_NOTICES.merge_left_order, &["{item}", "{waits}"][..]),
    (&JOB_NOTICES.done_merged, &["{done}", "{merged}", "{standing}"][..]),
    (&JOB_NOTICES.deploy_order, &["{item}", "{merged}", "{standing}"][..]),
    (&JOB_NOTICES.standing_ready, &["{repositories}"][..]),
    (&JOB_NOTICES.standing_goal_wait, &["{repository}", "{goal}", "{items}"][..]),
    (&JOB_NOTICES.go_live_order, &["{orders}"][..]),
    (&JOB_NOTICES.go_live_order_pair, &["{first}", "{then}"][..]),
    (&JOB_NOTICES.go_live_no_order, &[][..]),
    (&JOB_NOTICES.go_live_barred, &["{repository}", "{why}"][..]),
    (&JOB_NOTICES.go_live_wait_order, &["{item}", "{named}", "{why}"][..]),
    (&JOB_NOTICES.go_live_ring, &["{repositories}", "{items}"][..]),
    (&JOB_NOTICES.go_live_unreadable, &["{part}"][..]),
    (&JOB_NOTICES.go_live_unmet, &["{first}", "{then}", "{item}"][..]),
    (&JOB_NOTICES.stalled_order, &["{item}", "{minutes}", "{since}", "{waiting}"][..]),
    (&JOB_NOTICES.stalled_call, &["{tool}"][..]),
    (
      &JOB_NOTICES.failing_order,
      &["{item}", "{command}", "{minutes}", "{failed}", "{passed}", "{log}"][..],
    ),
    (&JOB_NOTICES.question_due_order, &["{question}", "{item}"][..]),
    (&JOB_NOTICES.question_due_supervisor_order, &["{question}"][..]),
    (&JOB_NOTICES.question_settled_order, &["{question}", "{answer}"][..]),
    (&JOB_NOTICES.failed_order, &["{item}", "{outcome}"][..]),
    (&JOB_NOTICES.undelivered_order, &["{notice}", "{agent}", "{why}"][..]),
    (
      &JOB_NOTICES.deploy_failed_order,
      &["{repository}", "{commit}", "{stage}", "{reason}", "{items}"][..],
    ),
  ] {
    for mark in marks {
      assert!(order.contains(mark), "{mark} in {order}");
    }

    assert!(!order.contains('\n'), "one line: {order}");
    assert_no_instruction(order);
  }
}

#[test]
fn the_peak_rest_reasons_carry_what_they_fill() {
  assert!(JOB_NOTICES.reasons.why.agents_peak_resting.contains("{agents}"));
  assert!(JOB_NOTICES.reasons.why.peak_rest.contains("{until}"));
}

// Which kinds' tag is not their first word (docs/agent-control.md, 「Every queue notice is one line」): every kind
// is told the same way, so only the table of kinds whose tag differs from their first word stands.
#[test]
fn the_tag_of_a_kind_is_its_first_word_unless_the_table_declares_another() {
  assert_eq!(
    JOB_NOTICES
      .tags
      .publisher
      .iter()
      .map(|(kind, tag)| (kind.as_str(), tag.as_str()))
      .collect::<Vec<_>>(),
    [
      ("item-waits-for-room", "queue"),
      ("job-question-due", "question"),
      ("job-question-due-supervisor", "question"),
      ("job-question-settled", "question"),
    ]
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
