use std::collections::BTreeMap;

use agency_server::lines::codex::*;
use indexmap::IndexMap;
use serde_json::{Value, json};

#[test]
fn a_chat_allowed_all_it_shows_puts_every_gate_aside_and_a_line_with_no_tools_reads_only() {
  let chat = Shape::of_line("chat", "m", "high", true, "/w", None, None, "Bash,Read", "Bash,Read,mcp__bmo");

  assert!(chat.has_tools && chat.may_write && chat.bypass && !chat.worker);
  assert_eq!((chat.sandbox(), chat.reasoning.as_str()), ("danger-full-access", "high"));

  let gate = Shape::of_line("gate", "m", "high", false, "/w", None, None, "", "");

  assert!(!gate.has_tools && !gate.bypass);
  assert_eq!((gate.sandbox(), gate.reasoning.as_str()), ("read-only", "low"));
}

#[test]
fn a_bearer_header_names_the_variable_its_token_is_read_from() {
  let headers: IndexMap<String, Value> =
    [("Authorization".to_owned(), json!("Bearer ${BMO_TOOL_TOKEN}"))].into_iter().collect();
  let literal: IndexMap<String, Value> =
    [("Authorization".to_owned(), json!("Bearer abc"))].into_iter().collect();

  assert_eq!(bearer_variable(&headers).as_deref(), Some("BMO_TOOL_TOKEN"));
  assert_eq!(bearer_variable(&literal), None);
}

#[test]
fn a_server_is_handed_the_place_and_the_runs_own_variables_by_name() {
  let env: BTreeMap<String, String> = [("BMO_RUN_CHAT", "1"), ("PATH", "/bin"), ("BMO_DATA_DIR", "/d")]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();

  assert_eq!(forwarded_names(&env), vec!["BMO_AGENT_PLACE", "BMO_DATA_DIR", "BMO_RUN_CHAT"]);
}
