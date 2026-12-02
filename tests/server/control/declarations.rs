//! The declarations' routes (docs/api.md, 「declarations」; docs/role-agents.md, 「The agents an account is given」):
//! the platform's own call declares, changes and removes; a person who heads no unit is refused; a fixed
//! declaration's change is laid on every agent given of it, and the person's own change to such an agent is refused;
//! and no seat is filed under a unit.

use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::places::Ground;
use agency_server::role_agents::{self, RoleAgent};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::ground_with;
use crate::support::scratch::Scratch;

const TOKEN: &str = "secret";

async fn front(ground: Ground) -> u16 {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), Arc::new(ground)).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  port
}

// A call to the front, as the platform where `person` is none, else as that member.
async fn call(
  port: u16,
  method: reqwest::Method,
  path: &str,
  person: Option<&str>,
  body: Option<Value>,
) -> (u16, Value) {
  let mut asked = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(TOKEN);

  if let Some(person) = person {
    asked = asked.header("Owner-Key", person).header("Owner-Role", "member");
  }

  if let Some(body) = body {
    asked = asked.json(&body);
  }

  let answer = asked.send().await.unwrap();
  let status = answer.status().as_u16();

  (status, answer.json::<Value>().await.unwrap_or(Value::Null))
}

async fn ground(scratch: &Scratch, home: &std::path::Path) -> Ground {
  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
           "line", "provider_order", "fold_ratio")
         VALUES ('making', 'Making', '[]', 1, 0, 1, 1, 'worker', '[]', 0.5)"#,
      vec![],
    )
    .await;

  ground_with(scratch.db().clone(), home, &std::collections::BTreeMap::new())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_platform_declares_and_a_fixed_declaration_s_change_is_laid_on_the_agents_given_of_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let port = front(ground(&scratch, home.path()).await).await;

  let (status, made) = call(
    port,
    reqwest::Method::POST,
    "/declarations",
    None,
    Some(json!({ "role": "making", "prompt": "Declared words.", "editable": false })),
  )
  .await;

  assert_eq!(status, 201, "{made}");
  assert_eq!(made["name"], "making-p");

  let (status, _) = call(
    port,
    reqwest::Method::POST,
    "/declarations",
    Some("7"),
    Some(json!({ "role": "making" })),
  )
  .await;

  assert_eq!(status, 403, "a member who heads no unit declares nothing for the platform");

  let given = RoleAgent {
    name: "making-u7".to_owned(),
    owner_account: Some(7),
    declared: false,
    declared_from: Some("making-p".to_owned()),
    prompt: Some("Declared words.".to_owned()),
    ..role_agents::named(scratch.db(), "making-p").await.unwrap().unwrap()
  };

  role_agents::write(scratch.db(), &given).await.unwrap();

  let (status, changed) = call(
    port,
    reqwest::Method::PATCH,
    "/declarations/making-p",
    None,
    Some(json!({ "prompt": "Changed words." })),
  )
  .await;

  assert_eq!(status, 200, "{changed}");
  assert_eq!(
    role_agents::named(scratch.db(), "making-u7").await.unwrap().unwrap().prompt.as_deref(),
    Some("Changed words."),
    "a fixed declaration's change reaches every agent given of it"
  );

  let (status, refused) = call(
    port,
    reqwest::Method::PATCH,
    "/role-agents/making-u7",
    Some("7"),
    Some(json!({ "prompt": "My own words." })),
  )
  .await;

  assert_eq!((status, refused["code"].as_str()), (403, Some("declared-fixed")), "{refused}");

  let (status, listed) = call(port, reqwest::Method::GET, "/declarations", None, None).await;

  assert_eq!(status, 200);
  assert_eq!(listed["link"], "platform");
  assert_eq!(listed["items"].as_array().map(Vec::len), Some(1));

  let (status, _) = call(port, reqwest::Method::DELETE, "/declarations/making-p", None, None).await;

  assert_eq!(status, 204);
  assert_eq!(
    role_agents::named(scratch.db(), "making-u7").await.unwrap().unwrap().declared_from,
    None,
    "the agents given of a removed declaration stay their people's, naming it no more"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn no_seat_is_filed_under_a_unit() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let port = front(ground(&scratch, home.path()).await).await;

  let (status, refused) = call(
    port,
    reqwest::Method::POST,
    "/role-agents",
    None,
    Some(json!({ "role": "making", "ownerUnit": 4 })),
  )
  .await;

  assert_eq!((status, refused["code"].as_str()), (422, Some("unit-holds-no-seat")), "{refused}");
}
