//! The model gateway's unit file (`deploy/bmo-llm-gateway.service`): the open-file limits the launcher
//! and its LiteLLM child inherit.

#[test]
fn the_gateway_unit_opens_a_soft_open_file_limit_far_above_its_working_set() {
  let text =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/deploy/bmo-llm-gateway.service"))
      .unwrap();
  let unit = ini::Ini::load_from_str_noescape(&text).unwrap();
  let limit = unit
    .get_from(Some("Service"), "LimitNOFILE")
    .expect("the unit sets the gateway's open-file limit");
  let (soft, hard) = limit.split_once(':').expect("LimitNOFILE names a soft and a hard limit");
  let soft: u64 = soft.trim().parse().unwrap();
  let hard: u64 = hard.trim().parse().unwrap();

  assert!(soft >= 65536, "the soft open-file limit {soft} is too low");
  assert!(hard >= soft, "the hard open-file limit {hard} is below the soft limit {soft}");
}

#[test]
fn the_gateway_unit_ends_a_stop_within_a_finite_timeout_above_the_drain_and_child_stop_spans() {
  let text =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/deploy/bmo-llm-gateway.service"))
      .unwrap();
  let unit = ini::Ini::load_from_str_noescape(&text).unwrap();
  let timeout = unit
    .get_from(Some("Service"), "TimeoutStopSec")
    .expect("the unit sets the gateway's stop timeout");
  let seconds: u64 = timeout
    .trim()
    .parse()
    .unwrap_or_else(|_| panic!("TimeoutStopSec is not a finite number of seconds: {timeout}"));
  let spans = policy::gateway::GATEWAY.drain_seconds + policy::gateway::GATEWAY.stop_seconds;

  assert!(
    seconds > spans,
    "the stop timeout {seconds}s does not stand above the drain and stop spans {spans}s"
  );
}
