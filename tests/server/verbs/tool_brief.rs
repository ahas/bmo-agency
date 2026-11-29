//! The tool brief (docs/agent-control.md, 「The tool brief」): the tool a call names, the words its situation is read
//! by, the text a describe printed, the lessons a brain reading holds, and no brief where nothing could be read, the tool left to be briefed at its
//! next call.

use agency_server::verbs::tool_brief::{brief, described_text, lessons_in, situation_of, tool_named};
use serde_json::json;

#[test]
fn the_tool_a_call_names_is_its_namespace_and_name_and_through_the_toolbook_the_tool_it_names() {
  assert_eq!(tool_named(&json!({ "tool_name": "mcp__bmo__send" })).as_deref(), Some("bmo/send"));
  assert_eq!(
    tool_named(&json!({ "tool_name": "mcp__toolbook__call", "tool_input": { "name": "voice/generate" } }))
      .as_deref(),
    Some("voice/generate")
  );
  assert_eq!(tool_named(&json!({ "tool_name": "Bash" })), None);
  assert_eq!(tool_named(&json!({ "tool_name": "mcp__toolbook__list", "tool_input": {} })), None);
}

#[test]
fn a_tools_skill_is_its_registered_services_and_its_namespaces_where_the_host_names_none() {
  use agency_server::verbs::tool_brief::skill_server;

  let raw = |service: serde_json::Value| {
    json!({ "namespace": "bmo", "name": "todo_list", "service": service }).to_string()
  };

  assert_eq!(skill_server("bmo/todo_list", Some(&raw(json!("bmo-job")))), "job");
  assert_eq!(skill_server("bmo/node_exec", Some(&raw(json!("agency")))), "agency");
  assert_eq!(skill_server("bmo/say", Some(&raw(json!(null)))), "bmo");
  assert_eq!(skill_server("mail/mail_read", None), "mail");
  assert_eq!(skill_server("mail/mail_read", Some("not json")), "mail");
}

#[test]
fn a_situation_is_the_tool_and_its_arguments_short_text() {
  let situation = situation_of(
    "bmo/node_exec",
    &json!({ "tool_input": { "node": "node-a", "command": "x".repeat(80) } }),
  );

  assert_eq!(situation, "bmo node exec node node-a command");
}

#[test]
fn a_reading_s_lessons_are_the_brain_s_own_then_the_base_s_three_in_all() {
  let row = |text: &str| json!({ "id": 1, "type": "tip", "text": text, "status": "active" });
  let printed = json!({
    "memories": [row("Own first."), row("  ")],
    "more": false,
    "base": [row("Shared second."), row("Shared third."), row("Past the bound.")],
  })
  .to_string();

  assert_eq!(lessons_in(&printed), ["- Own first.", "- Shared second.", "- Shared third."]);
  assert_eq!(
    lessons_in(&json!({ "memories": [], "base": [row("Only shared.")] }).to_string()),
    ["- Only shared."]
  );
  assert!(lessons_in("the agent \"worker\" has no brain").is_empty());
}

#[test]
fn a_describe_s_text_is_read_in_each_shape_it_prints() {
  assert_eq!(
    described_text("\"bmo/send: Send a message.\\nManual:\\nUse it so.\""),
    "bmo/send: Send a message.\nManual:\nUse it so."
  );
  assert_eq!(
    described_text(
      &json!({ "content": [{ "type": "text", "text": "a" }, { "type": "text", "text": "b" }] }).to_string()
    ),
    "a\nb"
  );
  assert_eq!(described_text(&json!({ "description": "d", "manual": "m" }).to_string()), "d\n\nm");
  assert_eq!(described_text("plain words"), "plain words");
}

#[tokio::test]
async fn nothing_read_hands_nothing_and_leaves_the_tool_to_its_next_call() {
  let place = tempfile::tempdir().unwrap();
  // No `bmo` stands on this test's path that answers, so neither read gives anything.
  let call = json!({ "tool_name": "mcp__bmo__send", "session_id": "session-a", "tool_input": {} });

  assert_eq!(brief(place.path(), &call).await, None);
  assert!(!place.path().join("tool-briefs").join("session-a.txt").exists());
}

#[test]
fn a_servers_skill_is_read_from_its_deploy_tree_without_its_front_matter() {
  let root = tempfile::tempdir().unwrap();
  let skill = root.path().join("bmo-explorer/deploy/plugin/skills/bmo-explorer");

  std::fs::create_dir_all(&skill).unwrap();
  std::fs::create_dir_all(root.path().join("bmo-explorer/deploy/node_modules/x/skills/y")).unwrap();
  std::fs::write(
    root.path().join("bmo-explorer/deploy/node_modules/x/skills/y/SKILL.md"),
    "---\nname: y\n---\nNot this one.\n",
  )
  .unwrap();
  std::fs::write(
    skill.join("SKILL.md"),
    "---\nname: bmo-explorer\ndescription: x\n---\n\n# Explorer\n\nWalk first.\n",
  )
  .unwrap();

  let read = agency_server::verbs::tool_brief::skill_of(root.path(), "explorer").unwrap();

  assert!(read.starts_with("# Explorer"), "{read}");
  assert!(read.contains("Walk first."));
  assert!(!read.contains("name: bmo-explorer"));
  assert_eq!(agency_server::verbs::tool_brief::skill_of(root.path(), "nobody"), None);
  assert_eq!(agency_server::verbs::tool_brief::skill_of(root.path(), "../etc"), None);
}

// A repository's own tests may hold skills of other services among their fixtures, and its tree other agents'
// skills beside the service's own: the skill is never taken from the fixtures, the one named for the service stands
// over a shallower one of another name, and a tree of several skills with none named for it briefs none.
#[test]
fn a_servers_skill_is_the_one_named_for_it_never_a_fixture_nor_another_agents() {
  let root = tempfile::tempdir().unwrap();
  let deploy = root.path().join("bmo-research/deploy");
  let write = |path: &str, text: &str| {
    let file = deploy.join(path);

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
  };
  let skill = || agency_server::verbs::tool_brief::skill_of(root.path(), "research");

  write("tests/fixtures/skills/bmo-research-kinds/SKILL.md", "A fixture.\n");

  assert_eq!(skill(), None);

  write("a/b/c/skills/deep/SKILL.md", "Deep.\n");

  assert_eq!(skill().as_deref(), Some("Deep."));

  write("skills/plain-writing/SKILL.md", "Another agent's.\n");

  assert_eq!(skill(), None);

  write("a/b/skills/bmo-research/SKILL.md", "---\nname: bmo-research\n---\nIts own.\n");

  assert_eq!(skill().as_deref(), Some("Its own."));
}
