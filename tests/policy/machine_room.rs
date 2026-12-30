use policy::machine_room::MACHINE_ROOM;

#[test]
fn each_limit_over_the_testbed_s_line_has_a_default_and_a_reason_naming_the_line_and_the_limit() {
  for limit in [&MACHINE_ROOM.launch_line_per_running, &MACHINE_ROOM.launch_line_gap_seconds] {
    assert!(limit.default > 0.0);

    for mark in ["{waiting}", "{running}", "{limit}"] {
      assert!(limit.held.contains(mark), "{mark} in {}", limit.held);
    }
  }

  assert!(!MACHINE_ROOM.start_now.label.is_empty() && MACHINE_ROOM.start_now.hint.contains("{label}"));
}

#[test]
fn no_fixed_job_count_holds_a_launch_and_each_count_still_says_why_where_the_owner_sets_one() {
  assert_eq!(MACHINE_ROOM.launch_jobs.default, None);
  assert_eq!(MACHINE_ROOM.launch_browser_jobs.default, None);
  assert!(MACHINE_ROOM.launch_jobs.held.contains("{limit}"));
  assert!(MACHINE_ROOM.launch_browser_jobs.held.contains("{limit}"));
}
