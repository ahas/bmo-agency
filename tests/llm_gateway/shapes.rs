use llm_gateway::shapes::Shapes;
use serde_json::json;

fn body(system: &str, tools: &[(&str, &str)]) -> Vec<u8> {
  let tools: Vec<_> =
    tools.iter().map(|(name, text)| json!({ "name": name, "description": text })).collect();

  serde_json::to_vec(&json!({ "model": "q", "system": [{ "type": "text", "text": system }], "tools": tools, "messages": [] }))
    .unwrap()
}

#[test]
fn a_session_whose_opening_stays_says_nothing() {
  let shapes = Shapes::default();

  assert_eq!(
    shapes.changed("s", &body("rules", &[("Bash", "runs")])),
    None,
    "a new session says nothing"
  );
  assert_eq!(shapes.changed("s", &body("rules", &[("Bash", "runs")])), None);
}

#[test]
fn a_changed_system_prompt_or_tool_list_is_told_with_what_changed() {
  let shapes = Shapes::default();

  shapes.changed("s", &body("the rules of stage one", &[("Bash", "runs"), ("Edit", "edits")]));

  let said = shapes.changed("s", &body("the rules of stage two", &[("Bash", "runs")])).unwrap();

  assert!(said.contains("system prompt"), "{said}");
  assert!(said.contains("\"Edit\""), "{said}");

  let said = shapes.changed("s", &body("the rules of stage two", &[("Bash", "runs now")])).unwrap();

  assert!(said.contains("redefined [\"Bash\"]") && !said.contains("system prompt"), "{said}");
}

#[test]
fn sessions_are_kept_apart() {
  let shapes = Shapes::default();

  shapes.changed("a", &body("one", &[]));

  assert_eq!(shapes.changed("b", &body("two", &[])), None);
}
