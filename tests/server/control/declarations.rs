//! The declarations' routes (docs/api.md, 「declarations」; docs/role-agents.md, 「The agents an account is given」):
//! the platform's own call declares, changes and removes; a person who heads no unit is refused; a fixed
//! declaration's change is laid on every agent given of it, and the person's own change to such an agent is refused;
//! a declaration holds fixed only the groups it names; a locked role refuses a unit's declaration of it; and no seat
//! is filed under a unit.

use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::places::Ground;
use agency_server::role_agents;
use agency_server::role_agents::RoleAgent;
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

  // The relations the account service answers, which hold no administrator.
  crate::support::relations::Stub::on(scratch.db(), &home.join("data")).await;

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
    copied_from: None,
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

  // Its roads are the declaration's as much as its words are: no road of it is added, moved or removed below.
  for (method, path, body) in [
    (
      reqwest::Method::POST,
      "/role-agents/making-u7/roads",
      Some(json!({ "provider": "deepseek", "model": "deepseek-pro" })),
    ),
    (reqwest::Method::DELETE, "/role-agents/making-u7/roads/0", None),
  ] {
    let (status, refused) = call(port, method, path, Some("7"), body).await;

    assert_eq!((status, refused["code"].as_str()), (403, Some("declared-fixed")), "{path}: {refused}");
  }

  // The terms a declaration holds its agents to are its own: an agent's change that names them writes none.
  let (status, _) = call(
    port,
    reqwest::Method::PATCH,
    "/role-agents/making-u7",
    Some("7"),
    Some(json!({ "editable": true, "fixed": [], "locked": true, "label": "mine" })),
  )
  .await;
  let held = role_agents::named(scratch.db(), "making-u7").await.unwrap().unwrap();

  assert_eq!(status, 200);
  assert_eq!(
    (held.editable, held.fixed_groups().len(), held.locked),
    (false, 5, false),
    "the given agent stays fixed in every group and locks nothing"
  );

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

// A declaration holds fixed only the groups it names: a person changes the rest of an agent given of it, and its
// change of a fixed group is laid on that agent while one of a free group is not; a locked role refuses a unit's
// declaration of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_declaration_holds_fixed_the_groups_it_names_and_its_lock_refuses_the_units_below() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let port = front(ground(&scratch, home.path()).await).await;

  let (status, made) = call(
    port,
    reqwest::Method::POST,
    "/declarations",
    None,
    Some(json!({ "role": "making", "prompt": "Declared words.", "fixed": ["switch"], "locked": true })),
  )
  .await;

  assert_eq!(status, 201, "{made}");
  assert_eq!(
    (&made["fixed"], &made["editable"], &made["locked"]),
    (&json!(["switch"]), &json!(false), &json!(true))
  );

  let given = RoleAgent {
    name: "making-u7".to_owned(),
    owner_account: Some(7),
    declared: false,
    declared_from: Some("making-p".to_owned()),
    copied_from: None,
    fixed: Vec::new(),
    locked: false,
    editable: true,
    ..role_agents::named(scratch.db(), "making-p").await.unwrap().unwrap()
  };

  role_agents::write(scratch.db(), &given).await.unwrap();

  let change =
    |body: Value| call(port, reqwest::Method::PATCH, "/role-agents/making-u7", Some("7"), Some(body));
  let (status, free) = change(json!({ "prompt": "My own words." })).await;

  assert_eq!(status, 200, "the instructions are left free: {free}");

  let (status, refused) = change(json!({ "enabled": false })).await;

  assert_eq!((status, refused["code"].as_str()), (403, Some("declared-fixed")), "{refused}");

  for body in [json!({ "prompt": "Changed words." }), json!({ "enabled": false })] {
    let (status, changed) =
      call(port, reqwest::Method::PATCH, "/declarations/making-p", None, Some(body)).await;

    assert_eq!(status, 200, "{changed}");
  }

  let laid = role_agents::named(scratch.db(), "making-u7").await.unwrap().unwrap();

  assert_eq!(
    (laid.prompt.as_deref(), laid.enabled),
    (Some("My own words."), false),
    "the fixed switch is laid on the agent, the free words stay the person's"
  );

  let (status, locked) = call(
    port,
    reqwest::Method::POST,
    "/declarations",
    None,
    Some(json!({ "role": "making", "unit": 4 })),
  )
  .await;

  assert_eq!((status, locked["code"].as_str()), (403, Some("declaration-locked")), "{locked}");

  let (status, wrong) = call(
    port,
    reqwest::Method::PATCH,
    "/declarations/making-p",
    None,
    Some(json!({ "fixed": ["roads", "everything"] })),
  )
  .await;

  assert_eq!(status, 422, "{wrong}");
}
