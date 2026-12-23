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

use crate::support::agents::role_agent;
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

pub(super) fn template() -> RoleAgent {
  RoleAgent {
    declared: true,
    added_at: 1,
    ..role_agent("making-01", "making")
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
  assert_eq!(added["agent"]["peakRest"], json!(false), "{added}");

  serving.abort();
}

// A person's agent has project use on by default, and switching it off on the own route switches its copies off
// and refuses switching a copy on while it is off (docs/role-agents.md, 「A seat copied into a place」).
#[tokio::test(flavor = "multi_thread")]
async fn project_use_switches_copies_off_on_the_own_agent_route() {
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

  let source = RoleAgent {
    name: "making-u7".to_owned(),
    declared: false,
    declared_from: None,
    owner_account: Some(7),
    place: Some("todo".to_owned()),
    project_use: true,
    ..template()
  };

  role_agents::write(scratch.db(), &source).await.unwrap();
  role_agents::write(
    scratch.db(),
    &RoleAgent {
      name: "making-copy-1".to_owned(),
      declared: false,
      declared_from: None,
      owner_account: Some(7),
      place: Some("project-3".to_owned()),
      copied_from: Some("making-u7".to_owned()),
      project_use: true,
      ..template()
    },
  )
  .await
  .unwrap();

  let port = front(ground).await;
  let patch = |name: &'static str, body: Value| async move {
    let answer = reqwest::Client::new()
      .patch(format!("http://127.0.0.1:{port}/own-agents/7/{name}"))
      .bearer_auth(TOKEN)
      .header("Owner-Key", "7")
      .header("Owner-Role", "member")
      .json(&body)
      .send()
      .await
      .unwrap();
    let status = answer.status().as_u16();

    (status, answer.json::<Value>().await.unwrap_or(Value::Null))
  };

  let (status, off) = patch("making-u7", json!({ "projectUse": false })).await;

  assert_eq!(status, 200, "{off}");
  assert_eq!(off["agent"]["projectUse"], json!(false));
  assert!(
    !role_agents::named(scratch.db(), "making-copy-1").await.unwrap().unwrap().enabled,
    "the copy is switched off with its source's project use"
  );

  let (status, refused) = patch("making-copy-1", json!({ "enabled": true })).await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("project-use-off")), "{refused}");

  // The person's own route takes the peak rest and the word to work through it.
  crate::support::rows::no_rest_windows(&scratch).await;
  crate::support::rows::rest_window(&scratch, None, Some(&["claude-code"]), "00:00", "00:00").await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'claude-code', "model" = 'claude-opus-5' WHERE "name" = 'making-u7'"#,
      vec![],
    )
    .await;

  let (status, refused) = patch("making-u7", json!({ "peakWork": true })).await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("not-peak-resting")), "{refused}");

  let (status, resting) = patch("making-u7", json!({ "peakRest": true })).await;

  assert_eq!(status, 200, "{resting}");
  assert!(resting["agent"]["peakRestUntil"].is_i64(), "{resting}");

  let (status, working) = patch("making-u7", json!({ "peakWork": true })).await;

  assert_eq!(status, 200, "{working}");
  assert!(working["agent"]["peakWorkUntil"].is_i64(), "{working}");

  let (status, on) = patch("making-u7", json!({ "projectUse": true })).await;

  assert_eq!(status, 200, "{on}");
  assert_eq!(on["agent"]["projectUse"], json!(true));
  assert!(
    role_agents::named(scratch.db(), "making-copy-1").await.unwrap().unwrap().enabled,
    "the copy comes back on with its source's project use"
  );
  serving.abort();
}

// A person's agent keeps the settings its own route lays, gives one back on null, and refuses a road its
// declaration holds fixed.
#[tokio::test(flavor = "multi_thread")]
async fn the_own_agent_route_lays_settings_and_keeps_a_fixed_road() {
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

  let mut declaration = template();

  declaration.set_fixed(&[role_agents::Group::Roads]);
  role_agents::write(scratch.db(), &declaration).await.unwrap();
  role_agents::write(
    scratch.db(),
    &RoleAgent {
      name: "making-u7".to_owned(),
      declared: false,
      declared_from: Some("making-01".to_owned()),
      owner_account: Some(7),
      ..template()
    },
  )
  .await
  .unwrap();

  let port = front(ground).await;
  let patch = |body: Value| async move {
    let answer = reqwest::Client::new()
      .patch(format!("http://127.0.0.1:{port}/own-agents/7/making-u7"))
      .bearer_auth(TOKEN)
      .header("Owner-Key", "7")
      .header("Owner-Role", "member")
      .json(&body)
      .send()
      .await
      .unwrap();
    let status = answer.status().as_u16();

    (status, answer.json::<Value>().await.unwrap_or(Value::Null))
  };
  let kept = || async { role_agents::named(scratch.db(), "making-u7").await.unwrap().unwrap() };

  let (status, set) = patch(json!({
    "prompt": "Mine.", "providerPrompts": { "codex": "My way." }, "bundles": [], "foldRatio": 0.4,
    "keepsCache": true, "sessions": "fresh"
  }))
  .await;

  assert_eq!(status, 200, "{set}");

  let held = kept().await;

  assert_eq!(
    (held.prompt.as_deref(), held.fold_ratio, held.keeps_cache),
    (Some("Mine."), Some(0.4), true)
  );
  assert_eq!(held.provider_prompts["codex"], "My way.");
  assert_eq!(held.bundles, Some(Vec::new()));

  let (status, back) = patch(
    json!({ "prompt": null, "providerPrompts": { "codex": null }, "bundles": null, "foldRatio": null }),
  )
  .await;

  assert_eq!(status, 200, "{back}");

  let held = kept().await;

  assert_eq!((held.prompt, held.bundles, held.fold_ratio), (None, None, None));
  assert!(held.provider_prompts.is_empty());

  let (status, refused) = patch(json!({ "provider": "claude-code", "model": "claude-opus-5" })).await;

  assert_eq!((status, refused["code"].as_str()), (403, Some("declared-fixed")), "{refused}");
  serving.abort();
}
