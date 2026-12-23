//! A unit's own supply changed through the routes (docs/supply.md, 「Organisation supply」; docs/api.md, 「accounts,
//! rest and usage」): a head of the unit renames its Claude account, a member who heads it not is refused, and a
//! gateway key takes no name.

use std::collections::BTreeMap;

use axum::http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use super::owned_accounts::{TOKEN, front};
use crate::support::grounds::ground_with;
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
