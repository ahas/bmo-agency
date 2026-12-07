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
      .agent_of_road("claude-code", model)
      .map(|agent| (agent.name.clone(), agent.advisor.clone().unwrap_or_default()))
  };

  let free = role.clone().seated(agents.clone(), &[]);

  assert_eq!(taken(&free, "claude-sonnet-5"), Some(("tr-a".to_owned(), "opus".to_owned())));
  assert_eq!(taken(&free, "claude-opus-5-5"), Some(("tr-c".to_owned(), "fable".to_owned())));
  assert_eq!(taken(&free, "claude-haiku-5-5"), None);

  let busy = role.seated(agents, &["tr-a".to_owned()]);

  assert_eq!(taken(&busy, "claude-sonnet-5"), Some(("tr-b".to_owned(), "fable".to_owned())));
}

// A launch takes the seats its account may take, and the deployment's own, of no account, the administrator's
// seats beside its own; an agent on the model it may not take is named with why, one of another road is not
// (docs/role-agents.md, 「Which agent a run takes」).
// This machine is the administrator's (docs/role-agents.md, 「What an agent is」): an agent of no account or of the
// administrator's runs here where nothing places it elsewhere, and one of another account or of a unit never does.
#[test]
fn only_the_platforms_and_the_administrators_agents_run_on_this_machine() {
  let filed = |name: &str, account: Option<i64>, unit: Option<i64>| agency_server::role_agents::RoleAgent {
    owner_account: account,
    owner_unit: unit,
    ..advised(name, "model-a", "none")
  };

  assert_eq!(filed("platform", None, None).foreign_here(Some("1")), None);
  assert_eq!(filed("owners", Some(1), None).foreign_here(Some("1")), None);

  let person = filed("persons", Some(65), None).foreign_here(Some("1")).unwrap();

  assert!(
    person.starts_with("foreign-machine:") && person.contains("persons") && person.contains("account 65"),
    "{person}"
  );
  assert!(filed("units", None, Some(4)).foreign_here(Some("1")).unwrap().contains("unit 4"));
  // With no administrator named, a person's agent is foreign all the same.
  assert!(filed("owners", Some(1), None).foreign_here(None).is_some());
}

#[test]
fn a_launch_of_no_account_takes_the_administrators_seats_and_names_why_it_takes_no_other() {
  use agency_server::role_agents::Launcher;

  let filed = |name: &str, account: Option<i64>, unit: Option<i64>| agency_server::role_agents::RoleAgent {
    role: "coder".to_owned(),
    provider: Some("registered".to_owned()),
    owner_account: account,
    owner_unit: unit,
    ..advised(name, "example-q38fn", "none")
  };
  let deployment = |administrator: Option<i64>| Launcher {
    account: None,
    administrator,
    run_place: None,
  };
  let owners = filed("owners", Some(1), None);
  let platform = filed("platform", None, None);
  let units = filed("units", None, Some(4));

  assert!(owners.candidate_for("coder", "example-q38fn", &deployment(Some(1))));
  assert!(owners.candidate_for("coder", "registered/example-q38fn", &deployment(Some(1))));
  assert!(platform.candidate_for("coder", "example-q38fn", &deployment(Some(1))));
  assert!(!units.candidate_for("coder", "example-q38fn", &deployment(Some(1))));
  assert_eq!(
    owners.untaken_for("coder", "example-q38fn", &deployment(None)).as_deref(),
    Some("filed under account 1, which the deployment's own launch, of no account, may not take")
  );

  // A person's launch takes neither the administrator's seat nor the deployment's own.
  let persons = Launcher {
    account: Some(60),
    administrator: Some(1),
    run_place: None,
  };

  assert!(!owners.candidate_for("coder", "example-q38fn", &persons));
  assert_eq!(
    platform.untaken_for("coder", "example-q38fn", &persons).as_deref(),
    Some("the deployment's own seat, which a launch of account 60 may not take")
  );

  let off = agency_server::role_agents::RoleAgent {
    enabled: false,
    ..platform.clone()
  };

  assert_eq!(
    off.untaken_for("coder", "example-q38fn", &deployment(Some(1))).as_deref(),
    Some("switched off")
  );
  assert_eq!(platform.untaken_for("coder", "claude-opus-5", &persons), None);
  assert_eq!(platform.untaken_for("worker", "example-q38fn", &persons), None);
}

// Every seat is a person's, the platform's the administrator's: his own launch takes his seats as the deployment's
// own does, and no launch takes a declaration, which only the agents people are given start from (docs/role-agents.md,
// 「What an agent is」).
#[test]
fn the_administrators_launch_takes_his_seats_and_no_launch_takes_a_declaration() {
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
  let administrators = Launcher {
    account: Some(1),
    administrator: Some(1),
    run_place: None,
  };
  let deployment = Launcher {
    account: None,
    administrator: Some(1),
    run_place: None,
  };

  assert!(seat.candidate_for("coder", "example-q38fn", &administrators));
  assert!(seat.candidate_for("coder", "example-q38fn", &deployment));

  for launcher in [&administrators, &deployment] {
    assert!(!declaration.candidate_for("coder", "example-q38fn", launcher));
    assert_eq!(
      declaration.untaken_for("coder", "example-q38fn", launcher).as_deref(),
      Some("a declaration the agents people are given are made from, which takes no run")
    );
  }
}

// A seat takes a run that names no agent only from the place that run is for, and a seat of no place takes no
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
    administrator: Some(1),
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
