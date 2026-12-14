//! What each run's turn waits on, asked of the front by a caller outside its process.

use std::collections::BTreeMap;

use bmo_agency_client::{
  AgencyClient, TurnWait, TurnWaitAnswer, TurnWaitCommand, TurnWaitCommands, TurnWaitLog, TurnWaitRest,
};
use serde_json::json;

use agency_server::turn_waits::{self, LogFacts, RestRun};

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

  turn_waits::park(resting, true);
  turn_waits::note_rests(
    resting,
    vec![RestRun {
      task: "t1".into(),
      command: "make all".into(),
      description: Some("the build".into()),
      at: 500,
    }],
  );
  turn_waits::note_logs(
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
  turn_waits::note_answer(resting, 91, 800);
  turn_waits::read_calls(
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

  let told: BTreeMap<String, TurnWait> = client
    .list_turn_waits()
    .await
    .unwrap()
    .items
    .into_iter()
    .map(|wait| (wait.run.clone(), wait))
    .collect();

  assert_eq!(
    told[resting],
    TurnWait {
      run: resting.into(),
      holding: Some("work".into()),
      parked: true,
      in_command: false,
      resting_since: turn_waits::resting_since(resting),
      answer: Some(TurnWaitAnswer {
        question: 91,
        since: 800
      }),
      logs: BTreeMap::from([(
        "t1".to_owned(),
        TurnWaitLog {
          wrote_at: 700,
          passed: Some(3),
          failed: None
        }
      )]),
      rests: vec![TurnWaitRest {
        task: "t1".into(),
        command: "make all".into(),
        description: Some("the build".into()),
        at: 500,
      }],
      command_turn: None,
    }
  );
  assert_eq!(
    told[standing],
    TurnWait {
      run: standing.into(),
      holding: Some("command".into()),
      parked: false,
      in_command: true,
      resting_since: None,
      answer: None,
      logs: BTreeMap::new(),
      rests: vec![],
      command_turn: Some(TurnWaitCommands {
        since: 1_000,
        commands: vec![TurnWaitCommand {
          command: "make".into(),
          description: None,
          at: 1_000
        }],
      }),
    }
  );

  turn_waits::released(resting);
  turn_waits::released(standing);

  let left = client.list_turn_waits().await.unwrap().items;

  assert!(left.iter().all(|wait| wait.run != resting && wait.run != standing), "{left:?}");
}
