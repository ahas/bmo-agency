//! How a placed tool reaches agency's server (docs/tools.md, 「Agency's server as a tool reaches it」): the port and
//! the token its own environment or the data root's `env/agency.env` name, and the refusals where either cannot be
//! read, each naming what is missing.

use std::path::Path;

use bmo_agency_client::AgencyClient;
use reqwest::Method;
use tool_call::{Control, Session};

use crate::support::bearers::{Callee, KEY, OLD, carrying, put_key};

fn none(_: &str) -> Option<String> {
  None
}

fn root_with(env_file: &str) -> tempfile::TempDir {
  let root = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(root.path().join("env")).unwrap();
  std::fs::write(root.path().join("env").join("agency.env"), env_file).unwrap();
  root
}

fn read(root: &Path) -> Result<Control, String> {
  Control::read(root, none)
}

#[test]
fn the_file_and_the_environment_name_the_server_and_a_named_port_is_the_declared_one_where_none_is_named() {
  let root = root_with("AGENCY_CONTROL_TOKEN=\"from-file\"\n");

  assert_eq!(
    read(root.path()).unwrap(),
    Control {
      port: 3220,
      token: "from-file".into(),
      old_token: None
    }
  );

  let named = Control::read(root.path(), |name| match name {
    "AGENCY_CONTROL_PORT" => Some("4001".into()),
    "AGENCY_CONTROL_TOKEN" => Some("from-env".into()),
    _ => None,
  });

  assert_eq!(
    named.unwrap(),
    Control {
      port: 4001,
      token: "from-env".into(),
      old_token: None
    }
  );
}

#[test]
fn a_missing_file_names_nothing_and_a_file_that_stands_unread_is_refused_with_its_path() {
  let root = tempfile::tempdir().unwrap();
  let from_env =
    Control::read(root.path(), |name| (name == "AGENCY_CONTROL_TOKEN").then(|| "t".to_owned()));

  assert_eq!(from_env.unwrap().token, "t");

  let unread = root.path().join("env").join("agency.env");

  std::fs::create_dir_all(&unread).unwrap();

  let why = read(root.path()).unwrap_err();

  assert!(why.contains(&unread.display().to_string()), "{why}");
}

#[test]
fn a_port_that_is_no_number_is_refused_naming_the_variable() {
  let root = root_with("AGENCY_CONTROL_PORT=http\nAGENCY_CONTROL_TOKEN=t\n");
  let why = read(root.path()).unwrap_err();

  assert!(why.contains("AGENCY_CONTROL_PORT"), "{why}");
}

#[test]
fn a_token_named_nowhere_is_refused_naming_both_variables() {
  let root = root_with("AGENCY_CONTROL_PORT=3220\n");
  let why = read(root.path()).unwrap_err();

  assert!(
    why.contains("AGENCY_CONTROL_TOKEN") && why.contains("AGENCY_CONTROL_TOKEN_FILE"),
    "{why}"
  );
}

#[test]
fn a_token_file_that_cannot_be_read_or_holds_nothing_is_refused_naming_the_file() {
  let root = root_with("");
  let gone = root.path().join("gone.token");
  let empty = root.path().join("empty.token");

  std::fs::write(&empty, "\n").unwrap();

  for file in [&gone, &empty] {
    let file = file.display().to_string();
    let why =
      Control::read(root.path(), |name| (name == "AGENCY_CONTROL_TOKEN_FILE").then(|| file.clone()))
        .unwrap_err();

    assert!(why.contains(&file) && why.contains("AGENCY_CONTROL_TOKEN_FILE"), "{why}");
  }
}

#[tokio::test]
async fn a_tool_called_under_a_record_naming_no_data_root_is_refused_before_agency_is_asked() {
  let answer =
    jobs_tool::call(&tool_call::Session::default(), "bmo/file_item", serde_json::json!({})).await;

  assert!(answer.is_error);
  assert!(answer.plain().contains("BMO_DATA_DIR"), "{}", answer.plain());
}

fn port_of(callee: &Callee) -> u16 {
  callee.address.rsplit(':').next().unwrap().parse().unwrap()
}

fn read_naming(root: &std::path::Path, control: Option<&str>) -> Control {
  Control::read(root, |name| {
    (name == "AGENCY_CONTROL_TOKEN").then(|| control.map(str::to_owned)).flatten()
  })
  .unwrap()
}

#[test]
fn the_key_is_the_credential_and_the_control_token_stands_behind_it() {
  let root = tempfile::tempdir().unwrap();

  let alone = read_naming(root.path(), Some(OLD));

  assert_eq!((alone.token.as_str(), alone.old_token.as_deref()), (OLD, None));

  put_key(root.path(), KEY);

  let held = read_naming(root.path(), Some(OLD));

  assert_eq!((held.token.as_str(), held.old_token.as_deref()), (KEY, Some(OLD)));

  let same = read_naming(root.path(), Some(KEY));

  assert_eq!((same.token.as_str(), same.old_token.as_deref()), (KEY, None));

  let keyed = read_naming(root.path(), None);

  assert_eq!((keyed.token.as_str(), keyed.old_token.as_deref()), (KEY, None));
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
      token: KEY.to_owned(),
      old_token: Some(OLD.to_owned()),
    };
    let answer = app_put_tool::put_with(&control, &session, input()).await;

    assert_eq!(old.bearers(), carrying(&[KEY, OLD]), "{}", serde_json::to_string(&answer).unwrap());
    assert!(!serde_json::to_string(&answer).unwrap().contains(&refusal.to_string()));
  }

  let new = Callee::new().await;
  let control = Control {
    port: port_of(&new),
    token: KEY.to_owned(),
    old_token: Some(OLD.to_owned()),
  };

  app_put_tool::put_with(&control, &session, input()).await;
  assert_eq!(new.bearers(), carrying(&[KEY]));

  let refusing = Callee::accepting(&[], 401).await;
  let control = Control {
    port: port_of(&refusing),
    token: KEY.to_owned(),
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
    token: KEY.to_owned(),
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
