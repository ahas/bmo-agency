//! Deployments that ended without going live (docs/agent-control.md, 「A deployment that did not go live is
//! told」): a progress record read as its run's judgement; a failed run told once, to the orderer of each waiting
//! item whose commit it holds, one instruction a room, and to the owner's private room where it carries none; a
//! first pass telling nothing of what had already ended; a run whose record a later run wrote over judged by its
//! unit's journal once its unit has ended; and a run the deploy queue's flush started that went live told to the
//! rooms of the items it carries.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use agency_server::queue::settings;
use agency_server::watches::deploy_failures::{
  Failure, Judgement, Root, STATE_KEY, State, Units, event_line, from_event, judged, last_said, watched,
};
use policy::job_notices::JOB_NOTICES;
use serde_json::{Value, json};

use crate::support::peers::{Peers, item, stand};
use crate::support::scratch::Scratch;

/// Units as a test sets them: those still running, the `deploy-failed` payload each one's journal holds, and the
/// lines each one's journal ends with.
#[derive(Default)]
struct StandIn {
  running: Mutex<BTreeSet<String>>,
  failed: BTreeMap<String, Value>,
  lines: Vec<String>,
}

impl Units for StandIn {
  async fn active(&self, unit: &str) -> Option<bool> {
    Some(self.running.lock().unwrap().contains(unit))
  }

  async fn failed_event(&self, unit: &str) -> Option<Value> {
    self.failed.get(unit).cloned()
  }

  async fn last_lines(&self, _unit: &str, count: usize) -> Vec<String> {
    self.lines.iter().take(count).cloned().collect()
  }
}

fn git(path: &Path, args: &[&str]) -> String {
  let done = Command::new("git")
    .arg("-C")
    .arg(path)
    .args(args)
    .env("GIT_AUTHOR_NAME", "tester")
    .env("GIT_AUTHOR_EMAIL", "tester@example.com")
    .env("GIT_COMMITTER_NAME", "tester")
    .env("GIT_COMMITTER_EMAIL", "tester@example.com")
    .output()
    .unwrap();

  assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));

  String::from_utf8_lossy(&done.stdout).trim().to_owned()
}

/// A checkout holding two commits, the first a close handed over and the second the batch's head.
fn checkout(path: &Path) -> (String, String) {
  git(path, &["init", "-q", "-b", "main"]);
  git(path, &["commit", "-q", "--allow-empty", "-m", "the mend"]);

  let handed = git(path, &["rev-parse", "HEAD"]);

  git(path, &["commit", "-q", "--allow-empty", "-m", "the batch's head"]);

  (handed, git(path, &["rev-parse", "HEAD"]))
}

fn record(unit: &str, commit: &str, ending: Value) -> Value {
  json!({
    "unit": unit, "pid": 1, "commit": commit, "repository": "web", "startedAt": 1,
    "plan": ["check", "backup"], "stages": [{ "stage": "check", "at": 2 }], "ahead": [], "running": null,
    "rolledBack": false, "refused": false, "ending": ending,
  })
}

fn write(root: &Path, record: &Value) {
  std::fs::write(root.join("deploy-progress.json"), record.to_string()).unwrap();
}

fn waiting(id: i64, room: &str, commit: &str) -> Value {
  item(
    id,
    "leased",
    json!({
      "scope": room,
      "closeRecord": [{ "repository": null, "phase": "waiting-batch", "commit": commit }],
    }),
  )
}

fn order(instruction: &Value) -> &str {
  instruction["said"]["order"].as_str().unwrap()
}

#[test]
fn a_progress_record_is_judged_by_its_outcome_and_a_journal_line_by_its_event() {
  let failed = judged(
    &record("u", "abc", json!({ "outcome": "stopped", "why": "the gate failed" })),
    "web",
    true,
  );

  assert_eq!(
    failed,
    Judgement::Failed(Failure {
      repository: "web".to_owned(),
      commit: "abc".to_owned(),
      unit: "u".to_owned(),
      outcome: "stopped".to_owned(),
      stage: Some("check".to_owned()),
      reason: Some("the gate failed".to_owned()),
    })
  );
  assert_eq!(judged(&record("u", "abc", json!({ "outcome": "live" })), "web", true), Judgement::Live);

  let mut refused = record("u", "abc", json!({ "outcome": "stopped" }));

  refused["refused"] = json!(true);
  assert_eq!(judged(&refused, "web", true), Judgement::Refused, "a refusal broke nothing");
  assert_eq!(judged(&record("u", "abc", Value::Null), "web", false), Judgement::Running);

  let Judgement::Failed(cut) = judged(&record("u", "abc", Value::Null), "web", true) else {
    panic!("a unit ended with no outcome written is cut off");
  };

  assert_eq!(cut.outcome, JOB_NOTICES.deploy_cut_off);

  let line = r#"event: deploy-failed {"repository":"web","commit":"abc","detail":{"commit":"abc","stage":"restart","reason":"no answer","rolled_back":true,"journal":"j"}}"#;
  let (name, payload) = event_line(line).unwrap();
  let told = from_event(&payload, "u", "fallback");

  assert_eq!(name, "deploy-failed");
  assert_eq!((told.outcome.as_str(), told.stage.as_deref()), ("rolled-back", Some("restart")));
  assert_eq!(event_line("deploying abc: a subject"), None);

  let said = format!("gate: a\ngate: b\nnothing went live\n{line}\n");

  assert_eq!(last_said(&said, 2), ["gate: b", "nothing went live"], "the event line is left out");
}

#[tokio::test]
async fn a_failed_deployment_is_told_once_to_each_room_of_the_items_it_carries() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let (peers, vars) = stand().await;
  let place = tempfile::tempdir().unwrap();
  let (handed, head) = checkout(place.path());
  let roots = [Root {
    path: place.path().to_path_buf(),
    checkout: place.path().to_path_buf(),
    repository: "web".to_owned(),
  }];
  let units = StandIn {
    lines: vec!["static check: cargo format FAILED".to_owned()],
    ..StandIn::default()
  };

  {
    let mut held = peers.lock().unwrap();

    held.items.insert(71, waiting(71, "-700", &handed));
    held.items.insert(72, waiting(72, "-800", &head));
    // A commit of another repository, which this checkout does not hold.
    held.items.insert(73, waiting(73, "-700", "0123456789abcdef0123456789abcdef01234567"));
    // Work closed in two repositories: its pair of this repository is read, whatever the summing pair names.
    held.items.insert(
      74,
      item(
        74,
        "leased",
        json!({ "scope": "-700", "closeRecord": [
          { "repository": "drive", "phase": "waiting-batch", "commit": "0123456789abcdef0123456789abcdef01234567" },
          { "repository": "web", "phase": "waiting-batch", "commit": handed },
        ] }),
      ),
    );
    // Another repository's pair, whatever commit it names, is no commit of this repository's.
    held.items.insert(
      75,
      item(
        75,
        "leased",
        json!({ "scope": "-700", "closeRecord": [{ "repository": "drive", "phase": "waiting-batch", "commit": handed }] }),
      ),
    );
  }

  // The first pass tells nothing of a run that had already ended.
  write(
    place.path(),
    &record("bmo-deploy-1", &head, json!({ "outcome": "failed", "why": "old" })),
  );
  watched(db, &vars, &roots, &units).await.unwrap();
  assert!(peers.lock().unwrap().instructed().is_empty());

  units.running.lock().unwrap().insert("bmo-deploy-2".to_owned());
  write(place.path(), &record("bmo-deploy-2", &head, Value::Null));
  watched(db, &vars, &roots, &units).await.unwrap();
  let started = told_as(&peers, "deploy-started:");

  assert_eq!(
    started.len(),
    2,
    "a run first seen running is told as started, once a room: {started:#?}"
  );
  assert_eq!(started[0]["kind"], "deploy-started:bmo-deploy-2");
  watched(db, &vars, &roots, &units).await.unwrap();
  assert_eq!(told_as(&peers, "deploy-started:").len(), 2, "and not again while it runs");

  units.running.lock().unwrap().clear();
  write(
    place.path(),
    &record("bmo-deploy-2", &head, json!({ "outcome": "stopped", "why": "the gate failed" })),
  );
  watched(db, &vars, &roots, &units).await.unwrap();
  watched(db, &vars, &roots, &units).await.unwrap();

  let told = told_as(&peers, "deploy-failed:");
  let rooms: Vec<Value> = told.iter().map(|told| told["room"].clone()).collect();

  assert_eq!(rooms, [json!(-800), json!(-700)], "one instruction a room, once: {told:#?}");
  assert_eq!(told[1]["kind"], "deploy-failed:bmo-deploy-2");
  assert_eq!(told[1]["events"], json!(["deploy-failed:#71", "deploy-failed:#74"]));

  let said = order(&told[1]);

  for part in [
    "web",
    &head[..12],
    "bmo-deploy-2",
    "stopped",
    "check",
    "the gate failed",
    "#71 (item 71)",
  ] {
    assert!(said.contains(part), "{part} in {said}");
  }

  assert!(said.contains("static check: cargo format FAILED"), "the journal's last lines: {said}");
  assert!(!said.contains("#73"), "an item of another repository: {said}");
  assert!(!said.contains("#75"), "an item waiting on another repository alone: {said}");
}

// The instructions told so far whose kind opens on `kind`.
fn told_as(peers: &Peers, kind: &str) -> Vec<Value> {
  let told = peers.lock().unwrap().instructed();

  told
    .into_iter()
    .filter(|told| told["kind"].as_str().is_some_and(|said| said.starts_with(kind)))
    .collect()
}

#[tokio::test]
async fn a_run_whose_record_was_written_over_is_told_from_its_journal_in_the_owners_room() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let (peers, vars) = stand().await;
  let place = tempfile::tempdir().unwrap();
  let roots = [Root {
    path: place.path().to_path_buf(),
    checkout: place.path().to_path_buf(),
    repository: "web".to_owned(),
  }];
  let failed = json!({ "repository": "web", "commit": "feedface",
    "detail": { "commit": "feedface", "stage": "check", "reason": "the gate failed", "rolled_back": false } });
  let units = StandIn {
    failed: [("bmo-deploy-5".to_owned(), failed)].into(),
    ..StandIn::default()
  };

  units
    .running
    .lock()
    .unwrap()
    .extend(["bmo-deploy-5".to_owned(), "bmo-deploy-6".to_owned()]);
  settings::set(db, STATE_KEY, "{}").await.unwrap();
  write(place.path(), &record("bmo-deploy-5", "feedface", Value::Null));
  watched(db, &vars, &roots, &units).await.unwrap();

  // A second run of the repository writes over the record while the first still runs, which then fails.
  write(place.path(), &record("bmo-deploy-6", "feedface", Value::Null));
  watched(db, &vars, &roots, &units).await.unwrap();
  units.running.lock().unwrap().remove("bmo-deploy-5");
  watched(db, &vars, &roots, &units).await.unwrap();
  watched(db, &vars, &roots, &units).await.unwrap();

  assert_eq!(told_as(&peers, "deploy-started:").len(), 2, "each run told as started");

  let told = told_as(&peers, "deploy-failed");

  assert_eq!(told.len(), 1, "{told:#?}");
  assert_eq!(told[0]["room"], Value::Null, "carrying no item, it goes to the owner's private room");
  assert_eq!(told[0]["events"], json!(["deploy-failed"]));
  assert!(order(&told[0]).contains(&JOB_NOTICES.deploy_failed_no_items), "{}", order(&told[0]));

  let kept: State = serde_json::from_str(&settings::get(db, STATE_KEY).await.unwrap().unwrap()).unwrap();

  assert_eq!(kept.running.keys().collect::<Vec<_>>(), ["bmo-deploy-6"], "the second still runs");
}

#[tokio::test]
async fn a_run_that_went_live_is_told_to_the_rooms_of_the_items_it_carries_the_flush_s_said_as_its() {
  use agency_server::watches::deploy_flush::why;

  let scratch = Scratch::new().await;
  let db = scratch.db();
  let (peers, vars) = stand().await;
  let place = tempfile::tempdir().unwrap();
  let (handed, head) = checkout(place.path());
  let roots = [Root {
    path: place.path().to_path_buf(),
    checkout: place.path().to_path_buf(),
    repository: "web".to_owned(),
  }];
  let units = StandIn::default();
  let deployed = |message: &str| {
    std::fs::write(
      place.path().join("deployed.json"),
      json!({ "commit": head, "message": message }).to_string(),
    )
    .unwrap();
  };

  settings::set(db, STATE_KEY, "{}").await.unwrap();
  peers.lock().unwrap().items.insert(71, waiting(71, "-700", &handed));
  peers.lock().unwrap().items.insert(72, waiting(72, "-800", &head));

  deployed("Batch deploy of web main: #71, #72");
  write(place.path(), &record("bmo-deploy-7", &head, json!({ "outcome": "live" })));
  watched(db, &vars, &roots, &units).await.unwrap();

  let own = told_as(&peers, "deploy-live:");

  assert_eq!(own.len(), 2, "a supervisor's own deployment is told live too: {own:#?}");
  assert!(!order(&own[0]).contains(&JOB_NOTICES.deploy_by_flush), "{}", order(&own[0]));

  deployed(&why(&[71, 72]));
  write(place.path(), &record("bmo-deploy-8", &head, json!({ "outcome": "live" })));
  watched(db, &vars, &roots, &units).await.unwrap();

  let told: Vec<Value> = told_as(&peers, "deploy-live:bmo-deploy-8");
  let rooms: Vec<Value> = told.iter().map(|told| told["room"].clone()).collect();

  assert_eq!(rooms, [json!(-800), json!(-700)], "one instruction a room: {told:#?}");
  assert_eq!(told[1]["events"], json!(["deploy-live:#71"]));
  assert!(order(&told[1]).contains(&JOB_NOTICES.deploy_by_flush), "{}", order(&told[1]));

  watched(db, &vars, &roots, &units).await.unwrap();
  assert_eq!(told_as(&peers, "deploy-live:").len(), 4, "a run is judged once");
}

// "A run whose record names the live commit as `containedIn` laid nothing down ... told under the same event ... but
// never as having gone live"
#[tokio::test]
async fn a_run_that_laid_nothing_down_is_told_so_with_the_commit_live_and_the_way_back() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let (peers, vars) = stand().await;
  let place = tempfile::tempdir().unwrap();
  let (handed, head) = checkout(place.path());
  let roots = [Root {
    path: place.path().to_path_buf(),
    checkout: place.path().to_path_buf(),
    repository: "web".to_owned(),
  }];
  let mut unchanged =
    record("bmo-deploy-9", &handed, json!({ "outcome": "live", "why": "nothing was laid down" }));

  unchanged["containedIn"] = json!(head);
  settings::set(db, STATE_KEY, "{}").await.unwrap();
  peers.lock().unwrap().items.insert(71, waiting(71, "-700", &handed));
  write(place.path(), &unchanged);
  watched(db, &vars, &roots, &StandIn::default()).await.unwrap();

  let told = told_as(&peers, "deploy-live:bmo-deploy-9");
  // The notice's own sentence, before the next step every notice of its event carries.
  let said = order(&told[0]).lines().next().unwrap();

  assert_eq!(told.len(), 1, "{told:#?}");
  assert_eq!(
    told[0]["events"],
    json!(["deploy-live:#71"]),
    "the items it carries close as for a live one"
  );
  assert!(said.contains("laid nothing down") && !said.contains("went live"), "{said}");
  assert!(said.contains(&head[..12]) && said.contains(&handed[..12]), "{said}");
  assert!(
    said.contains("nothing was changed") && said.contains("testbed/deploy_rollback"),
    "{said}"
  );
  assert!(told[0]["summary"].as_str().unwrap().contains("unchanged"), "{}", told[0]["summary"]);
}
