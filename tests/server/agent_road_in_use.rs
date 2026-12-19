//! The road of its list an agent runs on now (docs/role-agents.md, 「An agent's roads」): its row marks it, a run
//! walks the list from it round to the first again, and a move of the mark holds only from the road a run read.

use agency_server::order::Entry;
use agency_server::road::Road;
use agency_server::role_agents::{self, RoleAgent};

use crate::support::scratch::Scratch;

fn entry(model: &str) -> Entry {
  Entry {
    provider: "claude-code".to_owned(),
    account: None,
    model: model.to_owned(),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  }
}

fn agent(name: &str, roads: &[&str], mark: Option<&str>) -> RoleAgent {
  RoleAgent {
    name: name.to_owned(),
    label: None,
    role: "coder".to_owned(),
    owner_account: None,
    owner_unit: None,
    home_node: None,
    provider: Some("claude-code".to_owned()),
    account: None,
    model: Some(roads[0].to_owned()),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
    enabled: true,
    keeps_cache: false,
    place: Some("todo".to_owned()),
    rest: false,
    peak_rest: false,
    peak_work_until: None,
    project_use: true,
    declared: false,
    editable: true,
    fixed: Vec::new(),
    locked: false,
    withdrawn: false,
    mcp_off: Vec::new(),
    declared_from: None,
    declared_by: None,
    copied_from: None,
    sessions: Default::default(),
    fold_ratio: None,
    prompt: None,
    bundles: None,
    skills: None,
    added_at: 0,
    follows_asker: None,
    fallbacks: roads[1..].iter().map(|model| entry(model)).collect(),
    road_in_use: mark.map(|model| Road::of(&entry(model))),
    overrides: Vec::new(),
    ending: false,
  }
}

fn models(roads: Vec<Entry>) -> Vec<String> {
  roads.into_iter().map(|road| road.model).collect()
}

#[test]
fn a_run_walks_the_list_from_the_road_in_use_round_to_the_first() {
  let held = agent("coder-01", &["a", "b", "c"], Some("b"));

  assert_eq!(held.in_use(), 1);
  assert_eq!(models(held.walk()), ["b", "c", "a"]);
  assert_eq!(held.road().map(|road| road.model), Some("b".to_owned()));
  assert_eq!(models(held.roads()), ["a", "b", "c"], "the list keeps its rank");
}

#[test]
fn a_mark_that_names_no_road_of_the_list_stands_for_the_first() {
  let none = agent("coder-01", &["a", "b", "c"], None);
  let gone = agent("coder-01", &["a", "b", "c"], Some("d"));

  for held in [none, gone] {
    assert_eq!(held.in_use(), 0);
    assert_eq!(models(held.walk()), ["a", "b", "c"]);
    assert_eq!(held.road().map(|road| road.model), Some("a".to_owned()));
  }
}

#[tokio::test]
async fn the_road_in_use_moves_only_from_the_road_the_row_marks() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
           "line", "provider_order", "fold_ratio")
         VALUES ('coder', 'Coder', '[]', 1, 0, 1, 1, 'worker', '[]', 0.5)"#,
      vec![],
    )
    .await;
  role_agents::write(db, &agent("coder-01", &["a", "b", "c"], None)).await.unwrap();

  let marked = || async { role_agents::named(db, "coder-01").await.unwrap().unwrap().road_in_use };
  let (a, b, c) = (Road::of(&entry("a")), Road::of(&entry("b")), Road::of(&entry("c")));

  assert_eq!(marked().await, None);
  assert!(
    !role_agents::road_moved(db, "coder-01", Some(&b), &entry("c")).await.unwrap(),
    "a stale `from`"
  );
  assert_eq!(marked().await, None);
  assert!(role_agents::road_moved(db, "coder-01", None, &entry("b")).await.unwrap());
  assert_eq!(marked().await, Some(b.clone()));
  assert!(
    !role_agents::road_moved(db, "coder-01", None, &entry("c")).await.unwrap(),
    "the loser of a race"
  );
  assert_eq!(marked().await, Some(b.clone()));
  assert!(!role_agents::road_moved(db, "coder-01", Some(&a), &entry("c")).await.unwrap());
  assert!(role_agents::road_moved(db, "coder-01", Some(&b), &entry("c")).await.unwrap());
  assert_eq!(marked().await, Some(c));
}
