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
  front_of(Arc::new(ground)).await
}

async fn front_of(ground: Arc<Ground>) -> u16 {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap()));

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
    Some(json!({
      "prompt": "Changed words.", "providerPrompts": { "codex": "Declared way." }, "provider": "claude-code",
      "model": "claude-opus-5", "subagentModel": "haiku"
    })),
  )
  .await;

  assert_eq!(status, 200, "{changed}");
  assert_eq!(
    role_agents::named(scratch.db(), "making-u7")
      .await
      .unwrap()
      .unwrap()
      .subagent_model
      .as_deref(),
    Some("haiku"),
    "its roads are laid on the agent with the subagent model they name"
  );
  assert_eq!(
    role_agents::named(scratch.db(), "making-u7").await.unwrap().unwrap().prompt.as_deref(),
    Some("Changed words."),
    "a fixed declaration's change reaches every agent given of it"
  );
  assert_eq!(
    role_agents::named(scratch.db(), "making-u7").await.unwrap().unwrap().provider_prompts,
    [("codex".to_owned(), "Declared way.".to_owned())].into()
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

  let (status, refused) = call(
    port,
    reqwest::Method::PATCH,
    "/role-agents/making-u7",
    Some("7"),
    Some(json!({ "subagentModel": "haiku" })),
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

const PIPELINE_DECLARATION: &str = "pab12cd3-4ef567";

fn service_declaration() -> Value {
  json!({
    "declaredBy": "pipeline",
    "name": PIPELINE_DECLARATION,
    "role": "making",
    "label": "Dev / making",
    "prompt": "Make it.",
    "provider": "claude-code",
    "model": "claude-opus-5",
    "effort": "high",
  })
}

// A declaration a service brings stands apart from every link's: only the platform's own call makes or reads one,
// the route that lists a link's declarations never shows it, and no person is supplied a seat by it.
#[tokio::test(flavor = "multi_thread")]
async fn a_declaration_a_service_brings_is_no_links_and_supplies_no_seat() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = Arc::new(ground(&scratch, home.path()).await);
  let port = front_of(ground.clone()).await;

  let (status, made) =
    call(port, reqwest::Method::POST, "/declarations", Some("7"), Some(service_declaration())).await;

  assert_eq!(status, 403, "a person makes no declaration for a service: {made}");

  let (status, made) =
    call(port, reqwest::Method::POST, "/declarations", None, Some(service_declaration())).await;

  assert_eq!(status, 201, "{made}");
  assert_eq!(
    (
      &made["name"],
      &made["declaredBy"],
      &made["declared"],
      &made["ownerUnit"],
      &made["locked"]
    ),
    (
      &json!(PIPELINE_DECLARATION),
      &json!("pipeline"),
      &json!(true),
      &Value::Null,
      &json!(false)
    )
  );
  assert_eq!(made["fixed"].as_array().map(Vec::len), Some(5), "every group is fixed");
  assert_eq!((&made["model"], &made["effort"]), (&json!("claude-opus-5"), &json!("high")));

  for (body, field) in [
    (json!({ "unit": 4 }), "unit"),
    (json!({ "locked": true }), "locked"),
    (json!({ "name": "Bad Name" }), "name"),
  ] {
    let mut asked = service_declaration();

    asked["name"] = json!("other-one");
    asked.as_object_mut().unwrap().extend(body.as_object().unwrap().clone());

    let (status, refused) = call(port, reqwest::Method::POST, "/declarations", None, Some(asked)).await;

    assert_eq!(status, 422, "{field}: {refused}");
  }

  let (status, taken) =
    call(port, reqwest::Method::POST, "/declarations", None, Some(service_declaration())).await;

  assert_eq!(status, 409, "{taken}");

  let (status, listed) = call(port, reqwest::Method::GET, "/declarations", None, None).await;

  assert_eq!(status, 200);
  assert_eq!(
    listed["items"].as_array().map(Vec::len),
    Some(0),
    "the platform's declarations hold none of it"
  );

  let (status, listed) =
    call(port, reqwest::Method::GET, "/declarations?declaredBy=pipeline", None, None).await;

  assert_eq!(status, 200, "{listed}");
  assert_eq!(listed["items"][0]["name"], json!(PIPELINE_DECLARATION));

  let (status, _) =
    call(port, reqwest::Method::GET, "/declarations?declaredBy=pipeline", Some("7"), None).await;

  assert_eq!(status, 403);
  assert!(role_agents::declarations(scratch.db()).await.unwrap().is_empty());
  assert_eq!(role_agents::service_declarations(scratch.db(), "pipeline").await.unwrap().len(), 1);
  assert_eq!(role_agents::service_declarations(scratch.db(), "other").await.unwrap().len(), 0);

  let supply = agency_server::organisation::own_agents::supply(&ground, 7).await.unwrap();

  assert!(
    supply.iter().all(|role| role.supplied.is_empty() && role.template.is_none()),
    "a service's declaration supplies no seat and is no template"
  );
  assert!(agency_server::organisation::composition::compose(&ground, 7).await.unwrap().is_empty());
}

// A seat given of a declaration a service brought is made once for an account, takes no run that does not name it,
// follows the declaration's change, and goes with it.
#[tokio::test(flavor = "multi_thread")]
async fn the_seat_of_a_service_declaration_is_made_once_follows_it_and_is_removed_with_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = Arc::new(ground(&scratch, home.path()).await);
  let port = front_of(ground.clone()).await;
  seats_are_given_once_to_an_account(port).await;

  a_seat_follows_its_declaration(&scratch, &ground, port).await;

  a_declaration_is_removed_with_its_seats(&scratch, port).await;
}

async fn seats_are_given_once_to_an_account(port: u16) {
  let seats = format!("/declarations/{PIPELINE_DECLARATION}/seats");

  let (status, made) =
    call(port, reqwest::Method::POST, "/declarations", None, Some(service_declaration())).await;

  assert_eq!(status, 201, "{made}");

  let (status, refused) =
    call(port, reqwest::Method::POST, &seats, Some("7"), Some(json!({ "ownerAccount": 7 }))).await;

  assert_eq!(status, 403, "{refused}");

  let (status, seat) =
    call(port, reqwest::Method::POST, &seats, None, Some(json!({ "ownerAccount": 7 }))).await;

  assert_eq!(status, 201, "{seat}");
  assert_eq!(seat["name"], json!(format!("{PIPELINE_DECLARATION}-u7")));
  assert_eq!(
    (
      &seat["ownerAccount"],
      &seat["declaredFrom"],
      &seat["declared"],
      &seat["place"],
      &seat["model"]
    ),
    (
      &json!(7),
      &json!(PIPELINE_DECLARATION),
      &json!(false),
      &Value::Null,
      &json!("claude-opus-5")
    )
  );
  assert_eq!(seat["label"], json!("Dev / making"));

  let (status, again) =
    call(port, reqwest::Method::POST, &seats, None, Some(json!({ "ownerAccount": "7" }))).await;

  assert_eq!((status, &again["name"]), (200, &seat["name"]), "{again}");

  let (status, none) = call(port, reqwest::Method::POST, &seats, None, Some(json!({}))).await;

  assert_eq!(status, 201, "{none}");
  assert_eq!(none["name"], json!(format!("{PIPELINE_DECLARATION}-p")));

  let (status, wrong) = call(
    port,
    reqwest::Method::POST,
    "/declarations/nobody-here/seats",
    None,
    Some(json!({ "ownerAccount": 7 })),
  )
  .await;

  assert_eq!(status, 404, "{wrong}");

  let (_, own) =
    call(port, reqwest::Method::POST, "/declarations", None, Some(json!({ "role": "making" }))).await;

  assert_eq!(own["name"], json!("making-p"));

  let (status, wrong) = call(
    port,
    reqwest::Method::POST,
    "/declarations/making-p/seats",
    None,
    Some(json!({ "ownerAccount": 7 })),
  )
  .await;

  assert_eq!(status, 422, "a link's declaration is given no seat by a service: {wrong}");
}

async fn a_seat_follows_its_declaration(scratch: &Scratch, ground: &Ground, port: u16) {
  let held = agency_server::organisation::own_agents::held(ground, 7).await.unwrap();

  assert!(held.is_empty(), "a seat a service brought is no person's own");
  assert!(agency_server::organisation::composition::compose(ground, 7).await.unwrap().is_empty());

  let (status, changed) = call(
    port,
    reqwest::Method::PATCH,
    &format!("/declarations/{PIPELINE_DECLARATION}"),
    None,
    Some(json!({ "model": "claude-sonnet-5", "prompt": "Make it better.", "label": "Dev / renamed" })),
  )
  .await;

  assert_eq!(status, 200, "{changed}");

  for name in [format!("{PIPELINE_DECLARATION}-u7"), format!("{PIPELINE_DECLARATION}-p")] {
    let laid = role_agents::named(scratch.db(), &name).await.unwrap().unwrap();

    assert_eq!(
      (
        laid.model.as_deref(),
        laid.prompt.as_deref(),
        laid.label.as_deref(),
        laid.place.as_deref()
      ),
      (Some("claude-sonnet-5"), Some("Make it better."), Some("Dev / renamed"), None),
      "{name}"
    );
  }

  let (status, refused) = call(
    port,
    reqwest::Method::PATCH,
    &format!("/declarations/{PIPELINE_DECLARATION}"),
    None,
    Some(json!({ "locked": true })),
  )
  .await;

  assert_eq!(status, 422, "{refused}");
}

async fn a_declaration_is_removed_with_its_seats(scratch: &Scratch, port: u16) {
  let (status, refused) = call(
    port,
    reqwest::Method::DELETE,
    &format!("/declarations/{PIPELINE_DECLARATION}"),
    Some("7"),
    None,
  )
  .await;

  assert_eq!(status, 403, "{refused}");

  scratch
    .run(
      r#"INSERT INTO "role_slot_requests" ("token", "request_key", "owner", "source", "role", "provider", "model",
           "effort", "capacity", "state", "enqueued_at", "account", "seat")
         VALUES ('t1', 'k1', 'job:1', 'job', 'making', 'claude-code', 'claude-sonnet-5', 'high', 1, 'active', 1,
           '7', $1)"#,
      vec![format!("{PIPELINE_DECLARATION}-u7").into()],
    )
    .await;

  let (status, refused) = call(
    port,
    reqwest::Method::DELETE,
    &format!("/declarations/{PIPELINE_DECLARATION}"),
    None,
    None,
  )
  .await;

  assert_eq!(status, 409, "a seat that carries a run keeps its declaration: {refused}");
  assert!(role_agents::named(scratch.db(), PIPELINE_DECLARATION).await.unwrap().is_some());

  scratch.run(r#"DELETE FROM "role_slot_requests""#, vec![]).await;

  let (status, _) = call(
    port,
    reqwest::Method::DELETE,
    &format!("/declarations/{PIPELINE_DECLARATION}"),
    None,
    None,
  )
  .await;

  assert_eq!(status, 204);
  assert!(role_agents::named(scratch.db(), PIPELINE_DECLARATION).await.unwrap().is_none());
  assert!(
    role_agents::named(scratch.db(), &format!("{PIPELINE_DECLARATION}-u7"))
      .await
      .unwrap()
      .is_none()
  );
  assert!(
    role_agents::named(scratch.db(), &format!("{PIPELINE_DECLARATION}-p"))
      .await
      .unwrap()
      .is_none()
  );
  assert!(
    role_agents::named(scratch.db(), "making-p").await.unwrap().is_some(),
    "a link's declaration stays"
  );
}

// A declaration's change laid on the agent given of it reaches the project copies of that agent.
#[tokio::test(flavor = "multi_thread")]
async fn a_declaration_laid_on_a_given_agent_goes_on_to_its_project_copies() {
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

  let given = RoleAgent {
    name: "making-u7".to_owned(),
    owner_account: Some(7),
    declared: false,
    declared_from: Some("making-p".to_owned()),
    copied_from: None,
    enabled: true,
    place: Some("todo".to_owned()),
    place_use: true,
    prompt: Some("Declared words.".to_owned()),
    ..role_agents::named(scratch.db(), "making-p").await.unwrap().unwrap()
  };

  role_agents::write(scratch.db(), &given).await.unwrap();

  let (copy, _) = role_agents::copy_alone(scratch.db(), &given, "project-3").await.unwrap().unwrap();
  let (status, changed) = call(
    port,
    reqwest::Method::PATCH,
    "/declarations/making-p",
    None,
    Some(json!({ "provider": "claude-code", "model": "claude-opus-5" })),
  )
  .await;

  assert_eq!(status, 200, "{changed}");

  let followed = role_agents::named(scratch.db(), &copy.name).await.unwrap().unwrap();

  assert_eq!(followed.model.as_deref(), Some("claude-opus-5"));
  assert_eq!(followed.provider.as_deref(), Some("claude-code"));
}
