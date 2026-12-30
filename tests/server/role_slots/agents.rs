//! The agents a run is let in on, its seats and what is held per account and layer.

use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn a_run_reads_its_prompt_bundles_and_threshold_off_the_agent_it_is_let_in_on() {
  use agency_server::role_agents::{bundles_at, prompt_at, seated_at};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;

  // The role's first agent lays a prompt, bundles and a threshold of its own over its role's.
  let first = agency_server::role_agents::of_role(db, "worker").await.unwrap().remove(0);

  scratch
    .run(
      r#"UPDATE "role_agents" SET "prompt" = 'Work as the first seat.', "bundles" = '["web.read"]',
           "fold_ratio" = 0.4 WHERE "name" = $1"#,
      vec![first.name.as_str().into()],
    )
    .await;

  let role_prompt = agency_server::agent_roles::prompt_of(db, "worker", None).await.unwrap();
  let role_bundles = agency_server::agent_roles::bundles_of(db, "worker", None).await.unwrap();

  // No run stands anywhere: the role's own preset.
  assert_eq!(seated_at(db, Some("worker"), Some("/checkouts/one")).await.unwrap(), None);
  assert_eq!(prompt_at(db, "worker", Some("/checkouts/one")).await.unwrap(), role_prompt);
  assert_eq!(bundles_at(db, "worker", Some("/checkouts/one")).await.unwrap(), role_bundles);

  // A run let in at a folder sits on the role's first free agent, and reads that agent.
  let held = ask(&ground, "worker", "one").await;

  assert!(admitted(&ground, &held).await);

  let seat = seated_at(db, Some("worker"), Some("/checkouts/one")).await.unwrap().unwrap();

  assert_eq!(seat.name, first.name);
  assert_eq!(
    prompt_at(db, "worker", Some("/checkouts/one")).await.unwrap().as_deref(),
    Some("Work as the first seat.")
  );
  assert_eq!(bundles_at(db, "worker", Some("/checkouts/one/")).await.unwrap(), ["web.read"]);
  // The folder alone names the seat too, whatever its role, and a run that names no folder takes its role's
  // only active request.
  assert_eq!(seated_at(db, None, Some("/checkouts/one")).await.unwrap().unwrap().name, first.name);
  assert_eq!(seated_at(db, Some("worker"), None).await.unwrap().unwrap().name, first.name);
  // Another folder, and another role at the same folder, name no seat.
  assert_eq!(seated_at(db, Some("worker"), Some("/checkouts/two")).await.unwrap(), None);
  assert_eq!(seated_at(db, Some("coder"), Some("/checkouts/one")).await.unwrap(), None);
  assert_eq!(prompt_at(db, "worker", Some("/checkouts/two")).await.unwrap(), role_prompt);

  // The job's threshold is its agent's where the agent sets one, and its role's elsewhere.
  let role_ratio = agency_server::agent_roles::named(db, "worker").await.unwrap().unwrap().fold_ratio;

  assert_eq!(
    agency_server::worker_session::fold::worker_fold_ratio(
      &ground,
      "deepseek",
      None,
      Some("/checkouts/one")
    )
    .await,
    0.4
  );
  assert_eq!(
    agency_server::worker_session::fold::worker_fold_ratio(
      &ground,
      "deepseek",
      None,
      Some("/checkouts/two")
    )
    .await,
    role_ratio
  );

  // The slot given back, nothing stands on the agent, and the role's own preset is read again.
  assert!(finish(db, &ground.events, &held.token, "done", false).await.unwrap());
  assert_eq!(seated_at(db, Some("worker"), Some("/checkouts/one")).await.unwrap(), None);
  assert_eq!(bundles_at(db, "worker", Some("/checkouts/one")).await.unwrap(), role_bundles);
}

// A role that holds no agent is given its agents from what its row names (docs/role-agents.md, 「The roles the
// policy seeds」): as many as its count, each on the first road of its order, whatever its line, since every
// provider stands on every line (docs/providers.md), or on the provider forced on it.
#[tokio::test(flavor = "multi_thread")]
async fn a_role_is_given_its_agents_on_the_first_road_of_its_order_whatever_its_line() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;
  let order = r#"[{"provider":"deepseek","model":"deepseek-flash","effort":"high"},
    {"provider":"registered","model":"flash-next-coder"},
    {"provider":"claude-code","model":"claude-opus-5-5","effort":"high"}]"#;

  for role in ["worker", "voyager", "seeker", "translator"] {
    scratch
      .run(
        r#"UPDATE "roles" SET "provider_order" = $1, "max_concurrent" = 2, "active_provider" = NULL,
             "active_model" = NULL WHERE "name" = $2"#,
        vec![order.into(), role.into()],
      )
      .await;
  }

  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = $1, "max_concurrent" = 1, "active_provider" = 'claude-code',
           "active_model" = 'claude-sonnet-5' WHERE "name" = 'producer'"#,
      vec![order.into()],
    )
    .await;
  crate::support::rows::reseated(db).await;

  let mut roads = vec![];

  for role in ["worker", "voyager", "seeker", "translator", "producer"] {
    let agents = agency_server::role_agents::of_role(db, role).await.unwrap();
    let first = agents.first().unwrap();

    assert!(
      agents
        .iter()
        .all(|agent| agent.provider == first.provider && agent.model == first.model)
    );
    roads.push((
      role,
      agents.len(),
      first.provider.clone().unwrap(),
      first.model.clone().unwrap(),
      first.effort.clone(),
    ));
  }

  assert_eq!(
    roads,
    [
      // The worker, search, browse and translate lines all stand on the order's first road.
      ("worker", 2, "deepseek".to_owned(), "deepseek-flash".to_owned(), Some("high".to_owned())),
      (
        "voyager",
        2,
        "deepseek".to_owned(),
        "deepseek-flash".to_owned(),
        Some("high".to_owned())
      ),
      ("seeker", 2, "deepseek".to_owned(), "deepseek-flash".to_owned(), Some("high".to_owned())),
      (
        "translator",
        2,
        "deepseek".to_owned(),
        "deepseek-flash".to_owned(),
        Some("high".to_owned())
      ),
      // A forced provider stands on its forced model, at the effort the order names for it.
      (
        "producer",
        1,
        "claude-code".to_owned(),
        "claude-sonnet-5".to_owned(),
        Some("high".to_owned())
      ),
    ]
  );
}

// A role that holds an agent on a road of its own beside agents that name none (docs/role-agents.md, 「Which
// agent a run takes」): a run a supervisor asks takes the first free agent in the one order, an agent that
// names no road on that supervisor's road; a run no supervisor asks passes those agents over; and a run that
// names a road no agent stands on is let in on an agent that names none.
#[tokio::test(flavor = "multi_thread")]
async fn a_role_of_both_kinds_of_agent_seats_a_supervisors_run_in_one_order() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;
  scratch
    .run(
      r#"INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "provider", "model", "effort",
           "created_at", "updated_at")
         VALUES ('chat', 'agent', 'window', 'deepseek', 'deepseek-flash', 'max', 0, 0)"#,
      vec![],
    )
    .await;
  // The coder's second agent stands on a road of its own; its first and third name none.
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'deepseek', "model" = 'deepseek-flash', "effort" = 'low'
         WHERE "name" = 'coder-02'"#,
      vec![],
    )
    .await;

  let ask =
    async |key: &str, asked_by: Option<&'static str>, fixed: Option<agency_server::order::Entry>| {
      let asked = Asked {
        request_key: format!("mixed:{key}"),
        owner: format!("mixed:{key}"),
        wanted: Wanted {
          role: "coder",
          path: Some("/scratch/mixed"),
          fixed,
          agent: None,
        },
        asked_by,
        ..Asked::default()
      };
      let held = enqueue(&ground, &asked, "job", async |_, _| Ok(())).await.unwrap();

      acquire(&ground, &held).await.unwrap()
    };
  let seat = |request: &Option<dispatch::Request>| {
    request
      .as_ref()
      .map(|let_in| (let_in.seat.clone().unwrap_or_default(), let_in.effort.clone()))
  };

  // No supervisor asked: the agents that name no road are passed over, and the run sits on the one that does.
  let alone = ask("alone", None, None).await;

  assert_eq!(seat(&alone), Some(("coder-02".to_owned(), Some("low".to_owned()))));
  // A second run nobody asked waits for that agent, though two agents stand free.
  assert_eq!(seat(&ask("alone-again", None, None).await), None);

  // A supervisor's runs take the free agents in order, each on the supervisor's own road.
  let first = ask("first", Some("chat"), None).await;
  let third = ask("third", Some("chat"), None).await;

  assert_eq!(seat(&first), Some(("coder-01".to_owned(), Some("max".to_owned()))));
  assert_eq!(seat(&third), Some(("coder-03".to_owned(), Some("max".to_owned()))));
  assert_eq!(first.as_ref().unwrap().model, "deepseek-flash");

  // With coder-02 free again, a supervisor's run takes it on the agent's own road, in its place in the order.
  assert!(finish(db, &ground.events, &alone.unwrap().token, "done", false).await.unwrap());
  assert!(finish(db, &ground.events, &first.unwrap().token, "done", false).await.unwrap());

  // The waiting run nobody asked is ahead in the line and takes coder-02; the supervisor's next takes coder-01.
  let waited = dispatch::requests(db, &["waiting"]).await.unwrap();
  let waited = acquire(&ground, &waited[0]).await.unwrap();

  assert_eq!(seat(&waited), Some(("coder-02".to_owned(), Some("low".to_owned()))));
  assert_eq!(
    seat(&ask("again", Some("chat"), None).await),
    Some(("coder-01".to_owned(), Some("max".to_owned())))
  );

  // A run naming a road no agent stands on is let in on an agent that names none; with none of those free it
  // waits, and it is never refused while the role holds one.
  let pinned = agency_server::order::Entry {
    account: None,
    provider: "claude-code".to_owned(),
    model: "claude-opus-5".to_owned(),
    effort: Some("high".to_owned()),
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  };

  assert_eq!(seat(&ask("pinned", None, Some(pinned)).await), None);
}

// Whether a run keeps its session is its agent's own (docs/role-agents.md, 「What an agent row holds」): a run
// reads the sessions setting of the agent it is let in on.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_keeps_its_session_as_its_agent_says() {
  use agency_server::role_agents::sessions_at;
  use policy::roles::Sessions;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;
  // The worker's first agent keeps no session; its others keep theirs.
  scratch
    .run(r#"UPDATE "role_agents" SET "sessions" = 'fresh' WHERE "name" = 'worker-01'"#, vec![])
    .await;

  // No run stands at the folder, so no agent can be told and nothing is kept.
  assert_eq!(sessions_at(db, "worker", Some("/checkouts/one")).await.unwrap(), Sessions::Fresh);

  let first = ask(&ground, "worker", "one").await;
  let second = Asked {
    wanted: Wanted {
      role: "worker",
      path: Some("/checkouts/two"),
      fixed: None,
      agent: None,
    },
    ..asked("worker", "two")
  };
  let second = enqueue(&ground, &second, "job", async |_, _| Ok(())).await.unwrap();

  assert!(admitted(&ground, &first).await && admitted(&ground, &second).await);
  assert_eq!(sessions_at(db, "worker", Some("/checkouts/one")).await.unwrap(), Sessions::Fresh);
  assert_eq!(sessions_at(db, "worker", Some("/checkouts/two")).await.unwrap(), Sessions::Keep);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_names_an_agent_is_let_in_on_that_agent_alone_and_waits_for_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let second = agents[1].name.clone();
  let wanted = |key: &str| {
    let mut asked = asked("worker", key);

    asked.wanted.agent = Some(second.as_str());
    asked
  };

  // The first ask naming the second agent is let in on it, passing the first agent over.
  let one = enqueue(&ground, &wanted("one"), "job", async |_, _| Ok(())).await.unwrap();

  assert!(admitted(&ground, &one).await, "the named agent is free");

  let let_in = dispatch::request(db, &one.token).await.unwrap().unwrap();

  assert_eq!(let_in.agent_wanted.as_deref(), Some(second.as_str()));
  assert_eq!(
    let_in.seat.as_deref(),
    Some(second.as_str()),
    "let in on the agent it named, not the first"
  );

  // A second ask naming the same agent waits, though the role has free agents.
  let two = enqueue(&ground, &wanted("two"), "job", async |_, _| Ok(())).await.unwrap();

  assert!(!admitted(&ground, &two).await, "the named agent carries a run, so the ask waits");
  assert!(
    admitted(&ground, &ask(&ground, "worker", "three").await).await,
    "an ask naming none takes another agent"
  );

  // Given back, the named agent takes the waiting ask.
  finish(db, &ground.events, &one.token, "ended", true).await.unwrap();
  assert!(admitted(&ground, &two).await);
  assert_eq!(
    dispatch::request(db, &two.token).await.unwrap().unwrap().seat.as_deref(),
    Some(second.as_str())
  );

  // An agent the role does not hold is an error.
  let mut stranger = asked("worker", "four");

  stranger.wanted.agent = Some("nobody-01");
  assert!(enqueue(&ground, &stranger, "job", async |_, _| Ok(())).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_accounts_runs_take_its_own_agents_and_count_against_its_own_cap() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  deepseek_balance(&ground, 5.0).await;
  scratch
    .run(
      r#"INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "provider", "model", "effort",
           "created_at", "updated_at", "owner_account")
         VALUES ('secretary-a', 'agent', 'window', 'deepseek', 'deepseek-flash', 'high', 0, 0, 7)"#,
      vec![],
    )
    .await;

  let of_account = |key: &'static str| Asked {
    asked_by: Some("secretary-a"),
    ..asked("worker", key)
  };
  let first = enqueue(&ground, &of_account("account-one"), "job", async |_, _| Ok(())).await.unwrap();

  assert_eq!(first.account.as_deref(), Some("7"), "a slot belongs to its asking supervisor's account");
  assert!(
    !admitted(&ground, &first).await,
    "an account with no agent of the role runs nothing of it"
  );

  // One seat of the role for the account, on the road the deployment's workers stand on.
  let mut seat = agency_server::role_agents::of_role(&ground.db, "worker").await.unwrap().remove(0);

  seat.name = "worker-account-7".into();
  seat.owner_account = Some(7);
  agency_server::role_agents::write(&ground.db, &seat).await.unwrap();

  // The deployment's three seats fill with its own runs, and the account's run still takes its own.
  let mut deployment = vec![];

  for key in ["one", "two", "three"] {
    deployment.push(ask(&ground, "worker", key).await);
  }

  for request in &deployment {
    assert!(admitted(&ground, request).await, "the deployment's cap is its own seats'");
  }

  assert!(admitted(&ground, &first).await, "the account's run takes the account's seat");

  let let_in = dispatch::request(&ground.db, &first.token).await.unwrap().unwrap();

  assert_eq!(let_in.seat.as_deref(), Some("worker-account-7"));
  assert_eq!(used(&ground.db, "worker", Some("7")).await.unwrap(), 1);
  assert_eq!(used(&ground.db, "worker", None).await.unwrap(), 3);

  // A second run of the account waits on the account's cap of one, whatever the deployment's seats do.
  let second = enqueue(&ground, &of_account("account-two"), "job", async |_, _| Ok(())).await.unwrap();

  assert!(!admitted(&ground, &second).await, "the account's cap is its own agents switched on");
  assert!(finish(&ground.db, &ground.events, &deployment[0].token, "done", false).await.unwrap());
  assert!(
    !admitted(&ground, &second).await,
    "a deployment seat given back is no seat of the account's"
  );
  assert!(finish(&ground.db, &ground.events, &first.token, "done", false).await.unwrap());
  assert!(
    admitted(&ground, &second).await,
    "the account's own seat given back lets its next run in"
  );
}

// One role's asks are judged one at a time (docs/role-slots.md, 「The line」): two asks woken at once by the one
// agent freeing never both take it; one is let in and the other waits.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_asks_woken_at_once_never_both_take_the_one_free_agent() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = std::sync::Arc::new(seeded(scratch.db(), home.path()).await);

  deepseek_balance(&ground, 5.0).await;
  crate::support::rows::seats_of_no_owner(scratch.db(), "producer", &[("deepseek", "deepseek-flash")])
    .await;

  let mut holding = ask(&ground, "producer", "holding").await;

  assert!(admitted(&ground, &holding).await);

  for round in 0..30 {
    let first = ask(&ground, "producer", &format!("first-{round}")).await;
    let second = ask(&ground, "producer", &format!("second-{round}")).await;

    assert!(finish(&ground.db, &ground.events, &holding.token, "done", false).await.unwrap());

    // Both woken at once, each judged on a thread of its own.
    let woken = |held: dispatch::Request| {
      let ground = ground.clone();

      tokio::spawn(async move {
        let now = dispatch::request(&ground.db, &held.token).await.unwrap().unwrap();

        acquire(&ground, &now).await.unwrap().is_some()
      })
    };
    let (one, other) = tokio::join!(woken(first.clone()), woken(second.clone()));
    let (one, other) = (one.unwrap(), other.unwrap());

    assert!(!(one && other), "round {round}: both asks took the one agent");
    assert_eq!(agency_server::role_agents::carrying(&ground.db, "producer").await.unwrap().len(), 1);

    let (taken, left) = if one { (first, second) } else { (second, first) };

    assert!(one || other || admitted(&ground, &taken).await, "round {round}: neither was let in");
    assert!(finish(&ground.db, &ground.events, &left.token, "gone", true).await.unwrap());
    holding = taken;
  }
}

// The judging of an ask waits for its role's row (docs/role-slots.md, 「The line」): while another transaction
// holds that row the ask is not judged, and it is judged once the row is let go.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_ask_is_judged_only_while_it_holds_its_role() {
  use sea_orm::TransactionTrait;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = std::sync::Arc::new(seeded(scratch.db(), home.path()).await);

  deepseek_balance(&ground, 5.0).await;
  crate::support::rows::seats_of_no_owner(scratch.db(), "producer", &[("deepseek", "deepseek-flash")])
    .await;

  let held = ground.db.begin().await.unwrap();

  store::run(&held, r#"SELECT 1 FROM "roles" WHERE "name" = 'producer' FOR UPDATE"#, vec![])
    .await
    .unwrap();

  let asking = {
    let ground = ground.clone();

    tokio::spawn(async move {
      let request = enqueue(&ground, &asked("producer", "judged"), "job", async |_, _| Ok(()))
        .await
        .unwrap();

      acquire(&ground, &request).await.unwrap().is_some()
    })
  };

  tokio::time::sleep(std::time::Duration::from_millis(400)).await;
  assert!(!asking.is_finished(), "the ask was judged while another held its role");

  held.commit().await.unwrap();
  assert!(asking.await.unwrap(), "let go, the role's free agent takes the ask");
}

// A run naming no agent is let in only on a seat of the place it is for, and a seat at rest is let in all the
// same: rest stops a seat asking for items, never a line seating a run on it
// (docs/role-agents.md, 「The place a seat belongs to」, 「A seat at rest」).
#[tokio::test(flavor = "multi_thread")]
async fn a_run_naming_no_agent_takes_only_the_seat_of_the_place_it_is_for() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  deepseek_balance(&ground, 5.0).await;
  // One seat of the role in the global place, one in a project's, both on the same road.
  crate::support::rows::seats_of_no_owner(scratch.db(), "worker", &[("deepseek", "deepseek-flash")]).await;
  scratch
    .run(
      r#"INSERT INTO "role_agents" ("name", "role", "provider", "model", "place")
         VALUES ('worker-p7', 'worker', 'deepseek', 'deepseek-flash', 'project-7')"#,
      vec![],
    )
    .await;

  let global = ask(&ground, "worker", "global").await;

  assert!(admitted(&ground, &global).await, "an ask naming no place is for the global place");
  assert_eq!(
    the_seat(&ground, &global).await.as_deref(),
    Some("worker-01"),
    "and is never let in on another place's seat"
  );

  let project = enqueue(
    &ground,
    &Asked {
      seat_place: Some("project-7"),
      ..asked("worker", "project")
    },
    "job",
    async |_, _| Ok(()),
  )
  .await
  .unwrap();

  assert!(admitted(&ground, &project).await, "an ask of a project's place is let in");
  assert_eq!(
    the_seat(&ground, &project).await.as_deref(),
    Some("worker-p7"),
    "on that project's seat alone"
  );

  // A job's launch reads the same rule: the seats of its own place alone.
  for (place, seats_there) in
    [("project-7", vec!["worker-p7"]), ("project-9", vec![]), ("todo", vec!["worker-01"])]
  {
    for model in [None, Some("deepseek-flash")] {
      let seats = item_seats(&ground, None, model, "worker", None, place, false).await.unwrap();
      let candidates = match seats {
        Ok(ItemSeats::Role { candidates } | ItemSeats::Model { candidates, .. }) => candidates,
        _ => panic!("an item of {place} naming no agent reads candidates"),
      };

      assert_eq!(
        candidates.iter().map(|agent| agent.name.as_str()).collect::<Vec<_>>(),
        seats_there,
        "{place} {model:?}"
      );
    }
  }

  // The same seat, resting and free again: it asks for nothing of its own, and the line still seats a run on
  // it. The two asks above give their slots back first, since an agent at work takes no second run.
  for held in [&global, &project] {
    assert!(finish(&ground.db, &ground.events, &held.token, "done", false).await.unwrap());
  }

  scratch
    .run(r#"UPDATE "role_agents" SET "rest" = 1 WHERE "name" = 'worker-01'"#, vec![])
    .await;

  let resting = ask(&ground, "worker", "resting").await;

  assert!(admitted(&ground, &resting).await, "rest is no bar to being let in on a run");
  assert_eq!(the_seat(&ground, &resting).await.as_deref(), Some("worker-01"));
  assert!(finish(&ground.db, &ground.events, &resting.token, "done", false).await.unwrap());

  let unseated = enqueue(
    &ground,
    &Asked {
      seat_place: Some("project-9"),
      ..asked("worker", "unseated")
    },
    "job",
    async |_, _| Ok(()),
  )
  .await
  .unwrap();

  assert!(
    !admitted(&ground, &unseated).await,
    "a project holding no seat of the role waits while the global one stands free"
  );
  let role = agency_server::agent_roles::named(&ground.db, "worker").await.unwrap().unwrap();
  let taker = Taker {
    place: "project-9".to_owned(),
    ..Taker::of_account(None)
  };

  assert!(role.seats_for(&taker).is_empty(), "nor are a global seat's roads walked for it");
}

// An agent that rests at peak passes the road of a provider at its peak hours for its next one, the road in use
// staying, and waits where it has none; work under way and the word to work through the peak go out on it
// (docs/peak-hours.md, 「An agent that rests at peak」).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_resting_at_peak_passes_the_road_and_waits_only_with_no_other() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  declare_own_road(&scratch).await;

  openrouter_road(home.path(), &[("paid", "vendor/a-model", None)]);
  deepseek_balance(&ground, 5.0).await;
  crate::support::rows::no_rest_windows(&scratch).await;
  // Every day round the clock, so the peak is on whenever the test runs.
  crate::support::rows::rest_window(&scratch, None, Some(&["deepseek"]), "00:00", "00:00").await;
  scratch
    .run(
      r#"DELETE FROM "role_agents" WHERE "role" = 'own-road' AND "name" <>
           (SELECT MIN("name") FROM "role_agents" WHERE "role" = 'own-road')"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'deepseek', "model" = 'deepseek-flash', "enabled" = 1,
           "follows_asker" = 0, "peak_rest" = 1, "road_in_use" = NULL,
           "fallbacks" = '[{"provider":"openrouter","model":"paid"}]'
         WHERE "role" = 'own-road'"#,
      vec![],
    )
    .await;

  let let_in = async |key: &str, under_way: bool| {
    let run = Asked {
      under_way,
      ..asked("own-road", key)
    };
    let held = enqueue(&ground, &run, "job", async |_, _| Ok(())).await.unwrap();
    let admitted = acquire(&ground, &held).await.unwrap();
    let seen = dispatch::request(&ground.db, &held.token).await.unwrap().unwrap();

    finish(&ground.db, &ground.events, &held.token, "done", admitted.is_none())
      .await
      .unwrap();

    (admitted.map(|request| request.provider), seen.held_for)
  };

  let other = let_in("other-road", false).await;

  assert_eq!(other.0.as_deref(), Some("openrouter"), "{:?}", other.1);

  let agent = agency_server::role_agents::of_role(&ground.db, "own-road").await.unwrap().remove(0);

  assert_eq!(agent.road_in_use, None, "a peak spends no road");

  scratch
    .run(r#"UPDATE "role_agents" SET "fallbacks" = '[]' WHERE "role" = 'own-road'"#, vec![])
    .await;

  let (provider, why) = let_in("waits", false).await;

  assert_eq!(provider, None);
  assert!(why.as_deref().is_some_and(|why| why.contains("peak hours")), "{why:?}");
  assert_eq!(let_in("under-way", true).await.0.as_deref(), Some("deepseek"));

  scratch
    .run(
      r#"UPDATE "role_agents" SET "peak_work_until" = 99999999999 WHERE "role" = 'own-road'"#,
      vec![],
    )
    .await;

  assert_eq!(let_in("works-through", false).await.0.as_deref(), Some("deepseek"));
}

// Two accounts, each with a supervisor and one seat of the worker role of its own.
async fn two_accounts(ground: &Ground, scratch: &Scratch) {
  deepseek_balance(ground, 5.0).await;
  scratch
    .run(
      r#"INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "provider", "model", "effort",
           "created_at", "updated_at", "owner_account")
         VALUES ('secretary-a', 'agent', 'window', 'deepseek', 'deepseek-flash', 'high', 0, 0, 7),
           ('secretary-b', 'agent', 'window', 'deepseek', 'deepseek-flash', 'high', 0, 0, 8)"#,
      vec![],
    )
    .await;

  let held = agency_server::role_agents::of_role(&ground.db, "worker").await.unwrap().remove(0);

  for account in [7, 8] {
    let mut seat = held.clone();

    seat.name = format!("worker-u{account}");
    seat.owner_account = Some(account);
    agency_server::role_agents::write(&ground.db, &seat).await.unwrap();
  }
}

async fn ask_for(ground: &Ground, supervisor: &str, path: &str) -> dispatch::Request {
  let asked = Asked {
    asked_by: Some(supervisor),
    wanted: Wanted {
      role: "worker",
      path: Some(path),
      fixed: None,
      agent: None,
    },
    ..asked("worker", supervisor)
  };

  enqueue(ground, &asked, "job", async |_, _| Ok(())).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_switched_off_takes_none_of_that_account_s_runs_and_still_takes_another_s() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  two_accounts(&ground, &scratch).await;
  scratch
    .run(
      r#"INSERT INTO "role_layers" ("role", "account", "off", "updated_at") VALUES ('worker', 7, 1, 0)"#,
      vec![],
    )
    .await;

  let off = ask_for(&ground, "secretary-a", "/checkouts/one").await;
  let on = ask_for(&ground, "secretary-b", "/checkouts/two").await;

  assert!(!admitted(&ground, &off).await, "the account switched the role off");
  assert!(admitted(&ground, &on).await, "another account's seat of the role is let in");

  let role = agency_server::agent_roles::named(&ground.db, "worker").await.unwrap().unwrap();

  assert_eq!((role.cap_for(Some("7")), role.cap_for(Some("8"))), (0, 1));
  assert!(role.seats_for(&Taker::of_account(Some("7".to_owned()))).is_empty());
  assert_eq!(role.seats_for(&Taker::of_account(Some("8".to_owned()))).len(), 1);

  // The list of every role reads the same layers, and a role that is a person's own takes their seats alone.
  let listed = agency_server::agent_roles::every(&ground.db).await.unwrap();

  assert_eq!(listed.iter().find(|held| held.name == "worker").unwrap().layers, role.layers);
  scratch
    .run(r#"UPDATE "roles" SET "owner_account" = 7 WHERE "name" = 'worker'"#, vec![])
    .await;

  let owned = agency_server::agent_roles::named(&ground.db, "worker").await.unwrap().unwrap();

  assert_eq!(owned.cap_for(Some("8")), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_s_layer_over_a_role_reaches_their_own_seat_s_run_and_no_other() {
  use agency_server::role_agents::{bundles_at, prompt_at};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  two_accounts(&ground, &scratch).await;
  scratch
    .run(
      r#"INSERT INTO "role_layers" ("role", "account", "prompt", "bundles", "skills", "updated_at")
         VALUES ('worker', 7, 'Work my way.', '["web.read"]', '["mine"]', 0)"#,
      vec![],
    )
    .await;

  let role_prompt = agency_server::agent_roles::prompt_of(db, "worker", None).await.unwrap();
  let role_bundles = agency_server::agent_roles::bundles_of(db, "worker", None).await.unwrap();

  for (supervisor, path) in [("secretary-a", "/checkouts/one"), ("secretary-b", "/checkouts/two")] {
    let held = ask_for(&ground, supervisor, path).await;

    assert!(admitted(&ground, &held).await);
  }

  assert_eq!(
    prompt_at(db, "worker", Some("/checkouts/one")).await.unwrap().as_deref(),
    Some("Work my way.")
  );
  assert_eq!(bundles_at(db, "worker", Some("/checkouts/one")).await.unwrap(), ["web.read"]);
  assert_eq!(prompt_at(db, "worker", Some("/checkouts/two")).await.unwrap(), role_prompt);
  assert_eq!(bundles_at(db, "worker", Some("/checkouts/two")).await.unwrap(), role_bundles);
  assert_eq!(
    agency_server::builtins::role_skills(&ground, "worker", Some(7), false).await.unwrap(),
    ["mine"]
  );
  assert_ne!(
    agency_server::builtins::role_skills(&ground, "worker", Some(8), false).await.unwrap(),
    ["mine"]
  );

  // The agent's own prompt stands over its owner's layer.
  scratch
    .run(
      r#"UPDATE "role_agents" SET "prompt" = 'Work as this seat.' WHERE "name" = 'worker-u7'"#,
      vec![],
    )
    .await;

  assert_eq!(
    prompt_at(db, "worker", Some("/checkouts/one")).await.unwrap().as_deref(),
    Some("Work as this seat.")
  );
}
