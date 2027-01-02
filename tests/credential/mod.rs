//! The credential agency calls a unit with (docs/api.md, 「Calls agency makes」): the key first and, where the unit
//! refuses it 401 or 403, the same request once more under the old token; never a third try, and no credential in
//! anything printed.

use std::process::Command;

use credential::Credential;
use reqwest::{Client, StatusCode};
use serde_json::json;

use crate::support::bearers::{Callee, KEY, OLD, carrying};

const CALLEE: &str = "stand-in";

fn both() -> Credential {
  Credential::new(CALLEE, KEY).or_old(Some(OLD.to_owned()))
}

#[tokio::test]
async fn a_callee_on_its_old_release_answers_the_second_try_under_the_old_token() {
  for refusal in [401, 403] {
    let callee = Callee::old(refusal).await;
    let request = Client::new().post(format!("{}/items", callee.address)).json(&json!({ "title": "a" }));
    let answer = both().send(request).await.unwrap();

    assert_eq!(answer.status(), StatusCode::OK, "the second try's answer stands after a {refusal}");
    assert_eq!(callee.bearers(), carrying(&[KEY, OLD]), "the key once, then the old token once");

    let heard = callee.heard();

    assert_eq!(heard[0].body, heard[1].body, "the second try is the same request");
    assert_eq!((heard[1].method.as_str(), heard[1].path.as_str()), ("POST", "/items"));
  }
}

#[tokio::test]
async fn a_refusal_that_says_the_key_was_taken_stands_after_one_try() {
  let callee = Callee::refusing_person().await;
  let answer = both().send(Client::new().get(format!("{}/items", callee.address))).await.unwrap();

  assert_eq!(answer.status(), StatusCode::FORBIDDEN);
  assert_eq!(callee.bearers(), carrying(&[KEY]));
}

#[tokio::test]
async fn a_callee_that_takes_the_key_is_asked_once_and_never_under_the_old_token() {
  let callee = Callee::new().await;
  let answer = both().send(Client::new().get(format!("{}/items", callee.address))).await.unwrap();

  assert_eq!(answer.status(), StatusCode::OK);
  assert_eq!(callee.bearers(), carrying(&[KEY]));
}

#[tokio::test]
async fn a_callee_that_refuses_both_keeps_its_refusal_after_exactly_two_tries() {
  for refusal in [401, 403] {
    let callee = Callee::accepting(&[], refusal).await;
    let answer = both().send(Client::new().get(format!("{}/items", callee.address))).await.unwrap();

    assert_eq!(answer.status().as_u16(), refusal);
    assert_eq!(callee.bearers(), carrying(&[KEY, OLD]), "never a third try");
  }
}

#[tokio::test]
async fn with_no_old_token_the_refusal_stands_after_one_try() {
  let callee = Callee::old(401).await;
  let alone = Credential::new(CALLEE, KEY);
  let answer = alone.send(Client::new().get(format!("{}/items", callee.address))).await.unwrap();

  assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
  assert_eq!(callee.bearers(), carrying(&[KEY]));

  let same = Credential::new(CALLEE, KEY).or_old(Some(KEY.to_owned()));

  assert!(same.old().is_none(), "an old token that is the key is no other credential");
  assert!(Credential::new(CALLEE, KEY).or_old(Some(String::new())).old().is_none());
}

#[tokio::test]
async fn an_answer_that_is_no_refusal_of_the_credential_is_never_asked_again() {
  let callee = Callee::accepting(&[], 404).await;
  let answer = both().send(Client::new().get(format!("{}/items", callee.address))).await.unwrap();

  assert_eq!(answer.status(), StatusCode::NOT_FOUND);
  assert_eq!(callee.bearers(), carrying(&[KEY]));
}

#[tokio::test]
async fn a_request_with_a_streamed_body_is_sent_once() {
  let callee = Callee::old(401).await;
  let body =
    reqwest::Body::wrap_stream(futures_util::stream::iter([Ok::<_, std::io::Error>(vec![1_u8, 2, 3])]));
  let answer = both()
    .send(Client::new().post(format!("{}/files", callee.address)).body(body))
    .await
    .unwrap();

  assert_eq!(
    answer.status(),
    StatusCode::UNAUTHORIZED,
    "a body that cannot be replayed is not sent again"
  );
  assert_eq!(callee.bearers(), carrying(&[KEY]));
}

#[test]
fn neither_credential_is_in_what_a_credential_prints() {
  let shown = format!("{:?}", both());

  assert!(!shown.contains(KEY) && !shown.contains(OLD), "{shown}");
}

// The test run in a process of its own, whose output is read: a callee refusing the key, asked twice on one route
// and once on another, with a number and a query in the path.
const CHILD: &str = "CREDENTIAL_TEST_CHILD";

#[tokio::test]
async fn the_refusal_of_the_key_is_said_once_for_each_route_and_names_no_credential() {
  if std::env::var_os(CHILD).is_some() {
    let callee = Callee::old(401).await;

    for path in ["items/7?word=secret-query", "items/8", "rooms"] {
      both().send(Client::new().get(format!("{}/{path}", callee.address))).await.unwrap();
    }

    return;
  }

  let ran = Command::new(std::env::current_exe().unwrap())
    .args([
      "credential::the_refusal_of_the_key_is_said_once_for_each_route_and_names_no_credential",
      "--exact",
      "--nocapture",
    ])
    .env(CHILD, "1")
    .output()
    .unwrap();
  let said = format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));

  assert!(ran.status.success(), "{said}");
  assert_eq!(said.matches("for GET /items/*, retried under the old token").count(), 1, "{said}");
  assert_eq!(said.matches("for GET /rooms, retried under the old token").count(), 1, "{said}");
  assert!(!said.contains(KEY) && !said.contains(OLD) && !said.contains("secret-query"), "{said}");
}
