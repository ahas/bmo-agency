//! What each run waits on, asked of the front by a caller outside its process.

use std::collections::BTreeMap;

use bmo_agency_client::{
  AgencyClient, RunWait, RunWaitAnswer, RunWaitCommand, RunWaitCommands, RunWaitLog, RunWaitRest,
};
use serde_json::json;

use agency_server::run_waits::{self, LogFacts, RestRun};

use crate::support::access::{self, TOKEN};
use crate::support::scratch::Scratch;

#[tokio::test(flavor = "multi_thread")]
async fn each_run_something_waits_for_is_told_whole_with_what_it_waits_on() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = access::ground(&scratch, home.path()).await;
  let port = access::front(ground).await;
  let client = AgencyClient::new(&format!("http://127.0.0.1:{port}"), TOKEN).unwrap();
  let (resting, standing) = ("waits-over-http-resting", "waits-over-http-command");
  let at = chrono::DateTime::from_timestamp_millis(1_000).unwrap().to_rfc3339();

  run_waits::park(resting, true);
  run_waits::note_rests(
    resting,
    vec![RestRun {
      task: "t1".into(),
      command: "make all".into(),
      description: Some("the build".into()),
      at: 500,
    }],
  );
  run_waits::note_logs(
    resting,
    BTreeMap::from([(
      "t1".to_owned(),
      LogFacts {
        wrote_at: 700,
        passed: Some(3),
        failed: None,
      },
    )]),
  );
  run_waits::note_answer(resting, 91, 800);
  run_waits::read_calls(
    standing,
    &[json!({
      "type": "assistant",
      "timestamp": at,
      "message": {
        "content": [ { "type": "tool_use", "id": "a-call", "name": "Bash", "input": { "command": "make" } } ]
      }
    })],
    0,
  );

  let told: BTreeMap<String, RunWait> = client
    .list_run_waits()
    .await
    .unwrap()
    .items
    .into_iter()
    .map(|wait| (wait.run.clone(), wait))
    .collect();

  assert_eq!(
    told[resting],
    RunWait {
      run: resting.into(),
      holding: Some("work".into()),
      parked: true,
      in_command: false,
      resting_since: run_waits::resting_since(resting),
      answer: Some(RunWaitAnswer {
        question: 91,
        since: 800
      }),
      logs: BTreeMap::from([(
        "t1".to_owned(),
        RunWaitLog {
          wrote_at: 700,
          passed: Some(3),
          failed: None
        }
      )]),
      rests: vec![RunWaitRest {
        task: "t1".into(),
        command: "make all".into(),
        description: Some("the build".into()),
        at: 500,
      }],
      command_run: None,
      background: vec![],
    }
  );
  assert_eq!(
    told[standing],
    RunWait {
      run: standing.into(),
      holding: Some("command".into()),
      parked: false,
      in_command: true,
      resting_since: None,
      answer: None,
      logs: BTreeMap::new(),
      rests: vec![],
      command_run: Some(RunWaitCommands {
        since: 1_000,
        commands: vec![RunWaitCommand {
          command: "make".into(),
          description: None,
          at: 1_000
        }],
      }),
      background: vec![],
    }
  );

  run_waits::released(resting);
  run_waits::released(standing);

  let left = client.list_run_waits().await.unwrap().items;

  assert!(left.iter().all(|wait| wait.run != resting && wait.run != standing), "{left:?}");
}

#[test]
fn a_shell_left_in_the_background_is_told_until_its_end_is_noticed() {
  let run = "waits-background-shell";
  let at = chrono::DateTime::from_timestamp_millis(2_000).unwrap().to_rfc3339();
  let mut records = vec![
    json!({ "type": "assistant", "timestamp": at, "message": { "content": [
      { "type": "tool_use", "id": "bg", "name": "Bash",
        "input": { "command": "bmo check", "run_in_background": true } } ] } }),
    json!({ "type": "user", "message": { "content": [
      { "type": "tool_result", "tool_use_id": "bg",
        "content": "Command running in background with ID: bshell1" } ] } }),
  ];

  run_waits::read_calls(run, &records, 0);

  let told = run_waits::snapshot()
    .into_iter()
    .find(|wait| wait.run == run)
    .expect("a run with a shell alone");

  assert_eq!(told.holding, None);
  assert_eq!(
    told.background,
    [RunWaitRest {
      task: "bshell1".into(),
      command: "bmo check".into(),
      description: None,
      at: 2_000
    }]
  );

  records.push(json!({ "type": "user", "message": { "content":
    "<task-notification><task-id>bshell1</task-id><status>completed</status></task-notification>" } }));
  run_waits::read_calls(run, &records, 0);

  assert!(run_waits::snapshot().iter().all(|wait| wait.run != run));
}

#[test]
fn a_shell_whose_record_names_no_moment_is_told_from_when_it_was_first_read() {
  let run = "waits-untimed-shell";
  let records = [
    json!({ "type": "assistant", "message": { "content": [
      { "type": "tool_use", "id": "bg", "name": "Bash", "input": { "command": "bmo check" } } ] } }),
    json!({ "type": "user", "message": { "content": [
      { "type": "tool_result", "tool_use_id": "bg",
        "content": "Command running in background with ID: bshell2" } ] } }),
  ];
  let read = || {
    run_waits::read_calls(run, &records, 0);
    run_waits::background(run)[0].at
  };
  let first = read();
  let now = || chrono::Utc::now().timestamp_millis();
  let bound = std::time::Instant::now() + std::time::Duration::from_secs(5);

  // The second reading has to fall on a later millisecond to tell a kept moment from a new one.
  while now() <= first {
    assert!(std::time::Instant::now() < bound, "the clock stands still at {first}");
    std::hint::spin_loop();
  }

  let second = read();

  run_waits::released(run);

  assert!(first > 0);
  assert_eq!(second, first);
}
