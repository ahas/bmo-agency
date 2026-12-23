//! A registration's most runs.

use super::*;

// A registration's most runs at once hold back the next run on it at admission, a clear reason it waits out in
// its line with the most as its reason, and a run ended lets it in (docs/own-llm.md, 「What a registration
// holds」); the run already let in is never cut for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_past_its_registrations_most_runs_waits_in_its_line_and_goes_once_one_ends() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let data = home.path().join("data");
  let save = serde_json::json!({
    "action": "save", "name": "a-registration", "model": "m", "contextTokens": 32_768, "answerTokens": 4_096,
    "mostRuns": 1,
  });
  let address = serde_json::json!({
    "action": "set-address", "name": "a-registration", "node": "alpha",
    "url": "http://[::1]:9/v1/chat/completions", "key": null,
  });

  agency_server::control::registry::change(scratch.db(), &data, &save)
    .await
    .unwrap()
    .unwrap();
  agency_server::control::registry::change(scratch.db(), &data, &address)
    .await
    .unwrap()
    .unwrap();
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"registered","model":"a-registration"}]',
           "max_concurrent" = 2, "active_provider" = NULL, "active_model" = NULL WHERE "name" = 'worker'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;

  let first = ask(&ground, "worker", "first").await;
  let second = ask(&ground, "worker", "second").await;

  assert!(admitted(&ground, &first).await, "the first is let in under the most");
  assert!(
    !admitted(&ground, &second).await,
    "the second waits: the cap has room, the registration none"
  );

  let waiting = dispatch::request(&ground.db, &second.token).await.unwrap().unwrap();
  let why = waiting.held_for.unwrap_or_default();

  assert!(why.contains("a-registration serves at most 1 runs at once"), "{why}");

  let running = dispatch::request(&ground.db, &first.token).await.unwrap().unwrap();

  assert_eq!(running.state, "active", "the run let in goes on");

  assert!(finish(&ground.db, &ground.events, &first.token, "done", false).await.unwrap());
  assert!(admitted(&ground, &second).await, "a run ended lets the next in");
}

// A road held back only by its registration's most runs at once is not spent: the run goes out on the agent's next
// road and its road in use stays (docs/role-agents.md, 「An agent's roads」).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_s_road_in_use_stays_where_only_its_most_runs_hold_it_back() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  declare_own_road(&scratch).await;
  let data = home.path().join("data");
  let save = serde_json::json!({
    "action": "save", "name": "a-registration", "model": "m", "contextTokens": 32_768, "answerTokens": 4_096,
    "mostRuns": 1,
  });
  let address = serde_json::json!({
    "action": "set-address", "name": "a-registration", "node": "alpha",
    "url": "http://[::1]:9/v1/chat/completions", "key": null,
  });

  agency_server::control::registry::change(scratch.db(), &data, &save)
    .await
    .unwrap()
    .unwrap();
  agency_server::control::registry::change(scratch.db(), &data, &address)
    .await
    .unwrap()
    .unwrap();
  deepseek_balance(&ground, 5.0).await;
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"registered","model":"a-registration"}]',
           "max_concurrent" = 2, "active_provider" = NULL, "active_model" = NULL WHERE "name" = 'worker'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'registered', "model" = 'a-registration', "enabled" = 1,
           "follows_asker" = 0, "road_in_use" = NULL,
           "fallbacks" = '[{"provider":"deepseek","model":"deepseek-flash","effort":"high"}]'
         WHERE "role" = 'own-road'"#,
      vec![],
    )
    .await;

  let first = ask(&ground, "worker", "first").await;

  assert!(admitted(&ground, &first).await, "the first is let in under the most");

  let mut taken = vec![];

  for key in ["second"] {
    let asked = Asked {
      request_key: format!("most:{key}"),
      owner: format!("most:{key}"),
      wanted: Wanted {
        role: "own-road",
        path: None,
        fixed: None,
        agent: None,
      },
      ..Asked::default()
    };
    let held = enqueue(&ground, &asked, "voice", async |_, _| Ok(())).await.unwrap();

    assert!(admitted(&ground, &held).await, "{key}: let in");
    taken.push(dispatch::request(&ground.db, &held.token).await.unwrap().unwrap().provider);
  }

  assert_eq!(
    taken,
    ["deepseek"],
    "the run goes to the next road while the registration is at its most"
  );

  let role = agency_server::agent_roles::named(&ground.db, "own-road").await.unwrap().unwrap();

  assert!(
    role.agents.iter().all(|agent| agent.road_in_use.is_none()),
    "a road held back only by its most runs moves nothing"
  );
}

// A registration's most runs at once count sends on the model: a job whose send waits on a shell command, its
// check or its close, holds its lease and counts for none, so the next run is let in beside it; once the job's
// send is on the model again both go on and a third waits, the job's merged commit counting it all the same
// (docs/own-llm.md, 「What a registration holds」).
#[tokio::test(flavor = "multi_thread")]
async fn a_registrations_most_runs_count_the_sends_on_the_model_and_not_the_jobs_that_stand() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let data = home.path().join("data");
  let save = serde_json::json!({
    "action": "save", "name": "a-registration", "model": "m", "contextTokens": 32_768, "answerTokens": 4_096,
    "mostRuns": 1,
  });
  let address = serde_json::json!({
    "action": "set-address", "name": "a-registration", "node": "alpha",
    "url": "http://[::1]:9/v1/chat/completions", "key": null,
  });

  agency_server::control::registry::change(scratch.db(), &data, &save)
    .await
    .unwrap()
    .unwrap();
  agency_server::control::registry::change(scratch.db(), &data, &address)
    .await
    .unwrap()
    .unwrap();
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"registered","model":"a-registration"}]',
           "max_concurrent" = 3, "active_provider" = NULL, "active_model" = NULL WHERE "name" = 'worker'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;

  let job_asked = Asked {
    owner: format!("{}77", dispatch::JOB_OWNER),
    ..asked("worker", "job")
  };
  let job = enqueue(&ground, &job_asked, "job", async |_, _| Ok(())).await.unwrap();

  assert!(admitted(&ground, &job).await, "the job's first send is let in under the most");
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "run_name", "resting")
         VALUES (77, 7, 0, 'harness', 0, 'one', 'running', 0, 'work', 'job-77', TRUE)"#,
      vec![],
    )
    .await;

  let second = ask(&ground, "worker", "second").await;

  assert!(admitted(&ground, &second).await, "a job in a shell command of its send counts for none");

  scratch.run(r#"UPDATE "jobs" SET "resting" = FALSE WHERE "id" = 77"#, vec![]).await;

  let third = ask(&ground, "worker", "third").await;

  assert!(!admitted(&ground, &third).await, "two sends on the model meet the most of one");

  scratch.run(r#"UPDATE "jobs" SET "close_merged" = TRUE WHERE "id" = 77"#, vec![]).await;
  assert!(
    !admitted(&ground, &third).await,
    "a job whose commit is merged frees its seat, and its send on the model still counts"
  );

  for (held, whose) in [(&job, "the job"), (&second, "the second")] {
    let now = dispatch::request(&ground.db, &held.token).await.unwrap().unwrap();

    assert_eq!(now.state, "active", "{whose} goes on: a most met cuts no run");
  }
}
