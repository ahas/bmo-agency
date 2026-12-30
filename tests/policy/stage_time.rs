//! The numbers and words a job's time on a stage is told with (docs/agent-control.md, 「A stage that runs long is
//! told while it runs」): thresholds that only grow, a reading cap past the reading interval, and every mark of
//! each sentence filled.

use policy::stage_time::STAGE_TIME;

#[test]
fn a_stage_is_told_at_growing_minutes_and_read_within_its_cap() {
  assert!(STAGE_TIME.first_minutes > 0 && STAGE_TIME.first_minutes < STAGE_TIME.second_minutes);
  assert!(STAGE_TIME.every_minutes > 0);
  assert!(STAGE_TIME.read_seconds > 0 && STAGE_TIME.read_seconds < STAGE_TIME.read_cap_seconds);
  assert!(STAGE_TIME.longest_runs > 0 && STAGE_TIME.command_chars > 0 && STAGE_TIME.testbed_seconds > 0);
  assert!(STAGE_TIME.ended_keep_days > 0);
}

#[test]
fn every_sentence_names_the_marks_it_is_filled_with() {
  for (sentence, marks) in [
    (
      &STAGE_TIME.notice,
      &[
        "job",
        "item",
        "stage",
        "minutes",
        "model",
        "checks",
        "queue",
        "other",
        "step_waits",
        "longest",
        "running",
      ][..],
    ),
    (&STAGE_TIME.run, &["command", "minutes"][..]),
  ] {
    for mark in marks {
      assert!(sentence.contains(&format!("{{{mark}}}")), "{{{mark}}} in {sentence}");
    }
  }
}
