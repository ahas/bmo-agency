//! The credentials a road may name, in one read (docs/api.md, 「The credentials a road may name」): a person reads
//! their own keys and never another person's, each with whether their supply order holds its source; the platform
//! reads its own; a unit's read is its own keys'; no secret is answered; and a road naming a key is judged against
//! its road and its row's owner.

use std::sync::Arc;

use agency_server::control::{Front, router};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::ground_on;
use crate::support::scratch::Scratch;
use crate::support::supply::Consumer;

const TOKEN: &str = "secret";

// A call to the front, as the platform where `person` is none, else as that member.
async fn read(port: u16, path: &str, person: Option<&str>) -> (u16, Value) {
  let mut asked = reqwest::Client::new().get(format!("http://127.0.0.1:{port}{path}")).bearer_auth(TOKEN);

  if let Some(person) = person {
    asked = asked.header("Owner-Key", person).header("Owner-Role", "member");
  }

  let answer = asked.send().await.unwrap();

  (answer.status().as_u16(), answer.json::<Value>().await.unwrap_or(Value::Null))
}

async fn key(scratch: &Scratch, person: Option<i64>, unit: Option<i64>, enabled: bool) -> String {
  let row = store::one(
    scratch.db(),
    r#"INSERT INTO "personal_supply" ("owner_account", "owner_unit", "road", "secret", "place", "added_at", "enabled")
       VALUES ($1, $2, 'deepseek', 'a-secret-' || gen_random_uuid()::text, 1, 0, $3) RETURNING "id""#,
    vec![person.into(), unit.into(), enabled.into()],
  )
  .await
  .unwrap()
  .unwrap();

  format!("key:{}", row.try_get::<i64>("", "id").unwrap())
}

fn references(read: &Value) -> Vec<(String, String, String)> {
  read["items"]
    .as_array()
    .unwrap()
    .iter()
    .filter(|item| item["kind"] == "key")
    .map(|item| {
      (
        item["reference"].as_str().unwrap().to_owned(),
        item["owner"].as_str().unwrap().to_owned(),
        item["state"].as_str().unwrap().to_owned(),
      )
    })
    .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn each_holder_reads_the_credentials_it_may_name_and_a_person_whether_their_order_holds_them() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  // The relations the account service answers, which hold no administrator.
  crate::support::relations::Stub::on(scratch.db(), &home.path().join("data")).await;
  let ground = ground_on(scratch.db().clone(), home.path());
  let consumer = Consumer::stand().await;
  let platform = key(&scratch, None, None, true).await;
  let own = key(&scratch, Some(7), None, true).await;
  let own_off = key(&scratch, Some(7), None, false).await;
  let others = key(&scratch, Some(8), None, true).await;
  let units = key(&scratch, None, Some(4), true).await;

  consumer.register(&ground);
  // The person's organisation keeps them off their own keys: their order names no source of theirs.
  consumer.answers("order", json!({ "sources": ["plan"] }));

  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), Arc::new(ground)).unwrap()));
  let served = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let (status, persons) = read(port, "/credentials", Some("7")).await;

  assert_eq!(status, 200, "{persons}");
  assert_eq!((&persons["holder"], &persons["order"]), (&json!("person"), &json!(["plan"])));
  assert_eq!(
    references(&persons),
    [
      (own.clone(), "person".to_owned(), "open".to_owned()),
      (own_off.clone(), "person".to_owned(), "off".to_owned())
    ],
    "their own keys alone, never another person's, the platform's or a unit off their path"
  );
  assert_eq!(
    persons["items"][0]["closed"],
    json!(format!(
      "the road names {own}, whose source personal the person's supply order does not hold"
    ))
  );
  assert!(!persons.to_string().contains("a-secret-"), "no secret is answered: {persons}");

  let (status, platforms) = read(port, "/credentials", None).await;

  assert_eq!(status, 200, "{platforms}");
  assert_eq!(references(&platforms), [(platform, "none".to_owned(), "open".to_owned())]);
  assert_eq!(
    platforms["items"][0]["closed"],
    Value::Null,
    "the platform's rows walk no person's order"
  );

  let (status, unit) = read(port, "/credentials?unit=4", None).await;

  assert_eq!(status, 200, "{unit}");
  assert_eq!(references(&unit), [(units, "unit".to_owned(), "open".to_owned())]);
  assert!(!references(&unit).iter().any(|(reference, ..)| *reference == others));

  // The platform reads a person's rows as that person reads them; another person may not, and a read names a unit or
  // an account, never both.
  let (status, theirs) = read(port, "/credentials?account=7", None).await;

  assert_eq!(status, 200, "{theirs}");
  assert_eq!((&theirs["holder"], references(&theirs)), (&json!("person"), references(&persons)));
  let (status, platform_read) = read(port, "/credentials", None).await;

  assert_eq!(status, 200, "{platform_read}");
  assert_eq!(platform_read["holder"], json!("none"));
  assert_eq!(read(port, "/credentials?account=7", Some("8")).await.0, 403);
  assert_eq!(read(port, "/credentials?account=7&unit=4", None).await.0, 422);

  served.abort();
  consumer.down().await;
}

fn road(provider: &str, account: &str) -> agency_server::order::Entry {
  agency_server::order::Entry {
    provider: provider.to_owned(),
    account: Some(account.to_owned()),
    model: "a-model".to_owned(),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  }
}

// A gateway road names one key by its row, which must be a key of that road the row's owner may use: on a row of the
// platform's the platform's own keys alone, on a person's their own, never on Claude Code, which names its logins, and
// never on the registry's provider (docs/supply.md, 「A road naming a credential」).
#[tokio::test(flavor = "multi_thread")]
async fn a_gateway_road_names_a_key_of_its_own_road_its_rows_owner_may_use() {
  use agency_server::control::role_agents::account_judged;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  // The relations the account service answers, which hold no administrator.
  crate::support::relations::Stub::on(scratch.db(), &home.path().join("data")).await;
  let ground = ground_on(scratch.db().clone(), home.path());
  let platform = key(&scratch, None, None, true).await;
  let persons = key(&scratch, Some(7), None, true).await;

  for (provider, account, owner, why) in [
    ("deepseek", persons.as_str(), None, "a person's key on the platform's row"),
    ("deepseek", platform.as_str(), Some(7), "the platform's key on a person's row"),
    ("openrouter", platform.as_str(), None, "a key of another road"),
    ("deepseek", "key:999999", None, "a key no one holds"),
    ("claude-code", platform.as_str(), None, "a key on the road that names its logins"),
    ("registered", platform.as_str(), None, "a key on the registry's provider"),
  ] {
    let refused = account_judged(&ground, &road(provider, account), owner, None).await.unwrap_err();

    assert!(refused.error.starts_with("account:"), "{why}: {}", refused.error);
  }

  account_judged(&ground, &road("deepseek", &platform), None, None).await.unwrap();
  account_judged(&ground, &road("deepseek", &persons), Some(7), None).await.unwrap();
}
