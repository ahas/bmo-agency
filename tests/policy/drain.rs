use policy::drain::*;

#[test]
fn a_drain_bounds_the_short_calls_and_tells_a_refused_caller_when_to_ask_again() {
  assert!(DRAIN.short_calls_seconds > 0);
  assert!(DRAIN.retry_after_seconds > 0);
}

#[test]
fn the_stop_deadline_outlasts_a_drain_that_finishes_and_the_unit_outlasts_the_deadline() {
  assert!(DRAIN.stop_deadline_seconds > 2 * DRAIN.short_calls_seconds);
  assert!(DRAIN.stall_seconds > 1);

  let unit =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/deploy/bmo-agency.service")).unwrap();
  let unit = ini::Ini::load_from_str_noescape(&unit).unwrap();
  let timeout = unit
    .get_from(Some("Service"), "TimeoutStopSec")
    .and_then(|seconds| seconds.parse::<u64>().ok())
    .expect("the unit bounds its stop in seconds");

  assert!(timeout > DRAIN.stop_deadline_seconds);
}
