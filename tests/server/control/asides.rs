//! Words offered to a run's working send by a caller outside the front's process, answered by what the run's door
//! made of them.

use std::time::Duration;

use bmo_agency_client::{AgencyClient, AsideAsk, AsideSaid, ClientFailure};

use agency_server::door::aside;
use agency_server::door::resident::AsideOutcome;

use crate::support::access::{self, TOKEN};
use crate::support::scratch::Scratch;

#[tokio::test(flavor = "multi_thread")]
async fn words_offered_over_http_are_answered_by_the_door_that_took_them() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = access::ground(&scratch, home.path()).await;
  let port = access::front(ground).await;
  let client = AgencyClient::new(&format!("http://127.0.0.1:{port}"), TOKEN).unwrap();
  let asked = AsideAsk {
    run: "aside-over-http".to_owned(),
    words: "one more thing".to_owned(),
  };

  // No door listens yet, so the words go nowhere.
  match client.create_asides(&asked).await {
    Err(ClientFailure::Answered {
      status,
      answer: Some(body),
    }) => assert_eq!((status, body.code.as_str()), (409, "not-listening")),
    other => panic!("a refusal was due: {other:?}"),
  }

  let listening = aside::listen(&asked.run);

  for (outcome, said) in [
    (AsideOutcome::Delivered, AsideSaid::Delivered),
    (AsideOutcome::Waiting, AsideSaid::Waiting),
    (AsideOutcome::Refused, AsideSaid::Refused),
  ] {
    let answered = tokio::spawn({
      let (client, asked) = (client.clone(), asked.clone());

      async move { client.create_asides(&asked).await }
    });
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

    assert_eq!(offered.words, asked.words);
    listening.said(offered, outcome);
    assert_eq!(answered.await.unwrap().unwrap().said, said);
  }
}
