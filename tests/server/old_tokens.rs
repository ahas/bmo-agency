//! The units agency calls under its own key while the deployment's units go live one after another
//! (docs/api.md, 「Calls agency makes」): a unit still on its old release refuses the key 401 or 403, and the call is
//! made once more under the old token the deployment names for it. Each distinct path to a unit is run against a
//! stand-in that writes down the bearer of every request: the receiver's notices and handoffs, the job service's
//! reads, lease holds and filings, and the arbiter's master. The published clients of the node service, the brain and
//! the gate stand in `peers`.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use agency_server::control::item_filings::filing_credential;
use agency_server::control::registry::card_master;
use agency_server::handoff::{Asking, Cause, Handed, ask, tell};
use agency_server::job_leases::hold_launch;
use agency_server::outbox::Receiver;
use agency_server::queue::orderer::JobService;
use agency_server::watches::pull_requests::{Delivered, PullRequest, act};
use harness_machine::card_master::{Master, MasterAddress};
use serde_json::json;

use crate::support::bearers::{Callee, KEY, OLD, carrying, data_root_with_key};

// The settings of a deployment whose receiver and job service stand at `address`, naming the old token for each
// beside the key of the data root.
fn settings(address: &str, root: &Path, old: bool) -> BTreeMap<String, String> {
  let mut vars = BTreeMap::from([
    ("BMO_RECEIVER_URL".to_owned(), address.to_owned()),
    ("BMO_JOB_URL".to_owned(), address.to_owned()),
    ("BMO_DATA_DIR".to_owned(), root.to_string_lossy().into_owned()),
  ]);

  if old {
    vars.insert("BMO_RECEIVER_TOKEN".to_owned(), OLD.to_owned());
    vars.insert("BMO_JOB_TOKEN".to_owned(), OLD.to_owned());
  }

  vars
}

fn asking() -> Asking<'static> {
  Asking {
    reason: "the reason",
    room: Some(-5),
    cause: Cause::Other,
    clean: false,
    by: None,
  }
}

#[tokio::test]
async fn the_receiver_s_reads_and_kept_lines_are_asked_again_under_the_old_token_where_it_refuses_the_key()
{
  let root = data_root_with_key();

  for refusal in [401, 403] {
    let callee = Callee::old(refusal).await;
    let receiver = Receiver::of(&settings(&callee.address, root.path(), true)).unwrap();

    assert_eq!(receiver.private_room(3).await.unwrap(), Some(5));
    assert_eq!(callee.bearers(), carrying(&[KEY, OLD]));

    receiver.keep_line("agent-a", &json!({ "text": "a line" })).await.unwrap();
    assert_eq!(callee.bearers(), carrying(&[KEY, OLD, KEY, OLD]));

    let kept = callee.heard();

    assert_eq!(kept[3].body, kept[2].body, "the second try carries the body of the first");
  }

  let new = Callee::new().await;
  let receiver = Receiver::of(&settings(&new.address, root.path(), true)).unwrap();

  receiver.private_room(3).await.unwrap();
  assert_eq!(new.bearers(), carrying(&[KEY]), "a unit that takes the key is asked once");
}

#[tokio::test]
async fn a_handoff_told_or_asked_is_sent_again_under_the_old_token_instead_of_being_lost() {
  let root = data_root_with_key();
  let callee = Callee::old(401).await;
  let vars = settings(&callee.address, root.path(), true);

  tell(&vars, "agent-a", asking()).await;

  assert_eq!(callee.bearers(), carrying(&[KEY, OLD]), "the one-shot tell is made again once");
  assert_eq!(callee.heard()[1].body["ask"], json!(false));

  let handed = ask(&vars, "agent-a", asking(), Duration::from_millis(1)).await;

  assert_eq!(
    handed,
    Handed::Written {
      path: "/handoffs/agent.md".to_owned(),
      size: 3
    }
  );
  assert_eq!(callee.bearers(), carrying(&[KEY, OLD, KEY, OLD]));
}

#[tokio::test]
async fn a_receiver_refusing_both_keeps_its_refusal_and_one_naming_no_old_token_is_asked_once() {
  let root = data_root_with_key();
  let refusing = Callee::accepting(&[], 403).await;
  let handed = ask(
    &settings(&refusing.address, root.path(), true),
    "agent-a",
    asking(),
    Duration::from_millis(1),
  )
  .await;

  assert_eq!(handed, Handed::Failed("the receiver answered 403".to_owned()));
  assert_eq!(
    refusing.bearers(),
    carrying(&[KEY, OLD]),
    "the refusal stands after two tries, never three"
  );

  let old_only = Callee::old(401).await;
  let handed = ask(
    &settings(&old_only.address, root.path(), false),
    "agent-a",
    asking(),
    Duration::from_millis(1),
  )
  .await;

  assert_eq!(handed, Handed::Failed("the receiver answered 401".to_owned()));
  assert_eq!(old_only.bearers(), carrying(&[KEY]), "with no old token named there is one try");
}

#[tokio::test]
async fn with_no_key_the_deployment_s_token_is_the_one_credential_and_is_tried_once() {
  let bare = tempfile::tempdir().unwrap();
  let callee = Callee::new().await;
  let receiver = Receiver::of(&settings(&callee.address, bare.path(), true)).unwrap();

  assert!(
    receiver.private_room(3).await.is_err(),
    "the old token alone is refused by a unit that takes keys"
  );
  assert_eq!(callee.bearers(), carrying(&[OLD]));
}

#[tokio::test]
async fn the_job_service_is_asked_again_under_the_old_token_by_every_call_it_is_reached_with() {
  let root = data_root_with_key();
  let callee = Callee::old(401).await;
  let vars = settings(&callee.address, root.path(), true);
  let service = JobService::of(&vars).unwrap();

  // A read and a merge, the two paths the orderer's calls take.
  assert!(service.item(5).await.unwrap().is_some());
  service.merge_labels(&[5], &[("wait-reason", Some("review"))]).await.unwrap();
  assert_eq!(callee.bearers(), carrying(&[KEY, OLD, KEY, OLD]));

  // The lease hold of a launch.
  hold_launch(&vars, 1, 7, None).await;
  assert_eq!(callee.bearers().len(), 6);
  assert_eq!(&callee.bearers()[4..], carrying(&[KEY, OLD]).as_slice());
  assert_eq!(callee.heard()[5].path, "/leases/7");
  assert_eq!(callee.heard()[4].body, callee.heard()[5].body);

  // The supervisors' own token is no key: it is sent once.
  let mut chat = vars.clone();

  chat.insert("BMO_JOB_CHAT_TOKEN".to_owned(), "supervisors-token".to_owned());

  let supervisor = JobService::of_supervisor(&chat).unwrap();

  assert!(supervisor.item(5).await.is_err());
  assert_eq!(callee.bearers().len(), 7);
  assert_eq!(callee.bearers()[6].as_deref(), Some("supervisors-token"));
}

#[tokio::test]
async fn a_pull_request_filed_from_a_delivery_is_sent_again_under_the_old_token() {
  let root = data_root_with_key();
  let callee = Callee::old(403).await;
  let vars = settings(&callee.address, root.path(), true);
  let held = BTreeMap::from([("org/base-ui".to_owned(), "base-ui".to_owned())]);
  let request = PullRequest {
    url: "https://github.com/org/base-ui/pull/7".into(),
    repository: "org/base-ui".into(),
    number: 7,
    title: "Document the theme tokens".into(),
    head: Some("abc123".into()),
    author: "MEMBER".into(),
    head_repository: Some("org/base-ui".into()),
  };

  act(&vars, &held, &Delivered::Open(request)).await.unwrap();

  let heard = callee.heard();
  let filed: Vec<_> = heard.iter().filter(|call| call.method == "POST").collect();

  assert_eq!(filed.len(), 2, "the filing was sent twice: {heard:?}");
  assert_eq!(filed[0].bearer.as_deref(), Some(KEY));
  assert_eq!(filed[1].bearer.as_deref(), Some(OLD));
  assert_eq!(filed[0].body, filed[1].body);
  assert_eq!(
    heard.last().unwrap().bearer.as_deref(),
    Some(OLD),
    "the filing's answer is the old token's"
  );
}

#[tokio::test]
async fn the_arbiter_s_master_is_asked_again_under_the_old_token_by_every_call() {
  let old = Callee::old(401).await;
  let master = Master::new(
    MasterAddress {
      url: old.address.parse().unwrap(),
      token: Some(OLD.to_owned()),
      old_token: None,
    }
    .under_key(KEY),
  );

  assert!(master.demands().await.unwrap().is_empty());
  master.give_back(3).await.unwrap();
  assert_eq!(old.bearers(), carrying(&[KEY, OLD, KEY, OLD]));

  let new = Callee::new().await;
  let master = Master::new(
    MasterAddress {
      url: new.address.parse().unwrap(),
      token: Some(OLD.to_owned()),
      old_token: None,
    }
    .under_key(KEY),
  );

  master.demands().await.unwrap();
  assert_eq!(new.bearers(), carrying(&[KEY]));

  let refusing = Callee::accepting(&[], 403).await;
  let master = Master::new(
    MasterAddress {
      url: refusing.address.parse().unwrap(),
      token: Some(OLD.to_owned()),
      old_token: None,
    }
    .under_key(KEY),
  );

  assert!(master.demands().await.is_err());
  assert_eq!(refusing.bearers(), carrying(&[KEY, OLD]), "the refusal stands after two tries");

  // A master the deployment names no token for takes the key alone, and has none to fall back to.
  let bare = Callee::old(401).await;
  let master = Master::new(
    MasterAddress {
      url: bare.address.parse().unwrap(),
      token: None,
      old_token: None,
    }
    .under_key(KEY),
  );

  assert!(master.demands().await.is_err());
  assert_eq!(bare.bearers(), carrying(&[KEY]));
}

#[tokio::test]
async fn the_master_a_registration_s_health_reads_is_asked_under_the_key_with_its_token_behind_it() {
  let root = data_root_with_key();
  let callee = Callee::old(401).await;
  let settings = root.path().join("arbiter.env");

  std::fs::write(&settings, format!("CARD_MASTER_TOKEN={OLD}\n")).unwrap();

  let vars = BTreeMap::from([
    ("AGENCY_ARBITER_URL".to_owned(), callee.address.clone()),
    ("AGENCY_ARBITER_TOKEN_FILE".to_owned(), settings.to_string_lossy().into_owned()),
  ]);
  let master = card_master(root.path(), |name| vars.get(name).cloned()).unwrap();

  assert!(master.standing("arena").await.unwrap().is_none());
  assert_eq!(callee.bearers(), carrying(&[KEY, OLD]));
}

#[tokio::test]
async fn an_item_is_filed_under_the_key_with_the_old_token_behind_it_and_under_the_supervisors_token_once()
{
  let root = data_root_with_key();
  let callee = Callee::old(401).await;
  let mut vars = settings(&callee.address, root.path(), true);
  let filing = |credential: credential::Credential| {
    let address = callee.address.clone();

    async move {
      credential
        .send(
          reqwest::Client::new()
            .post(format!("{address}/items"))
            .json(&json!({ "title": "an item" })),
        )
        .await
        .unwrap()
        .status()
        .as_u16()
    }
  };

  assert_eq!(filing(filing_credential(&vars).unwrap()).await, 200);
  assert_eq!(callee.bearers(), carrying(&[KEY, OLD]));

  vars.insert("BMO_JOB_CHAT_TOKEN".to_owned(), "supervisors-token".to_owned());

  assert_eq!(filing(filing_credential(&vars).unwrap()).await, 401, "the supervisors' token is no key");
  assert_eq!(callee.bearers().len(), 3, "and is sent once");
  assert_eq!(callee.bearers()[2].as_deref(), Some("supervisors-token"));
}
