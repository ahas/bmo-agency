//! The numbers and words a job's checks are kept with (docs/agent-control.md, 「A check run again over a checkout
//! that did not change」): a count and a span that leave a check tried again two or three times alone, every mark
//! of each sentence filled, and a next step the notice says.

use policy::job_checks::JOB_CHECKS;

#[test]
fn a_job_is_marked_only_after_more_than_a_retry_and_a_stretch_of_time() {
  assert!(JOB_CHECKS.looping_runs >= 4, "a flaky case tried again twice or three times is no loop");
  assert!(
    JOB_CHECKS.looping_minutes >= 5,
    "a quick check run over and over is the alike-call watch's"
  );
  assert!(JOB_CHECKS.output_lines > 0 && JOB_CHECKS.line_chars > 0 && JOB_CHECKS.git_seconds > 0);
  assert!(JOB_CHECKS.check_words.iter().all(|word| word == word.trim() && !word.is_empty()));
}

#[test]
fn every_sentence_names_the_marks_it_is_filled_with() {
  for (sentence, marks) in [
    (
      &JOB_CHECKS.looping_order,
      &["job", "item", "worker", "command", "runs", "failed", "since", "changed", "checkouts"][..],
    ),
    (&JOB_CHECKS.looping_checkout, &["name", "head", "state"][..]),
    (&JOB_CHECKS.looping_words, &["command", "runs", "since", "changed"][..]),
    (&JOB_CHECKS.looping_note, &["command", "runs", "since"][..]),
    (&JOB_CHECKS.browser_middle, &["what"][..]),
    (&JOB_CHECKS.browser_again, &["what", "runs"][..]),
    (&JOB_CHECKS.browser_unnamed, &["what"][..]),
    (&JOB_CHECKS.browser_old_code, &["what"][..]),
  ] {
    for mark in marks {
      assert!(sentence.contains(&format!("{{{mark}}}")), "{{{mark}}} in {sentence}");
    }
  }
}
