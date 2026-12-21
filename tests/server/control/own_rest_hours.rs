//! A person's own rest hours (docs/peak-hours.md, 「A person's own rest hours」): the provider's held until they set
//! their own, written and taken away whole, theirs alone.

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

fn of<'a>(listed: &'a Value, name: &str) -> Option<&'a Value> {
  listed["providers"].as_array().unwrap().iter().find(|provider| provider["name"] == name)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_holds_the_provider_s_hours_until_they_write_their_own() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  crate::support::relations::Stub::on(scratch.db(), &data).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;

  scratch.run(r#"DELETE FROM "provider_peak_hours""#, vec![]).await;

  let form = json!({ "days": [3, 1], "starts": "01:00", "ends": "04:00", "timezone": "UTC" });
  let (status, admin) =
    ask(port, M::POST, "/providers/deepseek/peak-hours", None, Some(form.clone())).await;

  assert_eq!(status, 201, "{admin}");

  // Another person's custom provider is not theirs to be told of, whatever hours it holds.
  let custom = json!({
    "name": "lab-one",
    "protocol": "openai",
    "addresses": [{ "node": "main", "url": "https://engine.test/v1/chat/completions" }],
    "account": 8,
  });

  assert_eq!(ask(port, M::POST, "/providers", None, Some(custom)).await.0, 201);
  assert_eq!(
    ask(port, M::POST, "/providers/lab-one/peak-hours", None, Some(form.clone())).await.0,
    201
  );

  let path = "/own-agents/7/rest-hours";
  let one = "/own-agents/7/rest-hours/deepseek";
  let (status, listed) = ask(port, M::GET, path, Some("7"), None).await;

  assert_eq!(status, 200, "{listed}");

  let held = of(&listed, "deepseek").unwrap();

  assert_eq!((&held["own"], &held["windows"]), (&json!(false), &json!([admin])), "{held}");
  assert_eq!(held["defaults"], json!([admin]));
  assert_eq!(of(&listed, "claude-code").unwrap()["windows"], json!([]));
  assert_eq!(of(&listed, "lab-one"), None);

  let own = json!({ "windows": [{ "days": [5, 2], "starts": "09:00", "ends": "10:00", "timezone": "Asia/Seoul" }] });
  let (status, written) = ask(port, M::PUT, one, Some("7"), Some(own.clone())).await;

  assert_eq!(status, 200, "{written}");
  assert_eq!((&written["own"], &written["defaults"]), (&json!(true), &json!([admin])));
  assert_eq!(
    (
      &written["windows"][0]["id"],
      &written["windows"][0]["days"],
      &written["windows"][0]["starts"]
    ),
    (&Value::Null, &json!([2, 5]), &json!("09:00"))
  );
  assert_eq!(of(&ask(port, M::GET, path, Some("7"), None).await.1, "deepseek").unwrap(), &written);

  // An empty list is the person's own, not the provider's come back.
  let (_, emptied) = ask(port, M::PUT, one, Some("7"), Some(json!({ "windows": [] }))).await;

  assert_eq!((&emptied["own"], &emptied["windows"]), (&json!(true), &json!([])), "{emptied}");

  for (field, body) in [
    ("windows", json!({})),
    ("windows", json!({ "windows": vec![form.clone(); 33] })),
    ("note", json!({ "windows": [], "note": 1 })),
    (
      "starts",
      json!({ "windows": [{ "days": [1], "starts": "9", "ends": "10:00", "timezone": "UTC" }] }),
    ),
  ] {
    let (status, refused) = ask(port, M::PUT, one, Some("7"), Some(body)).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some(field)), "{refused}");
  }

  for name in ["nobody", "lab-one"] {
    let target = format!("{path}/{name}");

    assert_eq!(ask(port, M::PUT, &target, Some("7"), Some(own.clone())).await.0, 404, "{name}");
  }

  for (method, target) in [(M::GET, path), (M::PUT, one), (M::DELETE, one)] {
    let (status, refused) = ask(port, method, target, Some("8"), Some(own.clone())).await;

    assert_eq!((status, &refused["code"]), (403, &json!("forbidden")), "{refused}");
  }

  let (status, back) = ask(port, M::DELETE, one, Some("7"), None).await;

  assert_eq!(
    (status, &back["own"], &back["windows"]),
    (200, &json!(false), &json!([admin])),
    "{back}"
  );

  // A custom provider's removal takes every account's list for it.
  let theirs = "/own-agents/8/rest-hours/lab-one";

  assert_eq!(ask(port, M::PUT, theirs, Some("8"), Some(own)).await.0, 200);
  assert_eq!(ask(port, M::DELETE, "/providers/lab-one", None, None).await.0, 204);
  assert_eq!(scratch.count(r#"SELECT count(*) FROM "account_rest_hours""#, vec![]).await, 0);
}
