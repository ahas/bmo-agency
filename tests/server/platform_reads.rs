//! What agency keeps for the platform itself (docs/account-isolation.md, 「Relations」): the supply a run of no
//! account goes out on and the secret space no account and no unit owns are read only where the key the read is made
//! under holds `viewer` on `agency/supply:platform` and `agency/secret-space:platform`. Agency's own processes ask
//! under the key of the unit, which its declaration gives both rows; a unit calling under its own key under that one,
//! and one that holds neither is refused 403. An account service that does not answer is a refusal 503, never a pass,
//! and a deployment judging no permission reads both as it always did.

use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::designed::declare;
use agency_server::platform_reads::{Asker, SECRET_SPACE, SUPPLY};
use agency_server::secret_spaces::{of_owner, of_platform};
use agency_server::supply::{Choice, Source, choose};
use axum::http::StatusCode;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tool_call::account_service::{AccountService, Mode};
use tool_call::secret_space::SecretSpace;

use super::supply::asked;
use crate::support::grounds::{ground_on, seeded, standalone};
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

const KEY: &str = "agency-key";

// A data root whose account service is the stand-in, which knows agency's key and the key of another unit, and agency's
// declaration made under its key, so the rows the code asks are the ones `relations.toml` declares.
async fn declared(data: &std::path::Path) -> Stub {
  let stub = Stub::new().await;

  std::fs::create_dir_all(data.join("env/identity")).unwrap();
  std::fs::write(data.join("env/identity/agency.token"), format!("{KEY}\n")).unwrap();
  stub.key(KEY, "agency").key("web-key", "web").key("gate-key", "gate");
  stub.name_variables(data);

  let service = AccountService {
    address: stub.address.clone(),
    token: stub.variables()[1].1.clone(),
    key: Some(KEY.to_owned()),
    mode: Mode::Console,
  };

  declare(&service, data).await;
  assert_eq!(stub.declared().len(), 1);

  stub
}

fn refused(result: Result<impl std::fmt::Debug, agency_server::Refusal>) -> (StatusCode, String) {
  let refusal = result.expect_err("the read was due to be refused");

  (refusal.status, refusal.code)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_of_no_account_goes_out_on_the_platform_s_supply_only_where_agency_s_key_holds_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let stub = declared(&data).await;
  let ground = ground_on(scratch.db().clone(), home.path());

  // The declaration gives agency's key the row, so the run goes out on the deployment's own supply.
  match choose(&ground, &asked(None, "deepseek")).await.unwrap() {
    Choice::Go(chosen) => assert_eq!((chosen.source, chosen.account), (Source::Deployment, None)),
    Choice::Closed(closed) => panic!("the run was due to go out: {closed:?}"),
  }

  // A person's run asks no such row.
  assert!(stub.declared()[0].1["relations"].to_string().contains(SUPPLY));

  // The row withdrawn, nothing is left of the old default: the run is refused 403.
  let bare = Stub::new().await;

  std::fs::write(data.join("env/identity/agency.token"), "other-key\n").unwrap();
  bare.key("other-key", "agency");
  bare.name_variables(&data);

  assert_eq!(
    refused(choose(&ground, &asked(None, "deepseek")).await),
    (StatusCode::FORBIDDEN, "forbidden".to_owned())
  );

  // No answer from the account service is a refusal and never a pass.
  bare.answering(false);

  assert_eq!(
    refused(choose(&ground, &asked(None, "deepseek")).await),
    (StatusCode::SERVICE_UNAVAILABLE, "access-unchecked".to_owned())
  );

  // A unit holding no key of its own asks nothing it could be granted.
  std::fs::remove_file(data.join("env/identity/agency.token")).unwrap();
  bare.answering(true);

  assert_eq!(
    refused(choose(&ground, &asked(None, "deepseek")).await).0,
    StatusCode::SERVICE_UNAVAILABLE
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deployment_judging_no_permission_reads_the_platform_s_supply_and_secret_space_as_it_did() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  standalone(&home.path().join("data"));

  let ground = ground_on(scratch.db().clone(), home.path());

  assert!(matches!(choose(&ground, &asked(None, "deepseek")).await.unwrap(), Choice::Go(_)));
  assert_eq!(of_platform(&ground, &Asker::Own).await.unwrap(), [SecretSpace::Platform]);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_no_account_owns_reads_the_platform_s_secret_space_only_for_a_key_that_holds_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let stub = declared(&data).await;
  let ground = ground_on(scratch.db().clone(), home.path());

  // Agency's own processes hold the row by the declaration.
  assert_eq!(of_owner(&ground, None, &Asker::Own).await.unwrap(), [SecretSpace::Platform]);
  assert!(stub.declared()[0].1["relations"].to_string().contains(SECRET_SPACE));

  // Another unit's key is refused unless that unit was given the row; its own call reads what it was given.
  assert_eq!(
    refused(of_owner(&ground, None, &Asker::Key("gate-key".to_owned())).await),
    (StatusCode::FORBIDDEN, "forbidden".to_owned())
  );
  // The console's row is declared.
  assert_eq!(
    of_owner(&ground, None, &Asker::Key("web-key".to_owned())).await.unwrap(),
    [SecretSpace::Platform]
  );
  assert_eq!(
    refused(of_platform(&ground, &Asker::Key("not-a-key".to_owned())).await),
    (StatusCode::FORBIDDEN, "forbidden".to_owned())
  );

  stub.allow("gate", "viewer", SECRET_SPACE);

  assert_eq!(
    of_owner(&ground, None, &Asker::Key("gate-key".to_owned())).await.unwrap(),
    [SecretSpace::Platform]
  );

  // What a person owns is theirs, whichever key asks.
  assert_eq!(
    of_owner(&ground, Some(7), &Asker::Key("not-a-key".to_owned())).await.unwrap(),
    [SecretSpace::Person("7".to_owned())]
  );

  stub.answering(false);

  assert_eq!(
    refused(of_owner(&ground, None, &Asker::Own).await),
    (StatusCode::SERVICE_UNAVAILABLE, "access-unchecked".to_owned())
  );
}

// A call to the fallback screen's account change under a unit's key, naming a secret as the account's key file: the
// platform's space is read for it only where that key holds the row.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_under_a_unit_s_key_reads_the_platform_s_space_only_where_that_unit_holds_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let stub = declared(&data).await;
  let ground = Arc::new(seeded(scratch.db(), home.path()).await);
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new("secret".to_owned(), ground).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  stub.allow("gate", "editor", "agency/route:*");

  let login = home.path().join("login").to_string_lossy().into_owned();
  std::fs::create_dir_all(&login).unwrap();
  std::fs::create_dir_all(data.join("env")).unwrap();
  std::fs::write(data.join("env/pool.key"), "sk-ant-api-test\n").unwrap();

  let add = async |bearer: &str, name: &str| {
    let answer = reqwest::Client::new()
      .patch(format!("http://127.0.0.1:{port}/fallback"))
      .bearer_auth(bearer)
      .json(&json!({
        "action": "add-account", "name": name, "kind": "api-key", "path": &login, "keyFile": "pool.key", "owner": 1
      }))
      .send()
      .await
      .unwrap();
    let status = answer.status().as_u16();

    (status, answer.json::<Value>().await.unwrap_or(Value::Null))
  };

  let refused = add("gate-key", "pooled").await;

  assert_eq!((refused.0, refused.1["code"].as_str()), (403, Some("forbidden")), "{refused:?}");

  stub.allow("gate", "viewer", SECRET_SPACE);

  let passed = add("gate-key", "pooled").await;

  assert_eq!(passed.0, 200, "{passed:?}");

  // The deployment's own token is agency's own processes: it asks under agency's key, which holds the row.
  let own = add("secret", "pooled-own").await;

  assert_eq!(own.0, 200, "{own:?}");
}
