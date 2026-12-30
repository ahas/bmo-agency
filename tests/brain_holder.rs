//! What agency declares as its standing line in every agent's brain (`deploy/brain-holder.toml`), checked as the
//! file the deployment declares: every memory says when it is recalled and what to do, and the line about work
//! running in the background is there, since a notice about such work is worth nothing to its reader without the
//! check it sends them to (docs/agent-control.md, 「Every queue notice is one line」).

use std::path::Path;

const FILE: &str = "deploy/brain-holder.toml";

fn memories() -> Vec<toml::Value> {
  let read =
    std::fs::read_to_string(Path::new(FILE)).unwrap_or_else(|why| panic!("{FILE} was not read: {why}"));
  let held: toml::Value = toml::from_str(&read).unwrap_or_else(|why| panic!("{FILE} does not read: {why}"));

  held["memory"].as_array().unwrap_or_else(|| panic!("{FILE} holds no memories")).clone()
}

#[test]
fn every_held_memory_stands_before_every_turn_and_says_what_to_do() {
  let held = memories();

  assert!(!held.is_empty(), "{FILE} declares no memory");

  for one in &held {
    let key = one["key"].as_str().unwrap_or_default();

    assert_eq!(one["always"].as_bool(), Some(true), "{key} stands before every turn");
    for field in ["key", "type", "text"] {
      let said = one[field].as_str().unwrap_or_default();

      assert!(!said.is_empty(), "{key} declares no {field}");
    }

    assert!(key.starts_with("agency."), "{key} is not named for this service");
  }
}

#[test]
fn the_held_line_sends_its_reader_to_the_background_run_s_own_log() {
  let found = memories()
    .into_iter()
    .filter(|one| one["situations"][0].as_str().is_some_and(|said| said.contains("background")))
    .collect::<Vec<_>>();

  assert_eq!(found.len(), 1, "the line about background work stands once: {found:?}");

  let one = &found[0];
  let text = one["text"].as_str().unwrap_or_default();

  // "alive" stands for what is not an answer, which is the mistake the line exists to stop.
  for said in ["log", "fail", "alive"] {
    assert!(text.contains(said), "{said} in {text}");
  }
}

#[test]
fn the_held_line_on_skills_saves_a_personal_one_unless_built_in_is_said() {
  let held = memories();
  let one = held.iter().find(|one| one["key"].as_str() == Some("agency.skill")).unwrap();
  let text = one["text"].as_str().unwrap_or_default();

  for said in [
    "personal skill by default",
    "bmo/skill_put",
    "only when that person plainly says built-in",
  ] {
    assert!(text.contains(said), "{said}: {text}");
  }
}

#[test]
fn the_held_line_on_jobs_waits_on_the_owner_only_for_what_he_stopped_or_held() {
  let held = memories();
  let one = held.iter().find(|one| one["key"].as_str() == Some("agency.when")).unwrap();
  let text = one["text"].as_str().unwrap_or_default();

  assert!(
    text.contains("Only what the owner himself stopped or held waits for his word"),
    "{text}"
  );
  assert!(text.contains("waitsFor") && !text.contains("only on the owner's word"), "{text}");
  for said in ["take a hold off once", "put merged work live"] {
    assert!(text.contains(said), "{said}: {text}");
  }
}
