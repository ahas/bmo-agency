//! An agent is shown by its label, apart from the key every reference names it by (docs/role-agents.md, 「What
//! an agent row holds」): no two agents of one owner are shown alike, case aside, while another owner's agent
//! may be shown by the same name.

use std::collections::BTreeMap;

use agency_server::role_agents;
use agency_server::role_agents::{ItemSeats, RoleAgent};

use crate::support::grounds::ground_with;
use crate::support::scratch::Scratch;

fn agent(name: &str, label: Option<&str>, owner_account: Option<i64>) -> RoleAgent {
  RoleAgent {
    account: None,
    name: name.to_owned(),
    label: label.map(str::to_owned),
    role: "coder".to_owned(),
    owner_account,
    owner_unit: None,
    home_node: None,
    provider: None,
    model: None,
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
    fallbacks: Vec::new(),
    road_in_use: None,
    overrides: Vec::new(),
    ending: false,
  }
}

#[tokio::test]
async fn no_two_agents_of_one_owner_are_shown_alike() {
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
  role_agents::write(db, &agent("coder-01", Some("BL/Q38FN"), None)).await.unwrap();
  role_agents::write(db, &agent("coder-02", None, None)).await.unwrap();

  let read = role_agents::named(db, "coder-01").await.unwrap().unwrap();

  assert_eq!(read.label.as_deref(), Some("BL/Q38FN"), "a label keeps a slash");
  assert_eq!(read.shown(), "BL/Q38FN");

  let twin = |name: &str, label: Option<&str>, owner: Option<i64>| {
    let asked = agent(name, label, owner);

    async move { role_agents::shown_twin(db, &asked).await.unwrap().map(|twin| twin.name) }
  };

  assert_eq!(
    twin("coder-03", Some("bl/q38fn"), None).await.as_deref(),
    Some("coder-01"),
    "case aside"
  );
  assert_eq!(
    twin("coder-03", Some("coder-02"), None).await.as_deref(),
    Some("coder-02"),
    "another's key"
  );
  assert_eq!(
    twin("bl/q38fn", Some("Other"), None).await.as_deref(),
    Some("coder-01"),
    "a key another is shown by, case aside"
  );
  assert_eq!(twin("coder-01", Some("BL/Q38FN"), None).await, None, "its own name is its own");
  assert_eq!(twin("coder-03", Some("BL/Q38FN"), Some(7)).await, None, "another owner's agent");
}

#[tokio::test]
async fn adds_arriving_at_once_are_judged_one_after_another() {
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

  let shown_alike: Vec<RoleAgent> =
    (1..=8).map(|number| agent(&format!("coder-{number:02}"), Some("Twin"), None)).collect();
  let one_key: Vec<RoleAgent> =
    (1..=8).map(|number| agent("coder-20", Some(&format!("Key {number}")), None)).collect();
  let written = futures_util::future::join_all(
    shown_alike
      .iter()
      .chain(&one_key)
      .map(|asked| role_agents::write_alone(db, asked, true)),
  )
  .await;
  let (alike, key) = written.split_at(shown_alike.len());
  let passed = |results: &[Result<Result<(), role_agents::Clash>, store::Fault>]| {
    results.iter().filter(|result| matches!(result, Ok(Ok(())))).count()
  };

  assert_eq!(passed(alike), 1, "one of the agents shown alike is added");
  assert!(
    alike
      .iter()
      .all(|result| matches!(result, Ok(Ok(())) | Ok(Err(role_agents::Clash::Shown(_))))),
    "the rest are refused as shown alike"
  );
  assert_eq!(passed(key), 1, "one of the adds under one key is added");
  assert!(
    key
      .iter()
      .all(|result| matches!(result, Ok(Ok(())) | Ok(Err(role_agents::Clash::Named)))),
    "the rest are refused as named"
  );

  let held = role_agents::every(db).await.unwrap();

  assert_eq!(held.iter().filter(|agent| agent.label.as_deref() == Some("Twin")).count(), 1);
  assert_eq!(held.iter().filter(|agent| agent.name == "coder-20").count(), 1);
}

#[tokio::test]
async fn a_project_s_copy_keeps_its_source_s_label_and_each_place_reads_its_own() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let ground = ground_with(db.clone(), home.path(), &BTreeMap::new());

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
           "line", "provider_order", "fold_ratio")
         VALUES ('coder', 'Coder', '[]', 1, 0, 1, 1, 'worker', '[]', 0.5)"#,
      vec![],
    )
    .await;

  let source = agent("coder-01", Some("Builder"), Some(7));

  role_agents::write(db, &source).await.unwrap();

  let copied = |place: &'static str| {
    let source = source.clone();

    async move { role_agents::copy_alone(db, &source, place).await.unwrap().unwrap() }
  };
  let (copy, made) = copied("project-3").await;

  assert!(made);
  assert_eq!(copy.label.as_deref(), Some("Builder"));
  assert_eq!(copy.name, "coder-u7-9", "a copy takes no name of the person's own set");

  let mut unplaced = agent("coder-02", Some("Builder"), Some(7));

  unplaced.place = None;
  assert_eq!(
    role_agents::shown_twin(db, &unplaced).await.unwrap().map(|twin| twin.name).as_deref(),
    Some("coder-01"),
    "a seat of no place is told apart with the global ones"
  );

  let named = |place: &'static str| {
    let ground = &ground;

    async move {
      match role_agents::item_seats(ground, Some("builder"), None, "coder", Some(7), place, false)
        .await
        .unwrap()
      {
        Ok(ItemSeats::Named(seated)) => seated.name.clone(),
        _ => panic!("the label names one agent of {place}"),
      }
    }
  };

  assert_eq!(named("todo").await, "coder-01");
  assert_eq!(named("project-3").await, copy.name);

  let keyed = |place: &'static str| {
    let ground = &ground;

    async move {
      role_agents::item_seats(ground, Some("coder-01"), None, "coder", Some(7), place, false)
        .await
        .unwrap()
    }
  };

  assert!(
    matches!(keyed("project-3").await, Ok(ItemSeats::Named(seated)) if seated.name == copy.name),
    "a key of another place's seat is read as its copy in the run's place"
  );
  assert_eq!(
    keyed("project-5")
      .await
      .err()
      .and_then(|unseated| unseated.refusal("Job#1"))
      .map(|(code, _)| code),
    Some("seat-refused"),
    "and refused where the place holds no copy of it"
  );

  let mut declared = agent("coder-03", Some("Builder"), Some(7));

  declared.place = Some("project-4".to_owned());
  role_agents::write(db, &declared).await.unwrap();

  let (beside, _) = copied("project-4").await;

  assert_eq!(
    beside.label.as_deref(),
    Some("Coder"),
    "a label its place already reads gives way to the role's"
  );
}
