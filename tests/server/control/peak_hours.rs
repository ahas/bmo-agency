//! The routes that add, change and remove the platform's windows of peak hours (docs/peak-hours.md), and what the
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
async fn a_window_is_added_changed_and_removed_and_the_providers_it_is_for_answer_it() {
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

  crate::support::rows::no_rest_windows(&scratch).await;

  let form = json!({ "providers": ["claude-code"], "days": [3, 1], "starts": "22:00", "ends": "02:00",
    "timezone": "America/Los_Angeles" });
  let path = "/peak-hours";
  let (status, added) = ask(port, M::POST, path, None, Some(form.clone())).await;

  assert_eq!(status, 201, "{added}");
  assert_eq!(added["providers"], json!(["claude-code"]));
  assert_eq!(added["days"], json!([1, 3]));
  assert_eq!(
    added["endsAt"].as_i64().unwrap() - added["startsAt"].as_i64().unwrap(),
    4 * 60 * 60,
    "{added}"
  );

  for (field, value) in [
    ("providers", json!([])),
    ("providers", json!(["nobody"])),
    ("providers", json!(["codex", "codex"])),
    ("providers", json!("codex")),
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

  // A body naming no providers is never read as every provider.
  let mut unnamed = form.clone();

  unnamed.as_object_mut().unwrap().remove("providers");

  let (status, refused) = ask(port, M::POST, path, None, Some(unnamed)).await;

  assert_eq!((status, refused["field"].as_str()), (400, Some("providers")), "{refused}");

  let one = format!("{path}/{}", added["id"]);
  let mut wider = form.clone();

  wider["providers"] = json!(["codex", "claude-code"]);
  wider["ends"] = json!("23:00");

  let (status, changed) = ask(port, M::PUT, &one, None, Some(wider)).await;

  assert_eq!(
    (status, &changed["ends"], &changed["providers"]),
    (200, &json!("23:00"), &json!(["claude-code", "codex"]))
  );

  let shown = async |name: &str| {
    ask(port, M::GET, &format!("/providers/{name}"), None, None).await.1["peakHours"].clone()
  };

  assert_eq!(shown("claude-code").await, json!([changed]));
  assert_eq!(shown("codex").await, json!([changed]));
  assert_eq!(shown("deepseek").await, json!([]));

  // A member writes none.
  for (method, target) in [(M::POST, path), (M::PUT, one.as_str()), (M::DELETE, one.as_str())] {
    let (status, refused) = ask(port, method, target, Some("8"), Some(form.clone())).await;

    assert_eq!((status, &refused["code"]), (403, &json!("forbidden")), "{refused}");
  }

  // An account's own window is none of the platform's.
  crate::support::rows::rest_window(&scratch, Some(7), None, "01:00", "02:00").await;

  let own = scratch.count(r#"SELECT "id" FROM "rest_windows" WHERE "account" = 7"#, vec![]).await;

  assert_eq!(ask(port, M::DELETE, &format!("{path}/{own}"), None, None).await.0, 404);
  assert_eq!(ask(port, M::DELETE, &one, None, None).await.0, 204);
  assert_eq!(ask(port, M::DELETE, &one, None, None).await.0, 404);
  assert_eq!(shown("claude-code").await, json!([]));

  // A custom provider's removal takes the windows that were for it alone, and its name off the others.
  let custom = json!({
    "name": "lab-one",
    "protocol": "openai",
    "addresses": [{ "node": "main", "url": "https://engine.test/v1/chat/completions" }],
    "account": 7,
  });

  assert_eq!(ask(port, M::POST, "/providers", None, Some(custom)).await.0, 201);

  for providers in [json!(["lab-one"]), json!(["lab-one", "codex"]), Value::Null] {
    let mut written = form.clone();

    written["providers"] = providers;
    assert_eq!(ask(port, M::POST, path, None, Some(written)).await.0, 201);
  }

  assert_eq!(shown("lab-one").await.as_array().unwrap().len(), 3);
  assert_eq!(ask(port, M::DELETE, "/providers/lab-one", None, None).await.0, 204);

  let left = shown("codex").await;

  assert_eq!(
    left
      .as_array()
      .unwrap()
      .iter()
      .map(|held| held["providers"].clone())
      .collect::<Vec<_>>(),
    [json!(["codex"]), Value::Null]
  );
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "rest_windows" WHERE "account" IS NULL"#, vec![])
      .await,
    2
  );

  // The platform's list holds so many and no more.
  scratch
    .run(
      r#"INSERT INTO "rest_windows" ("every_provider", "days", "starts", "ends", "timezone", "updated_at")
         SELECT 1, '[1]', '01:00', '02:00', 'UTC', 0 FROM generate_series(1, 98)"#,
      vec![],
    )
    .await;

  let (status, refused) = ask(port, M::POST, path, None, Some(form)).await;

  assert_eq!((status, refused["field"].as_str()), (400, Some("days")), "{refused}");
}
