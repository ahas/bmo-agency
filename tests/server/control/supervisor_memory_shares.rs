//! The supervisors a supervisor shares its memories with (docs/supervisors.md, 「Sharing memories」): who may pair
//! them, which partners it can read, and what taking a pair off does.

use reqwest::Method as M;
use serde_json::{Value, json};

use crate::support::relations::Stub;
use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";

async fn ask(port: u16, method: M, name: &str, member: Option<&str>, body: Option<Value>) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}/supervisors/{name}/memory-shares"))
    .bearer_auth(TOKEN);

  if let Some(member) = member {
    request = request.header("owner-key", member);
  }

  if let Some(body) = body {
    request = request.json(&body);
  }

  let answer = request.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

async fn read(port: u16, name: &str) -> Value {
  let (status, answer) = ask(port, M::GET, name, None, None).await;

  assert_eq!(status, 200, "{answer}");
  answer
}

fn partner(name: &str) -> Value {
  json!({ "name": name, "label": Value::Null, "ownerAccount": 8 })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pair_is_made_only_between_supervisors_one_person_may_change_and_both_owners_reach() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();

  let stub = Stub::on(scratch.db(), &data).await;

  stub.admin(3);
  supervisor(scratch.db(), "mine", &[("owner_account", 8i64.into())]).await;
  supervisor(scratch.db(), "theirs", &[("owner_account", 9i64.into())]).await;
  supervisor(scratch.db(), "nobodys", &[("owner_account", Option::<i64>::None.into())]).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;
  let pairs = r#"SELECT count(*) FROM "supervisor_memory_shares""#;
  let with = |name: &str| Some(json!({ "with": [name] }));

  // Editor on the one side alone, and an administrator who may change both while their owners do not reach
  // each other's.
  for member in ["8", "3"] {
    let (status, answer) = ask(port, M::PUT, "mine", Some(member), with("theirs")).await;

    assert_eq!(status, 403, "{member}: {answer}");
  }

  for name in ["mine", "absent", "nobodys"] {
    let (status, answer) = ask(port, M::PUT, "mine", Some("8"), with(name)).await;

    assert_eq!(status, 400, "{name}: {answer}");
  }

  assert_eq!(scratch.count(pairs, vec![]).await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_partner_is_read_while_the_pair_stands_and_taking_it_off_starts_both_afresh() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();

  let stub = Stub::on(scratch.db(), &data).await;

  for name in ["one", "three", "two"] {
    supervisor(scratch.db(), name, &[("owner_account", 8i64.into()), ("session_id", name.into())]).await;
  }

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;
  let (status, saved) =
    ask(port, M::PUT, "one", Some("8"), Some(json!({ "with": ["two", "three"] }))).await;

  assert_eq!(status, 200, "{saved}");
  assert_eq!(saved["with"], json!(["three", "two"]));
  assert_eq!(saved["reads"], json!([partner("three"), partner("two")]));
  // Both ways, and never from one partner to another.
  assert_eq!(read(port, "two").await, json!({ "with": ["one"], "reads": [partner("one")] }));

  scratch
    .run(r#"INSERT INTO "supervisor_settings" ("agent", "brain_on") VALUES ('two', 0)"#, vec![])
    .await;
  assert_eq!(read(port, "two").await, json!({ "with": ["one"], "reads": [] }));

  stub.answering(false);
  assert_eq!(read(port, "one").await, json!({ "with": ["three", "two"], "reads": [] }));
  stub.answering(true);

  // Either side takes the pair off.
  let (status, saved) = ask(port, M::PUT, "two", Some("8"), Some(json!({ "with": [] }))).await;

  assert_eq!(status, 200, "{saved}");
  assert_eq!(read(port, "one").await, json!({ "with": ["three"], "reads": [partner("three")] }));

  let reset = |name: &str| format!(r#"SELECT count(*) FROM "session_resets" WHERE "agent" = '{name}'"#);

  assert_eq!(scratch.count(&reset("one"), vec![]).await, 1);
  assert_eq!(scratch.count(&reset("two"), vec![]).await, 1);
  assert_eq!(scratch.count(&reset("three"), vec![]).await, 0);

  let removed = reqwest::Client::new()
    .delete(format!("http://127.0.0.1:{port}/supervisors/three"))
    .bearer_auth(TOKEN)
    .send()
    .await
    .unwrap();

  assert!(removed.status().is_success(), "{}", removed.status());
  assert_eq!(scratch.count(r#"SELECT count(*) FROM "supervisor_memory_shares""#, vec![]).await, 0);
}
