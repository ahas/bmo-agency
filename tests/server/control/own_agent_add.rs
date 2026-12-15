//! A person's own agent added under a name of their own (docs/api.md, 「own agents」): the name it is shown by is
//! written with it and answered back, a name another of the person's agents is shown by is refused naming the
//! field, and a name out of shape is refused before anything is written.

use std::collections::{BTreeMap, HashMap};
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

// The account service standing in: person 7 under unit 4, every permission left to its default.
async fn chain_service() -> (String, tokio::task::JoinHandle<()>) {
  let app = axum::Router::new().route(
    "/chain/kinds/{key}/resolve",
    axum::routing::get(
      |axum::extract::Path(key): axum::extract::Path<String>,
       axum::extract::Query(_asked): axum::extract::Query<HashMap<String, String>>| async move {
        axum::Json(match key.as_str() {
          "supply.organisation" => json!({ "layers": [], "path": ["platform", "unit:4", "person:7"] }),
          _ => json!({ "layers": [] }),
        })
      },
    ),
  );
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  (address, tokio::spawn(async move { axum::serve(listener, app).await.unwrap() }))
}

async fn front(ground: Ground) -> u16 {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), Arc::new(ground)).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  port
}

async fn add(port: u16, body: Value) -> (u16, Value) {
  let answer = reqwest::Client::new()
    .post(format!("http://127.0.0.1:{port}/own-agents/7"))
    .bearer_auth(TOKEN)
    .header("Owner-Key", "7")
    .header("Owner-Role", "member")
    .json(&body)
    .send()
    .await
    .unwrap();
  let status = answer.status().as_u16();

  (status, answer.json::<Value>().await.unwrap_or(Value::Null))
}

fn template() -> RoleAgent {
  RoleAgent {
    account: None,
    name: "making-01".to_owned(),
    label: None,
    role: "making".to_owned(),
    provider: None,
    model: None,
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    enabled: true,
    keeps_cache: false,
    place: Some("todo".to_owned()),
    rest: false,
    declared: true,
    editable: true,
    fixed: Vec::new(),
    locked: false,
    withdrawn: false,
    declared_from: None,
    declared_by: None,
    copied_from: None,
    sessions: policy::roles::Sessions::default(),
    fold_ratio: None,
    prompt: None,
    bundles: None,
    skills: None,
    mcp_off: Vec::new(),
    added_at: 1,
    owner_account: None,
    owner_unit: None,
    home_node: None,
    follows_asker: None,
    fallbacks: Vec::new(),
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_added_under_a_name_is_shown_by_it_and_a_taken_or_bad_name_is_refused() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = chain_service().await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);
  let ground = ground_with(scratch.db().clone(), home.path(), &vars);

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
           "line", "provider_order", "fold_ratio")
         VALUES ('making', 'Making', '[]', 1, 0, 1, 1, 'worker', '[]', 0.5)"#,
      vec![],
    )
    .await;
  role_agents::write(scratch.db(), &template()).await.unwrap();

  let port = front(ground).await;

  let (status, added) = add(port, json!({ "role": "making", "label": "  Helper  " })).await;

  assert_eq!(status, 201, "{added}");
  assert_eq!(
    added["agent"]["label"],
    json!("Helper"),
    "the name is trimmed and written with the agent"
  );

  let name = added["name"].as_str().unwrap().to_owned();
  let stored = role_agents::named(scratch.db(), &name).await.unwrap().unwrap();

  assert_eq!(stored.label.as_deref(), Some("Helper"));
  assert_eq!(stored.owner_account, Some(7));

  let (status, refused) = add(port, json!({ "role": "making", "label": "Helper" })).await;

  assert_eq!(status, 409, "{refused}");
  assert_eq!(refused["code"], json!("label-taken"));
  assert_eq!(refused["field"], json!("label"));

  let (status, refused) = add(port, json!({ "role": "making", "label": "x".repeat(65) })).await;

  assert_eq!(status, 422, "{refused}");
  assert_eq!(refused["code"], json!("bad-label"));

  let (status, unnamed) = add(port, json!({ "role": "making" })).await;

  assert_eq!(status, 201, "{unnamed}");
  assert_eq!(unnamed["agent"]["label"], Value::Null, "an add naming none is shown by its role");

  serving.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_s_seats_are_not_counted_among_the_person_s_own() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = chain_service().await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);
  let ground = ground_with(scratch.db().clone(), home.path(), &vars);

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
           "line", "provider_order", "fold_ratio")
         VALUES ('making', 'Making', '[]', 1, 0, 1, 1, 'worker', '[]', 0.5)"#,
      vec![],
    )
    .await;

  for number in 0..policy::organisation::ORGANISATION.own_agents.most_agents {
    let copy = RoleAgent {
      name: format!("making-copy-{number}"),
      declared: false,
      owner_account: Some(7),
      place: Some("project-3".to_owned()),
      ..template()
    };

    role_agents::write(scratch.db(), &copy).await.unwrap();
  }

  let port = front(ground).await;
  let (status, added) = add(port, json!({ "role": "making" })).await;

  assert_eq!(status, 201, "{added}");

  serving.abort();
}
