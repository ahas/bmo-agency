//! The roles policy (docs/agent-roles.md, 「The roles the policy seeds」): the seventeen seeded roles with their
//! lines, caps, sessions, descriptions, provider prompts and orders, the defaults nothing names, the
//! supervisor bundles and the shape of a role's name.

use policy::roles::*;
use regex::Regex;

#[test]
fn the_policy_seeds_the_seventeen_roles_in_the_order_a_screen_lists_them() {
  let names: Vec<&str> = ROLES.roles.iter().map(|role| role.name.as_str()).collect();

  assert_eq!(
    names,
    [
      "worker",
      "coder",
      "scout",
      "verifier",
      "producer",
      "voyager",
      "seeker",
      "translator",
      "note-assistant",
      "narrator",
      "reviewer",
      "picture-reader",
      "challenge-reader",
      "screen-watcher",
      "talk-listener",
      "speech-mender",
      "research-reviewer"
    ]
  );
}

#[test]
fn each_role_starts_with_the_agents_the_owner_decided() {
  let caps: Vec<(&str, i64)> = ROLES.roles.iter().map(|role| (role.name.as_str(), role.agents)).collect();

  for (name, cap) in [
    ("worker", 3),
    ("coder", 3),
    ("scout", 1),
    ("verifier", 1),
    ("producer", 2),
    ("translator", 1),
    ("note-assistant", 1),
    ("narrator", 1),
    ("reviewer", 1),
  ] {
    assert!(caps.contains(&(name, cap)), "{name} starts with {cap} agents: {caps:?}");
  }
}

// Which providers an installation registers is its own, so the policy names none of them and no model.
#[test]
fn no_role_names_a_model_and_every_role_names_its_line() {
  for role in &ROLES.roles {
    assert!(role.order.is_empty(), "{} names a model", role.name);
    assert!(
      ["worker", "search", "browse", "plain", "translate"].contains(&role.line.as_str()),
      "{}",
      role.name
    );
  }
}

#[test]
fn every_feature_names_a_seeded_role() {
  for function in &ROLES.functions {
    assert!(ROLES.holds(&function.role), "{} names {}", function.name, function.role);
    assert!(function.told_with.as_deref().is_none_or(|role| ROLES.holds(role)), "{}", function.name);
  }
}

#[test]
fn only_the_coder_carries_a_provider_prompt_and_only_on_claude_code() {
  let carrying: Vec<(&str, Vec<&str>)> = ROLES
    .roles
    .iter()
    .filter(|role| !role.provider_prompts.is_empty())
    .map(|role| (role.name.as_str(), role.provider_prompts.keys().map(String::as_str).collect()))
    .collect();

  assert_eq!(carrying, [("coder", vec!["claude-code"])]);
}

#[test]
fn the_defaults_nothing_names_are_seeded_roles_and_each_bundle_a_role_gives_is_declared() {
  for role in [&ROLES.job, &ROLES.translate, &ROLES.aloud, &ROLES.review] {
    assert!(ROLES.holds(role), "{role} is seeded");
  }

  assert!(ROLES.default_role("worker"));
  assert!(!ROLES.default_role("producer"), "the producer is a role one names, and may go");
  assert_eq!(ROLES.supervisor, ["room.chat", "room.send", "web.read"]);
  assert!(ROLES.supervisor.contains(&ROLES.send));

  for role in &ROLES.roles {
    for bundle in &role.bundles {
      assert!(ROLES.declares_bundle(bundle), "{} names {bundle}, which is no bundle", role.name);
    }
  }
}

#[test]
fn a_roles_name_is_kebab_case() {
  let shape = Regex::new(&ROLES.name_pattern).unwrap();

  for role in &ROLES.roles {
    assert!(shape.is_match(&role.name), "{}", role.name);
  }

  assert!(!shape.is_match("Worker"));
  assert!(!shape.is_match("co_worker"));
}

#[test]
fn every_seeded_role_carries_the_label_a_log_keeps_of_it() {
  for role in &ROLES.roles {
    assert!(!role.label.trim().is_empty(), "{} carries no label", role.name);
    assert!(
      role.label.chars().count() <= ROLES.label_most,
      "{}'s label is past the policy's length",
      role.name
    );
  }
}

#[test]
fn every_role_declares_its_description() {
  for role in &ROLES.roles {
    let description = role.description.as_deref().unwrap_or_default();

    assert!(!description.trim().is_empty(), "{} states no description", role.name);
  }
}

#[test]
fn the_scout_and_the_verifier_are_worker_line_roles_with_one_agent_each() {
  for (name, prompt) in [("scout", "scout.md"), ("verifier", "verifier.md")] {
    let role = ROLES.role(name).unwrap();

    assert_eq!(role.line, "worker", "{name}");
    assert_eq!(role.agents, 1, "{name} is seeded with one agent");
    assert_eq!(role.prompt.as_deref(), Some(prompt), "{name}");
    assert_eq!(role.bundles, ["queue.read", "web.read", "brain.lessons"], "{name}");
    assert!(role.order.is_empty(), "{name}'s one agent follows the supervisor that asks it");
  }
}

#[test]
fn the_note_assistant_reaches_nothing_and_starts_on_a_main_model_that_thinks() {
  let assistant = ROLES.role("note-assistant").unwrap();

  assert_eq!(
    assistant.line, "plain",
    "the line whose system prompt is the instructions its caller hands in, and nothing else"
  );
  assert_eq!(assistant.prompt, None, "the note unit hands every session its instructions");
  assert!(assistant.bundles.is_empty(), "the note assistant reaches nothing itself");
  assert_eq!(
    assistant.sessions,
    Sessions::Fresh,
    "agency keeps no session for an agent carrying every note's asks; its caller names the one a talk continues"
  );
  let first = assistant.first_road.as_ref().unwrap();

  assert_eq!((first.model, first.thinking), (Tier::Main, Some(true)));
  assert!(!ROLES.default_role("note-assistant"), "the note assistant is a role its caller names");
}
