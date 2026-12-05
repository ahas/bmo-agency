use policy::record_digests::RECORD_DIGESTS;

#[test]
fn the_record_digests_wait_for_a_quiet_record_and_look_for_homes_below_the_data_root() {
  assert!(RECORD_DIGESTS.quiet_minutes > 0);
  assert!(RECORD_DIGESTS.login_home_depth > 0);
}
