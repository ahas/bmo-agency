//! A person's supervisor judged on its own supply, and a person's login on their own node that never takes a send
//! (docs/api.md, 「supervisors」; docs/supply.md, 「Signing a person's login in」 and 「Why none is left」): the road
//! read refuses at once with the sentence a send would end with where the person's supply holds nothing, however
//! many platform logins stand; a login on the person's node is counted signed in until a program on it is ended
//! past its bound, which marks it waiting for its person, so the road and the supply test then refuse it and no
//! file on this machine lifts the mark.

use std::collections::BTreeMap;

use agency_server::keepalive::logins::node_program_stood;
use agency_server::supply::{Closed, Shortfall};
use bmo_agency_client::SupplyTestAsk;
use serde_json::{Value, json};

use super::owned_accounts::{client, front};
use crate::support::grounds::{ground_with, signed_in};
use crate::support::scratch::Scratch;
use crate::support::supply::{Consumer, PERSON, account_service};

async fn road(port: u16) -> (bool, Value) {
  let read = road_read(port).await;

  (read["answers"] == json!(true), read["reason"].clone())
}

async fn road_read(port: u16) -> Value {
  let answer = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{port}/supervisors/u11/road"))
    .bearer_auth("secret")
    .send()
    .await
    .unwrap();

  assert_eq!(answer.status().as_u16(), 200);

  answer.json().await.unwrap()
}

async fn account(scratch: &Scratch, id: &str, path: &str, owner: Option<i64>, node: Option<&str>) {
  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account",
            "node")
         VALUES ($1, $1, 1, 1, 'directory', $2, 0, $3, $4)"#,
      vec![id.into(), path.into(), owner.into(), node.map(str::to_owned).into()],
    )
    .await;
}

fn env_of(path: &str) -> BTreeMap<String, String> {
  BTreeMap::from([("CLAUDE_CONFIG_DIR".to_owned(), path.to_owned())])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_s_road_holds_to_their_supply_and_a_login_on_their_node_that_never_takes_a_run_waits_for_them()
 {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let platform_login = home.path().join("platform");
  let own_login = home.path().join("own").to_string_lossy().into_owned();

  // The platform holds a login signed in here; person 11, no administrator, holds nothing of their own, and their
  // supervisor's road is Claude Code's.
  signed_in(&platform_login);
  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  account(&scratch, "platform", &platform_login.to_string_lossy(), None, None).await;
  crate::support::relations::Stub::on(scratch.db(), &home.path().join("data"))
    .await
    .admin(1);
  crate::support::rows::supervisor(scratch.db(), "u11", &[("owner_account", 11i64.into())]).await;

  let port = front(ground_with(scratch.db().clone(), home.path(), &BTreeMap::new())).await;
  let ground = ground_with(scratch.db().clone(), home.path(), &BTreeMap::new());
  let eleven = client(port, Some(("11", "member")));
  let tested = || async {
    let tested = eleven
      .test_supply(&SupplyTestAsk {
        road: "claude-code".to_owned(),
        model: None,
        local: None,
      })
      .await
      .unwrap();

    (tested.ok, tested.reason_code)
  };
  let no_personal = Closed::of(Shortfall::NoPersonal, "personal", String::new(), None).sentence;

  // With no supply hook the order is personal supply alone: the platform's login carries none of it, so the road
  // refuses at once with the sentence the send would end with.
  assert_eq!(road(port).await, (false, json!(no_personal)));
  assert_eq!(tested().await, (false, Some("no-source".to_owned())));

  // A login of the person's signed in on their node is counted as standing, since nothing here reads it.
  account(&scratch, "own", &own_login, Some(11), Some("pc-eleven")).await;

  assert_eq!(road(port).await, (true, Value::Null));
  assert_eq!(tested().await, (true, None));

  // Resting at its limit, it is said as a limit with the moment it opens.
  let until = agency_server::now_ms() / 1000 + 3600;

  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('rest_until:own', $1)"#,
      vec![format!("{until} limit {}", until - 3600).into()],
    )
    .await;
  assert_eq!(road_read(port).await["closed"], json!({ "why": "limit", "until": until }));
  scratch.run(r#"DELETE FROM "settings" WHERE "key" = 'rest_until:own'"#, vec![]).await;

  // A program on the platform's login ended past its bound marks nothing; one on the person's own login on their
  // node marks it waiting for them, and a credentials file standing here at its path does not lift the mark.
  node_program_stood(&ground, &env_of(&platform_login.to_string_lossy())).await;
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) AS "count" FROM "claude_accounts" WHERE "needs_login_at" IS NOT NULL"#,
        vec![]
      )
      .await,
    0
  );

  node_program_stood(&ground, &env_of(&own_login)).await;
  signed_in(std::path::Path::new(&own_login));

  // The road says why the person's own login is closed, and how to sign it in again, not that they hold none.
  let (answers, why) = road(port).await;

  assert!(!answers);
  assert!(
    why.as_str().is_some_and(|why| why.contains("own waits for a person to sign in again")),
    "{why}"
  );
  assert!(why.as_str().is_some_and(|why| why.contains(" claude /login")), "{why}");
  assert_eq!(tested().await, (false, Some("login-needed".to_owned())));
  assert_eq!(road_read(port).await["closed"], json!({ "why": "own-closed", "until": null }));
}

// The road says what a send would end closed with: a unit's login at its limit over the person's own that waits
// for them, whatever the road's own sentence is judged on.
#[tokio::test(flavor = "multi_thread")]
async fn a_road_s_closing_is_the_one_its_supply_ends_a_send_with() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = account_service().await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);
  let ground = ground_with(scratch.db().clone(), home.path(), &vars);
  let consumer = Consumer::stand().await;
  let login = home.path().join("login").to_string_lossy().into_owned();
  let now = agency_server::now_ms() / 1000;
  let until = now + 3600;

  signed_in(std::path::Path::new(&login));
  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  account(&scratch, "own", &login, Some(PERSON), None).await;
  account(&scratch, "team", &login, None, None).await;
  scratch
    .run(r#"UPDATE "claude_accounts" SET "owner_unit" = 4 WHERE "id" = 'team'"#, vec![])
    .await;

  for (id, kind) in [("own", "refused"), ("team", "limit")] {
    scratch
      .run(
        r#"INSERT INTO "settings" ("key", "value") VALUES ($1, $2)"#,
        vec![format!("rest_until:{id}").into(), format!("{until} {kind} {now}").into()],
      )
      .await;
  }

  crate::support::rows::supervisor(scratch.db(), "u11", &[("owner_account", PERSON.into())]).await;
  consumer.register(&ground);
  consumer.answers("order", json!({ "sources": ["personal", "organisation"] }));

  let read = road_read(front(ground).await).await;

  assert_eq!(read["closed"], json!({ "why": "limit", "until": until }), "{read}");
  consumer.down().await;
  serving.abort();
}

// A supply that is shut is a road that does not answer, though the person's own login is open: here the order
// names the organisation alone, which holds nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_road_whose_supply_is_shut_answers_nothing() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = account_service().await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);
  let ground = ground_with(scratch.db().clone(), home.path(), &vars);
  let consumer = Consumer::stand().await;
  let login = home.path().join("login").to_string_lossy().into_owned();

  signed_in(std::path::Path::new(&login));
  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  account(&scratch, "own", &login, Some(PERSON), None).await;
  crate::support::rows::supervisor(scratch.db(), "u11", &[("owner_account", PERSON.into())]).await;
  consumer.register(&ground);
  consumer.answers("order", json!({ "sources": ["organisation"] }));

  let read = road_read(front(ground).await).await;

  assert_eq!(read["answers"], false, "{read}");
  assert_eq!(read["closed"]["why"], "no-organisation", "{read}");
  consumer.down().await;
  serving.abort();
}
