use policy::job_handoff::*;

#[test]
fn the_handoff_s_templates_carry_every_mark_their_readers_fill() {
  let log = &JOB_HANDOFF.log;

  assert!(JOB_HANDOFF.opened.contains("{handoff}") && JOB_HANDOFF.opened.contains("{prompt}"));
  assert!(JOB_HANDOFF.from_log.contains("{why}") && JOB_HANDOFF.from_log.contains("{sections}"));
  assert!(JOB_HANDOFF.from_log_bare.contains("{why}"));
  assert!(JOB_HANDOFF.instruction.ends_with("the single word: none"));

  for (template, marks) in [
    (&log.stood, &["{parts}"][..]),
    (&log.stage, &["{stage}", "{stages}", "{step}"]),
    (&log.stage_final, &["{stages}"]),
    (&log.round, &["{round}"]),
    (&log.check, &["{check}"]),
    (&log.waited, &["{parts}"]),
    (&log.wait, &["{kind}", "{named}", "{since}"]),
    (&log.wait_of, &["{named}"]),
    (&log.wait_since, &["{since}"]),
    (&log.wait_item, &["{item}"]),
    (&log.wait_question, &["{question}", "{since}"]),
    (&log.wait_confirmation, &["{since}", "{question}"]),
    (&log.wait_words, &["{count}"]),
    (&log.left, &["{checkouts}"]),
    (&log.checkout, &["{repository}", "{branch}"]),
    (&log.commit, &["{commit}"]),
    (&log.commits_more, &["{count}"]),
    (&log.files_line, &["{files}"]),
    (&log.files_more, &["{files}", "{count}"]),
    (&log.kept, &["{runs}"]),
    (
      &log.kept_run,
      &["{command}", "{pid}", "{output}", "{log}", "bmo-testbed wait process {pid}"],
    ),
    (&log.kept_log, &["{log}"]),
    (&log.report, &["{report}"]),
    (&log.finding, &["{finding}"]),
    (&log.said, &["{lines}"]),
    (&log.said_line, &["{line}"]),
    (&log.said_repeated, &["{line}", "{count}"]),
  ] {
    for mark in marks {
      assert!(template.contains(mark), "{template:?} names no {mark}");
    }
  }
}

#[test]
fn the_log_handoff_s_bounds_are_set_and_its_parts_fit_the_whole() {
  let log = &JOB_HANDOFF.log;

  assert!(
    log.total_chars > 0 && log.total_chars <= 4000,
    "a session's own handoff holds at most 4,000"
  );
  assert!(log.git_seconds > 0 && log.tail_scan > 0);

  for bound in [
    log.step_chars,
    log.check_chars,
    log.question_chars,
    log.report_chars,
    log.finding_chars,
    log.left_chars,
    log.commits,
    log.commit_chars,
    log.files,
    log.file_chars,
    log.waits,
    log.wait_chars,
    log.tail_lines,
    log.tail_chars,
    log.kept_runs,
    log.kept_command_chars,
  ] {
    assert!(bound > 0);
  }

  assert!(
    log.report_chars + log.finding_chars < log.total_chars,
    "the report and the finding leave room for the sections ahead of them"
  );
  assert!(
    log.left_chars + log.report_chars + log.step_chars + log.check_chars + log.question_chars
      < log.total_chars,
    "the checkouts' share leaves the report room to stand whole"
  );
}
