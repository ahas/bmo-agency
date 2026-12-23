//! Whether an agent on a registration can be used now (docs/agent-control.md, 「An agent that cannot be used now」):
//! a registration gone, switched off or placed nowhere holds its runs back, so does its card service's held
//! placement, its engine standing aside and its most runs met; and its state word follows the same reading.

use agency_server::control::registry::Registration;
use agency_server::watches::availability::{health_unusable, most_runs_met, row_unusable, state, state_of};

fn registration(card_service: Option<&str>, most_runs: Option<i64>) -> Registration {
  Registration {
    name: "coder-flash".into(),
    label: "Coder Flash".into(),
    model: "coder-flash".into(),
    context_tokens: card_service.is_none().then_some(262_144),
    answer_tokens: 16_384,
    thinking: false,
    walked: false,
    keeps_research: false,
    card_service: card_service.map(str::to_owned),
    role_files: false,
    languages: vec![],
    owner_account: None,
    owner_unit: None,
    enabled: true,
    most_runs,
    reranker: false,
    addresses: vec![],
  }
}

#[test]
fn a_registration_holds_its_runs_back_by_its_row_its_health_and_its_most_runs() {
  let placed = registration(Some("flash"), Some(2));

  assert!(row_unusable("gone", None).unwrap().contains("stands no more"));
  assert!(
    row_unusable(
      "coder-flash",
      Some(&Registration {
        enabled: false,
        ..placed.clone()
      })
    )
    .unwrap()
    .contains("off")
  );
  assert!(
    row_unusable("coder-flash", Some(&registration(None, None)))
      .unwrap()
      .contains("no address")
  );
  assert_eq!(row_unusable("coder-flash", Some(&placed)), None);

  assert!(health_unusable(&placed, Some("held")).unwrap().contains("card service flash"));
  assert_eq!(health_unusable(&placed, None), None);

  assert_eq!(most_runs_met(&placed, 1), None);
  assert!(most_runs_met(&placed, 2).unwrap().contains("at most 2 runs at once, and 2 run on it"));
  assert_eq!(most_runs_met(&registration(Some("flash"), None), 9), None, "no number of its own");

  assert_eq!(state_of(&placed, None), state::ON);
  assert_eq!(state_of(&placed, Some("held")), state::CARD_HELD);
  assert_eq!(state_of(&registration(None, None), None), state::NO_ADDRESS);
  assert_eq!(
    state_of(
      &Registration {
        enabled: false,
        ..placed
      },
      None
    ),
    state::OFF
  );
}

// An address of a registration, with its most requests at once.
fn address(node: &str, most_runs: Option<i64>) -> agency_server::control::registry::Address {
  agency_server::control::registry::Address {
    node: node.into(),
    url: format!("http://{node}.test/v1/chat/completions"),
    key_file: None,
    key_owned: false,
    role_files: false,
    reach_port: None,
    protocol: "openai".into(),
    provider: None,
    most_runs,
  }
}

#[test]
fn a_registration_whose_addresses_all_name_a_most_holds_their_sum_its_own_most_the_fewer() {
  let seats = Registration {
    addresses: vec![address("a", Some(2)), address("b", Some(1))],
    ..registration(None, None)
  };

  assert_eq!(seats.most_at_once(), Some(3));
  assert!(most_runs_met(&seats, 3).unwrap().contains("at most 3 runs at once"));
  assert_eq!(most_runs_met(&seats, 2), None);
  assert_eq!(
    Registration {
      most_runs: Some(2),
      ..seats.clone()
    }
    .most_at_once(),
    Some(2)
  );
  assert_eq!(
    Registration {
      addresses: vec![address("a", Some(2)), address("b", None)],
      ..registration(None, None)
    }
    .most_at_once(),
    None,
    "an address with no limit of its own leaves the whole with none"
  );
}

/// a registration's most runs met holds back an agent on it by the sends on the model: a job whose send waits on a
/// shell command counts for none, and one whose item's close merged its commit frees its agent's seat while its
/// send on the model still counts
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_on_a_registration_is_held_back_by_the_sends_on_the_model_and_not_by_the_jobs_that_stand()
{
  use agency_server::order_run::dispatch;
  use agency_server::order_run::dispatch::{Asked, Wanted};

  let scratch = crate::support::scratch::Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;
  let db = &ground.db;
  let data = home.path().join("data");
  let save = serde_json::json!({
    "action": "save", "name": "a-registration", "model": "m", "contextTokens": 32_768, "answerTokens": 4_096,
    "mostRuns": 1,
  });
  let address = serde_json::json!({
    "action": "set-address", "name": "a-registration", "node": "alpha",
    "url": "http://[::1]:9/v1/chat/completions", "key": null,
  });

  agency_server::control::registry::change(db, &data, &save).await.unwrap().unwrap();
  agency_server::control::registry::change(db, &data, &address).await.unwrap().unwrap();
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"registered","model":"a-registration"}]',
           "max_concurrent" = 2, "active_provider" = NULL, "active_model" = NULL WHERE "name" = 'worker'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(db).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'registered', "model" = 'a-registration' WHERE "role" = 'worker'"#,
      vec![],
    )
    .await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let (first, second) = (agents[0].name.as_str(), agents[1].name.as_str());
  let asked = Asked {
    request_key: "job-77-1-1".to_owned(),
    owner: format!("{}77", dispatch::JOB_OWNER),
    wanted: Wanted {
      role: "worker",
      path: Some("/checkouts/one"),
      fixed: None,
      agent: Some(first),
    },
    ..Asked::default()
  };
  let held = dispatch::enqueue(&ground, &asked, dispatch::JOB, async |_, _| Ok(())).await.unwrap();
  let let_in = dispatch::acquire(&ground, &held).await.unwrap().unwrap();

  assert_eq!(let_in.seat.as_deref(), Some(first));
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "item_agent", "run_name")
         VALUES (77, 7, 0, 'harness', 0, 'one', 'running', 0, 'work', $1, 'job-77')"#,
      vec![first.into()],
    )
    .await;

  let unusable = async || {
    let carrying = agency_server::agent_capacity::carried(db, None).await.unwrap().full();
    let reading = agency_server::watches::availability::read(db, &data, &agents, &carrying).await;

    reading.unusable.into_keys().collect::<Vec<String>>()
  };

  // The job's send is on the model: its agent is busy and the other is held back by the most of one.
  assert_eq!(unusable().await, vec![second.to_owned()]);

  // Its item's close merged its commit while its send is on the model: its agent's seat is free, and the send
  // still holds the registration's most, so neither agent can be used.
  scratch.run(r#"UPDATE "jobs" SET "close_merged" = TRUE WHERE "id" = 77"#, vec![]).await;

  let mut both = vec![first.to_owned(), second.to_owned()];

  both.sort();
  assert_eq!(unusable().await, both);

  // Its send waits on a shell command: nothing goes out on the model, and both agents can be used.
  scratch.run(r#"UPDATE "jobs" SET "resting" = TRUE WHERE "id" = 77"#, vec![]).await;
  assert!(unusable().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reading_names_the_agents_resting_at_peak_whoever_s_they_are() {
  let scratch = crate::support::scratch::Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();

  crate::support::rows::seats_of_no_owner(db, "worker", &[("deepseek", "deepseek-flash")]).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "peak_rest" = 1, "owner_account" = 7 WHERE "role" = 'worker'"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "provider_peak_hours" ("provider", "days", "starts", "ends", "timezone", "updated_at")
         VALUES ('deepseek', '[1,2,3,4,5,6,7]', '00:00', '00:00', 'UTC', 0)"#,
      vec![],
    )
    .await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let reading = agency_server::watches::availability::read(db, home.path(), &agents, &[]).await;

  assert_eq!(reading.peak.keys().collect::<Vec<_>>(), [&agents[0].name]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_registration_s_change_is_told_to_its_owner_alone_naming_that_account_s_global_seats() {
  use agency_server::watches::availability::{Reading, tell_changes};

  let scratch = crate::support::scratch::Scratch::new().await;
  let (peers, vars) = crate::support::peers::stand().await;
  let db = scratch.db();
  let models = ["of-seven", "of-eight", "of-nine", "of-none"];

  crate::support::rows::supervisor(db, "keeper", &[("serves_platform", 1i64.into())]).await;
  crate::support::rows::supervisor(db, "seven", &[("owner_account", 7i64.into())]).await;
  peers.lock().unwrap().private_rooms.extend([(7, -700), (8, -800), (9, -900)]);
  peers.lock().unwrap().failing.insert("/accounts/9/private-room".to_owned());
  // Each seat of the one road: seven's global one, its project's, another account's and the platform's.
  crate::support::rows::seats_of_no_owner(db, "worker", &[("registered", "of-seven"); 4]).await;

  for (seat, set) in [
    ("worker-01", r#""owner_account" = 7"#),
    ("worker-02", r#""owner_account" = 7, "place" = 'project-3'"#),
    ("worker-03", r#""owner_account" = 8"#),
  ] {
    scratch
      .run(&format!(r#"UPDATE "role_agents" SET {set} WHERE "name" = '{seat}'"#), vec![])
      .await;
  }

  for (model, owner) in models.iter().zip([Some(7i64), Some(8), Some(9), None]) {
    let data = tempfile::tempdir().unwrap();
    let save = serde_json::json!({
      "action": "save", "name": model, "model": "m", "contextTokens": 32_768, "answerTokens": 4_096,
    });

    agency_server::control::registry::change(db, data.path(), &save).await.unwrap().unwrap();
    scratch
      .run(
        r#"UPDATE "registered_models" SET "owner_account" = $1 WHERE "name" = $2"#,
        vec![owner.into(), (*model).into()],
      )
      .await;
    agency_server::queue::settings::set(db, &format!("model_state:{model}"), state::OFF)
      .await
      .unwrap();
  }

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let reading = Reading {
    registrations: models.iter().map(|model| ((*model).to_owned(), state::ON.to_owned())).collect(),
    ..Reading::default()
  };

  tell_changes(db, &vars, &reading, &agents).await.unwrap();

  let told = peers.lock().unwrap().instructed();
  let of = |model: &str| told.iter().find(|body| body["kind"] == format!("model-state:{model}"));
  let seven = of("of-seven").unwrap();
  let order = seven["said"]["order"].as_str().unwrap();

  assert_eq!(
    (&seven["room"], &seven["agentName"]),
    (&serde_json::json!(-700), &serde_json::json!("seven"))
  );
  assert!(order.contains("worker-01"), "{order}");

  for other in ["worker-02", "worker-03", "worker-04"] {
    assert!(!order.contains(other), "{order}");
  }

  assert!(of("of-none").unwrap()["room"].is_null(), "the platform owner's");
  assert_eq!(told.len(), 2, "nobody to tell of eight's, and nine's was not read: {told:?}");

  for (model, kept) in models.iter().zip([state::ON, state::ON, state::OFF, state::ON]) {
    let row = agency_server::queue::settings::get(db, &format!("model_state:{model}")).await.unwrap();

    assert_eq!(row.as_deref(), Some(kept), "{model}");
  }
}
