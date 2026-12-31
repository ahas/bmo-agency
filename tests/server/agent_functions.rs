//! The agent picked for each feature (docs/agent-roles.md, 「A feature's agent」): picked, switched off and left
//! to the default by an administrator alone, asked by the feature's name, and resting with its reason.

use reqwest::Method as M;
use serde_json::{Value, json};

use crate::support::grounds;
use crate::support::relations::Stub;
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
async fn a_feature_s_agent_is_an_administrator_s_to_pick_and_a_resting_one_says_why_and_where() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  grounds::deepseek_road(home.path());

  let stub = Stub::on(scratch.db(), &data).await;

  stub.admin(3);

  grounds::settled(scratch.db(), home.path()).await;

  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'deepseek', "model" = 'deepseek-flash', "effort" = NULL
         WHERE "name" = 'translator-01'"#,
      vec![],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;
  let pick = |agent: Value| Some(json!({ "agent": agent }));
  let path = "/agent-functions/picture-reader";
  let asked = "/agent-answers/picture-reader";

  // A role waiting for a model is listed with what was looked at, a feature with the roads it passed over.
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value")
         VALUES ('translator_road_wanting', '[{"provider":"registered","model":"small","code":"not-owner"}]')"#,
      vec![],
    )
    .await;
  let (_, listed) = ask(port, M::GET, "/agent-functions", Some("3"), None).await;
  assert_eq!(
    listed["wanting"],
    json!([{ "role": "translator", "label": "Translator",
      "models": [{ "provider": "registered", "model": "small", "code": "not-owner" }] }])
  );
  assert_eq!(listed["functions"][0]["passed"], json!([]));

  for (method, at, body) in [(M::GET, "/agent-functions", None), (M::PUT, path, pick(json!("off")))] {
    let (status, answer) = ask(port, method, at, Some("8"), body).await;

    assert_eq!(status, 403, "{answer}");
  }

  let (status, picked) = ask(port, M::PUT, path, Some("3"), pick(json!("translator-01"))).await;
  assert_eq!(status, 200, "{picked}");
  assert_eq!(
    (picked["agent"].as_str(), picked["provider"].as_str(), picked["model"].as_str()),
    (Some("translator-01"), Some("deepseek"), Some("deepseek-flash"))
  );
  let (status, ready) = ask(port, M::GET, asked, None, None).await;
  assert_eq!((status, ready["model"].as_str()), (200, Some("deepseek-flash")), "{ready}");

  // A picked agent switched off rests the feature: no other agent stands in.
  scratch
    .run(r#"UPDATE "role_agents" SET "enabled" = 0 WHERE "name" = 'translator-01'"#, vec![])
    .await;
  let (status, refused) = ask(port, M::GET, asked, None, None).await;
  assert_eq!((status, refused["error"]["code"].as_str()), (409, Some("agent-off")), "{refused}");
  assert!(refused["error"]["message"].as_str().unwrap().contains("agents by feature"), "{refused}");

  let (status, off) = ask(port, M::PUT, path, Some("3"), pick(json!("off"))).await;
  assert_eq!((status, off["code"].as_str()), (200, Some("function-off")), "{off}");
  let (status, refused) = ask(port, M::GET, asked, None, None).await;
  assert_eq!((status, refused["error"]["code"].as_str()), (409, Some("function-off")), "{refused}");

  let (status, unknown) = ask(port, M::PUT, path, Some("3"), pick(json!("nobody"))).await;
  assert_eq!((status, unknown["code"].as_str()), (422, Some("unknown-agent")), "{unknown}");

  let (status, back) = ask(port, M::PUT, path, Some("3"), pick(Value::Null)).await;
  assert_eq!((status, &back["agent"]), (200, &Value::Null), "{back}");

  // A research nobody picked for is on and lists no road; its review takes its role's, then the picked agent's
  // every road in order.
  let (_, read) = ask(port, M::GET, "/roles/voyager", None, None).await;
  let functions = |read: &Value| -> Vec<(String, bool, Vec<String>)> {
    read["functions"]
      .as_array()
      .unwrap()
      .iter()
      .map(|function| {
        let roads = function["roads"].as_array().unwrap();
        let roads = roads.iter().map(|road| road["model"].as_str().unwrap().to_owned()).collect();

        (function["name"].as_str().unwrap().to_owned(), function["on"].as_bool().unwrap(), roads)
      })
      .collect()
  };
  let named = |name: &str, on: bool, roads: &[&str]| {
    (name.to_owned(), on, roads.iter().map(|road| (*road).to_owned()).collect::<Vec<_>>())
  };

  assert_eq!(functions(&read), [named("research", true, &[]), named("research-review", true, &[])]);

  scratch
    .run(
      r#"UPDATE "role_agents" SET "enabled" = 1,
           "fallbacks" = '[{"provider":"deepseek","model":"deepseek-pro"}]' WHERE "name" = 'translator-01'"#,
      vec![],
    )
    .await;
  ask(port, M::PUT, "/agent-functions/research", Some("3"), pick(json!("translator-01"))).await;
  ask(port, M::PUT, "/agent-functions/research-review", Some("3"), pick(json!("off"))).await;
  let (_, read) = ask(port, M::GET, "/roles/voyager", None, None).await;

  assert_eq!(
    functions(&read),
    [
      named("research", true, &["deepseek-flash", "deepseek-pro"]),
      named("research-review", false, &[])
    ]
  );
}
