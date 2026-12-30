//! The tool brief (docs/agent-control.md, 「The tool brief」): the tool a call names, the words its situation is read
//! by, the text a describe printed, the lessons a brain reading holds, what is left of it in the place, in what order and
//! once, and nothing marked of a part that was not read.

use std::collections::BTreeMap;
use std::path::Path;

use agency_server::verbs::behind::{collect, collect_later};
use agency_server::verbs::hook_text::{HookText, limit, units};
use agency_server::verbs::tool_brief::{
  Parts, Reading, ToolText, described_text, leave_parts, lessons_in, lessons_read, reading, situation_of,
  tool_named, tool_skill_of,
};
use serde_json::{Value, json};
use tokio::process::Command;

#[test]
fn the_tool_a_call_names_is_its_namespace_and_name_and_through_the_toolbook_the_tool_it_names() {
  assert_eq!(tool_named(&json!({ "tool_name": "mcp__bmo__send" })).as_deref(), Some("bmo/send"));
  assert_eq!(
    tool_named(&json!({ "tool_name": "mcp__toolbook__call", "tool_input": { "tool": "voice/generate" } }))
      .as_deref(),
    Some("voice/generate")
  );
  assert_eq!(
    tool_named(
      &json!({ "tool_name": "mcp__toolbook__describe", "tool_input": { "tool": "voice/generate" } })
    ),
    None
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

  assert_eq!(lessons_in(&printed).unwrap(), ["- Own first.", "- Shared second.", "- Shared third."]);
  assert_eq!(
    lessons_in(&json!({ "memories": [], "base": [row("Only shared.")] }).to_string()).unwrap(),
    ["- Only shared."]
  );

  for unread in ["the agent \"worker\" has no brain", "[]", "{\"memories\": 1}", "{\"error\": \"x\"}"] {
    assert_eq!(lessons_in(unread), None, "{unread}");
  }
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

#[test]
fn nothing_read_hands_nothing_and_leaves_the_tool_to_its_next_call() {
  let place = tempfile::tempdir().unwrap();
  let payload = call_of("send");
  let unread = Parts {
    tool: Reading::Unread,
    lessons: Reading::Unread,
  };

  leave_parts(place.path(), &payload, unread);

  assert_eq!(hook(place.path(), &payload), "");
  assert!(marks(place.path(), "session-a").is_empty());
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

fn call_of(tool: &str) -> Value {
  json!({ "tool_name": format!("mcp__bmo__{tool}"), "session_id": "session-a" })
}

// A manual of 34,000 characters and more, its last sections each naming one tool.
fn long_manual() -> String {
  let filler = |name: &str| format!("## {name}\n\n{}\n\n", "words\n".repeat(950));
  let mut manual = String::from("# The manual\n\nHow to read it.\n\n");

  for at in 0..6 {
    manual.push_str(&filler(&format!("Part {at}")));
  }

  manual.push_str("## Listing\n\nCall brain_list first.\n\n## Learning\n\nCall brain_learn after.\n");
  manual
}

fn parts(own: &str, manual: &str, lessons: Reading<Vec<String>>) -> Parts {
  Parts {
    tool: Reading::Got(ToolText {
      own: Some(own.to_owned()),
      tool_skill: None,
      manual: Some(manual.to_owned()),
      server: "brain".to_owned(),
      skill: None,
    }),
    lessons,
  }
}

fn hook(place: &Path, payload: &Value) -> String {
  let mut context = HookText::default();

  collect(place, payload, &mut context);
  collect_later(place, payload, &mut context);

  context.text().unwrap_or_default()
}

fn every_hook(place: &Path, payload: &Value) -> Vec<String> {
  std::iter::from_fn(|| Some(hook(place, payload)).filter(|text| !text.is_empty())).collect()
}

fn marks(place: &Path, recipient: &str) -> Vec<String> {
  std::fs::read_to_string(place.join("tool-briefs").join(format!("{recipient}.txt")))
    .unwrap_or_default()
    .lines()
    .map(str::to_owned)
    .collect()
}

#[test]
fn the_first_hook_holds_the_lessons_and_what_names_the_tool_ahead_of_the_rest() {
  let place = tempfile::tempdir().unwrap();
  let manual = long_manual();
  let lesson = format!("- {}", "careful\n".repeat(500));
  let payload = call_of("brain_list");

  assert!(manual.len() > 34_000);
  leave_parts(place.path(), &payload, parts("Lists.", &manual, Reading::Got(vec![lesson.clone()])));

  let handed = every_hook(place.path(), &payload);
  let first = &handed[0];
  let at = |text: &str| first.find(text).unwrap_or_else(|| panic!("{text} is missing: {first}"));

  assert!(handed.iter().all(|one| units(one) <= limit()));
  assert!(at("careful") < at("Lists.") && at("Lists.") < at("Call brain_list first."), "{first}");
  assert_eq!(first.matches("careful").count(), 500, "{first}");
  assert_eq!(handed.join("").matches("careful").count(), 500);
  assert_eq!(handed.join("").matches("words").count(), 5_700);
  assert_eq!(handed.join("").matches("Call brain_learn after.").count(), 1);
}

#[test]
fn a_second_tool_of_a_manual_adds_its_own_words_and_brings_its_waiting_sections_forward() {
  let place = tempfile::tempdir().unwrap();
  let manual = long_manual();
  let (listing, learning) = (call_of("brain_list"), call_of("brain_learn"));

  leave_parts(place.path(), &listing, parts("Lists.", &manual, Reading::Nothing));

  let first = hook(place.path(), &listing);

  assert!(!first.contains("Call brain_learn after."), "{first}");

  let lesson = Reading::Got(vec!["- Learn once.".to_owned()]);

  leave_parts(place.path(), &learning, parts("Learns.", &manual, lesson));

  let second = hook(place.path(), &learning);

  assert!(second.contains("Learn once.") && second.contains("Learns."), "{second}");
  assert!(second.contains("Call brain_learn after."), "{second}");

  let handed = [first, second]
    .into_iter()
    .chain(every_hook(place.path(), &learning))
    .collect::<String>();

  assert_eq!(handed.matches("How to read it.").count(), 1);
  assert_eq!(handed.matches("words").count(), 5_700);
  assert_eq!(handed.matches("Call brain_learn after.").count(), 1);
}

#[test]
fn two_tools_briefed_at_once_hand_their_manual_once() {
  let place = tempfile::tempdir().unwrap();
  let manual = long_manual();

  std::thread::scope(|scope| {
    for tool in ["brain_list", "brain_learn"] {
      scope.spawn(|| leave_parts(place.path(), &call_of(tool), parts(tool, &manual, Reading::Nothing)));
    }
  });

  let handed = every_hook(place.path(), &call_of("brain_list")).join("");

  assert_eq!(handed.matches("How to read it.").count(), 1);
}

#[test]
fn a_part_that_was_not_read_is_not_marked_and_marks_are_each_recipient_s_own() {
  let place = tempfile::tempdir().unwrap();
  let session = call_of("brain_list");
  let mut subagent = call_of("brain_list");

  subagent["agent_id"] = json!("a1");

  // A line of the old form says nothing of what was handed whole.
  std::fs::create_dir_all(place.path().join("tool-briefs")).unwrap();
  std::fs::write(place.path().join("tool-briefs/session-a.txt"), "bmo/brain_list\nskill:brain\n").unwrap();

  leave_parts(place.path(), &subagent, parts("Lists.", "A manual.", Reading::Unread));

  assert!(marks(place.path(), "session-a-a1").iter().any(|line| line == "tool:bmo/brain_list"));
  assert!(!marks(place.path(), "session-a-a1").iter().any(|line| line.starts_with("lessons:")));
  assert_eq!(marks(place.path(), "session-a"), ["bmo/brain_list", "skill:brain"]);

  leave_parts(place.path(), &session, parts("Lists.", "A manual.", Reading::Nothing));

  assert!(marks(place.path(), "session-a").iter().any(|line| line == "lessons:bmo/brain_list"));
  assert!(hook(place.path(), &session).contains("A manual."));
}

#[tokio::test]
async fn a_refusal_that_leaves_nothing_to_read_is_told_from_a_call_not_answered() {
  let refusing = |said: &str| {
    let mut command = Command::new("sh");

    command.args(["-c", &format!("echo '{said}' >&2; exit 1")]);
    command
  };
  let read = |mut command: Command| async move { reading(&mut command, "mail/read").await };

  assert_eq!(read(refusing("refused: ERROR: Tool mail/read not found")).await, Reading::Nothing);
  assert_eq!(read(refusing("the run works for no chat agent")).await, Reading::Nothing);
  assert_eq!(read(refusing("the brain did not answer")).await, Reading::Unread);
  assert_eq!(read(Command::new("/nonexistent/bmo")).await, Reading::Unread);
}

#[tokio::test]
async fn a_lesson_read_that_failed_leaves_its_cause_and_one_that_found_nothing_leaves_no_line() {
  let data = tempfile::tempdir().unwrap();
  let env = BTreeMap::from([("BMO_DATA_DIR".to_owned(), data.path().display().to_string())]);
  let shell = |script: &str| {
    let mut command = Command::new("sh");

    command.args(["-c", script]);
    command
  };
  let read = |mut command: Command| {
    let env = &env;

    async move { lessons_read(&mut command, env).await }
  };
  let cuts = data.path().join("agency/brief-cuts");

  let none = shell("echo '{\"memories\": []}'");
  let no_brain = shell("echo 'the run works for no chat agent' >&2; exit 1");

  assert_eq!(read(none).await, Reading::Got(vec![]));
  assert_eq!(read(no_brain).await, Reading::Nothing);
  assert!(!cuts.exists());

  assert_eq!(read(shell("echo 'secret words' >&2; exit 3")).await, Reading::Unread);
  assert_eq!(read(shell("echo 'secret words'")).await, Reading::Unread);
  assert_eq!(read(Command::new("/nonexistent/bmo")).await, Reading::Unread);

  let text = std::fs::read_to_string(&cuts).unwrap();
  let causes: Vec<&str> = text.lines().map(|line| line.split_once(' ').unwrap().1).collect();

  assert_eq!(
    causes,
    ["bmo/brain_list exit status: 3", "bmo/brain_list unreadable", "bmo/brain_list unrun"],
    "{text}"
  );
  assert!(!text.contains("secret"), "{text}");
}

#[test]
fn a_skill_longer_than_one_hand_is_read_to_its_end() {
  let root = tempfile::tempdir().unwrap();
  let skill = root.path().join("bmo-long/deploy/skills/bmo-long");

  std::fs::create_dir_all(&skill).unwrap();
  std::fs::write(skill.join("SKILL.md"), format!("{}The end.", "word ".repeat(6_000))).unwrap();

  let read = agency_server::verbs::tool_brief::skill_of(root.path(), "long").unwrap();

  assert!(read.ends_with("The end."));
}

#[test]
fn a_tool_s_own_skill_comes_ahead_of_its_manual_with_its_first_call() {
  let root = tempfile::tempdir().unwrap();
  let skill = root.path().join("bmo-node/deploy/skills/bmo-tools-pc");

  std::fs::create_dir_all(&skill).unwrap();
  std::fs::write(skill.join("SKILL.md"), "---\nname: bmo-tools-pc\n---\n\n# Screen\n\nAct at once.\n")
    .unwrap();

  let read = tool_skill_of(root.path(), "node", "bmo/pc").unwrap();

  assert!(read.starts_with("# Screen"), "{read}");
  assert_eq!(tool_skill_of(root.path(), "node", "bmo/say"), None);
  assert_eq!(tool_skill_of(root.path(), "receiver", "bmo/pc"), None);
  assert_eq!(tool_skill_of(root.path(), "node", "bmo/../pc_news"), None);
  // The one skill the tree holds is that tool's alone, so no other tool of the service is briefed with it.
  assert_eq!(agency_server::verbs::tool_brief::skill_of(root.path(), "node"), None);

  let place = tempfile::tempdir().unwrap();
  let payload = call_of("pc");
  let mut given = parts("Sees a PC.", &long_manual(), Reading::Got(vec![]));

  if let Reading::Got(text) = &mut given.tool {
    text.tool_skill = Some(read);
  }

  leave_parts(place.path(), &payload, given);

  let first = hook(place.path(), &payload);
  let at = |text: &str| first.find(text).unwrap_or_else(|| panic!("{text} is missing: {first}"));

  assert!(
    at("Sees a PC.") < at("Act at once.") && at("Act at once.") < at("How to read it."),
    "{first}"
  );
}
