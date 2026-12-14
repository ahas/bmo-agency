use crate::support::wording::assert_no_instruction;
use policy::job_notices::*;

#[test]
fn the_orderer_chain_is_bounded_and_every_order_is_one_line_of_data_and_no_instruction() {
  assert!(JOB_NOTICES.orderer_depth > 0);
  assert!(!JOB_NOTICES.any_worker.is_empty());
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
    (
      &JOB_NOTICES.overlap_order,
      &["{item}", "{other}", "{repository}", "{files}", "{clash}"][..],
    ),
    (&JOB_NOTICES.overlap_clash, &["{files}"][..]),
    (&JOB_NOTICES.wait_ended_order, &["{item}", "{reason}", "{waited}"][..]),
    (&JOB_NOTICES.waited_moment, &["{item}", "{until}", "{outcome}"][..]),
    (&JOB_NOTICES.question_order, &["{question}", "{item}"][..]),
    (&JOB_NOTICES.waiting_order, &["{item}", "{why}"][..]),
    (&JOB_NOTICES.waiting_again_order, &["{item}", "{minutes}", "{why}"][..]),
    (&JOB_NOTICES.waiting_long_order, &["{item}", "{minutes}", "{why}"][..]),
    (&JOB_NOTICES.close_order, &["{item}", "{lease}"][..]),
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

// Which kinds the session handles without saying anything in the room, and which kinds' tag is not their first word
// (docs/agent-control.md, 「Every queue notice is one line」): the plan's list of whisper kinds stands whole, and a
// kind told to the room is none of them.
#[test]
fn the_whisper_kinds_are_the_ones_the_session_handles_quietly() {
  for kind in [
    "queue-ask",
    "queue-ask-refused",
    "queue-take-failed",
    "agents-unused",
    "item-waits-for-room",
    "item-opened",
    "item-awaits-deploy",
    "item-queue-paused",
    "item-queue-resumed",
    "item-agent-refused",
    "item-role-unknown",
    "item-lease-changed",
    "item-lease-expired",
    "job-review",
    "job-woken",
    "job-stalled",
    "job-run-failing",
    "job-starting-long",
    "job-awaits-close",
    "deploy-started",
    "deploy-failed",
    "deploy-undeployable",
    "deploy-stale",
    "machine-room-held",
    "machine-room-returned",
    "workspace-overlap",
    "model-state",
    "node-link",
    "session-tools",
    "session-apps",
    "support-cleanup-failed",
  ] {
    assert!(JOB_NOTICES.tags.whisper.iter().any(|whisper| whisper == kind), "{kind} is a whisper");
  }

  for kind in [
    "job-started",
    "job-waiting",
    "job-waiting-long",
    "job-ended",
    "job-failed",
    "job-review-parked",
    "job-question-due",
    "job-question-due-supervisor",
    "job-question-settled",
    "question-awaits-answer",
    "item-awaits-approval",
    "item-unlaunchable",
    "item-no-candidate",
    "item-wait-ended",
    "item-moved-under-job",
    "item-closed",
    "deploy-live",
  ] {
    assert!(!JOB_NOTICES.tags.whisper.iter().any(|whisper| whisper == kind), "{kind} is told");
  }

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
