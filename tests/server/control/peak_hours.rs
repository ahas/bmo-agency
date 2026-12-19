//! The routes that add, change and remove a provider's windows of peak hours (docs/peak-hours.md), and what the
//! providers answer of them.

use serde_json::{Value, json};

use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";

async fn ask(
  port: u16,
  method: reqwest::Method,
  path: &str,
  member: Option<&str>,
  body: Option<Value>,
) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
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

#[tokio::test(flavor = "multi_thread")]
async fn a_window_is_added_changed_and_removed_and_its_provider_answers_it() {
  use reqwest::Method as M;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  // The relations the account service answers, which hold no administrator.
  crate::support::relations::Stub::on(scratch.db(), &data).await;
  // The seeds aside, so what stands is what this test writes.
  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;

  scratch.run(r#"DELETE FROM "provider_peak_hours""#, vec![]).await;

  let form =
    json!({ "days": [3, 1], "starts": "22:00", "ends": "02:00", "timezone": "America/Los_Angeles" });
  let path = "/providers/claude-code/peak-hours";
  let (status, added) = ask(port, M::POST, path, None, Some(form.clone())).await;

  assert_eq!(status, 201, "{added}");
  assert_eq!(added["days"], json!([1, 3]));
  assert_eq!(added["ends"], json!("02:00"));
  assert_eq!(
    added["endsAt"].as_i64().unwrap() - added["startsAt"].as_i64().unwrap(),
    4 * 60 * 60,
    "{added}"
  );

  for (field, value) in [
    ("days", json!([])),
    ("days", json!([0])),
    ("days", json!([1, 1])),
    ("starts", json!("9:00")),
    ("ends", json!("24:00")),
    ("timezone", json!("Mars/Base")),
    ("note", json!("x")),
  ] {
    let mut wrong = form.clone();

    wrong[field] = value;

    let (status, refused) = ask(port, M::POST, path, None, Some(wrong)).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some(field)), "{refused}");
  }

  let one = format!("{path}/{}", added["id"]);
  let (status, changed) = ask(port, M::PATCH, &one, None, Some(json!({ "ends": "23:00" }))).await;

  assert_eq!((status, &changed["ends"], &changed["starts"]), (200, &json!("23:00"), &json!("22:00")));

  let (_, shown) = ask(port, M::GET, "/providers/claude-code", None, None).await;

  assert_eq!(shown["peakHours"], json!([changed]), "{shown}");

  // Another provider's path finds it not, and no unknown provider holds one.
  let elsewhere = format!("/providers/codex/peak-hours/{}", added["id"]);

  assert_eq!(ask(port, M::DELETE, &elsewhere, None, None).await.0, 404);
  assert_eq!(
    ask(port, M::POST, "/providers/nobody/peak-hours", None, Some(form.clone())).await.0,
    404
  );

  // A member writes none.
  for (method, target) in [(M::POST, path), (M::PATCH, one.as_str()), (M::DELETE, one.as_str())] {
    let (status, refused) = ask(port, method, target, Some("8"), Some(form.clone())).await;

    assert_eq!((status, &refused["code"]), (403, &json!("forbidden")), "{refused}");
  }

  assert_eq!(ask(port, M::DELETE, &one, None, None).await.0, 204);
  assert_eq!(ask(port, M::GET, "/providers/claude-code", None, None).await.1["peakHours"], json!([]));

  // A custom provider answers its own hours, not those of the registry's provider whose road it goes out on, and
  // its removal takes them with it.
  let custom = json!({
    "name": "lab-one",
    "protocol": "openai",
    "addresses": [{ "node": "main", "url": "https://engine.test/v1/chat/completions" }],
    "account": 7,
  });

  assert_eq!(ask(port, M::POST, "/providers", None, Some(custom)).await.0, 201);
  assert_eq!(
    ask(port, M::POST, "/providers/registered/peak-hours", None, Some(form.clone())).await.0,
    201
  );
  assert_eq!(ask(port, M::GET, "/providers/lab-one", None, None).await.1["peakHours"], json!([]));
  assert_eq!(ask(port, M::POST, "/providers/lab-one/peak-hours", None, Some(form)).await.0, 201);
  assert_eq!(ask(port, M::DELETE, "/providers/lab-one", None, None).await.0, 204);
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "provider_peak_hours" WHERE "provider" = 'lab-one'"#, vec![])
      .await,
    0
  );
}
