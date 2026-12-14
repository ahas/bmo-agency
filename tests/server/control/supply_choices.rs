//! A supply choice told by a keeper outside the front's process stands as the one its launch reads.

use bmo_agency_client::AgencyClient;

use agency_server::supply::{Chosen, Source, chosen_for, job_key};

use crate::support::access::{self, TOKEN};
use crate::support::scratch::Scratch;

#[tokio::test(flavor = "multi_thread")]
async fn a_choice_told_over_http_is_the_one_the_front_s_process_reads() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = access::ground(&scratch, home.path()).await;
  let port = access::front(ground.clone()).await;
  let client = AgencyClient::new(&format!("http://127.0.0.1:{port}"), TOKEN).unwrap();
  let chosen = Chosen {
    run: job_key(41),
    account: Some(7),
    provider: "claude-code".to_owned(),
    model: "model-a".to_owned(),
    source: Source::Organisation {
      unit: 3,
      reservation: 11,
    },
    order: vec!["organisation".to_owned()],
    units: vec![3],
    step: 2,
    key: Some(5),
  };

  client
    .put_supply_choice(&job_key(41), &(&chosen).into())
    .await
    .expect("agency takes the choice");

  assert_eq!(chosen_for(&ground.roots.data, &job_key(41)), Some(chosen));
}
