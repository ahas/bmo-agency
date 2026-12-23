//! A person's own rest hours (docs/peak-hours.md, 「A person's own rest hours」): their windows beside the platform's,
//! the providers they take none of the platform's for, theirs alone.

use reqwest::Method as M;
use serde_json::{Value, json};

use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";

async fn ask(port: u16, method: M, path: &str, member: Option<&str>, body: Option<Value>) -> (u16, Value) {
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
async fn a_person_writes_their_own_windows_beside_the_platform_s() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  crate::support::relations::Stub::on(scratch.db(), &data).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;

  crate::support::rows::no_rest_windows(&scratch).await;

  // Another person's custom provider is not theirs to be told of, whatever windows name it.
  let custom = json!({
    "name": "lab-one",
    "protocol": "openai",
    "addresses": [{ "node": "main", "url": "https://engine.test/v1/chat/completions" }],
    "account": 8,
  });

  assert_eq!(ask(port, M::POST, "/providers", None, Some(custom)).await.0, 201);

  let form = |providers: Value| json!({ "providers": providers, "days": [5, 2], "starts": "09:00", "ends": "10:00", "timezone": "Asia/Seoul" });

  for providers in [json!(["deepseek", "lab-one"]), json!(["lab-one"]), Value::Null] {
    assert_eq!(ask(port, M::POST, "/peak-hours", None, Some(form(providers))).await.0, 201);
  }

  let path = "/own-agents/7/rest-hours";
  let (status, listed) = ask(port, M::GET, path, Some("7"), None).await;

  assert_eq!(status, 200, "{listed}");
  assert_eq!((&listed["windows"], &listed["withoutDefaults"]), (&json!([]), &json!([])));
  assert_eq!(
    listed["defaults"]
      .as_array()
      .unwrap()
      .iter()
      .map(|held| held["providers"].clone())
      .collect::<Vec<_>>(),
    [json!(["deepseek"]), Value::Null]
  );
  assert!(!listed.to_string().contains("lab-one"), "{listed}");

  let (status, added) = ask(port, M::POST, path, Some("7"), Some(form(json!(["deepseek"])))).await;

  assert_eq!((status, &added["days"]), (201, &json!([2, 5])), "{added}");

  let one = format!("{path}/{}", added["id"]);
  let (status, changed) = ask(port, M::PUT, &one, Some("7"), Some(form(Value::Null))).await;

  assert_eq!((status, &changed["providers"]), (200, &Value::Null), "{changed}");

  let (status, kept) =
    ask(port, M::PUT, path, Some("7"), Some(json!({ "withoutDefaults": ["deepseek"] }))).await;

  assert_eq!(
    (status, &kept["withoutDefaults"], &kept["windows"]),
    (200, &json!(["deepseek"]), &json!([changed])),
    "{kept}"
  );

  for (method, target, field, body) in [
    (M::POST, path, "providers", form(json!(["lab-one"]))),
    (M::PUT, one.as_str(), "providers", form(json!([]))),
    (M::PUT, path, "withoutDefaults", json!({})),
    (M::PUT, path, "withoutDefaults", json!({ "withoutDefaults": ["lab-one"] })),
    (M::PUT, path, "note", json!({ "withoutDefaults": [], "note": 1 })),
  ] {
    let (status, refused) = ask(port, method, target, Some("7"), Some(body)).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some(field)), "{refused}");
  }

  // Another person signed in reaches none of it, and on their own path finds none of this person's windows.
  for (method, target) in [
    (M::GET, path),
    (M::POST, path),
    (M::PUT, path),
    (M::PUT, one.as_str()),
    (M::DELETE, one.as_str()),
  ] {
    let (status, refused) = ask(port, method, target, Some("8"), Some(form(Value::Null))).await;

    assert_eq!((status, &refused["code"]), (403, &json!("forbidden")), "{refused}");
  }

  let theirs = format!("/own-agents/8/rest-hours/{}", added["id"]);

  assert_eq!(ask(port, M::PUT, &theirs, Some("8"), Some(form(Value::Null))).await.0, 404);
  assert_eq!(ask(port, M::DELETE, &theirs, Some("8"), None).await.0, 404);

  // Nor is a platform window theirs to change.
  let platform = format!("{path}/{}", listed["defaults"][0]["id"]);

  assert_eq!(ask(port, M::DELETE, &platform, Some("7"), None).await.0, 404);
  assert_eq!(ask(port, M::DELETE, &one, Some("7"), None).await.0, 204);
  assert_eq!(ask(port, M::GET, path, Some("7"), None).await.1["windows"], json!([]));

  // A custom provider's removal takes its name off what accounts keep.
  let (_, lab) =
    ask(port, M::POST, "/own-agents/8/rest-hours", Some("8"), Some(form(json!(["lab-one"])))).await;

  assert_eq!(lab["providers"], json!(["lab-one"]));
  assert_eq!(
    ask(
      port,
      M::PUT,
      "/own-agents/8/rest-hours",
      Some("8"),
      Some(json!({ "withoutDefaults": ["lab-one"] }))
    )
    .await
    .0,
    200
  );
  assert_eq!(ask(port, M::DELETE, "/providers/lab-one", None, None).await.0, 204);

  let (_, after) = ask(port, M::GET, "/own-agents/8/rest-hours", Some("8"), None).await;

  assert_eq!((&after["windows"], &after["withoutDefaults"]), (&json!([]), &json!([])), "{after}");
}
