//! Which jobs stand in the machine's turn (docs/role-agents.md, 「When an agent is busy」): a job testing or
//! waiting to test leaves its agent free, so the agent's next item is offered and let in beside it, and the
//! first job goes on with its seat once its test ends; a job between its stages or under review keeps its agent
//! busy while its commit waits for its repository's batch deployment. A testbed run is attributed to the job
//! whose own pane process started it, never by the checkout's path, so a run in a checkout a job shares with a
//! sibling frees the sibling and leaves the job at work.

use std::collections::{BTreeMap, BTreeSet};

use agency_server::lines::place::Place;
use agency_server::order_run::dispatch::{self, Asked, Wanted};
use agency_server::watches::machine_turn::{Reading, behind, checkouts_by_name, mark, mark_with, read};
use agency_server::watches::queue_idle::{Open, held, idle_agents};

use crate::support::grounds::{deepseek_balance, seeded};
use crate::support::program;
use crate::support::rows::repository;
use crate::support::scratch::Scratch;

fn ask<'a>(job: i64, path: &'a str, agent: &'a str) -> Asked<'a> {
  Asked {
    request_key: format!("job-{job}-1-1"),
    owner: format!("{}{job}", dispatch::JOB_OWNER),
    wanted: Wanted {
      role: "worker",
      path: Some(path),
      fixed: None,
      agent: Some(agent),
    },
    place_key: Some(path),
    ..Asked::default()
  }
}

fn item_for(id: i64, assignee: &str, agent: &str) -> Open {
  Open {
    id,
    title: format!("item {id}"),
    assignee: Some(assignee.to_owned()),
    agent: Some(agent.to_owned()),
    queue: "todo".to_owned(),
    ..Open::default()
  }
}

// The job `run`'s pane program is the process `pid`: its run's open turn names it, which a testbed run it
// started stands under.
async fn pane(scratch: &Scratch, run: &str, pid: i64) {
  scratch
    .run(
      r#"INSERT INTO "turn_liveness" ("execution", "run", "line", "session", "phase", "program_pid",
           "opened_at", "written_at")
         VALUES ($1, $2, 'worker', '', 'working', $3, 0, 0)"#,
      vec![format!("exec-{run}").into(), run.to_owned().into(), pid.into()],
    )
    .await;
}

// The machine's process tree as `mark_with` and `behind` walk it: a process's parent, and none for the roots.
fn parent_of<'a>(parents: &'a BTreeMap<i64, i64>) -> impl Fn(i64) -> Option<i64> + 'a {
  move |pid| parents.get(&pid).copied()
}

#[test]
fn the_testbed_records_each_run_by_its_process() {
  let printed = r#"{
    "queues": { "items": [
      { "name": "wide", "width": 24,
        "holder": { "scope": null, "checkout": "/checkouts/first/", "command": "cargo test", "pid": 11,
                    "askedAt": 1, "heldAt": 2, "kept": false, "front": false, "next": false },
        "holders": [
          { "scope": null, "checkout": "/checkouts/first/", "command": "cargo test", "pid": 11,
            "askedAt": 1, "heldAt": 2, "kept": false, "front": false, "next": false },
          { "scope": null, "checkout": "/checkouts/fifth", "command": "cargo test", "pid": 14,
            "askedAt": 1, "heldAt": 2, "kept": false, "front": false, "next": false } ],
        "placed": [
          { "scope": null, "checkout": "/checkouts/sixth", "command": "bmo-testbed check", "pid": 15,
            "askedAt": 1, "heldAt": null, "machine": "elsewhere", "kept": false, "front": false,
            "next": false } ],
        "waiting": [
          { "scope": null, "checkout": "/checkouts/third/crates/store", "command": "cargo check", "pid": 12,
            "askedAt": 3, "heldAt": null, "kept": false, "front": true, "next": false } ] },
      { "name": "narrow", "width": 1, "holder": null, "waiting": [] } ], "more": false },
    "closeLine": { "holder": null,
                   "waiting": [ { "scope": null, "checkout": "/checkouts/fourth", "askedAt": 4, "heldAt": null,
                                  "pid": 13 } ] }
  }"#;

  assert_eq!(
    Reading::testing_in(printed).unwrap(),
    [11_i64, 12, 13, 14, 15].into_iter().collect::<BTreeSet<i64>>(),
    "every lane's seat holder, waiter and placed run, and the close line's waiter, each by its process"
  );
  assert!(Reading::testing_in("not json").is_err());
}

// Each run's own process, walked up the machine's tree, names the panes a testbed run belongs to. Panes are
// siblings under the host that started them, never one above another, so a run's ancestors reach exactly the
// pane of the job that started it — and the shared host, which is no job's pane.
#[test]
fn a_run_marks_the_pane_it_was_started_under_and_no_other() {
  // Process 10 is the host's, under the machine's own first process; panes 11 and 12 stand beside one another.
  let parents: BTreeMap<i64, i64> =
    [(10_i64, 1_i64), (11, 10), (12, 10), (21, 11), (22, 11), (31, 12)].into();
  let behind = |runs: &[i64]| behind(&runs.iter().copied().collect(), &parent_of(&parents));

  assert!(behind(&[21]).contains(&11), "the pane a run was started under");
  assert!(behind(&[21]).contains(&21), "the run's own process");
  assert!(!behind(&[21]).contains(&12), "a sibling pane is no ancestor of the run");
  assert!(!behind(&[21]).contains(&31), "another pane's run");
  assert!(behind(&[22]).contains(&11), "a second run of the same pane");
  assert!(
    behind(&[21, 31]).contains(&11) && behind(&[21, 31]).contains(&12),
    "each run names its own pane"
  );
  assert!(behind(&[21]).contains(&10), "the host that started the panes stands in the chain");
  assert_eq!(behind(&[]), BTreeSet::new(), "no runs mark no pane");
  // A run whose parent the kernel no longer names walks no further; its own process stands in the chain.
  assert!(
    behind(&[99]).contains(&99) && !behind(&[99]).contains(&10),
    "a run no parent can be named for"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_whose_only_job_waits_in_the_testbed_s_line_is_offered_its_next_item_and_let_in_on_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;
  repository(db, "first", "/checkouts/first", &[]).await;
  repository(db, "second", "/checkouts/second", &[]).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let agent = agents[0].name.as_str();
  let state = async |token: &str| dispatch::request(db, token).await.unwrap().unwrap().state;
  let offered = async || {
    let standing = held(db, vec![item_for(52, "second", agent)]).await.unwrap();

    idle_agents(&standing)
      .iter()
      .filter(|idle| idle.agent.name == agent)
      .flat_map(|idle| idle.items.iter().map(|item| item.id))
      .collect::<Vec<_>>()
  };
  // The two checkouts are separate, so each job's pane owns its own testbed run: a run process 401 stands
  // under job 41's pane (400), and 421 under job 42's pane (420), both under the host (100).
  let parents: BTreeMap<i64, i64> =
    [(400_i64, 100_i64), (420, 100), (100, 1), (401, 400), (421, 420)].into();
  let in_turn = |runs: &[i64]| Reading {
    runs: runs.iter().copied().collect(),
    ..Reading::default()
  };

  // The agent's only job runs in its checkout, let in on the agent, its pane standing at 400.
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "item_agent", "run_name")
         VALUES (41, 51, 0, 'harness', 0, 'first', 'running', 0, 'work', $1, 'job-41')"#,
      vec![agent.into()],
    )
    .await;
  pane(&scratch, "job-41", 400).await;

  let first = agency_server::control::work::job_seat(&ground, 41, &ask(41, "/checkouts/first", agent))
    .await
    .unwrap()
    .unwrap();

  assert_eq!(first.seat.as_deref(), Some(agent));

  // While it writes, the agent is busy: its next item is not offered, and a job asking for it waits.
  assert!(offered().await.is_empty(), "a busy agent is not idle, its next item not offered");

  let second =
    dispatch::enqueue(&ground, &ask(42, "/checkouts/second", agent), dispatch::JOB, async |_, _| Ok(()))
      .await
      .unwrap();

  assert!(dispatch::acquire(&ground, &second).await.unwrap().is_none());

  // Its pane runs the testbed and waits in its line: the agent is free, its next item offered and let in on it.
  assert_eq!(
    mark_with(db, &in_turn(&[401]), home.path(), &parent_of(&parents)).await.unwrap(),
    vec![41]
  );
  assert_eq!(offered().await, vec![52], "the agent is idle, its next item offered");

  let asked_again = dispatch::request(db, &second.token).await.unwrap().unwrap();
  let let_in = dispatch::acquire(&ground, &asked_again).await.unwrap().unwrap();

  assert_eq!(let_in.seat.as_deref(), Some(agent), "the second job is let in on the same agent");
  assert_eq!(state(&first.token).await, "active", "the first job keeps its seat while it tests");

  // The job of the item offered stands running in its own checkout, its pane at 420.
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "item_agent", "run_name")
         VALUES (42, 52, 0, 'harness', 0, 'second', 'running', 0, 'work', $1, 'job-42')"#,
      vec![agent.into()],
    )
    .await;
  pane(&scratch, "job-42", 420).await;

  // With both jobs' panes in the testbed's line the agent is free; once the first one's test ends it goes on
  // on its seat, and that job alone makes the agent busy again.
  let busy = async || {
    agency_server::role_agents::busy(db, "worker")
      .await
      .unwrap()
      .contains(&agent.to_owned())
  };

  assert_eq!(
    mark_with(db, &in_turn(&[401, 421]), home.path(), &parent_of(&parents)).await.unwrap(),
    vec![42]
  );
  assert!(!busy().await, "an agent whose every job tests is free");

  assert_eq!(
    mark_with(db, &in_turn(&[421]), home.path(), &parent_of(&parents)).await.unwrap(),
    vec![41]
  );
  assert_eq!(state(&first.token).await, "active", "the first job goes on on its seat");
  assert!(busy().await, "an agent whose job is back at work is busy");
}

/// a job whose program rests while its round waits on its own background work frees its agent, and is at work
/// again once it wakes
#[tokio::test]
async fn a_job_resting_on_its_own_background_work_frees_its_agent() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  repository(db, "first", "/checkouts/first", &[]).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let agent = agents[0].name.as_str();

  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "item_agent", "run_name")
         VALUES (71, 81, 0, 'harness', 0, 'first', 'running', 0, 'work', $1, 'job-71')"#,
      vec![agent.into()],
    )
    .await;
  agency_server::control::work::job_seat(&ground, 71, &ask(71, "/checkouts/first", agent))
    .await
    .unwrap()
    .unwrap();

  let busy = async || {
    agency_server::role_agents::busy(db, "worker")
      .await
      .unwrap()
      .contains(&agent.to_owned())
  };

  assert!(busy().await, "a job at work keeps its agent busy");

  // Its program ends its turn on a long run left in the background: the round's watch names the run parked.
  let resting = Reading {
    parked: ["job-71".to_owned()].into(),
    ..Reading::default()
  };

  assert_eq!(mark(db, &resting, home.path()).await.unwrap(), vec![71]);
  assert!(!busy().await, "an agent whose job rests on its own background work is free");

  // The routes answer it so: it still carries the job's slot, and takes another run all the same.
  let seats = agency_server::control::role_agents::Standing::of_role(db, "worker").await.unwrap();
  let shown = agency_server::control::role_agents::view(&agents[0], false, &seats);

  assert_eq!(
    (&shown["carries"], &shown["busy"]),
    (&serde_json::json!(true), &serde_json::json!(false)),
    "{shown}"
  );

  // The run's notice wakes the program, and the watch names it no longer.
  assert_eq!(mark(db, &Reading::default(), home.path()).await.unwrap(), vec![71]);
  assert!(busy().await, "the woken job keeps its agent busy again");
}

#[test]
fn a_repository_s_checkout_goes_by_the_name_its_declaration_gives() {
  let home = tempfile::tempdir().unwrap();
  let declared = home.path().join("declared");
  let plain = home.path().join("plain");

  std::fs::create_dir_all(&declared).unwrap();
  std::fs::create_dir_all(&plain).unwrap();
  std::fs::write(declared.join("testbed.toml"), "name = \"drive\"\n").unwrap();

  let checkouts = checkouts_by_name([("drive-row", declared.as_path()), ("web", plain.as_path())]);

  assert_eq!(checkouts.keys().collect::<Vec<_>>(), ["drive", "web"]);
}

/// a job whose commit waits for its repository's batch deployment keeps its agent busy between its stages and
/// under review, as the queue's standing, the idle notice and the launch all read it
#[tokio::test]
async fn a_job_between_its_stages_keeps_its_agent_busy_while_its_commit_waits_for_its_deployment() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  // The job's checkout declares its deploy root, whose record runs an older commit than the one its close merged.
  let checkout = home.path().join("first");
  let git = |args: &[&str]| {
    let done = std::process::Command::new("git")
      .args(args)
      .current_dir(&checkout)
      .env("GIT_AUTHOR_NAME", "tester")
      .env("GIT_AUTHOR_EMAIL", "tester@example.com")
      .env("GIT_COMMITTER_NAME", "tester")
      .env("GIT_COMMITTER_EMAIL", "tester@example.com")
      .output()
      .unwrap();

    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8(done.stdout).unwrap().trim().to_owned()
  };

  std::fs::create_dir_all(&checkout).unwrap();
  std::fs::create_dir_all(home.path().join("first-root")).unwrap();
  git(&["init", "-q"]);
  std::fs::write(checkout.join("testbed.toml"), "name = \"first\"\n[deploy]\nroot = \"~/first-root\"\n")
    .unwrap();
  git(&["commit", "-q", "--allow-empty", "-m", "live"]);

  let live = git(&["rev-parse", "HEAD"]);

  git(&["commit", "-q", "--allow-empty", "-m", "merged"]);

  let merged = git(&["rev-parse", "HEAD"]);

  std::fs::write(
    home.path().join("first-root").join("deployed.json"),
    serde_json::json!({ "commit": live }).to_string(),
  )
  .unwrap();

  let path = checkout.to_str().unwrap();

  deepseek_balance(&ground, 5.0).await;
  repository(db, "first", path, &[]).await;
  repository(db, "second", "/checkouts/second", &[]).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let agent = agents[0].name.as_str();

  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "item_agent", "run_name")
         VALUES (61, 91, 0, 'harness', 0, 'first', 'running', 0, 'work', $1, 'job-61')"#,
      vec![agent.into()],
    )
    .await;
  pane(&scratch, "job-61", 600).await;
  agency_server::control::work::job_seat(&ground, 61, &ask(61, path, agent))
    .await
    .unwrap()
    .unwrap();

  let parents: BTreeMap<i64, i64> = [(600_i64, 100_i64), (100, 1), (601, 600)].into();
  let testing = Reading {
    runs: [601_i64].into(),
    ..Reading::default()
  };

  // Its first stage's close tests in its checkout, the run under its own pane: the agent is free meanwhile.
  assert_eq!(mark_with(db, &testing, home.path(), &parent_of(&parents)).await.unwrap(), vec![61]);

  // The close merged its commit, which waits for the batch deployment, and the job goes on.
  let closes = [(
    91,
    agency_server::watches::closes::of(&serde_json::json!({
      "close-phase": "waiting-batch", "close-commit": merged,
      "close-phase:first": "waiting-batch", "close-commit:first": merged,
    })),
  )]
  .into();
  let free_everywhere = async || {
    let standing = held(db, vec![item_for(92, "second", agent)]).await.unwrap();
    let idle = idle_agents(&standing).iter().any(|idle| idle.agent.name == agent);
    let launch = agency_server::agent_capacity::carried(db, Some(agent)).await.unwrap().takes_more(agent);
    let shown = agency_server::role_agents::busy(db, "worker")
      .await
      .unwrap()
      .contains(&agent.to_owned());

    (!standing.carrying.contains(&agent.to_owned()), idle, launch, !shown)
  };

  for state in ["running", "reviewing"] {
    scratch
      .run(r#"UPDATE "jobs" SET "state" = $1 WHERE "id" = 61"#, vec![state.into()])
      .await;

    // The commit waits for its deployment: it stands in no lane, and the job keeps its agent busy.
    let reading = read(db, &closes, Default::default()).await.unwrap();

    mark(db, &reading, home.path()).await.unwrap();
    assert_eq!(
      free_everywhere().await,
      (false, false, false, false),
      "a {state} job whose commit waits for its deployment keeps its agent busy in the standing, the idle \
       notice, the launch and the agent's route"
    );
  }
}

// A run in a checkout one job shares with a sibling is the job whose pane started it, never the other's: a
// sibling's test, the supervisor's run, and a second job in one checkout all cross the checkout's path and must
// not free a working job beside them (docs/role-agents.md, 「A testbed run belongs to the job that started it」).
#[tokio::test(flavor = "multi_thread")]
async fn a_run_in_a_shared_checkout_marks_only_the_job_whose_pane_started_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;
  repository(db, "shared", "/checkouts/shared", &[]).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();

  // Two jobs stand in one checkout, on two agents, each with its own pane under one host.
  for (id, agent, pid) in [(111_i64, agents[0].name.as_str(), 1100_i64), (112, &agents[1].name, 1110)] {
    scratch
      .run(
        r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
             "state", "started_at", "prompt", "item_agent", "run_name")
           VALUES ($1, $1, 0, 'harness', 0, 'shared', 'running', 0, 'work', $2, 'job-' || $1)"#,
        vec![id.into(), agent.to_owned().into()],
      )
      .await;
    pane(&scratch, &format!("job-{id}"), pid).await;
  }

  // The run (1200) is started inside job 112's pane (1110); both panes stand beside one another under the host.
  // The attribution is read by process alone, so no seat is needed to show it.
  let parents: BTreeMap<i64, i64> = [(1100_i64, 100_i64), (1110, 100), (100, 1), (1200, 1110)].into();
  let sibling_tests = Reading {
    runs: [1200_i64].into(),
    ..Reading::default()
  };

  assert_eq!(
    mark_with(db, &sibling_tests, home.path(), &parent_of(&parents)).await.unwrap(),
    vec![112],
    "the sibling whose pane started the run, never the job it shares the checkout with"
  );

  // The job that merely shares the checkout stays at work (its mark unset), and only the testing job is freed:
  // by the launch's own read, which counts a job in the machine's turn for none.
  let marked = async |id: i64| {
    store::one(db, r#"SELECT "machine_turn" FROM "jobs" WHERE "id" = $1"#, vec![id.into()])
      .await
      .unwrap()
      .unwrap()
      .try_get::<bool>("", "machine_turn")
      .unwrap()
  };

  assert!(!marked(111).await, "the working job stands in no machine's turn");
  assert!(marked(112).await, "the testing job stands in the machine's turn");

  let working = agents[0].name.as_str();

  assert!(
    !agency_server::agent_capacity::carried(db, Some(working))
      .await
      .unwrap()
      .takes_more(working),
    "the launch reads the working job's agent busy"
  );
  assert!(
    agency_server::agent_capacity::carried(db, Some(&agents[1].name))
      .await
      .unwrap()
      .takes_more(&agents[1].name),
    "the testing job's agent is free"
  );
}

// A turn that outlives the server process which opened its liveness row keeps a pane a run can belong to:
// with no open turn to name one, the pane is the program the run's place records for it, the one a restart
// reads when it picks the turn up (docs/role-agents.md, 「A testbed run belongs to the job that started it」).
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_picked_up_across_a_restart_is_marked_by_its_place_record() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  repository(db, "first", "/checkouts/first", &[]).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let agent = agents[0].name.as_str();

  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "item_agent", "run_name")
         VALUES (81, 88, 0, 'harness', 0, 'first', 'running', 0, 'work', $1, 'job-81')"#,
      vec![agent.into()],
    )
    .await;

  // The server restarted while the turn was working: its liveness row closed, no open one stands, and the
  // place of the run keeps the program the restart took over: the test's stand-in, alive throughout.
  let name = "apart-first-run-81";
  let place = Place::of(home.path(), name);
  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("apart-place.json"),
    serde_json::json!({ "place": name, "session": "s-81", "account": null }).to_string(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("run.json"),
    serde_json::json!({ "name": "job-81", "title": name, "person": false, "startedAt": 0, "endedAt": null })
      .to_string(),
  )
  .unwrap();
  let _stand_in = program::running(&place);

  // The testbed run (1210) was started inside that pane; its process chain reaches the recorded program.
  let pane = i64::from(place.running().unwrap().pid);
  let parents: BTreeMap<i64, i64> = [(pane, 100_i64), (100, 1), (1210, pane)].into();

  assert_eq!(
    mark_with(
      db,
      &Reading {
        runs: [1210_i64].into(),
        ..Reading::default()
      },
      home.path(),
      &parent_of(&parents)
    )
    .await
    .unwrap(),
    vec![81],
    "the picked-up turn stands in the machine's turn on its place record alone"
  );
  assert!(
    agency_server::agent_capacity::carried(db, Some(agent)).await.unwrap().takes_more(agent),
    "and its agent stands free to the launch alike"
  );

  // No run of its pane at all, and the job is at work again: the place record opens the pane, the reading
  // alone decides whether anything stands in it.
  assert_eq!(
    mark_with(db, &Reading::default(), home.path(), &parent_of(&parents)).await.unwrap(),
    vec![81],
    "no run of its pane leaves the job at work again"
  );
  assert!(
    !agency_server::agent_capacity::carried(db, Some(agent)).await.unwrap().takes_more(agent),
    "at work the agent takes no other run"
  );
}

// The standing and the launch are one read of what an agent carries: an agent the standing lists idle is never
// one the launch reads as busy, and an agent the launch refuses busy is never listed idle — across the job
// standing at work and standing in the machine's turn (docs/role-agents.md, 「When an agent is busy」).
#[tokio::test(flavor = "multi_thread")]
async fn the_standing_never_lists_an_agent_the_launch_reads_as_busy() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;
  repository(db, "first", "/checkouts/first", &[]).await;
  repository(db, "second", "/checkouts/second", &[]).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let agent = agents[0].name.as_str();

  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "item_agent", "run_name")
         VALUES (41, 51, 0, 'harness', 0, 'first', 'running', 0, 'work', $1, 'job-41')"#,
      vec![agent.into()],
    )
    .await;
  pane(&scratch, "job-41", 400).await;
  agency_server::control::work::job_seat(&ground, 41, &ask(41, "/checkouts/first", agent))
    .await
    .unwrap()
    .unwrap();

  let parents: BTreeMap<i64, i64> = [(400_i64, 100_i64), (100, 1), (401, 400)].into();
  let agree = async || {
    let standing = held(db, vec![item_for(52, "second", agent)]).await.unwrap();
    let listed_idle = idle_agents(&standing).iter().any(|idle| idle.agent.name == agent);
    let launch_free =
      agency_server::agent_capacity::carried(db, Some(agent)).await.unwrap().takes_more(agent);

    (listed_idle, launch_free)
  };

  // At work: not in the machine's turn. Neither the standing nor the launch calls the agent free.
  mark_with(db, &Reading::default(), home.path(), &parent_of(&parents)).await.unwrap();
  assert_eq!(
    agree().await,
    (false, false),
    "a job at work keeps the standing and the launch busy alike"
  );

  // Testing on its own pane: in the machine's turn. Both read the agent free.
  mark_with(
    db,
    &Reading {
      runs: [401_i64].into(),
      ..Reading::default()
    },
    home.path(),
    &parent_of(&parents),
  )
  .await
  .unwrap();
  assert_eq!(
    agree().await,
    (true, true),
    "a job testing frees the agent in the standing and the launch alike"
  );
}
