//! A job's process putting no words into a Claude Code session (docs/live-claude-guard.md,
//! 「Second layer: the guard in agency's code」).

use std::collections::BTreeMap;

use agency_server::door::guard::{launch_refusal, prompt_refusal};
use harness_providers::Machine;

#[test]
fn a_jobs_launch_and_words_are_refused() {
  let job = Machine::with_env(
    [("CLAUDECODE", "1"), ("BMO_TASK_LOCKED", "1")]
      .map(|(name, value)| (name.to_owned(), value.to_owned())),
    "/nowhere",
  );
  let line = ["claude".to_owned(), "-p".to_owned()];

  assert!(launch_refusal("worker", &line, &BTreeMap::new(), &job).is_some());
  assert!(prompt_refusal(&job).is_some());
}
