use policy::send_keys::*;

#[test]
fn a_keyed_send_end_is_kept_past_a_restart() {
  assert!(SEND_KEYS.kept_seconds >= 3600);
}
