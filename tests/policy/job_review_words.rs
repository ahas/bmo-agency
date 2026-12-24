//! The words of a job's review (docs/job-review.md, 「Stages」): every send that is told how to say its work is done
//! is told how to say it is blocked, and the words filled from the job, a blocked job's and a given plan's among
//! them, name the marks they are filled with.

use policy::job_review::JOB_REVIEW;

#[test]
fn every_send_told_of_the_word_is_told_of_the_blocked_word() {
  for words in [
    &JOB_REVIEW.self_question,
    &JOB_REVIEW.run_on_ask,
    &JOB_REVIEW.done_ask,
    &JOB_REVIEW.close_done_ask,
    &JOB_REVIEW.part_done_ask,
    &JOB_REVIEW.verifier_ask,
  ] {
    assert!(words.contains("`bmo job done --blocked '"), "{words}");
  }
}

#[test]
fn the_blocked_words_name_the_marks_they_are_filled_with() {
  for (words, marks) in [
    (&JOB_REVIEW.blocked_question, &["why", "words", "job"][..]),
    (&JOB_REVIEW.blocked_answered, &["words"][..]),
    (&JOB_REVIEW.close_repeated, &["permitted"][..]),
    (&JOB_REVIEW.blocked_waiting, &["item", "job", "question", "minutes"][..]),
  ] {
    for mark in marks {
      assert!(words.contains(&format!("{{{mark}}}")), "{{{mark}}} in {words}");
    }
  }

  assert!(!JOB_REVIEW.blocked_go_on.is_empty());
}

#[test]
fn the_words_of_a_given_plan_name_the_marks_they_are_filled_with() {
  for (words, marks) in [
    (&JOB_REVIEW.planned_finding, &["item", "job", "said", "report"][..]),
    (&JOB_REVIEW.opened_on_plan, &["stage", "plan"][..]),
    (&JOB_REVIEW.plan_amended, &["plan", "later"][..]),
  ] {
    for mark in marks {
      assert!(words.contains(&format!("{{{mark}}}")), "{{{mark}}} in {words}");
    }
  }
}
