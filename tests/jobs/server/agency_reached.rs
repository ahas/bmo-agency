//! What a pipeline standing apart reads and asks of agency over its routes (docs/api.md, 「executions」, 「turn
//! marks and asides」 and 「turn waits」) answers as the pipeline reads it in agency's own process.

use std::sync::Arc;
use std::time::Duration;

use agency_jobs::agency::{self, RunStops, TurnWaits};
use agency_server::door::aside;
use agency_server::door::turn::AsideOutcome;
use agency_server::places::Ground;
use agency_server::turn_marks::{self, Mark};
use agency_server::turn_waits::{self, HOLDING_COMMAND, HOLDING_WORK, RestRun};
use bmo_agency_client::AgencyClient;
use serde_json::json;

use crate::support::access::{self, TOKEN};
use crate::support::scratch::Scratch;

// An agency served on the scratch store, and the client a pipeline apart reaches it with.
async fn served(scratch: &Scratch, home: &std::path::Path) -> (Arc<Ground>, AgencyClient) {
  let (ground, _stub) = access::ground(scratch, home).await;
  let port = access::front(ground.clone()).await;

  (ground, AgencyClient::new(&format!("http://127.0.0.1:{port}"), TOKEN).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_stopped_over_the_routes_stands_cancelled() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (_ground, client) = served(&scratch, home.path()).await;

  RunStops::Over(client)
    .cancel("job-stopped-apart")
    .await
    .expect("agency cancels the run");

  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "settings" WHERE "key" = 'execution_cancel:job-stopped-apart'"#,
        vec![],
      )
      .await,
    1
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_s_mark_reads_over_the_routes_as_agency_holds_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (_ground, client) = served(&scratch, home.path()).await;
  let mark = Mark {
    chat_id: -100,
    privileged: true,
    answers: vec![7, 9],
  };

  turn_marks::carrying("marked-apart", "chat:-100:1", mark.clone());

  let read =
    async |agent: &str| agency::mark_over(&client, agent, None).await.map_err(|refused| refused.error);

  assert_eq!(read("marked-apart").await, Ok(Some(mark)));
  assert_eq!(read("unmarked-apart").await, Ok(None), "an agent carrying no turn has no mark");
  assert_eq!(read("").await, Ok(None), "no turn is an unnamed agent's");

  turn_marks::ended("marked-apart", "chat:-100:1");
}

#[tokio::test(flavor = "multi_thread")]
async fn words_offered_over_the_routes_are_answered_by_the_run_s_door() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (_ground, client) = served(&scratch, home.path()).await;
  let run = "job-hearing-apart";

  assert_eq!(agency::offer_over(&client, run, "unheard").await, None, "no door listens yet");

  let listening = aside::listen(run);
  let offering = tokio::spawn(async move { agency::offer_over(&client, run, "one more thing").await });
  let offered = tokio::time::timeout(Duration::from_secs(20), async {
    loop {
      if let Some(offered) = listening.take() {
        return offered;
      }

      tokio::time::sleep(Duration::from_millis(10)).await;
    }
  })
  .await
  .expect("the words reach the door");

  assert_eq!(offered.words, "one more thing");
  listening.said(offered, AsideOutcome::Waiting);
  assert_eq!(offering.await.unwrap(), Some(AsideOutcome::Waiting));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_turn_waits_read_over_the_routes_as_this_process_reads_them() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (_ground, client) = served(&scratch, home.path()).await;
  let (resting, in_command) = ("job-resting-apart", "job-commanding-apart");

  turn_waits::park(resting, true);
  turn_waits::note_rests(
    resting,
    vec![RestRun {
      task: "t1".to_owned(),
      command: "bmo check".to_owned(),
      description: None,
      at: 1_000,
    }],
  );
  turn_waits::read_calls(
    in_command,
    &[json!({
      "type": "assistant",
      "timestamp": "2026-01-01T00:00:00Z",
      "message": {
        "content": [
          { "type": "tool_use", "id": "call", "name": "Bash", "input": { "command": "bmo check" } }
        ]
      }
    })],
    0,
  );

  let over = agency::waits_over(&client).await.expect("agency answers its waits");
  let here = TurnWaits::here();

  for run in [resting, in_command] {
    assert_eq!(over.run(run), here.run(run));
    assert!(over.run(run).is_some());
  }

  assert_eq!(over.holding(resting), Some(HOLDING_WORK));
  assert_eq!(over.holding(in_command), Some(HOLDING_COMMAND));
  assert!(over.parked().contains(resting) && !over.parked().contains(in_command));
  assert!(over.in_command().contains(in_command) && !over.in_command().contains(resting));
  assert_eq!(over.holding("job-unread-apart"), None);

  turn_waits::released(resting);
  turn_waits::released(in_command);
}
