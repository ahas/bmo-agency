//! A job's review (docs/job-review.md): an answered turn puts the job under review rather than ending it, its
//! checkout and lease kept; the orderer's moves refused where they do not fit — no turn, a job not under review,
//! the owner asked before the ceiling; a report examined by its one check and ended on its verdict, a job of one
//! stage ending once that check passes, a job of several going on to its next stage, even once its close merged
//! its commit, and the stage a plan marks for the live system held while its item still waits to go live and
//! handed by the pass that reads the deployment — handed once, standing at its own stage, whether the deployment
//! finished before the examination reached it or after, and going on from its own report rather than being handed
//! again; a job standing at a check the policy holds not passed over as it stands; a move's
//! answer read through the agency's own client while the job stays under review; and a rejection counted, its
//! round moved on and its rework turned out; the owner asked once for one question, an escalation made again taking the question that
//! waits, which stays open until a reply settles it; and the seat a job holds kept through its review and across
//! a restart, so its next stage runs on its agent before a job waiting for that agent starts.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::control::work;
use agency_server::control::{Front, router};
use agency_server::job_review::{Resumed, result_language};
use agency_server::now_ms;
use agency_server::order_run::dispatch::{self, Asked, Wanted};
use agency_server::outbox::{owed, restarted, send_due};
use agency_server::places::Ground;
use agency_server::queue::settings;
use agency_server::turn_marks::{self, Mark};
use agency_server::watches::job_events::{CURSOR_KEY, QUESTION_OWED};
use bmo_agency_client::{AgencyClient, JobReviewAsk, JobState};
use harness_providers::Machine;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::git::{at, git};
use crate::support::grounds::{deepseek_balance, let_in_seat, seeded};
use crate::support::peers::{Peers, item, stand};
use crate::support::rows::repository;
use crate::support::scratch::Scratch;

// The pass with no gate deployed, so a word for a job goes as written. The front stands on a home of the pass's
// own, taken down with it: an ask's answer is carried across the server's own boundary.
async fn pass(
  db: &sea_orm::DatabaseConnection,
  vars: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
  let home = tempfile::TempDir::new().unwrap();
  let front = crate::support::grounds::front_on(db, home.path());

  agency_server::watches::job_events::pass(db, vars, &crate::support::gates::none(), &front).await
}

const TOKEN: &str = "secret";

fn ground(scratch: &Scratch, home: &std::path::Path) -> Arc<Ground> {
  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), home.to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ],
    home.join("data"),
  );

  Arc::new(Ground::new(&service, &machine, None))
}

// A ground naming the stand-in as its job service and its receiver, with the stand-in and its settings.
async fn ground_on_peers(
  scratch: &Scratch,
  home: &std::path::Path,
) -> (Arc<Ground>, Peers, BTreeMap<String, String>) {
  on_peers(scratch, home, &[]).await
}

// The same ground with the pause before a plan is asked again set to a moment, so a pass whose plan cannot be
// read is refused in the test's own time rather than the policy's (`BMO_WORK_ORDER_PAUSE_MS`,
// policy/job-review.toml).
async fn ground_reading_at_once(scratch: &Scratch, home: &std::path::Path) -> (Arc<Ground>, Peers) {
  let (ground, peers, _) = on_peers(scratch, home, &[("BMO_WORK_ORDER_PAUSE_MS", "1")]).await;

  (ground, peers)
}

async fn on_peers(
  scratch: &Scratch,
  home: &std::path::Path,
  extra: &[(&str, &str)],
) -> (Arc<Ground>, Peers, BTreeMap<String, String>) {
  let (peers, mut vars) = stand().await;

  for (name, value) in extra {
    vars.insert((*name).to_owned(), (*value).to_owned());
  }

  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let env = [
    ("HOME".to_owned(), home.to_string_lossy().into_owned()),
    ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
  ]
  .into_iter()
  .chain(vars.clone());
  let ground = Arc::new(Ground::new(&service, &Machine::with_env(env, home.join("data")), None));

  (ground, peers, vars)
}

// The turn the job's row owes and the words it carries, and what it stands held for: a pass that is refused
// moves none of them.
async fn owed_turn(scratch: &Scratch, job: i64) -> Value {
  let row = store::one(
    scratch.db(),
    r#"SELECT "review_turn" AS "t", "turn_words" AS "w", "held_for" AS "h" FROM "jobs" WHERE "id" = $1"#,
    vec![job.into()],
  )
  .await
  .unwrap();
  match row {
    Some(row) => json!([
      row.try_get::<Option<String>>("", "t").ok().flatten(),
      row.try_get::<Option<String>>("", "w").ok().flatten(),
      row.try_get::<Option<String>>("", "h").ok().flatten()
    ]),
    None => Value::Null,
  }
}

// What the job's row keeps as its plan, which a pass writes from the plan it read.
async fn kept(scratch: &Scratch, job: i64) -> Value {
  let kept = store::one(
    scratch.db(),
    r#"SELECT "review_stages" AS "s" FROM "jobs" WHERE "id" = $1"#,
    vec![job.into()],
  )
  .await
  .unwrap()
  .and_then(|row| row.try_get::<Option<String>>("", "s").ok().flatten())
  .unwrap_or_default();

  serde_json::from_str(&kept).unwrap_or(Value::Null)
}

async fn front(ground: Arc<Ground>) -> u16 {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  port
}

async fn call(port: u16, method: reqwest::Method, path: &str, body: Option<Value>) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(TOKEN);

  if let Some(body) = body {
    request = request.json(&body);
  }

  let answer = request.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

// A repository's checkout with one running job on an item in `stages` stages, its assignment running.
async fn running(scratch: &Scratch, worker: &str, job: i64, item: i64, stages: &[&str]) {
  let now = now_ms();

  repository(scratch.db(), worker, &format!("/checkouts/{worker}"), &[]).await;
  scratch
    .run(
      r#"INSERT INTO "assignments" ("id", "item_id", "holder_name", "worker_name", "state", "created_at",
           "changed_at")
         VALUES ($1, $2, 'harness', $3, 'running', $4, $4)"#,
      vec![job.into(), item.into(), worker.into(), now.into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "review_stages", "review_stage", "review_turn")
         VALUES ($1, $2, 0, 'harness', $1, $3, 'running', $4, 'work', $5, 1, 'work')"#,
      vec![
        job.into(),
        item.into(),
        worker.into(),
        now.into(),
        serde_json::to_string(stages).unwrap().into(),
      ],
    )
    .await;
}

async fn read(port: u16, job: i64) -> Value {
  call(port, reqwest::Method::GET, &format!("/jobs/{job}"), None).await.1
}

// What the job's review holds itself to be waiting on, as its row keeps it.
async fn waits(scratch: &Scratch, job: i64) -> Value {
  store::one(
    scratch.db(),
    r#"SELECT "review_waits" AS "w" FROM "jobs" WHERE "id" = $1"#,
    vec![job.into()],
  )
  .await
  .unwrap()
  .and_then(|row| row.try_get::<Option<String>>("", "w").ok().flatten())
  .map(Value::from)
  .unwrap_or(Value::Null)
}

// Where the job's row says its review stands: the stage under way, what the review waits on, and the kind of turn
// it has going out.
async fn stands(scratch: &Scratch, job: i64) -> Value {
  store::one(
    scratch.db(),
    r#"SELECT "review_stage" AS "stage", "review_waits" AS "waits", "review_turn" AS "turn"
         FROM "jobs" WHERE "id" = $1"#,
    vec![job.into()],
  )
  .await
  .unwrap()
  .map(|row| {
    json!({
      "stage": row.try_get::<Option<i64>>("", "stage").unwrap(),
      "waits": row.try_get::<Option<String>>("", "waits").unwrap(),
      "turn": row.try_get::<Option<String>>("", "turn").unwrap(),
    })
  })
  .unwrap_or(Value::Null)
}

async fn review(port: u16, agent: &str, job: i64, action: &str, text: Option<&str>) -> (u16, Value) {
  call(
    port,
    reqwest::Method::POST,
    "/job-reviews",
    Some(json!({ "agentName": agent, "jobId": job, "action": action, "text": text })),
  )
  .await
}

// The seat of the agent a job's turn was let in on, standing let in as a job's slot request does.
async fn seated(scratch: &Scratch, job: i64) {
  scratch
    .run(
      r#"INSERT INTO "role_slot_requests" ("token", "request_key", "owner", "source", "role", "path", "provider",
           "model", "effort", "capacity", "state", "enqueued_at", "class", "seat")
         VALUES ($1, $1, $2, 'job', 'coder', '/checkouts/', 'deepseek', 'deepseek-flash', '', 1, 'active', 0,
           'foreground', 'coder-05')"#,
      vec![format!("seat-{job}").into(), format!("job-{job}").into()],
    )
    .await;
}

async fn seat_state(scratch: &Scratch, job: i64) -> i64 {
  scratch
    .count(
      r#"SELECT COUNT(*) FROM "role_slot_requests" WHERE "owner" = $1 AND "state" = 'active'"#,
      vec![format!("job-{job}").into()],
    )
    .await
}

// Waits until the job stands in `state`, however its turn comes to it.
async fn until_state(port: u16, job: i64, state: &str) -> Value {
  for _ in 0..200 {
    let member = read(port, job).await;

    if member["state"] == state {
      return member;
    }

    tokio::time::sleep(Duration::from_millis(50)).await;
  }

  panic!("job {job} never stood {state}: {}", read(port, job).await);
}

fn carrying(agent: &str, run: &str) {
  turn_marks::carrying(
    agent,
    run,
    Mark {
      chat_id: -5,
      privileged: false,
      answers: Vec::new(),
    },
  );
}

// A repository's checkout standing on its own commit, ahead of the main of the bare remote it follows: what the
// close's turn reads as owed. The paths of the checkout and of its remote.
fn checkout_ahead_of_its_remote(home: &std::path::Path) -> (String, String) {
  let checkout = home.join("checkout");
  let remote = home.join("remote.git");

  git(&["init", "-q", "-b", "main", &at(&checkout)]);
  commit_in(&checkout, "first.md", "the commit the remote holds");
  git(&["clone", "-q", "--bare", &at(&checkout), &at(&remote)]);
  git(&["-C", &at(&checkout), "remote", "add", "origin", &at(&remote)]);
  commit_in(&checkout, "second.md", "the commit the job closes");

  (at(&checkout), at(&remote))
}

// One file added and committed in `checkout`.
fn commit_in(checkout: &std::path::Path, file: &str, message: &str) {
  std::fs::write(checkout.join(file), file).unwrap();
  git(&["-C", &at(checkout), "add", file]);
  git(&["-C", &at(checkout), "commit", "-q", "-m", message]);
}

// The commit a checkout stands at.
fn head(checkout: &str) -> String {
  git(&["-C", checkout, "rev-parse", "HEAD"])
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answered_turn_puts_the_job_under_review_and_keeps_its_checkout() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, home.path());
  let port = front(ground.clone()).await;

  running(&scratch, "worker-r", 21, 61, &[]).await;
  seated(&scratch, 21).await;
  agency_server::job_review::reported(
    &ground,
    21,
    "Done: the guard is mended and its test passes.",
    None,
    true,
  )
  .await;

  // Its agent answers for it until it ends: the seat its turn was let in on stays the job's under review.
  assert_eq!(seat_state(&scratch, 21).await, 1);

  let member = read(port, 21).await;

  assert_eq!(member["state"], "reviewing", "{member}");
  assert_eq!(member["report"], "Done: the guard is mended and its test passes.");
  assert_eq!(
    (&member["review"]["check"], &member["review"]["round"], &member["review"]["rejections"]),
    (&json!("promises"), &json!(1), &json!(0))
  );

  // The job keeps its checkout while it is under review.
  let (_, view) = call(port, reqwest::Method::GET, "/repositories/worker-r", None).await;

  assert!(!view["checkouts"][0]["job"].is_null(), "{view}");
  assert_eq!(call(port, reqwest::Method::GET, "/assignments/21", None).await.1["state"], "running");

  let (_, listed) = call(port, reqwest::Method::GET, "/jobs?running=true", None).await;

  assert_eq!(listed["items"][0]["id"], 21, "{listed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_check_passed_ends_a_job_of_one_stage_with_its_report() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, home.path());
  let port = front(ground.clone()).await;
  let agent = "reviewing-chat-agent";

  running(&scratch, "worker-s", 22, 62, &[]).await;
  agency_server::job_review::reported(&ground, 22, "All of it is done.", None, true).await;

  // No turn, no move.
  let (status, refused) = review(port, agent, 22, "pass", None).await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("no-turn")), "{refused}");
  carrying(agent, "run-r1");

  // A move outside the four, and one that needs words and names none, are refused.
  let (status, refused) = review(port, agent, 22, "approve", None).await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");

  let (status, refused) = review(port, agent, 22, "reject", None).await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");

  // The owner is not asked before the work was sent back as often as the ceiling.
  let (status, refused) = review(port, agent, 22, "escalate", Some("Is this his call?")).await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("escalation-early")), "{refused}");

  // One check, one verdict: passed, it ends a job of one stage with its report and owes nothing further.
  let (status, member) = review(port, agent, 22, "pass", Some("Every promise is kept.")).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    (&member["state"], &member["review"]["check"]),
    (&json!("ended"), &Value::Null),
    "{member}"
  );
  assert_eq!(read(port, 22).await["report"], "All of it is done.");
  assert_eq!(call(port, reqwest::Method::GET, "/assignments/22", None).await.1["state"], "released");

  // A job no longer under review takes no move.
  let (status, refused) = review(port, agent, 22, "pass", None).await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("not-reviewing")), "{refused}");
  turn_marks::ended(agent, "run-r1");
}

// One report, one instruction, one verdict (docs/job-review.md, 「The checks」): the orderer is told the one check
// with what it requires in full and with the report whole, and the single pass carries the stage on. The route's
// answer carries the job's position alone, read once through the route and once through the agency's own client,
// which is what the review tool calls.
#[tokio::test(flavor = "multi_thread")]
async fn one_check_and_one_verdict_settle_a_report_and_the_move_answers_where_the_job_stands() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "client-reviewing-agent";
  let report = "All of it is done: the guard is mended and its test passes.";

  peers.lock().unwrap().items.insert(66, item(66, "leased", json!({ "roomId": -5 })));
  running(&scratch, "worker-c", 26, 66, &["Investigate", "Implement"]).await;
  agency_server::job_review::reported(&ground, 26, report, None, true).await;

  // The one order names the one check, says all that it requires, and carries the report itself.
  send_due(scratch.db(), &vars).await.unwrap();

  let orders: Vec<String> = peers
    .lock()
    .unwrap()
    .instructed()
    .iter()
    .filter(|told| told["kind"] == "job-review:66")
    .map(|told| told["said"]["order"].as_str().unwrap_or_default().to_owned())
    .collect();
  let order = orders.iter().find(|told| told.contains("The check due now is promises:")).unwrap();

  assert!(order.contains("Every item the work committed to was carried out"), "{order}");
  assert!(order.contains("every matter the report leaves to the owner"), "{order}");
  assert!(order.contains(&format!("The worker's report:\n\n{report}")), "{order}");
  assert!(!orders.iter().any(|told| told.contains("is decisions")), "{orders:?}");

  // The one verdict carries the stage on, its entry written once under the check it passed, and the answer carries
  // the job's position alone: no report, no steps and no spend.
  carrying(agent, "run-c1");

  let (status, member) = review(port, agent, 26, "pass", Some("Every promise is kept.")).await;

  assert_eq!(status, 200, "{member}");
  let mut fields: Vec<&String> = member.as_object().unwrap().keys().collect();

  fields.sort();
  assert_eq!(fields, ["id", "itemId", "review", "state"]);
  assert_eq!(
    member["review"],
    json!({ "stage": 2, "stages": 2, "round": 1, "check": null, "rejections": 0, "question": null })
  );

  let passes: Vec<Value> = peers
    .lock()
    .unwrap()
    .calls
    .iter()
    .filter(|call| call.path == "/items/66/reviews" && call.body["kind"] == "pass")
    .map(|call| call.body.clone())
    .collect();

  assert_eq!(passes.len(), 1, "{passes:?}");
  assert_eq!(passes[0]["labels"]["check"], "promises");

  // The stage went out as a turn, which finds no seat on this ground; it is waited out, so nothing of it still
  // holds the store when the test's database is dropped.
  until_state(port, 26, "stopped").await;
  turn_marks::ended(agent, "run-c1");

  // The same route read through the agency's own client, which is what the review tool calls: a job of one stage
  // ends on its one verdict, and the answer holds its position with nothing of its report.
  peers.lock().unwrap().items.insert(67, item(67, "leased", json!({ "roomId": -5 })));
  running(&scratch, "worker-c2", 27, 67, &[]).await;
  agency_server::job_review::reported(&ground, 27, "The one stage is whole.", None, true).await;
  carrying(agent, "run-c2");

  let client = AgencyClient::new(&format!("http://127.0.0.1:{port}"), TOKEN).unwrap();
  let job = client
    .create_job_reviews(&JobReviewAsk {
      agent_name: agent.to_owned(),
      place: None,
      job_id: 27,
      action: "pass".to_owned(),
      text: None,
      report: None,
      mends: Vec::new(),
      steps: None,
      open: None,
      live_stage: None,
    })
    .await
    .unwrap();

  assert_eq!((job.id, job.item_id, job.state), (27, 67, JobState::Ended));
  assert_eq!(
    (job.review.check.as_deref(), job.review.round, job.review.stage, job.review.stages),
    (None, 1, Some(1), 1)
  );
  turn_marks::ended(agent, "run-c2");
}

// A job under review outlives the policy its check was read from: one standing at a check the policy holds not is
// passed as it stands, its orderer told nothing of it, and the review goes on from there (docs/job-review.md,
// 「The checks」).
#[tokio::test(flavor = "multi_thread")]
async fn a_job_standing_at_a_check_the_policy_holds_not_is_passed_and_goes_on() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;

  peers.lock().unwrap().items.insert(70, item(70, "leased", json!({ "roomId": -5 })));
  running(&scratch, "worker-n", 30, 70, &["Investigate", "Implement"]).await;

  // A report of an earlier agency, examined once already and standing at the check that followed that one: no turn
  // going out, no owner's question out.
  scratch
    .run(
      r#"UPDATE "jobs" SET "state" = 'reviewing', "review_turn" = NULL, "review_check" = 'decisions',
           "review_words" = 'The whole of it is done.'
         WHERE "id" = 30"#,
      vec![],
    )
    .await;

  agency_server::job_review::pass_unheld_checks(ground.clone(), None).await;

  // The stage passed and the next one was handed over as a turn, which finds no seat on this ground and is waited
  // out; the check that stands no more owes nothing.
  let member = until_state(port, 30, "stopped").await;

  assert_eq!(
    (&member["review"]["stage"], &member["review"]["check"]),
    (&json!(2), &Value::Null),
    "{member}"
  );
  assert!(
    owed(scratch.db(), "job-review:70").await.unwrap().is_empty(),
    "nothing of it stands owed"
  );

  // Agency passed it, under its own name, naming the check its record stood on.
  let passes: Vec<Value> = peers
    .lock()
    .unwrap()
    .calls
    .iter()
    .filter(|call| call.path == "/items/70/reviews" && call.body["kind"] == "pass")
    .map(|call| call.body.clone())
    .collect();

  assert_eq!(passes.len(), 1, "{passes:?}");
  assert_eq!(passes[0]["actorName"], "agency", "{passes:?}");
  assert_eq!(passes[0]["labels"]["check"], "decisions", "{passes:?}");
  assert!(passes[0]["body"].as_str().unwrap().contains("holds not"), "{passes:?}");

  // No order goes out to an orderer for a check that does not stand.
  assert!(
    peers.lock().unwrap().instructed().iter().all(|told| told["kind"] != "job-review:70"),
    "{:?}",
    peers.lock().unwrap().instructed()
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rejection_is_counted_and_a_stage_passed_hands_the_next_one_over() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, home.path());
  let port = front(ground.clone()).await;
  let agent = "staging-chat-agent";

  carrying(agent, "run-s1");

  // Sent back: counted, the round moves on, and the rework goes out as a turn of the job.
  running(&scratch, "worker-t", 23, 63, &[]).await;
  agency_server::job_review::reported(&ground, 23, "Done, but the docs are for later.", None, true).await;

  let (status, member) =
    review(port, agent, 23, "reject", Some("The docs were part of the brief: write them now.")).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!((&member["review"]["rejections"], &member["review"]["round"]), (&json!(1), &json!(2)));

  // This ground stands no places, so the rework's turn fails as it goes out; that it went out is what is read.
  until_state(port, 23, "stopped").await;

  // Two stages: the first stage's one verdict hands the second over as the next turn.
  running(&scratch, "worker-u", 24, 64, &["Change the screen", "Check it with the design skill"]).await;
  agency_server::job_review::reported(&ground, 24, "The screen is changed.", None, true).await;

  let (status, member) = review(port, agent, 24, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!((&member["review"]["stage"], &member["review"]["round"]), (&json!(2), &json!(1)));
  assert_eq!(member["review"]["stages"], 2);
  assert_eq!(
    read(port, 24).await["review"]["stages"],
    json!(["Change the screen", "Check it with the design skill"])
  );
  // The second stage goes out as a turn the way the rework did; it is waited out, so no turn of it still holds the
  // store when the test's database is dropped.
  until_state(port, 24, "stopped").await;
  turn_marks::ended(agent, "run-s1");
}

#[tokio::test]
async fn a_stage_passed_after_the_close_merged_hands_the_next_stage_over_rather_than_the_final_report() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "verifying-chat-agent";

  carrying(agent, "run-v1");

  // Three stages, the second of them under way, and the item's close already merged its commit, which waits for
  // the batch deployment.
  peers.lock().unwrap().items.insert(
    67,
    item(67, "leased", json!({ "roomId": -5, "closeRecord": [{ "repository": null, "phase": "waiting-batch", "commit": null }] })), 
  );
  running(
    &scratch,
    "worker-v",
    27,
    67,
    &["Investigate", "Implement and close", "Verify once deployed"],
  )
  .await;
  scratch.run(r#"UPDATE "jobs" SET "review_stage" = 2 WHERE "id" = 27"#, vec![]).await;
  agency_server::job_review::reported(&ground, 27, "Implemented, committed and closed.", None, true).await;

  let (status, member) = review(port, agent, 27, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!((&member["review"]["stage"], &member["review"]["round"]), (&json!(3), &json!(1)));
  // A turn handed over is no sending back: neither the close's turn nor a later stage's moves the count.
  assert_eq!(member["review"]["rejections"], json!(0), "{member}");

  // The third stage goes out as a turn, which fails on this ground of no places; it is waited out.
  until_state(port, 27, "stopped").await;
  turn_marks::ended(agent, "run-v1");
}

#[tokio::test]
async fn the_stage_marked_for_the_live_system_waits_for_its_deployment_and_the_pass_hands_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "holding-chat-agent";

  carrying(agent, "run-h1");

  // Three stages with its third marked as the one that works on the live system, the second under way, and the
  // item's close already merged its commit, which still waits for its batch deployment.
  peers.lock().unwrap().items.insert(
    68,
    item(
      68,
      "leased",
      json!({ "roomId": -5, "closeRecord": [{ "repository": null, "phase": "waiting-batch", "commit": "1a2b3c4d" }] }),
    ),
  );
  peers
    .lock()
    .unwrap()
    .work_orders
    .insert(68, json!({ "state": "saved", "liveStage": 3 }));
  running(&scratch, "worker-h", 28, 68, &["Investigate", "Implement", "Check it once it is live"]).await;
  scratch.run(r#"UPDATE "jobs" SET "review_stage" = 2 WHERE "id" = 28"#, vec![]).await;
  agency_server::job_review::reported(&ground, 28, "Implemented, committed and closed.", None, true).await;

  let (status, member) = review(port, agent, 28, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  // The examination reached the mark: the stage stands, the wait is written, and no turn went out. The job is held
  // under review for its deployment rather than handed a stage it cannot yet work, with nothing sent back by hand.
  assert_eq!((&member["review"]["stage"], &member["review"]["round"]), (&json!(3), &json!(1)));
  assert_eq!(member["state"], json!("reviewing"), "{member}");
  assert_eq!(waits(&scratch, 28).await, json!("live"));
  assert_eq!(member["review"]["check"], Value::Null, "the wait lets go of the check due with it");

  // The commit goes live and its entry is taken back: the pass that reads the waiting reviews hands the stage, so
  // no word goes back to the supervisor.
  peers.lock().unwrap().items.insert(68, item(68, "leased", json!({ "roomId": -5 })));
  agency_server::job_review::owed_turns(ground.clone(), None).await;

  assert_eq!(waits(&scratch, 28).await, Value::Null, "the wait is let go as the stage goes out");
  assert_eq!(read(port, 28).await["review"]["stage"], json!(3));

  // The turn went out and found no seat on this ground; it is waited out so nothing of it stands when the test's
  // database is dropped.
  until_state(port, 28, "stopped").await;
  turn_marks::ended(agent, "run-h1");
}

#[tokio::test]
async fn a_mend_merged_at_the_stage_marked_for_the_live_system_holds_it_again() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "mending-chat-agent";

  carrying(agent, "run-m1");

  // The marked stage's own round is answered while the item's record still holds a commit waiting to go live: the
  // stage is owed again over that commit, and not the final report.
  peers.lock().unwrap().items.insert(
    69,
    item(
      69,
      "leased",
      json!({ "roomId": -5, "closeRecord": [{ "repository": null, "phase": "waiting-batch", "commit": "9f8e7d6c" }] }),
    ),
  );
  peers
    .lock()
    .unwrap()
    .work_orders
    .insert(69, json!({ "state": "saved", "liveStage": 3 }));
  running(&scratch, "worker-m", 29, 69, &["Investigate", "Implement", "Check it once it is live"]).await;
  scratch.run(r#"UPDATE "jobs" SET "review_stage" = 3 WHERE "id" = 29"#, vec![]).await;
  agency_server::job_review::reported(
    &ground,
    29,
    "Checked live, and one commit more was needed and closed.",
    None,
    true,
  )
  .await;

  let (status, member) = review(port, agent, 29, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(member["state"], json!("reviewing"), "{member}");
  assert_eq!(
    waits(&scratch, 29).await,
    json!("live"),
    "the marked stage waits for the new commit to go live"
  );

  // The new commit goes live, the pass hands the stage again, and its round — answered with nothing left waiting —
  // goes on past the mark instead of holding there.
  peers.lock().unwrap().items.insert(69, item(69, "leased", json!({ "roomId": -5 })));
  agency_server::job_review::owed_turns(ground.clone(), None).await;
  until_state(port, 29, "stopped").await;

  // This ground stands no seat, so the stage's turn ends the job as it goes out. The work it asked for is played
  // as the job's own turn: the job at work again, its report carried in as any report is.
  scratch
    .run(
      r#"UPDATE "jobs" SET "state" = 'running', "outcome" = NULL, "ended_at" = NULL WHERE "id" = 29"#,
      vec![],
    )
    .await;
  agency_server::job_review::reported(&ground, 29, "Checked live over the mended commit.", None, true)
    .await;

  let (status, member) = review(port, agent, 29, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    waits(&scratch, 29).await,
    Value::Null,
    "nothing waits, so the examination goes on from the marked stage"
  );

  // What it goes on to is the final report, asked for as a turn that finds no seat and is waited out.
  until_state(port, 29, "stopped").await;
  turn_marks::ended(agent, "run-m1");
}

// The examination reaching the mark while nothing of the change is left to deploy: the item went live before the
// stage before it passed, so the marked stage goes out at once rather than waiting, and it goes out standing at
// its own stage. Its own report is told as that stage's, and its round passing goes on to the final report
// instead of handing the same stage over a second time
// (docs/job-review.md, 「A stage that works on the live system」).
#[tokio::test]
async fn the_live_stage_handed_over_with_nothing_left_to_deploy_stands_at_that_stage() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "already-live-chat-agent";

  carrying(agent, "run-a1");

  // Three stages with its third marked for the live system, the second under way, and an item whose record of
  // closes is already empty: its commit went live while the second stage's report was still being read.
  peers.lock().unwrap().items.insert(84, item(84, "leased", json!({ "roomId": -5 })));
  peers
    .lock()
    .unwrap()
    .work_orders
    .insert(84, json!({ "state": "saved", "liveStage": 3 }));
  running(&scratch, "worker-a", 44, 84, &["Investigate", "Implement", "Check it once it is live"]).await;
  scratch.run(r#"UPDATE "jobs" SET "review_stage" = 2 WHERE "id" = 44"#, vec![]).await;
  agency_server::job_review::reported(&ground, 44, "Implemented, committed and closed.", None, true).await;
  let (status, member) = review(port, agent, 44, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    stands(&scratch, 44).await,
    json!({ "stage": 3, "waits": null, "turn": "work" }),
    "the marked stage goes out at once, its row standing at that stage"
  );

  // This ground stands no seat, so the turn ends the job as it goes out; the work it asked for is played as the
  // job's own turn, its report carried in as any report is.
  until_state(port, 44, "stopped").await;
  scratch
    .run(
      r#"UPDATE "jobs" SET "state" = 'running', "outcome" = NULL, "ended_at" = NULL WHERE "id" = 44"#,
      vec![],
    )
    .await;
  agency_server::job_review::reported(&ground, 44, "Checked it live; every promise is kept.", None, true)
    .await;

  let entries = peers.lock().unwrap().reviews[&84].clone();
  let report = entries.iter().rfind(|entry| entry["kind"] == "report").cloned().unwrap_or(Value::Null);

  assert_eq!(report["stage"], json!(3), "its report is told as the marked stage's: {entries:?}");

  let (status, member) = review(port, agent, 44, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    stands(&scratch, 44).await,
    json!({ "stage": null, "waits": null, "turn": "final" }),
    "the marked stage's own round passing goes on to the final report, and no second turn of it goes out"
  );

  until_state(port, 44, "stopped").await;
  turn_marks::ended(agent, "run-a1");
}

// A step written behind the stage the plan marks for the live system, once the work passed that stage: its round
// passing with nothing of the change waiting goes on to the final report, and the marked stage is not handed over
// again (docs/job-review.md, 「A stage that works on the live system」).
#[tokio::test]
async fn a_step_behind_the_live_mark_passing_goes_on_without_the_marked_stage_again() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "past-live-chat-agent";

  carrying(agent, "run-p1");

  // Three stages with the second marked for the live system and the third written behind it, under way, and an
  // item whose record of closes is empty: the third stage's mend is merged and live.
  peers.lock().unwrap().items.insert(93, item(93, "leased", json!({ "roomId": -5 })));
  peers
    .lock()
    .unwrap()
    .work_orders
    .insert(93, json!({ "state": "saved", "liveStage": 2 }));
  running(
    &scratch,
    "worker-p",
    79,
    93,
    &["Implement", "Check it once it is live", "Mend what the check found"],
  )
  .await;
  scratch.run(r#"UPDATE "jobs" SET "review_stage" = 3 WHERE "id" = 79"#, vec![]).await;
  agency_server::job_review::reported(&ground, 79, "Mended; the mend is merged and live.", None, true)
    .await;

  let (status, member) = review(port, agent, 79, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    stands(&scratch, 79).await,
    json!({ "stage": null, "waits": null, "turn": "final" }),
    "the stage behind the mark goes on to the final report, and the marked stage is not handed over again"
  );

  until_state(port, 79, "stopped").await;
  turn_marks::ended(agent, "run-p1");
}

// The close's turn went out, the job merged and its deployment finished before the examination read the close's
// report: that report passing hands the stage the plan marks for the live system, standing at that stage, and that
// stage's own round passing goes on to the final report
// (docs/job-review.md, 「The close's turn」 and 「A stage that works on the live system」).
#[tokio::test(flavor = "multi_thread")]
async fn the_live_stage_handed_over_after_the_close_s_report_stands_at_that_stage() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "closing-chat-agent";
  let (checkout, remote) = checkout_ahead_of_its_remote(home.path());

  carrying(agent, "run-b1");

  // Three stages with its third marked for the live system and the second under way, the job holding a checkout
  // whose head its remote's main does not yet hold. The item's record is empty: an earlier commit of this item
  // went live, and only this job's own close is still owed.
  peers.lock().unwrap().items.insert(85, item(85, "leased", json!({ "roomId": -5 })));
  peers
    .lock()
    .unwrap()
    .work_orders
    .insert(85, json!({ "state": "saved", "liveStage": 3 }));
  running(&scratch, "worker-b", 45, 85, &["Investigate", "Implement", "Check it once it is live"]).await;
  scratch
    .run(
      r#"UPDATE "repositories" SET "path" = $1 WHERE "name" = 'worker-b'"#,
      vec![checkout.clone().into()],
    )
    .await;
  scratch.run(r#"UPDATE "jobs" SET "review_stage" = 2 WHERE "id" = 45"#, vec![]).await;
  agency_server::job_review::reported(&ground, 45, "Implemented and committed.", None, true).await;
  let (status, member) = review(port, agent, 45, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    stands(&scratch, 45).await,
    json!({ "stage": 2, "waits": null, "turn": "close" }),
    "the examination reached the close and handed its turn over"
  );

  // The close ran: its commit is on the remote's main and the deployment took it live, so the record is empty
  // again before the close's report is read.
  until_state(port, 45, "stopped").await;
  git(&["-C", &checkout, "push", "-q", "origin", "HEAD:main"]);
  assert_eq!(git(&["ls-remote", &remote, "main"]).split_whitespace().next().unwrap(), head(&checkout));
  peers.lock().unwrap().items.insert(85, item(85, "leased", json!({ "roomId": -5 })));
  scratch
    .run(
      r#"UPDATE "jobs" SET "state" = 'running', "outcome" = NULL, "ended_at" = NULL WHERE "id" = 45"#,
      vec![],
    )
    .await;
  agency_server::job_review::reported(
    &ground,
    45,
    "Merged; the batch deployment took it live.",
    None,
    true,
  )
  .await;
  let (status, member) = review(port, agent, 45, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    stands(&scratch, 45).await,
    json!({ "stage": 3, "waits": null, "turn": "work" }),
    "the close's report passing hands the marked stage over, its row standing at that stage"
  );

  until_state(port, 45, "stopped").await;
  scratch
    .run(
      r#"UPDATE "jobs" SET "state" = 'running', "outcome" = NULL, "ended_at" = NULL WHERE "id" = 45"#,
      vec![],
    )
    .await;
  agency_server::job_review::reported(&ground, 45, "Checked it live; nothing waits.", None, true).await;
  let (status, member) = review(port, agent, 45, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    stands(&scratch, 45).await,
    json!({ "stage": null, "waits": null, "turn": "final" }),
    "the marked stage's own round passing goes on to the final report, and no second turn of it goes out"
  );

  until_state(port, 45, "stopped").await;
  turn_marks::ended(agent, "run-b1");
}

// A plan of one stage that marks that stage for the live system is held the same way: the record says whether
// anything waits to go live, the stage goes out once the deployment is read, its report is told as that stage's,
// and its own round passing ends the job rather than handing the stage again.
#[tokio::test]
async fn a_one_stage_plan_marked_live_hands_its_stage_once_and_ends_on_its_report() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "single-live-chat-agent";

  carrying(agent, "run-s1");

  // One stage marked for the live system, its close merged, and the batch deployment yet to come.
  peers.lock().unwrap().items.insert(
    86,
    item(
      86,
      "leased",
      json!({ "roomId": -5, "closeRecord": [{ "repository": null, "phase": "waiting-batch", "commit": "4d5e6f70" }] }),
    ),
  );
  peers
    .lock()
    .unwrap()
    .work_orders
    .insert(86, json!({ "state": "saved", "liveStage": 1 }));
  running(&scratch, "worker-s", 46, 86, &["Implement, close and check it once it is live"]).await;
  agency_server::job_review::reported(&ground, 46, "Implemented, committed and closed.", None, true).await;
  let (status, member) = review(port, agent, 46, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    stands(&scratch, 46).await,
    json!({ "stage": 1, "waits": "live", "turn": null }),
    "the one stage is held for its deployment"
  );

  // The commit goes live and the pass that reads the waiting reviews hands the stage.
  peers.lock().unwrap().items.insert(86, item(86, "leased", json!({ "roomId": -5 })));
  agency_server::job_review::owed_turns(ground.clone(), None).await;

  assert_eq!(
    stands(&scratch, 46).await,
    json!({ "stage": 1, "waits": null, "turn": "work" }),
    "the stage goes out standing at itself"
  );

  until_state(port, 46, "stopped").await;
  scratch
    .run(
      r#"UPDATE "jobs" SET "state" = 'running', "outcome" = NULL, "ended_at" = NULL WHERE "id" = 46"#,
      vec![],
    )
    .await;
  agency_server::job_review::reported(&ground, 46, "Checked it live; nothing waits.", None, true).await;

  let entries = peers.lock().unwrap().reviews[&86].clone();
  let report = entries.iter().rfind(|entry| entry["kind"] == "report").cloned().unwrap_or(Value::Null);

  assert_eq!(report["stage"], json!(1), "its report is told as the marked stage's: {entries:?}");

  let (status, member) = review(port, agent, 46, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    (&member["state"], &stands(&scratch, 46).await["turn"]),
    (&json!("ended"), &Value::Null),
    "the marked stage's own round passing ends the job; no second turn of it goes out"
  );

  turn_marks::ended(agent, "run-s1");
}

// The writing that carries a job on is what lets go of its report's check (docs/job-review.md, 「The checks」):
// refused, the check stays due and owed as it was, and the next verdict carries the job on. A row left standing
// under review with no check, no turn, no wait and no question would be told to nobody and passed by nobody.
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_whose_way_on_the_store_refuses_leaves_the_check_due_and_the_next_one_goes_on() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "refusing-chat-agent";

  peers.lock().unwrap().items.insert(71, item(71, "leased", json!({ "roomId": -5 })));
  running(&scratch, "worker-x", 31, 71, &["Investigate", "Implement"]).await;
  agency_server::job_review::reported(&ground, 31, "The first stage is whole.", None, true).await;
  carrying(agent, "run-x1");

  // The store refuses the one writing that hands the next stage over.
  scratch
    .run(
      r#"ALTER TABLE "jobs" ADD CONSTRAINT refuse_handing CHECK
           (NOT ("review_stage" = 2 AND "review_waits" IS NULL))"#,
      vec![],
    )
    .await;

  let (status, refused) = review(port, agent, 31, "pass", None).await;

  assert_eq!(status, 400, "{refused}");
  let stood = read(port, 31).await;

  assert_eq!(
    (&stood["state"], &stood["review"]["stage"], &stood["review"]["check"]),
    (&json!("reviewing"), &json!(1), &json!("promises")),
    "the report is still owed its verdict: {stood}"
  );
  assert!(
    peers.lock().unwrap().reviews[&71].iter().all(|entry| entry["kind"] != json!("pass")),
    "a pass the store refused wrote no verdict: {:?}",
    peers.lock().unwrap().reviews[&71]
  );
  assert_eq!(owed(scratch.db(), "job-review:71").await.unwrap().len(), 1, "the orderer is told again");

  // The store takes it again: the next verdict carries the stage on and lets the check go with it.
  scratch.run(r#"ALTER TABLE "jobs" DROP CONSTRAINT refuse_handing"#, vec![]).await;

  let (status, member) = review(port, agent, 31, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    (&member["review"]["stage"], &member["review"]["check"]),
    (&json!(2), &Value::Null),
    "{member}"
  );
  assert!(
    owed(scratch.db(), "job-review:71").await.unwrap().is_empty(),
    "nothing of it stands owed"
  );

  // The stage went out as a turn, which finds no seat on this ground; it is waited out.
  until_state(port, 31, "stopped").await;
  turn_marks::ended(agent, "run-x1");
}

// The close's turn reads a job's checkouts by the job's own name, never by the seat holding it (docs/job-review.md,
// 「The close's turn」). On the live system a seat carries several jobs at once and the checkouts lent to one stand
// under `job:<id>`, so reading them by the seat's holder would let one job's last pass permit another job's checkout
// and miss its own loans. The rows stand as they were read live: the own checkout under the seat, running;
// the loan under `job:<id>`, held; another job of the same seat on its own item, running.
#[tokio::test(flavor = "multi_thread")]
async fn the_close_reads_a_seat_s_two_jobs_apart_and_each_job_s_loans_as_its_own() {
  let scratch = Scratch::new().await;
  let now = now_ms();

  for (worker, path) in [
    ("agency-a", "/checkouts/agency-a"),
    ("job-a", "/checkouts/job-a"),
    ("mail-b", "/checkouts/mail-b"),
  ] {
    repository(scratch.db(), worker, path, &[]).await;
  }

  let assign = |id: i64, item: i64, holder: &str, worker: &str, state: &str| {
    vec![id.into(), item.into(), holder.into(), worker.into(), state.into(), now.into()]
  };

  for row in [
    assign(3003, 4531, "bongq-01", "agency-a", "running"), // job 908544's own checkout
    assign(3004, 4531, "job:908544", "job-a", "held"),     // job 908544's one lent checkout
    assign(3007, 4537, "bongq-01", "mail-b", "running"),   // job 908546's own checkout
  ] {
    scratch
      .run(
        r#"INSERT INTO "assignments" ("id", "item_id", "holder_name", "worker_name", "state", "created_at",
             "changed_at")
           VALUES ($1, $2, $3, $4, $5, $6, $6)"#,
        row,
      )
      .await;
  }

  // Job 908544's own two repositories — its own checkout and the one lent to it — and nothing of the other job the
  // same seat holds.
  let first = agency_server::job_review::checkout_names(scratch.db(), 908544, 3003).await;

  assert!(first.contains(&"agency-a".to_owned()), "its own checkout is read: {first:?}");
  assert!(first.contains(&"job-a".to_owned()), "its own loan is read: {first:?}");
  assert!(
    !first.contains(&"mail-b".to_owned()),
    "the seat's other job is no part of it: {first:?}"
  );

  // The other job reads only its own checkout: neither the first job's seat checkout nor its loan is its holder.
  let second = agency_server::job_review::checkout_names(scratch.db(), 908546, 3007).await;

  assert_eq!(second, vec!["mail-b".to_owned()], "{second:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_s_word_holds_the_review_gives_the_checkout_up_past_its_wait_and_comes_back_as_a_check() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, home.path());
  let port = front(ground.clone()).await;
  let agent = "escalating-chat-agent";
  let vars = std::collections::BTreeMap::new();

  carrying(agent, "run-e1");
  running(&scratch, "worker-v", 25, 65, &[]).await;
  seated(&scratch, 25).await;
  agency_server::job_review::reported(&ground, 25, "Done, but one matter is the owner's.", None, true)
    .await;

  // Past the ceiling the work may be put to the owner: refused here only because this ground names no job
  // service to ask the question in, never as too early.
  scratch.run(r#"UPDATE "jobs" SET "rejections" = 10 WHERE "id" = 25"#, vec![]).await;

  let (status, refused) = review(port, agent, 25, "escalate", Some("Is the colour his call?")).await;

  assert_eq!((status, refused["code"].as_str()), (502, Some("upstream-failed")), "{refused}");

  // While the owner's question waits, nothing of the review moves.
  scratch.run(r#"UPDATE "jobs" SET "review_question" = 77 WHERE "id" = 25"#, vec![]).await;

  let (status, refused) = review(port, agent, 25, "pass", None).await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("awaits-owner")), "{refused}");

  // Past its due time the job gives its checkout up, its item still its own.
  agency_server::job_review::question_due(scratch.db(), &vars, 77).await.unwrap();

  let member = read(port, 25).await;

  assert_eq!(
    (&member["state"], &member["review"]["parked"]),
    (&json!("reviewing"), &json!(true)),
    "{member}"
  );
  assert_eq!(call(port, reqwest::Method::GET, "/assignments/25", None).await.1["state"], "released");

  // Paused so, it answers for its agent no longer: the seat is given back for a job waiting on that agent.
  assert_eq!(seat_state(&scratch, 25).await, 1);
  agency_server::control::work::paused_seats_given_back(&ground).await;
  assert_eq!(seat_state(&scratch, 25).await, 0);

  // The owner's answer comes back as the check due, and the review moves again.
  agency_server::job_review::ruled(
    scratch.db(),
    &vars,
    &json!({ "questionId": 77, "choice": "Send the work back", "text": "Settle the colour yourself." }),
  )
  .await;

  assert_eq!(read(port, 25).await["review"]["question"], Value::Null);

  // Sent back, the job takes its checkout again before its turn goes out.
  let (status, member) =
    review(port, agent, 25, "reject", Some("The owner says: settle the colour yourself.")).await;

  assert_eq!(status, 200, "{member}");

  let member = until_state(port, 25, "stopped").await;

  assert_eq!(member["review"]["parked"], false, "{member}");
  turn_marks::ended(agent, "run-e1");
}

// One question is one row told once (docs/job-review.md, 「The owner's word」): an escalation made again after its
// question landed but its answer was lost takes the question that waits; with no reply it stays open and the job
// waits on it; a settling reply alone lets the review move; and a question already answered is never taken again.
#[tokio::test(flavor = "multi_thread")]
async fn an_escalation_made_again_asks_the_owner_once_and_waits_until_a_reply_settles_it() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "asking-once-agent";
  let words = Some("Is the colour his call?");
  let first = format!("{QUESTION_OWED}1");

  peers.lock().unwrap().items.insert(67, item(67, "leased", json!({ "scope": "-670" })));
  settings::set(db, CURSOR_KEY, "0").await.unwrap();
  carrying(agent, "run-q1");
  running(&scratch, "worker-q", 27, 67, &[]).await;
  agency_server::job_review::reported(&ground, 27, "Done, but one matter is the owner's.", None, true)
    .await;
  scratch.run(r#"UPDATE "jobs" SET "rejections" = 10 WHERE "id" = 27"#, vec![]).await;

  // The question lands, but its answer is lost on the way back.
  peers.lock().unwrap().lost.insert("POST /questions".to_owned());

  let (status, refused) = review(port, agent, 27, "escalate", words).await;

  assert_eq!((status, refused["code"].as_str()), (502, Some("upstream-failed")), "{refused}");
  peers.lock().unwrap().lost.clear();

  // Made again, the escalation takes the question that waits rather than asking the owner a second time.
  let (status, member) = review(port, agent, 27, "escalate", words).await;

  assert_eq!((status, &member["review"]["question"]), (200, &json!(1)), "{member}");
  assert_eq!(peers.lock().unwrap().questions.len(), 1, "one question, one row");

  // The escalation is the supervisor's move: asked of a person under the supervisors' own token.
  {
    let held = peers.lock().unwrap();
    let asked = held
      .calls
      .iter()
      .find(|call| call.method.as_str() == "POST" && call.path == "/questions")
      .expect("the question asked");

    assert_eq!(asked.body["addressee"], "person");
    assert_eq!(asked.body["choices"].as_array().map(Vec::len), Some(2), "a person is offered a choice");
    assert_eq!(asked.bearer.as_deref(), Some("supervisors-token"));
  }

  pass(db, &vars).await.unwrap();
  pass(db, &vars).await.unwrap();

  let told = peers.lock().unwrap().instructed();
  let questions_told: Vec<_> = told
    .iter()
    .filter(|said| said["kind"].as_str().is_some_and(|kind| kind.starts_with(QUESTION_OWED)))
    .collect();

  assert_eq!(questions_told.len(), 1, "told once: {questions_told:?}");

  // With no reply the question stays open: nothing here moves its state, and the job waits on it.
  {
    let held = peers.lock().unwrap();

    assert_eq!(held.questions[0]["state"], "open");
    assert!(
      !held
        .calls
        .iter()
        .any(|call| call.method.as_str() == "PATCH" && call.path.starts_with("/questions"))
    );
  }
  assert_eq!(read(port, 27).await["review"]["question"], json!(1));
  assert!(!owed(db, &first).await.unwrap().is_empty(), "its instruction still owed");

  // A settling reply answers it: the instruction is let go and the owner's word comes back as the check due.
  peers.lock().unwrap().settle(1, "Send the work back");
  pass(db, &vars).await.unwrap();

  assert!(owed(db, &first).await.unwrap().is_empty(), "its instruction let go");

  let member = read(port, 27).await;

  assert_eq!(
    (&member["state"], &member["review"]["question"]),
    (&json!("reviewing"), &Value::Null),
    "{member}"
  );

  // The same words put to the owner again once he answered are a new question: an answered one is never taken.
  let (status, member) = review(port, agent, 27, "escalate", words).await;

  assert_eq!((status, &member["review"]["question"]), (200, &json!(2)), "{member}");
  assert_eq!(peers.lock().unwrap().questions.len(), 2);
  turn_marks::ended(agent, "run-q1");
}

// One turn's ask of a job's seat, as the job's turn asks it: under the job's owner, at its checkout, naming the
// one agent its item names.
fn turn_ask(job: i64, turn: i64, agent: &str) -> Asked<'_> {
  Asked {
    request_key: format!("job-{job}-{turn}-1"),
    owner: format!("{}{job}", dispatch::JOB_OWNER),
    wanted: Wanted {
      role: "worker",
      path: Some("/checkouts/seated"),
      fixed: None,
      agent: Some(agent),
    },
    ..Asked::default()
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_under_review_keeps_its_agent_from_a_waiting_job_and_its_next_stage_runs_on_its_own_seat() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let agent = agents[0].name.as_str();
  let active = async |token: &str| dispatch::request(db, token).await.unwrap().unwrap().state == "active";

  // The first job's first stage is let in on the agent its item names.
  running(&scratch, "worker-first", 31, 71, &["Implement", "Verify"]).await;

  let first = let_in_seat(work::job_seat(&ground, 31, &turn_ask(31, 1, agent))).await;

  assert_eq!(first.seat.as_deref(), Some(agent));

  // A second job naming the same agent waits for it.
  let second = dispatch::enqueue(&ground, &turn_ask(32, 1, agent), dispatch::JOB, async |_, _| Ok(()))
    .await
    .unwrap();

  assert!(dispatch::acquire(&ground, &second).await.unwrap().is_none());

  // The first stage's turn runs, its run seen standing by the line's pass, then ends with its report: the pass
  // reads that run gone, and agency restarts while the job stands under review.
  let mut standing = std::collections::HashSet::new();

  standing.insert("job-31".to_owned());

  for seen in [standing, std::collections::HashSet::new()] {
    let leases = dispatch::bound_leases(db).await.unwrap();

    dispatch::release_ended(db, &ground.events, &leases, &seen).await.unwrap();
  }

  agency_server::job_review::reported(&ground, 31, "Stage 1 is implemented.", None, true).await;
  dispatch::release_every_session(db, &ground.events).await.unwrap();
  work::paused_seats_given_back(&ground).await;

  assert!(active(&first.token).await, "the first job keeps its seat under review");

  let asked_again = dispatch::request(db, &second.token).await.unwrap().unwrap();

  assert!(
    dispatch::acquire(&ground, &asked_again).await.unwrap().is_none(),
    "the waiting job is not let in on the agent of a job under review (docs/role-agents.md, 「When an agent is busy」)"
  );

  // The first job's next stage goes out on the seat it holds, asking nothing.
  let next = let_in_seat(work::job_seat(&ground, 31, &turn_ask(31, 2, agent))).await;

  assert_eq!(next.token, first.token, "the next stage runs on the seat its first stage held");
  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "role_slot_requests" WHERE "owner" = 'job-31'"#, vec![])
      .await,
    1,
    "the next stage asks for no slot of its own"
  );
  assert!(active(&first.token).await, "the first job holds the agent's seat");
}

// The order a check is told in names the language the run writes its results for a person in, read off the road
// its last turn answered on: a registration naming the languages it writes says them and that an English report
// is no reason to send the work back; a registration naming none, another road, and a job with no road kept name
// the goal's language (docs/job-review.md, 「The checks」).
#[tokio::test]
async fn the_review_names_the_language_the_run_writes_its_results_in() {
  let scratch = Scratch::new().await;

  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
            "thinking", "walked", "added_at", "keeps_research", "languages")
         VALUES ('narrow', 'Narrow', 'served', 200000, 8000, 1, 1, 1, 0, '["English"]'),
                ('wide', 'Wide', 'served', 200000, 8000, 1, 1, 2, 0, NULL)"#,
      vec![],
    )
    .await;

  let road = |provider: &str, model: &str| Resumed {
    account: None,
    provider: provider.to_owned(),
    model: model.to_owned(),
    session: "s".to_owned(),
    effort: None,
    prefix: None,
  };
  let db = scratch.db();
  let goal = "Its results for a person are written in the language its goal names.";

  assert_eq!(
    result_language(db, Some(&road("registered", "narrow"))).await,
    "It ran on narrow, which writes a result for a person in English alone: where the goal names a language \
     outside these, its results for a person are written in English and the person reads them through a \
     translation, so an English report is no reason to send the work back."
  );

  for other in [road("registered", "wide"), road("claude-code", "narrow"), road("registered", "gone")] {
    assert_eq!(result_language(db, Some(&other)).await, goal, "{other:?}");
  }

  assert_eq!(result_language(db, None).await, goal);
}

// A check told while the receiver is cut — nothing listening at its address — stays owed with its order whole,
// and once the receiver stands again and agency starts again the order told names the run's result language: a
// run on a registration writing English alone is said to report in English, so its English report is not sent
// back for its language (docs/job-review.md, 「The checks」).
#[tokio::test(flavor = "multi_thread")]
async fn a_check_owed_across_a_cut_receiver_and_a_restart_names_the_run_s_result_language() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (peers, live) = stand().await;
  // The receiver cut: its address holds nothing that listens, so the first try is refused at the connection.
  let cut = {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();

    format!("http://{}", listener.local_addr().unwrap())
  };
  let mut vars = live.clone();

  vars.insert("BMO_RECEIVER_URL".to_owned(), cut);

  let machine = Machine::with_env(
    vars.iter().map(|(name, value)| (name.clone(), value.clone())).chain([
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ]),
    home.path().join("data"),
  );
  let service = Service::new(
    scratch.db().clone(),
    Config::read(|name| HashMap::<String, String>::new().get(name).cloned()).unwrap(),
  );
  let ground = Ground::new(&service, &machine, None);

  peers.lock().unwrap().items.insert(67, item(67, "leased", json!({ "roomId": -5 })));
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
            "thinking", "walked", "added_at", "keeps_research", "languages")
         VALUES ('narrow', 'Narrow', 'served', 200000, 8000, 1, 1, 1, 0, '["English"]')"#,
      vec![],
    )
    .await;
  running(&scratch, "worker-l", 27, 67, &[]).await;
  scratch
    .run(
      r#"UPDATE "jobs" SET "review_session" = '{"provider":"registered","model":"narrow","session":"s-27"}'
         WHERE "id" = 27"#,
      vec![],
    )
    .await;

  agency_server::job_review::reported(&ground, 27, "The work is done, reported in English.", None, true)
    .await;

  assert!(peers.lock().unwrap().instructed().is_empty(), "nothing reached a receiver that was cut");
  assert_eq!(owed(scratch.db(), "job-review:67").await.unwrap().len(), 1, "the check stays owed");

  // The receiver stands again and agency starts again: the owed check is told then, its order whole.
  restarted(scratch.db()).await.unwrap();
  assert_eq!(send_due(scratch.db(), &live).await.unwrap(), 1);

  let told = peers.lock().unwrap().instructed();
  let order = told.last().unwrap()["said"]["order"].as_str().unwrap().to_owned();

  assert_eq!(told.last().unwrap()["kind"], "job-review:67");
  assert!(
    order.contains(
      "so far. It ran on narrow, which writes a result for a person in English alone: where the goal names a \
       language outside these, its results for a person are written in English and the person reads them \
       through a translation, so an English report is no reason to send the work back.\n\nThe check due now is \
       promises:"
    ),
    "{order}"
  );
  assert!(
    order.contains("The worker's report:\n\nThe work is done, reported in English."),
    "{order}"
  );
  // The verdict is the call alone: a reply the round stands on is kept with the keep mark, never with an empty
  // answer, which reads as no answer at all.
  assert!(
    order.contains(
      "Give the verdict by calling review_job on job 27 with one of its actions: `ask`, `correct`, `reject` or \
       `pass`. The call alone is the verdict, and the room's reply says nothing of it"
    ),
    "{order}"
  );
  assert!(order.contains("answer <<KEEP>> after the call to keep that reply as it is"), "{order}");
  assert!(!order.contains("<<SKIP>>"), "{order}");
}

// A pass may carry the report written again for the person it is for: it stands beside the worker's own words in
// the item's review, moves onto the job's own line and is what the job ends with, and overwrites nothing
// (docs/job-review.md, 「The checks」).
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_may_carry_the_report_written_again_for_the_person_it_is_for() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "rewording-chat-agent";

  carrying(agent, "run-w1");
  running(&scratch, "worker-w", 41, 81, &[]).await;
  agency_server::job_review::reported(&ground, 41, "Done. The guard refuses it now.", None, true).await;

  let (status, member) = call(
    port,
    reqwest::Method::POST,
    "/job-reviews",
    Some(json!({
      "agentName": agent,
      "jobId": 41,
      "action": "pass",
      "report": "The work is done: the guard refuses a good command.",
    })),
  )
  .await;

  assert_eq!(status, 200, "{member}");

  let entries = peers.lock().unwrap().reviews[&81].clone();
  let kinds: Vec<&str> = entries.iter().filter_map(|entry| entry["kind"].as_str()).collect();
  let of = |kind: &str| -> Vec<&Value> { entries.iter().filter(|entry| entry["kind"] == kind).collect() };

  assert!(kinds.ends_with(&["correction", "accepted", "pass"]), "{kinds:?}");
  assert_eq!(kinds.iter().filter(|kind| **kind == "correction").count(), 1, "{kinds:?}");
  assert_eq!(of("correction")[0]["body"], "The work is done: the guard refuses a good command.");
  assert_eq!(of("correction")[0]["labels"]["corrects"], "report");
  assert_eq!(
    of("report")[0]["body"],
    "Done. The guard refuses it now.",
    "the worker's own words stand"
  );
  assert_eq!(
    read(port, 41).await["report"],
    "The work is done: the guard refuses a good command.",
    "the job is ended with the report its line carries"
  );
  assert_eq!(read(port, 41).await["state"], "ended");

  turn_marks::ended(agent, "run-w1");
}

// A correction hands the job the sentences and moves the round on, and the count of times the work was sent back
// does not move with it (docs/job-review.md, 「The checks」).
#[tokio::test(flavor = "multi_thread")]
async fn a_correction_goes_to_the_job_and_sends_the_work_back_no_further() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "correcting-chat-agent";

  carrying(agent, "run-k1");
  running(&scratch, "worker-k", 42, 82, &[]).await;
  agency_server::job_review::reported(&ground, 42, "Done, with the row saying its words.", None, true)
    .await;

  let (status, member) = call(
    port,
    reqwest::Method::POST,
    "/job-reviews",
    Some(json!({
      "agentName": agent,
      "jobId": 42,
      "action": "correct",
      "text": "i18n/locales/ko.yaml todo.state.awaiting: the row is to say the words of the queue, not its own.",
    })),
  )
  .await;

  assert_eq!(status, 200, "{member}");
  assert_eq!((&member["review"]["rejections"], &member["review"]["round"]), (&json!(0), &json!(2)));

  // The sentences go out as a turn of the job. This ground stands no places, so the turn fails as it goes out;
  // that it went out is what is read.
  until_state(port, 42, "stopped").await;

  let entries = peers.lock().unwrap().reviews[&82].clone();
  let kinds: Vec<&str> = entries.iter().filter_map(|entry| entry["kind"].as_str()).collect();

  assert!(kinds.ends_with(&["correction"]), "{kinds:?}");
  assert!(!kinds.contains(&"rejection"), "{kinds:?}");
  assert_eq!(
    entries
      .iter()
      .rev()
      .find(|entry| entry["kind"] == "correction")
      .expect("the correction")["labels"]["corrects"],
    "sentences"
  );

  turn_marks::ended(agent, "run-k1");
}

// A job of one stage under agency's own review, its report standing and the question agency asks about it out
// at `round`, answered with `answer`; agency's own review then makes its move.
async fn answered_to_agency(
  scratch: &Scratch,
  ground: &Arc<Ground>,
  job: i64,
  item: i64,
  round: i64,
  answer: &str,
) {
  settings::set(scratch.db(), agency_server::job_review::ORDERER_EXAMINES_ROW, "false")
    .await
    .unwrap();
  running(scratch, &format!("worker-{job}"), job, item, &[]).await;
  scratch
    .run(
      r#"UPDATE "jobs" SET "review_turn" = 'question', "review_check" = 'promises',
           "review_words" = 'The guard is written.', "review_round" = $2
         WHERE "id" = $1"#,
      vec![job.into(), round.into()],
    )
    .await;

  agency_server::job_review::reported(ground, job, answer, None, true).await;
  agency_server::job_review::self_review(ground.clone(), None).await;
}

// An answer to agency's own question that leaves work undone sends the worker on with a turn of its own: recorded
// as the question it follows from and naming no sentence to put in, its round moved on and no sending back counted
// (docs/job-review.md, 「The checks」).
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_leaving_work_undone_sends_the_worker_on_with_no_correction() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;

  answered_to_agency(&scratch, &ground, 43, 83, 1, "The guard's test is still to write.").await;

  let turn = owed_turn(&scratch, 43).await;
  let words = turn[1].as_str().unwrap_or_default();

  assert_eq!(turn[0], "work", "{turn}");
  assert!(words.contains(&policy::job_review::JOB_REVIEW.self_go_on_turn), "{words}");
  assert!(!words.contains("word for word"), "{words}");

  let round = scratch
    .count(r#"SELECT "review_round" + 10 * "rejections" FROM "jobs" WHERE "id" = 43"#, vec![])
    .await;

  assert_eq!(round, 2, "the round moved on and no sending back was counted");

  until_state(port, 43, "stopped").await;

  let entries = peers.lock().unwrap().reviews[&83].clone();
  let kinds: Vec<&str> = entries.iter().filter_map(|entry| entry["kind"].as_str()).collect();

  assert!(kinds.ends_with(&["answer", "question"]), "{kinds:?}");
  assert!(!kinds.contains(&"correction"), "{kinds:?}");
  assert_eq!(entries.last().unwrap()["labels"]["continues"], "unfinished");
  assert!(peers.lock().unwrap().instructed().is_empty(), "no orderer was told");
}

// The done mark is read on the answer itself, not on the report it answers for: an answer ending on it passes the
// work, which ends on its report (docs/job-review.md, 「The checks」).
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_ending_on_the_done_mark_passes_the_work() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;

  answered_to_agency(&scratch, &ground, 44, 84, 1, "Nothing is left.\n\n<<DONE>>").await;

  let member = read(port, 44).await;

  assert_eq!(member["state"], "ended", "{member}");
  assert_eq!(member["report"], "The guard is written.");

  let entries = peers.lock().unwrap().reviews[&84].clone();

  assert!(entries.iter().all(|entry| entry["kind"] != "question"), "{entries:?}");
}

// An answer still leaving work undone goes to the orderer, told why above it, rather than sending the worker on
// again: once the stage took every turn of going on the policy allows, and where what is left waits only on an
// event outside the worker's reach (docs/job-review.md, 「The checks」).
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_past_the_turns_or_waiting_outside_the_worker_goes_to_the_orderer() {
  let review = &policy::job_review::JOB_REVIEW;
  let limit = review.self_go_on_limit;
  let past = review.self_handed_turns.replace("{turns}", &limit.to_string());
  let cases = [
    (45, 85, limit + 1, "The guard's test is still to write.", past.as_str()),
    (
      46,
      86,
      1,
      "WAITS: the check on the live console waits for the deployment.",
      &review.self_handed_waits,
    ),
  ];

  for (job, item_id, round, answer, why) in cases {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;

    peers
      .lock()
      .unwrap()
      .items
      .insert(item_id, item(item_id, "leased", json!({ "roomId": -5 })));
    answered_to_agency(&scratch, &ground, job, item_id, round, answer).await;

    let told = peers.lock().unwrap().instructed();
    let order = told.last().expect("the orderer told")["said"]["order"].as_str().unwrap().to_owned();

    assert!(order.contains(&format!("{why}\n\n{answer}")), "{order}");
    assert_eq!(owed_turn(&scratch, job).await[0], Value::Null, "no turn goes out");

    let entries = peers.lock().unwrap().reviews[&item_id].clone();

    assert!(entries.iter().all(|entry| entry["kind"] != "question"), "{entries:?}");
  }
}

// A report handed with any other action is refused before anything is written: the verdict that lets the worker's
// words stand as they were is the pass's alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_report_written_again_belongs_to_a_pass_and_to_no_other_action() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "repeating-report-chat-agent";

  carrying(agent, "run-m1");
  running(&scratch, "worker-m", 43, 83, &[]).await;
  agency_server::job_review::reported(&ground, 43, "Done.", None, true).await;

  let (status, body) = call(
    port,
    reqwest::Method::POST,
    "/job-reviews",
    Some(json!({
      "agentName": agent,
      "jobId": 43,
      "action": "reject",
      "text": "Go on: the checks are not run.",
      "report": "The work is whole.",
    })),
  )
  .await;

  assert_eq!(status, 400, "{body}");
  assert_eq!(body["code"], "bad-request");
  assert!(
    body["error"].as_str().is_some_and(|said| said.contains("only `pass` carries")),
    "{body}"
  );

  let held = peers.lock().unwrap();
  let kinds: Vec<&str> = held.reviews[&83].iter().filter_map(|entry| entry["kind"].as_str()).collect();

  assert_eq!(kinds, ["report"], "a refusal writes nothing: {kinds:?}");
  drop(held);

  turn_marks::ended(agent, "run-m1");
}

#[tokio::test]
async fn a_pass_goes_on_where_the_plan_took_the_steps_behind_the_work() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers) = ground_reading_at_once(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "growing-chat-agent";

  carrying(agent, "run-g1");

  // The job was launched on one step; the orderer has since written the plan behind it, and the pass reads the
  // plan as it stands rather than the one the launch kept (docs/job-review.md, 「Stages」).
  peers.lock().unwrap().items.insert(71, item(71, "leased", json!({ "roomId": -5 })));
  peers.lock().unwrap().work_orders.insert(
    71,
    json!({
      "state": "saved",
      "steps": ["Investigate", "Implement", "Verify once deployed"],
      "open": false,
      "liveStage": null
    }),
  );
  running(&scratch, "worker-g", 31, 71, &["Investigate"]).await;
  agency_server::job_review::reported(&ground, 31, "Investigated, and here is what I found.", None, true)
    .await;

  let (status, member) = review(port, agent, 31, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    (&member["review"]["stage"], &member["review"]["stages"]),
    (&json!(2), &json!(3)),
    "the job of one stage went on into the plan the item now holds"
  );
  assert_eq!(
    kept(&scratch, 31).await,
    json!(["Investigate", "Implement", "Verify once deployed"]),
    "the plan as it now stands is what the job keeps"
  );

  until_state(port, 31, "stopped").await;
  turn_marks::ended(agent, "run-g1");
}

#[tokio::test]
async fn a_pass_hands_the_step_the_plan_now_holds_where_a_head_step_was_taken_out() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers) = ground_reading_at_once(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "shortening-chat-agent";

  carrying(agent, "run-s1");

  // Four steps kept at the launch, and the plan now holds three: the step the orderer left out was ahead of the
  // work, so the next stage is the step the plan holds now.
  peers.lock().unwrap().items.insert(72, item(72, "leased", json!({ "roomId": -5 })));
  peers.lock().unwrap().work_orders.insert(
    72,
    json!({
      "state": "saved",
      "steps": ["Investigate", "Implement", "Ship it on the branch"],
      "open": false,
      "liveStage": null
    }),
  );
  running(
    &scratch,
    "worker-s",
    32,
    72,
    &["Investigate", "Implement", "Hold the release", "Ship it"],
  )
  .await;
  scratch.run(r#"UPDATE "jobs" SET "review_stage" = 2 WHERE "id" = 32"#, vec![]).await;
  agency_server::job_review::reported(&ground, 32, "Implemented and committed.", None, true).await;

  let (status, member) = review(port, agent, 32, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!((&member["review"]["stage"], &member["review"]["stages"]), (&json!(3), &json!(3)));
  assert_eq!(kept(&scratch, 32).await, json!(["Investigate", "Implement", "Ship it on the branch"]));

  until_state(port, 32, "stopped").await;
  turn_marks::ended(agent, "run-s1");
}

#[tokio::test]
async fn a_pass_of_the_last_step_of_a_plan_still_open_is_refused_and_moves_nothing() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers) = ground_reading_at_once(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "open-plan-chat-agent";

  carrying(agent, "run-o1");

  // Steps are still to be written behind the plan: its last step passed, and where it ends is the orderer's to write.
  peers.lock().unwrap().items.insert(73, item(73, "leased", json!({ "roomId": -5 })));
  peers.lock().unwrap().work_orders.insert(
    73,
    json!({ "state": "saved", "steps": ["Investigate"], "open": true, "liveStage": null }),
  );
  running(&scratch, "worker-o", 33, 73, &["Investigate"]).await;
  agency_server::job_review::reported(&ground, 33, "Investigated.", None, true).await;
  let before = read(port, 33).await;
  let owed = owed_turn(&scratch, 33).await;

  let (status, member) = review(port, agent, 33, "pass", None).await;

  assert_eq!(status, 409, "{member}");
  assert_eq!(member["code"], json!("plan-open"), "{member}");
  assert!(
    member["error"].as_str().is_some_and(|why| why.contains("to be written")),
    "the refusal says the way on: {member}"
  );

  // The job stands where it did: under review, its stage and its check due unchanged, no wait written and no
  // turn handed to its worker.
  let stood = read(port, 33).await;
  assert_eq!(stood["state"], json!("reviewing"), "{stood}");
  assert_eq!(
    (&stood["review"]["stage"], &stood["review"]["stages"]),
    (&json!(1), &json!(["Investigate"])),
    "the job stands at its one stage with the plan it stood on: {stood}"
  );
  assert_eq!(stood["review"]["check"], before["review"]["check"], "the check stays due");
  assert_eq!(waits(&scratch, 33).await, Value::Null, "nobody is told of an idle worker");
  assert_eq!(owed_turn(&scratch, 33).await, owed, "no turn went out, nothing stands held");
  assert_eq!(kept(&scratch, 33).await, json!(["Investigate"]), "the plan kept is unchanged");
  let entries = peers.lock().unwrap().reviews[&73].clone();
  let kinds: Vec<&str> = entries.iter().filter_map(|entry| entry["kind"].as_str()).collect();
  assert_eq!(kinds, ["report"], "the refusal writes nothing on the review: {kinds:?}");

  // The orderer ends the plan: the same pass then goes on, and the job ends on its report.
  peers.lock().unwrap().work_orders.insert(
    73,
    json!({ "state": "saved", "steps": ["Investigate"], "open": false, "liveStage": null }),
  );
  let (status, member) = review(port, agent, 33, "pass", None).await;

  assert_eq!(status, 200, "{member}");

  turn_marks::ended(agent, "run-o1");
}

#[tokio::test]
async fn a_pass_whose_plan_cannot_be_read_ends_nothing_and_is_made_again() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers) = ground_reading_at_once(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "unread-plan-chat-agent";

  carrying(agent, "run-u1");

  peers.lock().unwrap().items.insert(74, item(74, "leased", json!({ "roomId": -5 })));
  peers.lock().unwrap().work_orders.insert(
    74,
    json!({ "state": "saved", "steps": ["Investigate", "Implement"], "open": false, "liveStage": null }),
  );
  running(&scratch, "worker-u", 34, 74, &["Investigate", "Implement"]).await;
  agency_server::job_review::reported(&ground, 34, "Investigated.", None, true).await;

  // The job service is down for that read: the plan is asked again and again, then the pass is refused with
  // nothing of the review moved, the hold it took while asking let go with the refusal.
  peers.lock().unwrap().failing.insert("/items/74/work-order".to_owned());

  let (status, member) = review(port, agent, 34, "pass", None).await;

  assert_eq!(status, 502, "{member}");
  assert_eq!(member["code"], json!("upstream-failed"), "{member}");
  let stood = read(port, 34).await;
  assert_eq!(stood["state"], json!("reviewing"), "{stood}");
  assert_eq!(stood["review"]["stage"], json!(1), "the stage did not move");
  assert!(stood["review"]["check"].is_string(), "the check stays due: {stood}");
  assert_eq!(
    owed_turn(&scratch, 34).await[2],
    Value::Null,
    "the asking is over, so nothing stands held"
  );
  assert_eq!(waits(&scratch, 34).await, Value::Null);

  // The service answers again: the pass is made and the stage behind it goes out.
  peers.lock().unwrap().failing.remove("/items/74/work-order");

  let (status, member) = review(port, agent, 34, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(member["review"]["stage"], json!(2), "the plan read again carries the job on");

  until_state(port, 34, "stopped").await;
  turn_marks::ended(agent, "run-u1");
}

#[tokio::test]
async fn a_cut_between_a_stage_and_its_turn_leaves_the_job_where_it_stood() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers) = ground_reading_at_once(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "atomic-stage-chat-agent";

  carrying(agent, "run-a1");

  peers.lock().unwrap().items.insert(75, item(75, "leased", json!({ "roomId": -5 })));
  peers.lock().unwrap().work_orders.insert(
    75,
    json!({
      "state": "saved",
      "steps": ["Investigate", "Implement", "Verify it whole"],
      "open": false,
      "liveStage": null
    }),
  );
  running(&scratch, "worker-a", 35, 75, &["Investigate", "Implement"]).await;
  agency_server::job_review::reported(&ground, 35, "Investigated.", None, true).await;

  // The store refuses the one writing that hands the next stage over with its turn: the stage, the plan, the
  // round, the wait and the check let go and the turn going out stand or fall together (docs/job-review.md,
  // 「The checks」).
  scratch
    .run(
      r#"ALTER TABLE "jobs" ADD CONSTRAINT refuse_carry CHECK
           (NOT ("review_stage" = 2 AND "turn_words" <> ''))"#,
      vec![],
    )
    .await;

  let (status, refused) = review(port, agent, 35, "pass", None).await;

  assert_eq!(status, 400, "{refused}");
  let stood = read(port, 35).await;
  assert_eq!(
    (&stood["state"], &stood["review"]["stage"], &stood["review"]["check"]),
    (&json!("reviewing"), &json!(1), &json!("promises")),
    "the job stands where it did, its report still owed its verdict: {stood}"
  );
  assert_eq!(
    kept(&scratch, 35).await,
    json!(["Investigate", "Implement"]),
    "the plan the job keeps did not move without its stage"
  );
  assert_eq!(owed(scratch.db(), "job-review:75").await.unwrap().len(), 1, "the orderer is told again");

  // The store takes it: the next verdict carries the stage, the plan and the turn out together.
  scratch.run(r#"ALTER TABLE "jobs" DROP CONSTRAINT refuse_carry"#, vec![]).await;

  let (status, member) = review(port, agent, 35, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!((&member["review"]["stage"], &member["review"]["stages"]), (&json!(2), &json!(3)));
  assert_eq!(
    kept(&scratch, 35).await,
    json!(["Investigate", "Implement", "Verify it whole"]),
    "the plan it runs on moved with the stage"
  );

  until_state(port, 35, "stopped").await;
  turn_marks::ended(agent, "run-a1");
}

#[tokio::test]
async fn a_cut_between_the_live_stage_and_its_wait_leaves_the_report_owed_its_verdict() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers) = ground_reading_at_once(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "atomic-live-chat-agent";

  carrying(agent, "run-b1");

  // The third stage works on the live system and the item still waits to go live: the pass stands the stage and
  // its wait, lets go of the check and takes the round again in one writing.
  peers.lock().unwrap().items.insert(
    76,
    item(
      76,
      "leased",
      json!({ "roomId": -5, "closeRecord": [{ "repository": null, "phase": "waiting-batch", "commit": "1a2b3c4d" }] }),
    ),
  );
  peers.lock().unwrap().work_orders.insert(
    76,
    json!({ "state": "saved", "steps": ["Investigate", "Implement", "Check it live"], "liveStage": 3 }),
  );
  running(&scratch, "worker-b", 36, 76, &["Investigate", "Implement", "Check it live"]).await;
  scratch.run(r#"UPDATE "jobs" SET "review_stage" = 2 WHERE "id" = 36"#, vec![]).await;
  agency_server::job_review::reported(&ground, 36, "Implemented.", None, true).await;

  scratch
    .run(
      r#"ALTER TABLE "jobs" ADD CONSTRAINT refuse_live_stand CHECK
           (NOT ("review_stage" = 3 AND "review_waits" = 'live'))"#,
      vec![],
    )
    .await;

  let (status, refused) = review(port, agent, 36, "pass", None).await;

  assert_eq!(status, 400, "{refused}");
  let stood = read(port, 36).await;
  assert_eq!(
    (&stood["review"]["stage"], &stood["review"]["check"]),
    (&json!(2), &json!("promises")),
    "the live stage did not stand without its wait: {stood}"
  );
  assert_eq!(waits(&scratch, 36).await, Value::Null, "no wait stands without the stage");

  // The store takes it again: the stage, its wait and the check let go stand together, and the live stage is
  // never passed unworked.
  scratch.run(r#"ALTER TABLE "jobs" DROP CONSTRAINT refuse_live_stand"#, vec![]).await;

  let (status, member) = review(port, agent, 36, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(member["review"]["stage"], json!(3), "{member}");
  assert_eq!(waits(&scratch, 36).await, json!("live"));
  assert_eq!(member["review"]["check"], Value::Null, "the wait lets go of the check with it");

  // The stage stands held for its deployment with no turn out; the test ends the round it carried.
  turn_marks::ended(agent, "run-b1");
}

#[tokio::test]
async fn the_live_stage_handed_over_at_once_stands_where_its_turn_works() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers) = ground_reading_at_once(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "live-now-chat-agent";

  carrying(agent, "run-c1");

  // Nothing of the item waits to go live, so the marked stage is handed over at once: the stage the job stands on
  // moves with the turn that says so, in the one writing (docs/job-review.md, 「The checks」).
  peers.lock().unwrap().items.insert(77, item(77, "leased", json!({ "roomId": -5 })));
  peers.lock().unwrap().work_orders.insert(
    77,
    json!({ "state": "saved", "steps": ["Investigate", "Implement", "Check it live"], "liveStage": 3 }),
  );
  running(&scratch, "worker-l", 37, 77, &["Investigate", "Implement", "Check it live"]).await;
  scratch.run(r#"UPDATE "jobs" SET "review_stage" = 2 WHERE "id" = 37"#, vec![]).await;
  agency_server::job_review::reported(&ground, 37, "Implemented and committed.", None, true).await;

  let (status, member) = review(port, agent, 37, "pass", None).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(member["review"]["stage"], json!(3), "{member}");
  assert_eq!(
    read(port, 37).await["review"]["stage"],
    json!(3),
    "the row stands at the stage its turn was handed"
  );
  assert_eq!(waits(&scratch, 37).await, Value::Null, "nothing waits, so no wait stands");

  until_state(port, 37, "stopped").await;
  turn_marks::ended(agent, "run-c1");
}

// The round a sending back moves on goes out with its rework's turn in one writing (docs/job-review.md,
// 「The checks」): the store refusing that writing leaves the count of times the work went back, the round and the
// stage where they stood, the report still owed its verdict and the orderer told the check again. The making again
// carries all of them out together.
#[tokio::test]
async fn a_cut_between_a_sending_back_and_its_turn_leaves_the_count_and_the_round_unmoved() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "atomic-reject-chat-agent";

  carrying(agent, "run-y1");
  peers.lock().unwrap().items.insert(87, item(87, "leased", json!({ "roomId": -5 })));
  running(&scratch, "worker-y", 47, 87, &["Investigate", "Implement"]).await;
  agency_server::job_review::reported(&ground, 47, "Investigated, but on no ground.", None, true).await;

  // The store refuses the writing that carries the round, the count and the stage out with the rework's turn.
  scratch
    .run(
      r#"ALTER TABLE "jobs" ADD CONSTRAINT refuse_sending CHECK
           (NOT ("review_round" = 2 AND "turn_words" <> ''))"#,
      vec![],
    )
    .await;

  let (status, refused) =
    review(port, agent, 47, "reject", Some("Name the ground the finding stands on.")).await;

  assert_eq!(status, 400, "{refused}");
  let stood = read(port, 47).await;

  assert_eq!(
    (&stood["review"]["round"], &stood["review"]["rejections"], &stood["review"]["check"]),
    (&json!(1), &json!(0), &json!("promises")),
    "the round, the count and the check stand where they did: {stood}"
  );
  assert_eq!(stands(&scratch, 47).await["turn"], Value::Null, "no rework went out");
  assert_eq!(owed(scratch.db(), "job-review:87").await.unwrap().len(), 1, "the orderer is told again");

  // The store takes it: the rework's turn goes out with the round it moved on and the sending back counted.
  scratch.run(r#"ALTER TABLE "jobs" DROP CONSTRAINT refuse_sending"#, vec![]).await;

  let (status, member) =
    review(port, agent, 47, "reject", Some("Name the ground the finding stands on.")).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    (&member["review"]["round"], &member["review"]["rejections"], &member["review"]["check"]),
    (&json!(2), &json!(1), &Value::Null),
    "{member}"
  );
  assert_eq!(stands(&scratch, 47).await["turn"], json!("work"), "the rework's turn stands with them");

  until_state(port, 47, "stopped").await;
  turn_marks::ended(agent, "run-y1");
}

// A correction moves the round on and counts no sending back, and the round goes out with its turn in the one
// writing too: refused, the round stands where it did with its check still due, and the same verdict made again
// hands the sentences over (docs/job-review.md, 「The checks」).
#[tokio::test]
async fn a_cut_between_a_correction_and_its_turn_leaves_the_round_unmoved() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "atomic-correct-chat-agent";

  carrying(agent, "run-z1");
  peers.lock().unwrap().items.insert(88, item(88, "leased", json!({ "roomId": -5 })));
  running(&scratch, "worker-z", 48, 88, &["Investigate", "Implement"]).await;
  agency_server::job_review::reported(&ground, 48, "Done, with the row saying its own words.", None, true)
    .await;

  let sentences = "i18n/locales/ko.yaml todo.state.awaiting: the row is to say the words of the queue.";

  scratch
    .run(
      r#"ALTER TABLE "jobs" ADD CONSTRAINT refuse_correcting CHECK
           (NOT ("review_round" = 2 AND "turn_words" <> ''))"#,
      vec![],
    )
    .await;

  let (status, refused) = review(port, agent, 48, "correct", Some(sentences)).await;

  assert_eq!(status, 400, "{refused}");
  let stood = read(port, 48).await;

  assert_eq!(
    (&stood["review"]["round"], &stood["review"]["rejections"], &stood["review"]["check"]),
    (&json!(1), &json!(0), &json!("promises")),
    "the round did not move without the turn that carries the sentences: {stood}"
  );
  assert_eq!(stands(&scratch, 48).await["turn"], Value::Null, "no turn went out");

  scratch.run(r#"ALTER TABLE "jobs" DROP CONSTRAINT refuse_correcting"#, vec![]).await;

  let (status, member) = review(port, agent, 48, "correct", Some(sentences)).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    (&member["review"]["round"], &member["review"]["rejections"], &member["review"]["check"]),
    (&json!(2), &json!(0), &Value::Null),
    "{member}"
  );
  assert_eq!(
    stands(&scratch, 48).await["turn"],
    json!("work"),
    "the sentences went out with the round"
  );

  until_state(port, 48, "stopped").await;
  turn_marks::ended(agent, "run-z1");
}

// A question's turn is the one verdict that leaves the check due standing: the same report is examined again once
// its answer comes back, and nothing else of the review's position moves with it (docs/job-review.md,
// 「The checks」).
#[tokio::test]
async fn a_question_goes_out_with_its_check_still_due_and_no_round_moved() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "asking-chat-agent";

  carrying(agent, "run-j1");
  peers.lock().unwrap().items.insert(89, item(89, "leased", json!({ "roomId": -5 })));
  running(&scratch, "worker-j", 49, 89, &[]).await;
  agency_server::job_review::reported(&ground, 49, "Done, on the road the brief names.", None, true).await;

  let (status, member) = review(port, agent, 49, "ask", Some("Which road answered the turn?")).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    (&member["review"]["round"], &member["review"]["rejections"], &member["review"]["check"]),
    (&json!(1), &json!(0), &json!("promises")),
    "the same check stays due under the answer: {member}"
  );
  assert_eq!(
    stands(&scratch, 49).await,
    json!({ "stage": 1, "waits": null, "turn": "question" }),
    "the question's turn goes out with the round and the stage standing where they were"
  );

  until_state(port, 49, "stopped").await;
  turn_marks::ended(agent, "run-j1");
}

// The steps that follow a stage are written by the pass that lets it go (docs/job-review.md, 「Stages」): the plan
// is saved first, behind the step the work reached, and the stage handed over in this same call is the first of the
// steps then named.
#[tokio::test]
async fn a_pass_writes_the_steps_behind_the_stage_and_hands_over_the_first_of_them() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "writing-pass-chat-agent";

  carrying(agent, "run-w1");

  // An open plan of two steps, its investigation the one under way: the steps behind it are what this pass writes.
  peers.lock().unwrap().items.insert(90, item(90, "leased", json!({ "roomId": -5 })));
  peers.lock().unwrap().work_orders.insert(
    90,
    json!({ "state": "saved", "steps": ["Investigate", "Implement"], "open": true, "liveStage": null }),
  );
  peers.lock().unwrap().tasks.insert(
    90,
    vec![json!({
      "id": 1, "itemId": 90, "stage": 1, "title": "Investigate", "repository": null, "examined": true,
      "state": "current", "assigneeName": "worker-w", "after": null,
    })],
  );
  running(&scratch, "worker-w", 50, 90, &["Investigate", "Implement"]).await;
  agency_server::job_review::reported(
    &ground,
    50,
    "Investigated; the guard is not the problem.",
    None,
    true,
  )
  .await;

  let (status, member) = call(
    port,
    reqwest::Method::POST,
    "/job-reviews",
    Some(json!({
      "agentName": agent,
      "jobId": 50,
      "action": "pass",
      "steps": [{ "title": "Mend the guard", "repository": "bmo-agency" }, "Check it over"],
      "open": false,
    })),
  )
  .await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    (&member["review"]["stage"], &member["review"]["stages"]),
    (&json!(2), &json!(3)),
    "the stage under way is the first of the steps this pass wrote: {member}"
  );
  assert_eq!(
    kept(&scratch, 50).await,
    json!(["Investigate", "Mend the guard", "Check it over"]),
    "the plan the job runs on moved with the pass"
  );

  let stood = owed_turn(&scratch, 50).await;

  assert_eq!(stood[0], json!("work"), "{stood}");
  assert!(
    stood[1].as_str().is_some_and(|words| words.contains("Mend the guard")),
    "the turn carries the step as this pass wrote it: {stood}"
  );

  let saved: Vec<Value> = peers
    .lock()
    .unwrap()
    .calls
    .iter()
    .filter(|heard| heard.path == "/items/90/work-order" && heard.method.as_str() != "GET")
    .map(|heard| heard.body.clone())
    .collect();

  assert_eq!(
    saved,
    vec![json!({
      "steps": [
        "Investigate",
        { "title": "Mend the guard", "repository": "bmo-agency", "examined": true },
        "Check it over",
      ],
      "open": false,
    })],
    "one save of the plan, the reached step standing before the steps named, in the same save as its marks"
  );

  until_state(port, 50, "stopped").await;
  turn_marks::ended(agent, "run-w1");
}

// Where the job service refuses the plan a pass writes, the pass changes nothing of the review: no verdict stands
// in the record, the stage stays under way and its report is still owed its examination
// (docs/job-review.md, 「Stages」).
#[tokio::test]
async fn a_pass_whose_plan_is_refused_changes_nothing_of_the_review() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "refused-write-chat-agent";

  carrying(agent, "run-w2");

  // The work stands on the plan's second step, though this job's row says the first: the steps named would take
  // the place the work reached, which the job service refuses naming it.
  peers.lock().unwrap().items.insert(91, item(91, "leased", json!({ "roomId": -5 })));
  peers.lock().unwrap().work_orders.insert(
    91,
    json!({ "state": "saved", "steps": ["Investigate", "Implement"], "open": true, "liveStage": null }),
  );
  peers.lock().unwrap().tasks.insert(
    91,
    vec![
      json!({
        "id": 1, "itemId": 91, "stage": 1, "title": "Investigate", "repository": null, "examined": true,
        "state": "done", "assigneeName": "worker-y", "after": null,
      }),
      json!({
        "id": 2, "itemId": 91, "stage": 2, "title": "Implement", "repository": null, "examined": true,
        "state": "current", "assigneeName": "worker-y", "after": null,
      }),
    ],
  );
  running(&scratch, "worker-y", 51, 91, &["Investigate", "Implement"]).await;
  agency_server::job_review::reported(&ground, 51, "Investigated.", None, true).await;

  let (status, refused) = call(
    port,
    reqwest::Method::POST,
    "/job-reviews",
    Some(json!({ "agentName": agent, "jobId": 51, "action": "pass", "steps": ["Mend the guard"] })),
  )
  .await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("conflict")), "{refused}");
  assert!(refused["error"].as_str().is_some_and(|why| why.contains("Implement")), "{refused}");

  let stood = read(port, 51).await;

  assert_eq!(
    (&stood["state"], &stood["review"]["stage"], &stood["review"]["check"]),
    (&json!("reviewing"), &json!(1), &json!("promises")),
    "the report is still owed its verdict: {stood}"
  );
  assert_eq!(
    stands(&scratch, 51).await["turn"],
    Value::Null,
    "no turn went out on a plan that was not saved"
  );
  assert_eq!(
    kept(&scratch, 51).await,
    json!(["Investigate", "Implement"]),
    "the plan the job keeps did not move"
  );

  let entries = peers.lock().unwrap().reviews[&91].clone();
  let kinds: Vec<&str> = entries.iter().filter_map(|entry| entry["kind"].as_str()).collect();

  assert!(!kinds.contains(&"pass"), "no verdict stands for a pass that went nowhere: {kinds:?}");
  assert_eq!(
    peers.lock().unwrap().work_orders[&91]["steps"],
    json!(["Investigate", "Implement"]),
    "the job service saved nothing"
  );
  assert_eq!(owed(scratch.db(), "job-review:91").await.unwrap().len(), 1, "the orderer is told again");

  turn_marks::ended(agent, "run-w2");
}

// The plan belongs to the verdict that lets a stage go: no other action names steps or marks
// (docs/job-review.md, 「What the orderer may do」).
#[tokio::test]
async fn the_steps_behind_a_stage_belong_to_a_pass_and_to_no_other_action() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "misfit-plan-chat-agent";

  carrying(agent, "run-w3");
  peers.lock().unwrap().items.insert(92, item(92, "leased", json!({ "roomId": -5 })));
  running(&scratch, "worker-v", 52, 92, &["Investigate", "Implement"]).await;
  agency_server::job_review::reported(&ground, 52, "Investigated.", None, true).await;

  let (status, refused) = call(
    port,
    reqwest::Method::POST,
    "/job-reviews",
    Some(json!({
      "agentName": agent,
      "jobId": 52,
      "action": "reject",
      "text": "The finding names no ground.",
      "steps": ["Mend the guard"],
    })),
  )
  .await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");
  assert!(refused["error"].as_str().is_some_and(|why| why.contains("only `pass`")), "{refused}");

  let stood = read(port, 52).await;

  assert_eq!(
    (&stood["review"]["round"], &stood["review"]["rejections"], &stood["review"]["check"]),
    (&json!(1), &json!(0), &json!("promises")),
    "the refused verdict moved nothing: {stood}"
  );
  assert!(
    peers
      .lock()
      .unwrap()
      .calls
      .iter()
      .all(|heard| !heard.path.ends_with("/work-order") || heard.method.as_str() == "GET"),
    "no plan was asked of the job service"
  );

  turn_marks::ended(agent, "run-w3");
}

// A job launched with one step is not held to the shape it launched with: the pass that writes the steps behind it
// hands over the first of them and the job goes on (docs/job-review.md, 「Stages」).
#[tokio::test]
async fn a_job_launched_on_one_step_goes_on_into_the_plan_its_first_pass_writes() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "one-step-chat-agent";

  carrying(agent, "run-w4");

  peers.lock().unwrap().items.insert(99, item(99, "leased", json!({ "roomId": -5 })));
  peers.lock().unwrap().work_orders.insert(
    99,
    json!({ "state": "saved", "steps": ["Investigate the guard"], "open": true, "liveStage": null }),
  );
  peers.lock().unwrap().tasks.insert(
    99,
    vec![json!({
      "id": 1, "itemId": 99, "stage": 1, "title": "Investigate the guard", "repository": null, "examined": true,
      "state": "current", "assigneeName": "worker-u", "after": null,
    })],
  );
  running(&scratch, "worker-u", 53, 99, &["Investigate the guard"]).await;
  agency_server::job_review::reported(&ground, 53, "Investigated it; here is what follows.", None, true)
    .await;

  let (status, member) = call(
    port,
    reqwest::Method::POST,
    "/job-reviews",
    Some(json!({
      "agentName": agent,
      "jobId": 53,
      "action": "pass",
      "steps": [{ "title": "Mend the guard", "repository": "bmo-agency" }, "Verify it whole"],
    })),
  )
  .await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    (&member["review"]["stage"], &member["review"]["stages"]),
    (&json!(2), &json!(3)),
    "{member}"
  );
  assert_eq!(
    kept(&scratch, 53).await,
    json!(["Investigate the guard", "Mend the guard", "Verify it whole"]),
    "the plan written over a job of one stage is the plan it runs on"
  );

  let stood = owed_turn(&scratch, 53).await;

  assert!(
    stood[1]
      .as_str()
      .is_some_and(|words| words.contains("stage 2 of 3") && words.contains("Mend the guard")),
    "the turn is told the stage as the plan now stands: {stood}"
  );

  until_state(port, 53, "stopped").await;
  turn_marks::ended(agent, "run-w4");
}

// The plan of an item whose stages run on: its stages, each with whether the orderer examines its work as it
// ends. The item, its work order and its tasks stand as the job service holds them.
fn running_on(peers: &Peers, item: i64, worker: &str, steps: &[(&str, bool)]) {
  let over: Vec<(&str, bool, &str)> =
    steps.iter().map(|(words, examined)| (*words, *examined, "")).collect();

  running_over(peers, item, worker, &over);
}

// The same plan, each step naming the one repository its work changes: none where the words leave it open.
fn running_over(peers: &Peers, item: i64, worker: &str, steps: &[(&str, bool, &str)]) {
  let mut held = peers.lock().unwrap();

  held.items.insert(item, item_row_of(item));
  held.work_orders.insert(
    item,
    json!({
      "itemId": item,
      "state": "saved",
      "steps": steps.iter().map(|(words, _, _)| *words).collect::<Vec<_>>(),
      "open": false,
      "liveStage": null,
    }),
  );
  held.tasks.insert(
    item,
    steps
      .iter()
      .enumerate()
      .map(|(place, (words, examined, repository))| {
        json!({
          "id": place as i64 + 1,
          "itemId": item,
          "stage": place as i64 + 1,
          "title": words,
          "repository": if repository.is_empty() { Value::Null } else { json!(repository) },
          "examined": examined,
          "state": if place == 0 { "current" } else { "waiting" },
          "assigneeName": worker,
          "after": null,
        })
      })
      .collect(),
  );
}

// An item row of a leased item worked in its room.
fn item_row_of(item: i64) -> Value {
  json!({ "id": item, "title": "Mend the guard", "brief": "The guard refuses a good command.", "state": "leased" })
}

// A checkout of `worker` on a remote of its own, holding `committed` and, where asked, a file no commit took.
async fn checkout_of(
  scratch: &Scratch,
  home: &std::path::Path,
  worker: &str,
  committed: bool,
  open: bool,
) -> String {
  use crate::support::git::{at, git};

  let base = at(&home.join(worker));
  let remote = at(&home.join(format!("{worker}.git")));

  git(&["init", "-q", "-b", "main", &base]);
  git(&["-C", &base, "commit", "-q", "--allow-empty", "-m", "start"]);
  git(&["clone", "-q", "--bare", &base, &remote]);
  git(&["-C", &base, "remote", "add", "origin", &remote]);
  git(&["-C", &base, "fetch", "-q", "origin"]);
  git(&["-C", &base, "branch", "-q", "-u", "origin/main", "main"]);

  if committed {
    std::fs::write(home.join(worker).join("work.txt"), "done\n").unwrap();
    git(&["-C", &base, "add", "work.txt"]);
    git(&["-C", &base, "commit", "-q", "-m", "work"]);
  }

  if open {
    std::fs::write(home.join(worker).join("its guard note.txt"), "left out\n").unwrap();
  }

  scratch
    .run(
      r#"UPDATE "repositories" SET "path" = $1 WHERE "name" = $2"#,
      vec![base.clone().into(), worker.into()],
    )
    .await;

  base
}

// A stage whose work is not examined runs on: its report stands on the item's review with no verdict beside it,
// its task is done, and the next stage goes out in the same session with nothing told to the orderer
// (docs/job-review.md, 「A stage that is not examined runs on」).
#[tokio::test]
async fn a_step_that_is_not_examined_runs_the_next_stage_out_with_no_word_to_the_orderer() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "running-on-chat-agent";

  carrying(agent, "run-r1");
  running_on(
    &peers,
    101,
    "worker-r",
    &[("Cut the guard", false), ("Mend its test", false), ("Verify the guard", true)],
  );
  running(&scratch, "worker-r", 61, 101, &["Cut the guard", "Mend its test", "Verify the guard"]).await;

  let handed =
    agency_server::job_review::reported(&ground, 61, "The guard is cut to size.\n<<RUN ON>>", None, true)
      .await
      .expect("the stage ran on to the next one");

  assert!(handed.words.contains("stage 2 of 3"), "the next stage is handed over: {}", handed.words);
  assert!(
    handed.words.contains(agency_server::job_review::RUNS_ON),
    "the stage handed over is itself unexamined, so it is asked for the mark: {}",
    handed.words
  );

  let stood = read(port, 61).await;
  assert_eq!(stood["state"], json!("running"), "the job keeps running over its own report: {stood}");
  assert_eq!(
    (&stood["review"]["stage"], &stood["review"]["check"]),
    (&json!(2), &Value::Null),
    "the next stage stands under way with nothing owed on it: {stood}",
  );
  assert_eq!(waits(&scratch, 61).await, Value::Null, "no wait is written where a stage ran on");
  assert_eq!(owed_turn(&scratch, 61).await[0], json!("work"), "the turn that went out is a work turn");
  assert_eq!(
    stood["report"],
    json!("The guard is cut to size.\n<<RUN ON>>"),
    "the report of the turn that ended stands in the job's own words: {stood}"
  );

  let kept = owed_turn(&scratch, 61).await[1].as_str().unwrap_or_default().to_owned();

  assert!(kept.contains("stage 2 of 3"), "the next stage's words are what its turn keeps: {kept}");
  assert!(
    !kept.contains("The guard is cut to size"),
    "no report of the stage that ran on stands in a turn's words: {kept}"
  );

  let held = peers.lock().unwrap();
  let kinds: Vec<&str> = held.reviews[&101].iter().filter_map(|one| one["kind"].as_str()).collect();
  assert_eq!(kinds, ["report"], "the report stands with no verdict beside it: {kinds:?}");
  assert_eq!(
    held.reviews[&101][0]["labels"],
    json!({ "ran_on": "whole" }),
    "the record says it ran on"
  );
  assert!(held.instructed().is_empty(), "nothing was told to the orderer: {:?}", held.instructed());
  assert_eq!(
    held.tasks[&101].iter().map(|one| one["state"].clone()).collect::<Vec<_>>(),
    vec![json!("done"), json!("current"), json!("waiting")],
    "the stage that ran on is done and the next stands under way",
  );

  turn_marks::ended(agent, "run-r1");
}

// A stage handed over by a run-on whose own work is examined is asked for no mark.
#[tokio::test]
async fn a_step_running_on_to_examined_work_hands_it_over_asking_no_mark() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let _port = front(ground.clone()).await;
  let agent = "running-onward-chat-agent";

  carrying(agent, "run-r2");
  running_on(&peers, 102, "worker-n", &[("Cut the guard", false), ("Verify the guard", true)]);
  running(&scratch, "worker-n", 62, 102, &["Cut the guard", "Verify the guard"]).await;

  let handed = agency_server::job_review::reported(&ground, 62, "Cut.\n<<RUN ON>>", None, true)
    .await
    .expect("the stage ran on");

  assert!(handed.words.contains("stage 2 of 2"), "{}", handed.words);
  assert!(
    !handed.words.contains(agency_server::job_review::RUNS_ON),
    "examined work is asked for no mark: {}",
    handed.words
  );

  turn_marks::ended(agent, "run-r2");
}

// Without the mark the orderer is told at once, with what was found, and the report keeps the worker's own words.
#[tokio::test]
async fn a_step_that_ends_without_its_mark_is_told_with_what_was_found() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "unmarked-chat-agent";

  carrying(agent, "run-r3");
  running_on(&peers, 103, "worker-u", &[("Cut the guard", false), ("Verify the guard", true)]);
  running(&scratch, "worker-u", 63, 103, &["Cut the guard", "Verify the guard"]).await;

  let handed = agency_server::job_review::reported(
    &ground,
    63,
    "The guard is cut, though its test still fails.",
    None,
    true,
  )
  .await;

  assert!(handed.is_none(), "an unmarked turn hands nothing over");

  let stood = read(port, 63).await;
  assert_eq!(stood["state"], json!("reviewing"), "{stood}");
  assert_eq!(
    stood["review"]["check"],
    json!("promises"),
    "the report is owed its examination: {stood}"
  );
  assert_eq!(
    stood["report"], "The guard is cut, though its test still fails.",
    "the worker's own words stand in its report: {stood}"
  );

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let text = told["said"]["order"].as_str().unwrap_or_default();

  assert!(text.contains("## What was found"), "the finding goes with the report: {text}");
  assert!(text.contains("<<RUN ON>>"), "it names the mark the turn did not end on: {text}");

  turn_marks::ended(agent, "run-r3");
}

// Files no commit took stop the run-on: the work is not whole, and the orderer is told with what was found.
#[tokio::test]
async fn a_step_running_on_over_files_no_commit_took_is_told_with_what_was_found() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "open-files-chat-agent";

  carrying(agent, "run-r4");
  running_on(&peers, 104, "worker-o", &[("Cut the guard", false), ("Verify the guard", true)]);
  running(&scratch, "worker-o", 64, 104, &["Cut the guard", "Verify the guard"]).await;
  checkout_of(&scratch, home.path(), "worker-o", false, true).await;

  let handed =
    agency_server::job_review::reported(&ground, 64, "Cut to size.\n<<RUN ON>>", None, true).await;

  assert!(handed.is_none(), "work left outside a commit runs on nothing");

  let stood = read(port, 64).await;
  assert_eq!(stood["review"]["check"], json!("promises"), "{stood}");

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let text = told["said"]["order"].as_str().unwrap_or_default();

  assert!(text.contains("files no commit took"), "{text}");
  assert!(text.contains("its guard note.txt"), "the whole name is told, space and all: {text}");

  turn_marks::ended(agent, "run-r4");
}

// A commit standing in a repository the step does not name is the orderer's to look at, not a stage's to run on.
#[tokio::test]
async fn a_step_running_on_over_a_commit_in_another_repository_is_told_with_what_was_found() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "foreign-commit-chat-agent";

  carrying(agent, "run-r5");
  running_on(&peers, 105, "worker-f", &[("Cut the guard", false), ("Verify the guard", true)]);
  running(&scratch, "worker-f", 65, 105, &["Cut the guard", "Verify the guard"]).await;
  checkout_of(&scratch, home.path(), "worker-f", true, false).await;

  // The step changes another repository: what its own checkout commits stands outside it.
  peers.lock().unwrap().tasks.get_mut(&105).expect("the tasks stand")[0]["repository"] =
    json!("another-repository");

  let handed =
    agency_server::job_review::reported(&ground, 65, "Cut to size.\n<<RUN ON>>", None, true).await;

  assert!(handed.is_none(), "a commit outside the step's repository runs on nothing");

  let stood = read(port, 65).await;
  assert_eq!(stood["review"]["check"], json!("promises"), "{stood}");

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let text = told["said"]["order"].as_str().unwrap_or_default();

  assert!(text.contains("outside the repository this step changes"), "{text}");
  assert!(text.contains("another-repository"), "the step's repository is named: {text}");

  turn_marks::ended(agent, "run-r5");
}

// Where no places stand to carry the next stage's turn on, the report waits for its examination rather than
// standing handed to nobody (docs/job-review.md, 「A stage that is not examined runs on」).
#[tokio::test]
async fn a_step_running_on_without_places_to_carry_its_next_stage_is_told_instead() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "unplaced-chat-agent";

  carrying(agent, "run-r6");
  running_on(&peers, 106, "worker-p", &[("Cut the guard", false), ("Verify the guard", true)]);
  running(&scratch, "worker-p", 66, 106, &["Cut the guard", "Verify the guard"]).await;

  let handed =
    agency_server::job_review::reported(&ground, 66, "Cut to size.\n<<RUN ON>>", None, false).await;

  assert!(handed.is_none(), "no turn went out");

  let stood = read(port, 66).await;
  assert_eq!(
    (&stood["state"], &stood["review"]["stage"]),
    (&json!("reviewing"), &json!(1)),
    "{stood}"
  );

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let text = told["said"]["order"].as_str().unwrap_or_default();

  assert!(text.contains("no places of its own"), "{text}");

  turn_marks::ended(agent, "run-r6");
}

// A job stopped between its turn's end and the run-on's writing is handed nothing: no task moves, no report of a
// run-on stands on the record, and no turn goes out (docs/job-review.md, 「A stage that is not examined runs on」).
#[tokio::test]
async fn a_job_stopped_while_its_stage_ran_on_is_handed_no_next_stage() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "stopped-running-on-chat-agent";

  carrying(agent, "run-r7");
  running_on(&peers, 107, "worker-k", &[("Cut the guard", false), ("Verify the guard", true)]);
  running(&scratch, "worker-k", 67, 107, &["Cut the guard", "Verify the guard"]).await;
  scratch.run(r#"UPDATE "jobs" SET "state" = 'stopped' WHERE "id" = 67"#, vec![]).await;

  let handed =
    agency_server::job_review::reported(&ground, 67, "Cut to size.\n<<RUN ON>>", None, true).await;

  assert!(handed.is_none(), "a job stopped meanwhile is handed no turn");

  let stood = read(port, 67).await;
  assert_eq!(
    (&stood["state"], &stood["review"]["stage"], &stood["review"]["check"]),
    (&json!("stopped"), &json!(1), &Value::Null),
    "the stop stands as it was, with no check raised: {stood}"
  );

  let held = peers.lock().unwrap();
  assert!(
    held.reviews.get(&107).is_none_or(|entries| entries.is_empty()),
    "nothing was written of a run-on that never happened: {:?}",
    held.reviews.get(&107)
  );
  assert_eq!(
    held.tasks[&107].iter().map(|one| one["state"].clone()).collect::<Vec<_>>(),
    vec![json!("current"), json!("waiting")],
    "no task moved for a job that was stopped",
  );

  turn_marks::ended(agent, "run-r7");
}

// What a turn that ran on cost stands on the job, as it does for a report that came due for examination.
#[tokio::test]
async fn a_stage_that_ran_on_keeps_what_its_turn_cost() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let agent = "costed-running-on-chat-agent";

  carrying(agent, "run-r8");
  running_on(&peers, 108, "worker-c", &[("Cut the guard", false), ("Verify the guard", true)]);
  running(&scratch, "worker-c", 68, 108, &["Cut the guard", "Verify the guard"]).await;

  let spent = agency_server::run_ledger::Spent {
    input_tokens: Some(100),
    output_tokens: Some(50),
    cache_read_tokens: Some(0),
    cache_write_tokens: Some(0),
    cost_micros: 4000,
  };

  agency_server::job_review::reported(&ground, 68, "Cut to size.\n<<RUN ON>>", Some(spent), true)
    .await
    .expect("the stage ran on");

  let kept = store::one(
    scratch.db(),
    r#"SELECT "cost_micros" AS "cost", "token_count" AS "tokens" FROM "jobs" WHERE "id" = $1"#,
    vec![68.into()],
  )
  .await
  .unwrap()
  .map(|row| {
    json!({
      "cost": row.try_get::<Option<i64>>("", "cost").ok().flatten(),
      "tokens": row.try_get::<Option<i64>>("", "tokens").ok().flatten(),
    })
  })
  .unwrap_or(Value::Null);

  assert_eq!(kept["tokens"], json!(150), "the turn's tokens stand: {kept}");
  assert_eq!(kept["cost"], json!(4000), "and so does what it cost: {kept}");

  turn_marks::ended(agent, "run-r8");
}

// The item's review as a job that ran unexamined steps ahead of the one under examination holds it: each report
// under its own stage, its label saying where the stage ran on whole.
fn ran_before(item: i64, job: i64, reports: &[(&str, i64, bool)]) -> Vec<Value> {
  reports
    .iter()
    .enumerate()
    .map(|(at, (words, stage, ran_on))| {
      json!({
        "id": at as i64 + 1,
        "itemId": item,
        "kind": "report",
        "body": words,
        "actorName": "worker",
        "ref": format!("job:{job}"),
        "stage": stage,
        "round": 1,
        "labels": if *ran_on { json!({ "ran_on": "whole" }) } else { json!({}) },
      })
    })
    .collect()
}

// The job standing at the stage its run-ons carried it to, which is where its bundle ends.
async fn standing_at(scratch: &Scratch, job: i64, stage: i64) {
  scratch
    .run(
      r#"UPDATE "jobs" SET "review_stage" = $1 WHERE "id" = $2"#,
      vec![stage.into(), job.into()],
    )
    .await;
}

// The steps a verdict sent back, written as the round that carried them wrote them.
fn sent_back_at(item: i64, job: i64, steps: &[(i64, &str)]) -> Vec<Value> {
  steps
    .iter()
    .enumerate()
    .map(|(at, (stage, words))| {
      json!({
        "id": at as i64 + 1,
        "itemId": item,
        "kind": "rejection",
        "body": words,
        "actorName": "supervisor",
        "ref": format!("job:{job}"),
        "stage": stage,
        "round": 1,
        "labels": json!({ "check": "promises", "reason": "Two of these do not hold." }),
      })
    })
    .collect()
}

// An examined report brings the steps that ran on before it: the instruction names every step of the bundle by its
// number, with the report that step ended on and the commits standing in the repository it changes, and says what
// became of each (docs/job-review.md, 「A bundle and its one verdict」).
#[tokio::test]
async fn an_examined_report_brings_the_steps_that_ran_on_before_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let agent = "bundling-chat-agent";
  let worker = "worker-n";

  carrying(agent, "run-b1");
  running_over(
    &peers,
    110,
    worker,
    &[
      ("Cut the guard", false, ""),
      ("Mend the guard", false, ""),
      ("Verify the guard", true, ""),
    ],
  );
  running(&scratch, worker, 70, 110, &["Cut the guard", "Mend the guard", "Verify the guard"]).await;
  peers.lock().unwrap().reviews.insert(
    110,
    ran_before(
      110,
      70,
      &[
        ("The guard is cut.\n<<RUN ON>>", 1, true),
        ("The guard is mended.\n<<RUN ON>>", 2, true),
      ],
    ),
  );
  standing_at(&scratch, 70, 3).await;

  agency_server::job_review::reported(&ground, 70, "The guard holds.", None, true).await;

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let order = told["said"]["order"].as_str().unwrap_or_default();

  assert!(
    order.contains("every step since the last examination"),
    "the reports are one bundle: {order}"
  );
  assert!(order.contains("Step 1 (Cut the guard), ran on unexamined"), "{order}");
  assert!(order.contains("Step 2 (Mend the guard), ran on unexamined"), "{order}");
  assert!(order.contains("Step 3 (Verify the guard), under examination now"), "{order}");
  assert!(order.contains("The guard is cut."), "the step stands under its own report: {order}");
  assert!(order.contains("The guard is mended."), "{order}");
  assert!(order.contains("The guard holds."), "{order}");
  assert!(
    !order.contains("Its commits"),
    "a step naming no repository is told no commits: {order}"
  );
  assert!(
    !order.contains(agency_server::job_review::RUNS_ON),
    "the mark a turn ended on is no part of a report: {order}"
  );
  turn_marks::ended(agent, "run-b1");
}

// A rejection names the steps that are wrong, each with what is to be mended there: one turn works those alone,
// each step named carries a sending back of its own, and no stage is reopened and made to wait.
#[tokio::test]
async fn a_rejection_names_the_steps_it_sends_back_and_one_turn_works_those_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "mending-bundle-chat-agent";
  let worker = "worker-m2";

  carrying(agent, "run-b2");
  running_over(
    &peers,
    111,
    worker,
    &[
      ("Cut the guard", false, ""),
      ("Mend the guard", false, ""),
      ("Verify the guard", true, ""),
    ],
  );
  running(&scratch, worker, 71, 111, &["Cut the guard", "Mend the guard", "Verify the guard"]).await;
  peers.lock().unwrap().reviews.insert(
    111,
    ran_before(111, 71, &[("The guard is cut.", 1, true), ("The guard is mended.", 2, true)]),
  );
  standing_at(&scratch, 71, 3).await;

  // The two steps that ran on stand done on the work order, as their run-ons left them.
  {
    let mut held = peers.lock().unwrap();
    let tasks = held.tasks.get_mut(&111).unwrap();
    tasks[0]["state"] = json!("done");
    tasks[1]["state"] = json!("done");
  }

  agency_server::job_review::reported(&ground, 71, "The guard holds.", None, true).await;

  let (status, member) = call(
    port,
    reqwest::Method::POST,
    "/job-reviews",
    Some(json!({
      "agentName": agent,
      "jobId": 71,
      "action": "reject",
      "text": "Two of these do not hold.",
      "mends": [
        { "stage": 1, "words": "The guard is cut in the wrong place." },
        { "stage": 3, "words": "No verify test was run." },
      ],
    })),
  )
  .await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(
    (&member["review"]["rejections"], &member["review"]["round"], &member["review"]["stage"]),
    (&json!(1), &json!(2), &json!(3)),
    "one verdict, counted once, and the job stays at its stage: {member}"
  );

  let words = owed_turn(&scratch, 71).await[1].as_str().unwrap_or_default().to_owned();

  assert!(words.contains("sent back 2 step(s)"), "the turn names its steps: {words}");
  assert!(
    words.contains("Step 1 (Cut the guard): The guard is cut in the wrong place."),
    "{words}"
  );
  assert!(words.contains("Step 3 (Verify the guard): No verify test was run."), "{words}");
  assert!(
    !words.contains("Step 2"),
    "the step it left alone is not put before the worker again: {words}"
  );

  {
    let held = peers.lock().unwrap();
    let back: Vec<&Value> =
      held.reviews[&111].iter().filter(|entry| entry["kind"] == json!("rejection")).collect();

    assert_eq!(back.len(), 2, "one entry under each step named: {:?}", held.reviews[&111]);
    assert_eq!((back[0]["stage"].as_i64(), back[1]["stage"].as_i64()), (Some(1), Some(3)), "{back:?}");
    assert_eq!(back[0]["body"], json!("The guard is cut in the wrong place."), "{back:?}");
    assert_eq!(back[1]["body"], json!("No verify test was run."), "{back:?}");
    assert_eq!(back[0]["labels"]["reason"], json!("Two of these do not hold."), "{back:?}");
    assert_eq!(
      held.tasks[&111].iter().map(|task| task["state"].clone()).collect::<Vec<_>>(),
      vec![json!("current"), json!("done"), json!("current")],
      "the step left alone stands done, and nothing waits afresh"
    );
  }

  until_state(port, 71, "stopped").await;
  turn_marks::ended(agent, "run-b2");
}

// The round after a rejection is the bundle's again: the steps that were sent back are marked as worked again, the
// rework's words stand under the step under examination, and the steps left alone are said to stand.
#[tokio::test]
async fn the_round_after_a_rejection_shows_the_mended_steps_and_says_the_rest_stands() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let agent = "reworking-bundle-chat-agent";

  carrying(agent, "run-b3");
  running_over(
    &peers,
    112,
    "worker-r9",
    &[
      ("Cut the guard", false, ""),
      ("Mend the guard", false, ""),
      ("Verify the guard", true, ""),
    ],
  );
  running(&scratch, "worker-r9", 72, 112, &["Cut the guard", "Mend the guard", "Verify the guard"]).await;

  let mut record =
    ran_before(112, 72, &[("The guard is cut.", 1, true), ("The guard is mended.", 2, true)]);
  record.extend(sent_back_at(112, 72, &[(1, "Cut it where you were told."), (3, "No test ran.")]));
  peers.lock().unwrap().reviews.insert(112, record);
  standing_at(&scratch, 72, 3).await;
  scratch.run(r#"UPDATE "jobs" SET "review_round" = 2 WHERE "id" = 72"#, vec![]).await;

  agency_server::job_review::reported(
    &ground,
    72,
    "The guard is cut where it was told, and its test runs.",
    None,
    true,
  )
  .await;

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let order = told["said"]["order"].as_str().unwrap_or_default();

  assert!(order.contains("Step 1 (Cut the guard), sent back and worked again"), "{order}");
  assert!(order.contains("Step 2 (Mend the guard), ran on unexamined"), "{order}");
  assert!(order.contains("Step 3 (Verify the guard), under examination now"), "{order}");
  assert!(
    order.contains("The guard is cut where it was told"),
    "the rework's words stand: {order}"
  );
  assert!(
    order.contains("Steps 2 were not sent back"),
    "the step left alone is said to stand: {order}"
  );
  assert!(
    !order.contains("Steps 1, 2") && !order.contains("Steps 1 were"),
    "a step that was sent back is not named among those left alone: {order}"
  );

  turn_marks::ended(agent, "run-b3");
}

// A plan that marks every step examined makes bundles of one, and the verdict reads as it always did: the
// instruction names the report before it and no other, and the pass says on the record which steps it let go.
#[tokio::test]
async fn a_plan_whose_steps_are_all_examined_is_examined_one_report_at_a_time() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "single-bundle-chat-agent";

  carrying(agent, "run-b4");
  running_on(&peers, 113, "worker-s9", &[("Change the screen", true), ("Check it", true)]);
  running(&scratch, "worker-s9", 73, 113, &["Change the screen", "Check it"]).await;

  let report = "The screen is changed.";
  agency_server::job_review::reported(&ground, 73, report, None, true).await;

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let order = told["said"]["order"].as_str().unwrap_or_default();

  assert!(
    order.contains(&format!("The worker's report:\n\n{report}")),
    "a bundle of one is told as the report it always was: {order}"
  );
  assert!(!order.contains("Step 1"), "a lone step is framed as no bundle: {order}");
  assert!(!order.contains("ran on"), "nothing of it ran on: {order}");

  let (status, member) = review(port, agent, 73, "pass", Some("The first step holds.")).await;

  assert_eq!(status, 200, "{member}");
  assert_eq!(member["review"]["stage"], json!(2), "{member}");

  {
    let held = peers.lock().unwrap();
    let passed = held.reviews[&113]
      .iter()
      .rev()
      .find(|entry| entry["kind"] == json!("pass"))
      .expect("a pass");

    assert_eq!(passed["labels"]["bundle"], json!("1"), "the verdict names what it settled: {passed}");
  }

  until_state(port, 73, "stopped").await;
  turn_marks::ended(agent, "run-b4");
}

// The steps a rejection names are its own: one the job has not reached, a step named twice, and `mends` beside any
// other verdict are refused before anything of the review moves.
#[tokio::test]
async fn a_rejection_names_only_steps_the_job_has_reached_and_each_once() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "overreaching-chat-agent";

  carrying(agent, "run-b5");
  running_on(&peers, 114, "worker-o9", &[("Cut the guard", false), ("Verify the guard", true)]);
  running(&scratch, "worker-o9", 74, 114, &["Cut the guard", "Verify the guard"]).await;
  standing_at(&scratch, 74, 2).await;

  agency_server::job_review::reported(&ground, 74, "The guard holds.", None, true).await;

  for mends in [
    json!([{ "stage": 3, "words": "Beyond the plan." }]),
    json!([{ "stage": 0, "words": "Before the plan." }]),
    json!([{ "stage": 1, "words": "Once." }, { "stage": 1, "words": "Twice." }]),
  ] {
    let (status, refused) = call(
      port,
      reqwest::Method::POST,
      "/job-reviews",
      Some(
        json!({ "agentName": agent, "jobId": 74, "action": "reject", "text": "Mend it.", "mends": mends }),
      ),
    )
    .await;

    assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");
  }

  let (status, refused) = call(
    port,
    reqwest::Method::POST,
    "/job-reviews",
    Some(json!({
      "agentName": agent,
      "jobId": 74,
      "action": "pass",
      "text": "Whole.",
      "mends": [{ "stage": 1, "words": "Not a pass's business." }],
    })),
  )
  .await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");

  let stood = read(port, 74).await;

  assert_eq!(
    (
      &stood["review"]["round"],
      &stood["review"]["rejections"],
      &stood["review"]["check"],
      &stood["review"]["stage"]
    ),
    (&json!(1), &json!(0), &json!("promises"), &json!(2)),
    "no refused verdict moved the review: {stood}"
  );
  assert!(
    peers.lock().unwrap().reviews[&114]
      .iter()
      .all(|entry| entry["kind"] != json!("rejection")),
    "nothing was written of a rejection that was refused"
  );

  turn_marks::ended(agent, "run-b5");
}

// A verdict the store refused is entered nowhere: the steps it named keep the count they had, and the same verdict
// made again writes one entry each (docs/job-review.md, 「A bundle and its one verdict」).
#[tokio::test]
async fn a_rejection_the_store_refuses_counts_on_no_step_until_it_is_made_again() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "refusing-rejection-chat-agent";

  carrying(agent, "run-b6");
  running_over(
    &peers,
    115,
    "worker-f9",
    &[
      ("Cut the guard", false, ""),
      ("Mend the guard", false, ""),
      ("Verify the guard", true, ""),
    ],
  );
  running(&scratch, "worker-f9", 75, 115, &["Cut the guard", "Mend the guard", "Verify the guard"]).await;
  peers.lock().unwrap().reviews.insert(
    115,
    ran_before(115, 75, &[("The guard is cut.", 1, true), ("The guard is mended.", 2, true)]),
  );
  standing_at(&scratch, 75, 3).await;

  // The two steps that ran on stand done on the work order, as their run-ons left them.
  {
    let mut held = peers.lock().unwrap();
    let tasks = held.tasks.get_mut(&115).unwrap();
    tasks[0]["state"] = json!("done");
    tasks[1]["state"] = json!("done");
  }

  agency_server::job_review::reported(&ground, 75, "The guard holds.", None, true).await;

  scratch
    .run(
      r#"ALTER TABLE "jobs" ADD CONSTRAINT refuse_rework CHECK
           (NOT ("review_turn" = 'work' AND "review_round" = 2))"#,
      vec![],
    )
    .await;

  let mends = json!([
    { "stage": 1, "words": "Cut it where you were told." },
    { "stage": 3, "words": "Run the verify test." },
  ]);
  let verdict = |port: u16, mends: Value| {
    call(
      port,
      reqwest::Method::POST,
      "/job-reviews",
      Some(
        json!({ "agentName": agent, "jobId": 75, "action": "reject", "text": "Mend both.", "mends": mends }),
      ),
    )
  };

  let (status, refused) = verdict(port, mends.clone()).await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");

  let stood = read(port, 75).await;

  assert_eq!(
    (&stood["review"]["rejections"], &stood["review"]["round"], &stood["review"]["stage"]),
    (&json!(0), &json!(1), &json!(3)),
    "the refused verdict moved nothing: {stood}"
  );
  assert!(
    peers.lock().unwrap().reviews[&115]
      .iter()
      .all(|entry| entry["kind"] != json!("rejection")),
    "no step was counted for a rejection that never happened"
  );
  assert_eq!(
    tasks_of(&peers, 115),
    vec![json!("done"), json!("done"), json!("waiting")],
    "no task moved for a rejection that never happened"
  );

  scratch.run(r#"ALTER TABLE "jobs" DROP CONSTRAINT refuse_rework"#, vec![]).await;

  let (status, member) = verdict(port, mends).await;

  assert_eq!(status, 200, "{member}");

  {
    let held = peers.lock().unwrap();
    let back: Vec<&Value> =
      held.reviews[&115].iter().filter(|entry| entry["kind"] == json!("rejection")).collect();

    assert_eq!(back.len(), 2, "the verdict made again counted each step once: {:?}", held.reviews[&115]);
    assert_eq!(
      (back[0]["body"].as_str(), back[1]["body"].as_str()),
      (Some("Cut it where you were told."), Some("Run the verify test.")),
      "{back:?}"
    );
  }

  until_state(port, 75, "stopped").await;
  turn_marks::ended(agent, "run-b6");
}

// A job launched anew over an item whose first steps passed under another run begins its bundle behind that pass:
// the settled steps are not brought again, and the step that ran on under the earlier run is in the bundle now.
#[tokio::test]
async fn a_bundle_is_read_from_the_whole_record_behind_a_pass_another_run_wrote() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let agent = "relaunching-bundle-chat-agent";

  carrying(agent, "run-b7");
  running_over(
    &peers,
    116,
    "worker-l9",
    &[("Investigate", false, ""), ("Write it up", false, ""), ("Verify", true, "")],
  );
  running(&scratch, "worker-l9", 76, 116, &["Investigate", "Write it up", "Verify"]).await;

  let mut record = ran_before(116, 9, &[("The ground was read.", 1, true)]);
  record.push(passed_at(116, 9, 1));
  record.extend(ran_before(116, 76, &[("The finding is written up.", 2, true)]));
  peers.lock().unwrap().reviews.insert(116, record);
  standing_at(&scratch, 76, 3).await;

  agency_server::job_review::reported(&ground, 76, "It all holds.", None, true).await;

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let order = told["said"]["order"].as_str().unwrap_or_default();

  assert!(!order.contains("Step 1"), "the step another run settled is not brought again: {order}");
  assert!(order.contains("Step 2 (Write it up), ran on unexamined"), "{order}");
  assert!(
    order.contains("The finding is written up."),
    "the earlier run's report is read too: {order}"
  );
  assert!(order.contains("Step 3 (Verify), under examination now"), "{order}");

  turn_marks::ended(agent, "run-b7");
}

// One turn works the steps a rejection named, so its report is told once and named for those steps; which steps
// were sent back is read from the rejections written after the last pass, and of those the newest verdict's.
#[tokio::test]
async fn the_rework_report_is_told_once_and_named_for_the_steps_it_worked() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let agent = "reworking-once-chat-agent";

  carrying(agent, "run-b8");
  running_over(
    &peers,
    117,
    "worker-g9",
    &[
      ("Cut the guard", false, ""),
      ("Mend the guard", false, ""),
      ("Verify the guard", true, ""),
    ],
  );
  running(&scratch, "worker-g9", 77, 117, &["Cut the guard", "Mend the guard", "Verify the guard"]).await;

  // An earlier bundle was sent back twice and settled; this one was sent back once, at its first round.
  let mut record = sent_back_at(117, 77, &[(1, "The ground is thin.")]);
  record[0]["round"] = json!(3);
  record.push(passed_at(117, 77, 1));
  record[1]["round"] = json!(3);
  record.extend(ran_before(117, 77, &[("The guard is mended.", 2, true)]));
  record.extend(sent_back_at(117, 77, &[(2, "Mend it where you were told.")]));
  peers.lock().unwrap().reviews.insert(117, record);
  standing_at(&scratch, 77, 3).await;
  scratch.run(r#"UPDATE "jobs" SET "review_round" = 2 WHERE "id" = 77"#, vec![]).await;

  let rework = "The guard is mended where it was told, and its test runs.";
  agency_server::job_review::reported(&ground, 77, rework, None, true).await;

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let order = told["said"]["order"].as_str().unwrap_or_default();
  let sections: Vec<&str> = order.split("### Step").collect();
  let (s1, s2) = (sections[1], sections[2]);

  assert_eq!(sections.len(), 3, "the bundle is the two steps after that pass: {order}");
  assert!(sections[1].contains("2 (Mend the guard), sent back and worked again"), "{order}");
  assert!(!sections[1].contains("The guard is mended."), "its old words stand no more: {s1}");
  assert!(sections[2].contains("3 (Verify the guard), under examination now"), "{order}");
  assert!(
    sections[2].contains("This turn worked steps 2 again."),
    "the report is named for its steps: {s2}"
  );
  assert!(order.contains(rework), "the rework's words stand once: {order}");
  assert_eq!(order.matches(rework).count(), 1, "and only once: {order}");
  assert!(!order.contains("were not sent back"), "nothing of this bundle was left alone: {order}");

  turn_marks::ended(agent, "run-b8");
}

// A step sent back from behind the last pass is told with the bundle, belongs to what the next verdict settles
// and stands done again when it lets the work go.
#[tokio::test]
async fn a_step_sent_back_from_behind_the_bundle_is_told_and_settled_with_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "behind-bundle-chat-agent";

  carrying(agent, "run-b9");
  running_over(&peers, 118, "worker-h9", &[("Investigate", true, ""), ("Write it up", true, "")]);
  running(&scratch, "worker-h9", 78, 118, &["Investigate", "Write it up"]).await;

  let mut record = vec![passed_at(118, 78, 1)];
  record.extend(ran_before(118, 78, &[("The ground was read.", 1, false)]));
  record.extend(sent_back_at(118, 78, &[(1, "The finding names no ground.")]));
  peers.lock().unwrap().reviews.insert(118, record);
  standing_at(&scratch, 78, 2).await;
  scratch.run(r#"UPDATE "jobs" SET "review_round" = 2 WHERE "id" = 78"#, vec![]).await;

  agency_server::job_review::reported(&ground, 78, "The ground is named now.", None, true).await;

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let order = told["said"]["order"].as_str().unwrap_or_default();

  assert!(
    order.contains("Step 1 (Investigate), sent back and worked again"),
    "the step behind the pass is told: {order}"
  );
  assert!(order.contains("This turn worked steps 1 again."), "{order}");
  assert!(order.contains("Step 2 (Write it up), under examination now"), "{order}");

  let (status, member) = review(port, agent, 78, "pass", Some("Both steps hold.")).await;

  assert_eq!(status, 200, "{member}");

  {
    let held = peers.lock().unwrap();
    let passed = held.reviews[&118]
      .iter()
      .rev()
      .find(|entry| entry["kind"] == json!("pass"))
      .expect("a pass");

    assert_eq!(
      passed["labels"]["bundle"],
      json!("1,2"),
      "the verdict settles the sent-back step too: {passed}"
    );
  }

  until_state(port, 78, "stopped").await;

  assert_eq!(
    tasks_of(&peers, 118),
    vec![json!("done"), json!("done")],
    "no sent-back step is left standing at work"
  );

  turn_marks::ended(agent, "run-b9");
}

// A step is told with the commits between the report before it and its own: what its repository stood at when the
// earlier report was written, and where its own was. Where the earlier commit is gone from the branch, everything
// outside the main branch is told and said to be so.
#[tokio::test]
async fn a_step_is_told_with_the_commits_its_own_report_added() {
  use crate::support::git::{at, git};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let agent = "committing-bundle-chat-agent";
  let worker = "worker-n9";

  carrying(agent, "run-c0");
  running_over(
    &peers,
    119,
    worker,
    &[
      ("Cut the guard", false, worker),
      ("Mend the guard", false, worker),
      ("Verify the guard", true, worker),
    ],
  );
  running(&scratch, worker, 79, 119, &["Cut the guard", "Mend the guard", "Verify the guard"]).await;
  checkout_of(&scratch, home.path(), worker, true, false).await;

  let base = home.path().join(worker);
  let first = git(&["-C", &at(&base), "rev-parse", "--short", "HEAD"]);

  std::fs::write(base.join("note.txt"), "more\n").unwrap();
  git(&["-C", &at(&base), "add", "note.txt"]);
  git(&["-C", &at(&base), "commit", "-q", "-m", "note"]);

  let second = git(&["-C", &at(&base), "rev-parse", "--short", "HEAD"]);
  let second_full = git(&["-C", &at(&base), "rev-parse", "HEAD"]);

  let mut record = vec![reported_with(119, 79, "The guard is cut.", 1, "ffffffffffffffff")];
  record.push(reported_with(119, 79, "The guard is mended.", 2, &second_full));
  peers.lock().unwrap().reviews.insert(119, record);
  standing_at(&scratch, 79, 3).await;

  agency_server::job_review::reported(&ground, 79, "It all holds.", None, true).await;

  let told = peers.lock().unwrap().instructed().pop().expect("the orderer was told");
  let order = told["said"]["order"].as_str().unwrap_or_default();
  let sections: Vec<&str> = order.split("### Step").collect();
  let (s1, s2, s3) = (sections[1], sections[2], sections[3]);

  assert_eq!(sections.len(), 4, "{order}");
  assert!(
    !sections[1].contains("Its commits"),
    "a commit that cannot be read is told as nothing: {s1}"
  );
  assert!(
    sections[2].contains(&format!("{worker}@{first}")),
    "all of it, since its base is gone: {s2}"
  );
  assert!(sections[2].contains("its branch was rewritten"), "{s2}");
  assert!(sections[3].contains("Its commits: none."), "a step that added nothing says so: {s3}");
  assert!(!sections[3].contains(&format!("{worker}@{second}")), "{s3}");

  turn_marks::ended(agent, "run-c0");
}

// The job service reads an entry's labels as metadata of strings and refuses a body whose value is anything else,
// so a report entry holds the commit of each checkout the job holds under that repository's own key, and a verdict
// lets its bundle go numbered in one string. An entry that was refused leaves the move it records with no record at
// all, which is what the bundle and the count of sendings back are read from (docs/job-review.md, 「The record」).
#[tokio::test]
async fn the_record_holds_every_label_as_one_string() {
  use crate::support::git::{at, git};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, peers, _vars) = ground_on_peers(&scratch, home.path()).await;
  let port = front(ground.clone()).await;
  let agent = "labelling-bundle-chat-agent";
  let worker = "worker-q7";

  carrying(agent, "run-c3");
  running_over(
    &peers,
    121,
    worker,
    &[("Cut the guard", true, worker), ("Verify the guard", true, worker)],
  );
  running(&scratch, worker, 82, 121, &["Cut the guard", "Verify the guard"]).await;
  checkout_of(&scratch, home.path(), worker, true, false).await;
  let head = git(&["-C", &at(&home.path().join(worker)), "rev-parse", "HEAD"]);

  agency_server::job_review::reported(&ground, 82, "The guard is cut to size.", None, true).await;

  let told = {
    let held = peers.lock().unwrap();

    held.reviews[&121]
      .iter()
      .rev()
      .find(|entry| entry["kind"] == json!("report"))
      .expect("the report stands on the record")
      .clone()
  };

  assert_eq!(told["labels"][format!("head.{worker}")], head, "its commit under its own key: {told}");

  let (status, member) = review(port, agent, 82, "pass", Some("The step holds.")).await;

  assert_eq!(status, 200, "{member}");

  let passed = {
    let held = peers.lock().unwrap();

    held.reviews[&121]
      .iter()
      .rev()
      .find(|entry| entry["kind"] == json!("pass"))
      .expect("the pass stands on the record")
      .clone()
  };

  assert_eq!(
    passed["labels"]["bundle"],
    json!("1"),
    "the steps one verdict let go, in one string: {passed}"
  );

  until_state(port, 82, "stopped").await;
  turn_marks::ended(agent, "run-c3");
}

// One entry of the item's review: a pass that settled a step, and a report written where the job's checkouts stood.
fn passed_at(item: i64, job: i64, stage: i64) -> Value {
  json!({
    "id": 0,
    "itemId": item,
    "kind": "pass",
    "body": "Whole.",
    "actorName": "supervisor",
    "ref": format!("job:{job}"),
    "stage": stage,
    "round": 1,
    "labels": json!({ "check": "promises" }),
  })
}

fn reported_with(item: i64, job: i64, words: &str, stage: i64, head: &str) -> Value {
  json!({
    "id": 0,
    "itemId": item,
    "kind": "report",
    "body": words,
    "actorName": "worker",
    "ref": format!("job:{job}"),
    "stage": stage,
    "round": 1,
    "labels": json!({ "head.worker-n9": head }),
  })
}

// The states the item's work order holds for its steps, in order.
fn tasks_of(peers: &Peers, item: i64) -> Vec<Value> {
  peers
    .lock()
    .unwrap()
    .tasks
    .get(&item)
    .cloned()
    .unwrap_or_default()
    .iter()
    .map(|task| task["state"].clone())
    .collect()
}

// One head, made in one place, opens every word agency hands out, and no text under it says the item's number or
// numbers the step again. The head's own pieces are the only texts that carry them, beside the sentences a refusal
// answers a caller with, which stand alone with no head above them
// (docs/job-review.md, 「The head every word opens with」).
#[test]
fn no_text_of_the_review_repeats_the_head_it_opens_with() {
  let said =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/policy/job-review.toml")).unwrap();
  let texts: Vec<&str> = said.lines().filter(|line| line.contains(" = \"")).collect();
  const ONCE: &[&str] = &[
    "turn_head",
    "turn_head_untitled",
    "stage_one",
    "stage_of",
    "stage_final",
    "work_order_unread",
    "work_order_wait",
    "plan_open",
    "unheld_pass",
    "agent_unnamed",
    "no_candidate",
    "no_candidate_untaken",
  ];

  assert!(texts.len() > 40, "the policy's texts were read: {}", texts.len());

  for line in texts {
    let (key, text) = line.split_once(" = \"").expect("a key and its text");
    let key = key.trim();

    if ONCE.contains(&key) {
      continue;
    }

    for marker in ["#{item}", "Item #", "item #", "of {stages}"] {
      assert!(!text.contains(marker), "`{key}` says the head's `{marker}` again: {text}");
    }
  }
}

// The head names the item by its number and what its work is to reach, and where the work stands; with
// no goal to read it names the number alone, and a job of one stage is at its one stage.
#[test]
fn the_head_names_the_item_and_where_the_work_stands() {
  let fills = [
    ("item", "4541"),
    ("goal", "The road reads nothing again."),
    ("stage", "stage 3 of 11 (Verify the guard)"),
  ];

  let head = policy::fill_marks(
    &policy::job_review::JOB_REVIEW.turn_head,
    &fills.iter().map(|(name, value)| (*name, *value)).collect::<Vec<_>>(),
  );

  assert_eq!(head, "Item #4541 (The road reads nothing again.), stage 3 of 11 (Verify the guard).");

  let stands = policy::fill_marks(
    &policy::job_review::JOB_REVIEW.turn_head_untitled,
    &[("item", "4541"), ("stage", &policy::job_review::JOB_REVIEW.stage_one)],
  );

  assert_eq!(stands, "Item #4541, its one stage.");
}
