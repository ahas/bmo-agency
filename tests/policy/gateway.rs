use policy::gateway::*;

#[test]
fn a_stream_is_given_three_minutes_of_silence_before_it_is_cut() {
  assert_eq!(GATEWAY.stall_seconds, 180);
}

#[test]
fn a_child_is_given_ten_seconds_to_end_before_it_is_killed() {
  assert_eq!(GATEWAY.stop_seconds, 10);
}

#[test]
fn a_stop_gives_the_requests_in_hand_thirty_seconds_before_letting_them_go() {
  assert_eq!(GATEWAY.drain_seconds, 30);
}

#[test]
fn upstream_connections_are_bounded_per_gateway_and_per_host() {
  assert_eq!(GATEWAY.upstream_connections, 256);
  assert_eq!(GATEWAY.upstream_connections_per_host, 64);
  assert_eq!(GATEWAY.upstream_keepalive_seconds, 5);
}
