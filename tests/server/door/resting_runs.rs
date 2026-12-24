//! A resting round whose command runs something that takes a turn at the machine is not told as stalled while
//! that run lives (docs/agent-control.md, 「A command the round rests on is held to the same clock」). Every moment
//! is handed in, so nothing waits out the span.

use agency_server::door::stall::{StallChange, StallClock};
use agency_server::door::tool_clock::{RestCall, RestClock, ToolClock};
use agency_server::now_ms;
use policy::tool_clock::TOOL_CLOCK;
use serde_json::json;

use crate::support::shell::Shelled;

const MINUTE: i64 = 60_000;

// How many stalls a round resting on a run of that name is told: one look past the span from the start, and one
// a span later.
async fn stalls(name: &str, blocked: bool) -> usize {
  let dir = tempfile::tempdir().unwrap();
  let shelled = Shelled::stand_as(dir.path(), "b1", name);
  let now = now_ms();
  let wrote = chrono::DateTime::from_timestamp_millis(now - 20 * MINUTE).unwrap().to_rfc3339();
  let records = [json!({ "type": "assistant", "timestamp": wrote,
    "message": { "content": [{ "type": "text", "text": "Waiting on the check." }] } })];
  let calls = [RestCall {
    task: "b1".to_owned(),
    command: "bmo check > check.log 2>&1".to_owned(),
    description: None,
    started_at: Some(now - 20 * MINUTE),
  }];
  let mut resting = RestClock::taken_up(ToolClock::from(&TOOL_CLOCK.call), StallClock::policy());
  let mut told = 0;

  for at in [now, now + 20 * MINUTE] {
    resting.note_records(&records, 0, at);
    resting.look(name, shelled.program.pid, &calls, blocked, at).await;

    while let Some(change) = resting.take_stall() {
      told += usize::from(matches!(change, StallChange::Stalled(_)));
    }
  }

  told
}

#[tokio::test]
async fn a_live_run_taking_a_turn_keeps_its_resting_round_from_being_told_as_stalled() {
  for name in ["/opt/bin/bmo-testbed check", "bmo-job job close"] {
    assert_eq!(stalls(name, false).await, 0, "{name}");
  }
}

#[tokio::test]
async fn a_run_that_takes_no_turn_or_a_program_at_its_own_question_is_told_once() {
  for (name, blocked) in [("sleep", false), ("bmo-testbed wait", false), ("bmo-testbed check", true)] {
    assert_eq!(stalls(name, blocked).await, 1, "{name}, blocked: {blocked}");
  }
}
