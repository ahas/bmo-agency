//! Agency's server as a placed tool and a process of agency reach it (docs/tools.md, 「Agency's server as a tool
//! reaches it」): the key first, and the control token behind it, which a call the server refuses 401 or 403 under the
//! key is made once more under; through the tool's raw requests and through the published client alike.

use bmo_agency_client::AgencyClient;
use reqwest::Method;
use tool_call::{Control, Session};

use crate::support::bearers::{Callee, KEY, OLD, carrying, put_key};

fn port_of(callee: &Callee) -> u16 {
  callee.address.rsplit(':').next().unwrap().parse().unwrap()
}

fn read(root: &std::path::Path, control: Option<&str>) -> Control {
  Control::read(root, |name| {
    (name == "AGENCY_CONTROL_TOKEN").then(|| control.map(str::to_owned)).flatten()
  })
}

#[test]
fn the_key_is_the_credential_and_the_control_token_stands_behind_it() {
  let root = tempfile::tempdir().unwrap();

  let alone = read(root.path(), Some(OLD));

  assert_eq!((alone.token.as_deref(), alone.old_token.as_deref()), (Some(OLD), None));

  put_key(root.path(), KEY);

  let held = read(root.path(), Some(OLD));

  assert_eq!((held.token.as_deref(), held.old_token.as_deref()), (Some(KEY), Some(OLD)));

  let same = read(root.path(), Some(KEY));

  assert_eq!((same.token.as_deref(), same.old_token.as_deref()), (Some(KEY), None));

  let keyed = read(root.path(), None);

  assert_eq!((keyed.token.as_deref(), keyed.old_token.as_deref()), (Some(KEY), None));
  assert!(!format!("{held:?}").is_empty() && keyed.credential().is_some());
}

#[tokio::test]
async fn a_tool_s_raw_request_is_sent_again_under_the_control_token_where_the_server_refuses_the_key() {
  let session = Session {
    owner_account: Some("8".to_owned()),
    ..Session::default()
  };
  let input = || app_put_tool::PutInput {
    name: "weekly".to_owned(),
    action: None,
    version: None,
  };

  for refusal in [401, 403] {
    let old = Callee::old(refusal).await;
    let control = Control {
      port: port_of(&old),
      token: Some(KEY.to_owned()),
      old_token: Some(OLD.to_owned()),
    };
    let answer = app_put_tool::put_with(&control, &session, input()).await;

    assert_eq!(old.bearers(), carrying(&[KEY, OLD]), "{}", serde_json::to_string(&answer).unwrap());
    assert!(!serde_json::to_string(&answer).unwrap().contains(&refusal.to_string()));
  }

  let new = Callee::new().await;
  let control = Control {
    port: port_of(&new),
    token: Some(KEY.to_owned()),
    old_token: Some(OLD.to_owned()),
  };

  app_put_tool::put_with(&control, &session, input()).await;
  assert_eq!(new.bearers(), carrying(&[KEY]));

  let refusing = Callee::accepting(&[], 401).await;
  let control = Control {
    port: port_of(&refusing),
    token: Some(KEY.to_owned()),
    old_token: Some(OLD.to_owned()),
  };
  let answer = app_put_tool::put_with(&control, &session, input()).await;

  assert!(
    serde_json::to_string(&answer).unwrap().contains("\"isError\":true"),
    "the refusal stands: {}",
    serde_json::to_string(&answer).unwrap()
  );
  assert_eq!(refusing.bearers(), carrying(&[KEY, OLD]));

  let bare = Callee::old(401).await;
  let control = Control {
    port: port_of(&bare),
    token: Some(KEY.to_owned()),
    old_token: None,
  };

  app_put_tool::put_with(&control, &session, input()).await;
  assert_eq!(bare.bearers(), carrying(&[KEY]), "no control token named: one try");
}

#[tokio::test]
async fn the_published_client_asks_again_under_the_old_token_once_for_any_route() {
  let old = Callee::old(403).await;
  let client = AgencyClient::new(&old.address, KEY).unwrap().with_old_token(Some(OLD.to_owned()));
  let answer = client
    .relayed(Method::POST, &["events"], Some(&serde_json::json!({ "kind": "a" })))
    .await
    .unwrap();

  assert_eq!(answer["ok"], true);
  assert_eq!(old.bearers(), carrying(&[KEY, OLD]));

  let heard = old.heard();

  assert_eq!(heard[0].body, heard[1].body);

  let refusing = Callee::accepting(&[], 403).await;
  let client = AgencyClient::new(&refusing.address, KEY).unwrap().with_old_token(Some(OLD.to_owned()));
  let refused = client.relayed(Method::GET, &["runs"], None::<&()>).await.unwrap_err();

  assert!(refused.to_string().contains("403"), "{refused}");
  assert_eq!(refusing.bearers(), carrying(&[KEY, OLD]));

  let alone = Callee::old(401).await;
  let client = AgencyClient::new(&alone.address, KEY).unwrap();

  assert!(client.relayed(Method::GET, &["runs"], None::<&()>).await.is_err());
  assert_eq!(alone.bearers(), carrying(&[KEY]));
}
