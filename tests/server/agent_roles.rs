//! The roles as the store keeps them (docs/agent-roles.md, 「What a role row holds」): every field read off a
//! role's row at every use, and a role the store does not hold giving nothing.

use agency_server::agent_roles::{bundles_of, named, prompt_of, provider_prompt, provider_prompts};

use crate::support::scratch::Scratch;

#[tokio::test]
async fn a_roles_row_is_read_whole_and_a_role_the_store_does_not_hold_gives_nothing() {
  let scratch = Scratch::new().await;

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "prompt", "position", "created_at",
           "updated_at", "description", "line", "provider_order", "fold_ratio")
         VALUES ('making', 'Making', '["web.read"]', 1, 'Make it.', 0, 1, 1, 'What making is for.', 'worker',
           '[{"provider":"deepseek","model":"deepseek-flash","effort":"low"}]', 0.5)"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;

  let making = named(scratch.db(), "making").await.unwrap().unwrap();

  assert_eq!(making.max_concurrent, 1);
  assert_eq!(making.line, "worker");
  assert_eq!(making.order.entry("deepseek").and_then(|entry| entry.effort.as_deref()), Some("low"));
  assert_eq!(making.fold_ratio, 0.5);
  assert_eq!(bundles_of(scratch.db(), "making").await.unwrap(), ["web.read"]);
  assert_eq!(prompt_of(scratch.db(), "making").await.unwrap().as_deref(), Some("Make it."));
  scratch
    .run(
      r#"INSERT INTO "role_provider_prompts" ("role", "provider", "prompt", "updated_at")
         VALUES ('making', 'claude-code', 'Use your subagents.', 1)"#,
      vec![],
    )
    .await;
  assert_eq!(
    provider_prompt(scratch.db(), "making", "claude-code").await.unwrap().as_deref(),
    Some("Use your subagents.")
  );
  assert!(provider_prompt(scratch.db(), "making", "deepseek").await.unwrap().is_none());
  assert_eq!(provider_prompts(scratch.db(), "making").await.unwrap().len(), 1);

  assert!(named(scratch.db(), "nobody").await.unwrap().is_none());
  assert!(bundles_of(scratch.db(), "nobody").await.unwrap().is_empty());
}

// An agent of a role on Claude Code, on a model, with an advisor.
fn advised(name: &str, model: &str, advisor: &str) -> agency_server::role_agents::RoleAgent {
  agency_server::role_agents::RoleAgent {
    account: None,
    name: name.to_owned(),
    label: None,
    role: "translating".to_owned(),
    owner_account: None,
    owner_unit: None,
    home_node: None,
    provider: Some("claude-code".to_owned()),
    model: Some(model.to_owned()),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: Some(advisor.to_owned()),
    enabled: true,
    keeps_cache: false,
    place: Some("todo".to_owned()),
    rest: false,
    declared: false,
    editable: true,
    fixed: Vec::new(),
    locked: false,
    withdrawn: false,
    mcp_off: Vec::new(),
    declared_from: None,
    sessions: Default::default(),
    fold_ratio: None,
    prompt: None,
    bundles: None,
    skills: None,
    added_at: 0,
    follows_asker: None,
    fallbacks: Vec::new(),
  }
}

/// a run that holds no seat — a translation — goes out as the agent its road was taken from, with that agent's
/// advisor: the first free agent on the road, a busy one passed over, and each model's own
#[tokio::test]
async fn a_run_that_holds_no_seat_goes_out_as_the_agent_its_road_was_taken_from() {
  let scratch = Scratch::new().await;

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at",
           "updated_at", "line", "provider_order", "fold_ratio")
         VALUES ('translating', 'Translating', '[]', 1, 0, 1, 1, 'translate', '[]', 0.5)"#,
      vec![],
    )
    .await;

  let role = named(scratch.db(), "translating").await.unwrap().unwrap();
  let agents = vec![
    advised("tr-a", "claude-sonnet-5", "opus"),
    advised("tr-b", "claude-sonnet-5", "fable"),
    advised("tr-c", "claude-opus-5-5", "fable"),
  ];
  let taken = |role: &agency_server::agent_roles::AgentRole, model: &str| {
    role
      .agent_of_road("claude-code", model, None)
      .map(|agent| (agent.name.clone(), agent.advisor.clone().unwrap_or_default()))
  };

  let free = role.clone().seated(agents.clone(), &[]);

  assert_eq!(taken(&free, "claude-sonnet-5"), Some(("tr-a".to_owned(), "opus".to_owned())));
  assert_eq!(taken(&free, "claude-opus-5-5"), Some(("tr-c".to_owned(), "fable".to_owned())));
  assert_eq!(taken(&free, "claude-haiku-5-5"), None);

  let busy = role.seated(agents, &["tr-a".to_owned()]);

  assert_eq!(taken(&busy, "claude-sonnet-5"), Some(("tr-b".to_owned(), "fable".to_owned())));
}

// A seat at rest takes no new run, so its road comes after every working seat's, a busy one's among them: a run
// reading the role's roads first goes out on a road a working seat stands on (docs/role-agents.md, 「A seat at
// rest」).
#[tokio::test]
async fn a_resting_agents_road_comes_after_every_working_agents() {
  let scratch = Scratch::new().await;

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at",
           "updated_at", "line", "provider_order", "fold_ratio")
         VALUES ('translating', 'Translating', '[]', 1, 0, 1, 1, 'translate', '[]', 0.5)"#,
      vec![],
    )
    .await;

  let role = named(scratch.db(), "translating").await.unwrap().unwrap();
  let mut resting = advised("tr-rest", "claude-opus-5-5", "fable");

  resting.rest = true;

  let seated =
    role.seated(vec![resting, advised("tr-work", "claude-sonnet-5", "opus")], &["tr-work".to_owned()]);
  let models: Vec<&str> = seated.order.entries.iter().map(|entry| entry.model.as_str()).collect();

  assert_eq!(
    models,
    ["claude-sonnet-5", "claude-opus-5-5"],
    "the busy working agent's road leads, and the free resting agent's comes last"
  );
}

// Every agent's first road stands before any agent's second, the free working agent's before the busy one's and the
// resting agent's lists after both, and one model on two accounts is two roads (docs/role-agents.md, 「An agent's
// roads」).
#[tokio::test]
async fn a_roles_roads_are_every_agents_roads_depth_by_depth_each_account_once() {
  let scratch = Scratch::new().await;

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at",
           "updated_at", "line", "provider_order", "fold_ratio")
         VALUES ('translating', 'Translating', '[]', 1, 0, 1, 1, 'translate', '[]', 0.5)"#,
      vec![],
    )
    .await;

  let role = named(scratch.db(), "translating").await.unwrap().unwrap();
  let on = |name: &str, first: &str, second: &str| {
    let mut agent = advised(name, "claude-opus-5-5", "fable");

    agent.account = Some(first.to_owned());
    agent.fallbacks = vec![agency_server::order::Entry {
      account: Some(second.to_owned()),
      ..agent.entry().unwrap()
    }];
    agent
  };
  let mut resting = on("tr-rest", "login-4", "login-1");

  resting.rest = true;

  let seated = role.seated(
    vec![resting, on("tr-busy", "login-1", "shared"), on("tr-free", "login-2", "shared")],
    &["tr-busy".to_owned()],
  );
  let roads: Vec<(&str, &str)> = seated
    .order
    .entries
    .iter()
    .zip(&seated.road_agents)
    .map(|(entry, agent)| (entry.account.as_deref().unwrap(), agent.as_str()))
    .collect();

  assert_eq!(
    roads,
    [
      ("login-2", "tr-free"),
      ("login-1", "tr-busy"),
      ("shared", "tr-free"),
      ("login-4", "tr-rest")
    ]
  );
  assert_eq!(
    seated
      .agent_of_road("claude-code", "claude-opus-5-5", Some("login-1"))
      .map(|agent| agent.name.as_str()),
    Some("tr-busy")
  );
}

// A launch takes the seats its account may take, and the deployment's own, of no account, the seats of no account
// alone; an agent on the model it may not take is named with why, one of another road is not (docs/role-agents.md,
// 「Which agent a run takes」).
// This machine's own space is the platform's (docs/role-agents.md, 「What an agent is」): an agent of no account or of
// an account the relations answer a platform administrator runs here where nothing places it elsewhere, and one of
// another account or of a unit never does.
#[test]
fn only_the_platforms_and_a_platform_administrators_agents_run_on_this_machine() {
  let filed = |name: &str, account: Option<i64>, unit: Option<i64>| agency_server::role_agents::RoleAgent {
    owner_account: account,
    owner_unit: unit,
    ..advised(name, "model-a", "none")
  };

  assert_eq!(filed("platform", None, None).foreign_here(false), None);
  assert_eq!(filed("owners", Some(1), None).foreign_here(true), None);

  let person = filed("persons", Some(65), None).foreign_here(false).unwrap();

  assert!(
    person.starts_with("foreign-machine:") && person.contains("persons") && person.contains("account 65"),
    "{person}"
  );
  assert!(filed("units", None, Some(4)).foreign_here(true).unwrap().contains("unit 4"));
}

#[test]
fn a_launch_of_no_account_takes_the_seats_of_no_account_and_names_why_it_takes_no_other() {
  use agency_server::role_agents::Launcher;

  let filed = |name: &str, account: Option<i64>, unit: Option<i64>| agency_server::role_agents::RoleAgent {
    role: "coder".to_owned(),
    provider: Some("registered".to_owned()),
    owner_account: account,
    owner_unit: unit,
    ..advised(name, "example-q38fn", "none")
  };
  let deployment = Launcher {
    account: None,
    run_place: None,
  };
  let owners = filed("owners", Some(1), None);
  let platform = filed("platform", None, None);
  let units = filed("units", None, Some(4));

  assert!(platform.candidate_for("coder", "example-q38fn", &deployment));
  assert!(platform.candidate_for("coder", "registered/example-q38fn", &deployment));
  assert!(!owners.candidate_for("coder", "example-q38fn", &deployment));
  assert!(!units.candidate_for("coder", "example-q38fn", &deployment));
  assert_eq!(
    owners.untaken_for("coder", "example-q38fn", &deployment).as_deref(),
    Some("filed under account 1, which the deployment's own launch, of no account, may not take")
  );

  // An account's launch takes its own seats, and neither another account's nor the deployment's own.
  let ones = Launcher {
    account: Some(1),
    run_place: None,
  };
  let persons = Launcher {
    account: Some(60),
    run_place: None,
  };

  assert!(owners.candidate_for("coder", "example-q38fn", &ones));
  assert!(!owners.candidate_for("coder", "example-q38fn", &persons));
  assert_eq!(
    platform.untaken_for("coder", "example-q38fn", &persons).as_deref(),
    Some("the deployment's own seat, which a launch of account 60 may not take")
  );

  let off = agency_server::role_agents::RoleAgent {
    enabled: false,
    ..platform.clone()
  };

  assert_eq!(off.untaken_for("coder", "example-q38fn", &deployment).as_deref(), Some("switched off"));
  assert_eq!(platform.untaken_for("coder", "claude-opus-5", &persons), None);
  assert_eq!(platform.untaken_for("worker", "example-q38fn", &persons), None);
}

// No launch takes a declaration, which only the agents people are given start from (docs/role-agents.md, 「What an
// agent is」).
#[test]
fn no_launch_takes_a_declaration() {
  use agency_server::role_agents::Launcher;

  let seat = agency_server::role_agents::RoleAgent {
    role: "coder".to_owned(),
    provider: Some("registered".to_owned()),
    owner_account: Some(1),
    ..advised("o55-01", "example-q38fn", "none")
  };
  let declaration = agency_server::role_agents::RoleAgent {
    name: "platform-coder".to_owned(),
    owner_account: None,
    declared: true,
    editable: true,
    fixed: Vec::new(),
    locked: false,
    withdrawn: false,
    mcp_off: Vec::new(),
    declared_from: None,
    ..seat.clone()
  };
  let owners = Launcher {
    account: Some(1),
    run_place: None,
  };
  let deployment = Launcher {
    account: None,
    run_place: None,
  };

  assert!(seat.candidate_for("coder", "example-q38fn", &owners));

  for launcher in [&owners, &deployment] {
    assert!(!declaration.candidate_for("coder", "example-q38fn", launcher));
    assert_eq!(
      declaration.untaken_for("coder", "example-q38fn", launcher).as_deref(),
      Some("a declaration the agents people are given are made from, which takes no run")
    );
  }
}

// A project that holds no seat of a role the launch may take is served by the global seats, and one that holds
// one, switched on or not, by its own alone (docs/role-agents.md, 「The place a seat belongs to」).
#[test]
fn a_project_holding_no_seat_of_a_role_is_served_by_the_global_ones() {
  use agency_server::role_agents::serving_place;

  let seat = |role: &str, account: i64, place: &str| agency_server::role_agents::RoleAgent {
    role: role.to_owned(),
    owner_account: Some(account),
    place: Some(place.to_owned()),
    ..advised("seat", "example-q38fn", "none")
  };
  let own = agency_server::role_agents::RoleAgent {
    enabled: false,
    ..seat("coder", 60, "project-7")
  };
  let agents = [
    seat("coder", 60, "todo"),
    own,
    seat("verifier", 60, "project-8"),
    seat("coder", 61, "project-8"),
  ];

  assert_eq!(serving_place(&agents, "coder", Some("60"), "project-7"), "project-7");
  assert_eq!(
    serving_place(&agents, "coder", Some("60"), "project-8"),
    "todo",
    "another role's seat and another account's are none of the run's"
  );
  assert_eq!(serving_place(&agents, "coder", Some("60"), "project-9"), "todo");
  assert_eq!(serving_place(&agents, "coder", Some("60"), "todo"), "todo");
}

// A seat takes a run that names no agent only from the place that serves it, and a seat of no place takes no
// unnamed run at all; naming the seat is what lets a run take it whatever place it stands in, and resting stops
// a seat asking and nothing else (docs/role-agents.md, 「The place a seat belongs to」, 「A seat at rest」,
// 「Which agent a run takes」).
#[test]
fn a_seat_takes_a_run_naming_no_agent_only_from_its_own_place() {
  use agency_server::role_agents::Launcher;

  let seat = |name: &str, place: Option<&str>| agency_server::role_agents::RoleAgent {
    role: "coder".to_owned(),
    provider: Some("registered".to_owned()),
    owner_account: Some(60),
    place: place.map(str::to_owned),
    rest: false,
    ..advised(name, "example-q38fn", "none")
  };
  let global = Launcher {
    account: Some(60),
    run_place: None,
  };
  let project = global.clone().for_place("project-7");
  let nowhere = seat("kept-back", None);
  let here = seat("global-coder", Some("todo"));
  let there = seat("project-coder", Some("project-7"));

  assert!(
    here.candidate_for("coder", "example-q38fn", &global),
    "a seat of the place is a candidate for its run"
  );
  assert!(
    there.candidate_for("coder", "example-q38fn", &project),
    "and a project's seat for its project's run"
  );
  assert!(
    !there.candidate_for("coder", "example-q38fn", &global),
    "a project's seat answers no global run"
  );
  assert!(
    !here.candidate_for("coder", "example-q38fn", &project),
    "nor a global seat a project's run"
  );
  assert!(
    !nowhere.candidate_for("coder", "example-q38fn", &global),
    "a seat of no place answers none"
  );
  assert_eq!(
    nowhere.untaken_for("coder", "example-q38fn", &global).as_deref(),
    Some("of no place, so it takes only the runs that name it")
  );
  assert_eq!(
    there.untaken_for("coder", "example-q38fn", &global).as_deref(),
    Some("of the place project-7, which takes no run of todo")
  );
  assert!(global.seat(nowhere).is_ok(), "a run that names its seat takes one of no place");
  assert!(global.seat(there).is_ok(), "and one of another place, naming being what takes it");

  let resting = agency_server::role_agents::RoleAgent {
    rest: true,
    ..here.clone()
  };

  assert!(
    resting.candidate_for("coder", "example-q38fn", &global),
    "a resting seat is still a candidate"
  );
  assert!(global.seat(resting).is_ok(), "and still seated by a run that names it");
}
