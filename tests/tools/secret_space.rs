//! Whose secret space a caller's secrets stand in (docs/tools.md, 「Whose secret space」): a unit's caller its
//! unit's space with no standing read, a person the platform space or their own as the account service answers
//! their standing, and no space where it cannot be read; each space's folder, its secrets' addresses and the
//! label a record carries it under.

use std::path::Path;

use axum::Router;
use axum::extract::Path as Segment;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use serde_json::json;
use tokio::net::TcpListener;
use tool_call::account_service::AccountService;
use tool_call::secret_space::{SecretSpace, Unreadable, administrator_in, ask_administrator};

#[test]
fn each_space_names_its_folder_its_addresses_and_its_label() {
  let root = Path::new("/data");
  let spaces = [
    (SecretSpace::Platform, "/data/env", "key", "platform"),
    (SecretSpace::Person("8".to_owned()), "/data/env/users/8", "users/8/key", "users/8"),
    (SecretSpace::Unit(12), "/data/env/units/12", "units/12/key", "units/12"),
  ];

  for (space, folder, address, label) in spaces {
    assert_eq!(space.folder(root).as_os_str(), folder, "{space:?}");
    assert_eq!(space.address("key"), address, "{space:?}");
    assert_eq!(space.name_at(address), Some("key"), "{space:?}");
    assert_eq!(space.to_string(), label, "{space:?}");
    assert_eq!(label.parse::<SecretSpace>().as_ref(), Ok(&space), "{space:?}");
  }

  assert_eq!(SecretSpace::Person("8".to_owned()).name_at("users/9/key"), None);
  assert_eq!(SecretSpace::Person("8".to_owned()).name_at("key"), None);
  assert_eq!(SecretSpace::Platform.name_at("users/8/key"), None);

  for label in ["", "users", "users/", "users/..", "users/8/x", "units/x", "env", "Platform"] {
    assert!(label.parse::<SecretSpace>().is_err(), "{label:?}");
  }
}

// "a unit's caller is answered the unit's space ... no standing is read for it"; "what no account owns is the
// platform's"
#[tokio::test]
async fn a_unit_s_caller_and_a_caller_of_no_account_read_no_standing() {
  let never = |_: String| async { panic!("no standing is read") };

  assert_eq!(SecretSpace::of(Some(12), Some("8"), never).await, Ok(SecretSpace::Unit(12)));
  assert_eq!(SecretSpace::of(None, None, never).await, Ok(SecretSpace::Platform));
  assert_eq!(
    SecretSpace::of(None, Some("7"), |_| async { Ok(true) }).await,
    Ok(SecretSpace::Platform)
  );
  assert_eq!(
    SecretSpace::of(None, Some("8"), |_| async { Ok(false) }).await,
    Ok(SecretSpace::Person("8".to_owned()))
  );
  assert_eq!(SecretSpace::of(None, Some("8"), |_| async { Err(Unreadable) }).await, Err(Unreadable));
}

#[test]
fn only_a_success_naming_administrator_true_or_false_is_a_standing() {
  assert_eq!(administrator_in(200, &json!({ "administrator": true })), Ok(true));
  assert_eq!(administrator_in(200, &json!({ "administrator": false })), Ok(false));
  assert_eq!(administrator_in(200, &json!({})), Err(Unreadable));
  assert_eq!(administrator_in(200, &json!({ "administrator": "yes" })), Err(Unreadable));
  assert_eq!(administrator_in(404, &json!({ "administrator": false })), Err(Unreadable));
  assert_eq!(administrator_in(503, &json!(null)), Err(Unreadable));
}

async fn user(Segment(user): Segment<String>) -> axum::response::Response {
  match user.as_str() {
    "7" => axum::Json(json!({ "user": "7", "administrator": true })).into_response(),
    "8" => axum::Json(json!({ "user": "8", "administrator": false })).into_response(),
    "9" => axum::Json(json!({ "user": "9" })).into_response(),
    "10" => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    _ => (StatusCode::NOT_FOUND, axum::Json(json!({ "code": "not-found" }))).into_response(),
  }
}

// "a person's space follows their standing, read from the account service"; "a standing that cannot be read names
// no space": a user the console does not hold, a failing service, a body with no standing and no service named
#[tokio::test]
async fn the_standing_is_asked_of_the_account_service_s_user_read() {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let serving = tokio::spawn(async move {
    axum::serve(listener, Router::new().route("/users/{user}", get(user))).await.unwrap();
  });
  let service = AccountService {
    address,
    token: "chain".to_owned(),
  };

  assert_eq!(ask_administrator(&service, "7").await, Ok(true));
  assert_eq!(ask_administrator(&service, "8").await, Ok(false));

  for unread in ["9", "10", "11"] {
    assert_eq!(ask_administrator(&service, unread).await, Err(Unreadable), "{unread}");
  }

  assert_eq!(ask_administrator(&AccountService::default(), "7").await, Err(Unreadable));

  serving.abort();
}
