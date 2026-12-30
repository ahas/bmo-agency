//! A unit's own supply changed through the routes (docs/supply.md, 「Organisation supply」; docs/api.md, 「accounts,
//! rest and usage」): a head of the unit renames its Claude account, a member who heads it not is refused, and a
//! gateway key takes no name; and no call for one owner of a key reaches another's.

use std::collections::BTreeMap;

use axum::http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use super::owned_accounts::{TOKEN, front};
use crate::support::grounds::{deepseek_road, ground_with};
use crate::support::scratch::Scratch;

// The account service standing in: person 7 alone writes unit 40's link, so heads it.
async fn chain_service() -> (String, tokio::task::JoinHandle<()>) {
  let app = axum::Router::new().route(
    "/chain/kinds/{key}/links/{link}",
    axum::routing::get(|headers: HeaderMap| async move {
      let head = headers.get("Owner-Key").is_some_and(|key| key == "7");

      (if head { StatusCode::OK } else { StatusCode::FORBIDDEN }, axum::Json(json!({})))
    }),
  );
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  (address, tokio::spawn(async move { axum::serve(listener, app).await.unwrap() }))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_head_of_the_unit_renames_its_account_and_a_member_does_not() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, chain) = chain_service().await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);

  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_unit")
         VALUES ('team', 'team', 5, 1, 'directory', $1, 0, 40)"#,
      vec![home.path().to_string_lossy().into_owned().into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "personal_supply" ("id", "owner_unit", "road", "secret", "place", "added_at")
         VALUES (900, 40, 'deepseek', 'team-key', 1, 0)"#,
      vec![],
    )
    .await;

  let port = front(ground_with(scratch.db().clone(), home.path(), &vars)).await;
  // The client has no method for the route, so the request is sent as the console sends it.
  let rename = async |person: &str, item: &str| {
    let answer = reqwest::Client::new()
      .patch(format!("http://127.0.0.1:{port}/organisation-supply/40/{item}"))
      .bearer_auth(TOKEN)
      .header("Owner-Key", person)
      .header("Owner-Role", "member")
      .json(&json!({ "name": "shared" }))
      .send()
      .await
      .unwrap();

    (answer.status().as_u16(), answer.json::<Value>().await.unwrap())
  };
  let (status, answer) = rename("8", "account-team").await;

  assert_eq!((status, &answer["code"]), (403, &json!("forbidden")));

  let (status, answer) = rename("7", "key-900").await;

  assert_eq!((status, &answer["field"]), (400, &json!("name")));

  let (status, page) = rename("7", "account-team").await;
  let account = page["items"]
    .as_array()
    .unwrap()
    .iter()
    .find(|item| item["id"] == "account-team")
    .unwrap();

  assert_eq!((status, &account["name"], &account["enabled"]), (200, &json!("shared"), &json!(true)));

  chain.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_of_one_owner_is_reached_by_no_call_for_another() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, chain) = chain_service().await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);

  deepseek_road(home.path());
  // Person 7 and unit 7 share a number, so a key read by the wrong owner column is caught.
  scratch
    .run(
      r#"INSERT INTO "personal_supply" ("id", "owner_unit", "owner_account", "road", "secret", "place", "added_at")
         VALUES (900, 7, NULL, 'deepseek', 'ds', 1, 0), (901, 41, NULL, 'deepseek', 'other-unit', 1, 0),
           (902, NULL, 7, 'deepseek', 'mine', 1, 0)"#,
      vec![],
    )
    .await;

  let port = front(ground_with(scratch.db().clone(), home.path(), &vars)).await;
  let send = async |method: reqwest::Method, path: &str, body: Value| {
    let answer = reqwest::Client::new()
      .request(method, format!("http://127.0.0.1:{port}{path}"))
      .bearer_auth(TOKEN)
      .header("Owner-Key", "7")
      .header("Owner-Role", "member")
      .json(&body)
      .send()
      .await
      .unwrap();
    let status = answer.status().as_u16();

    (status, answer.json::<Value>().await.unwrap_or_default())
  };
  let ids = |page: &Value| -> Vec<Value> {
    page["items"].as_array().unwrap().iter().map(|item| item["id"].clone()).collect()
  };

  for (method, path) in [
    (reqwest::Method::PATCH, "/organisation-supply/7/key-901"),
    (reqwest::Method::DELETE, "/organisation-supply/7/key-901"),
    (reqwest::Method::PATCH, "/organisation-supply/7/key-902"),
    (reqwest::Method::DELETE, "/organisation-supply/7/key-902"),
    (reqwest::Method::PATCH, "/personal-supply/900"),
    (reqwest::Method::DELETE, "/personal-supply/900"),
  ] {
    let (status, answer) = send(method.clone(), path, json!({ "enabled": false })).await;

    assert_eq!((status, &answer["code"]), (404, &json!("unknown-supply")), "{method} {path}");
  }

  assert_eq!(
    scratch.count(r#"SELECT COUNT(*) FROM "personal_supply" WHERE "enabled""#, vec![]).await,
    3
  );

  let (_, mine) = send(reqwest::Method::GET, "/personal-supply", Value::Null).await;
  let (_, unit) =
    send(reqwest::Method::PATCH, "/organisation-supply/7/key-900", json!({ "enabled": true })).await;

  assert_eq!((ids(&mine), ids(&unit)), (vec![json!(902)], vec![json!("key-900")]));

  // The same secret on the same road is another owner's to add, last of their own keys alone.
  let (status, added) =
    send(reqwest::Method::POST, "/personal-supply", json!({ "road": "deepseek", "secret": "ds" })).await;

  assert_eq!((status, &added["place"]), (201, &json!(2)));

  chain.abort();
}
