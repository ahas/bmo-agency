//! What a Codex run leaves in the run log: the rollout's items as lines.

use agency_server::run_log::codex::*;
use agency_server::run_log::json::Json;
use agency_server::run_log::lines::Line;

fn json(text: &str) -> Json {
  Json::parse(text).unwrap()
}

#[test]
fn a_rollouts_response_items_are_the_turns_words_calls_and_answers_and_the_rest_is_none() {
  let records = [
    r#"{"type":"session_meta","payload":{"id":"thread-1","cwd":"/w"}}"#,
    r#"{"type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"rules"}]}}"#,
    r#"{"type":"response_item","payload":{"type":"reasoning","summary":[{"type":"summary_text","text":"planning"}]}}"#,
    r#"{"type":"response_item","payload":{"type":"function_call","name":"exec_command","arguments":"{\"cmd\":\"ls\"}","call_id":"call-1"}}"#,
    r#"{"type":"response_item","payload":{"type":"function_call_output","call_id":"call-1","output":"listed"}}"#,
    r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"exec","input":"run()","call_id":"call-2"}}"#,
    r#"{"type":"response_item","payload":{"type":"custom_tool_call_output","call_id":"call-2","output":[{"type":"input_text","text":"ran"}]}}"#,
    r#"{"type":"event_msg","payload":{"type":"token_count","info":null}}"#,
    r#"{"type":"response_item","payload":{"type":"message","role":"assistant","id":"msg-1","content":[{"type":"output_text","text":"done"}]}}"#,
  ];
  let lines: Vec<Line> = records.iter().flat_map(|record| rollout_lines(&json(record))).collect();
  let seen: Vec<_> = lines
    .iter()
    .map(|line| {
      (
        line.kind,
        line.name.as_deref(),
        line.reference.as_deref(),
        line.text.as_str(),
        line.state,
      )
    })
    .collect();

  assert_eq!(
    seen,
    [
      ("thinking", None, None, "planning", None),
      ("tool", Some("exec_command"), Some("call-1"), r#"{"cmd":"ls"}"#, Some("requested")),
      ("tool-result", None, Some("call-1"), "listed", Some("unverified")),
      ("tool", Some("exec"), Some("call-2"), "run()", Some("requested")),
      ("tool-result", None, Some("call-2"), "ran", Some("unverified")),
      ("text", None, None, "done", None),
    ]
  );
  assert_eq!(lines[5].source_id.as_deref(), Some("msg-1"));
}
