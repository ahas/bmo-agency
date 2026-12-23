//! A person's own agents (docs/role-agents.md, 「A person's own agents」): the set the locked declarations of their
//! path supply, each seat with the link that declared it and its road; an unlocked declaration supplying no seat and
//! standing as the role's initial setting; whether the person may change the set and choose roads, the link that
//! withheld it named; and a seat laid on another road no longer standing as supplied until it is put back.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use agency_server::control::{Front, router};

use agency_server::organisation::own_agents;
use agency_server::organisation::own_agents::Supplied;
use agency_server::role_agents;
use agency_server::role_agents::RoleAgent;
use axum::extract::{Path as Route, Query};
use serde_json::{Value, json};

use crate::support::agents::role_agent;
use crate::support::grounds::ground_with;
use crate::support::scratch::Scratch;

const PERSON: i64 = 7;

// The account service standing in: the person's path through units 3 and 4, the own-agents permission withheld by
// unit 3, and every other kind saying nothing, so its default stands.
async fn account_service() -> (String, tokio::task::JoinHandle<()>) {
  let app = axum::Router::new()
    .route(
      "/chain/kinds/{key}",
      axum::routing::put(|axum::Json(body): axum::Json<Value>| async move { axum::Json(body) }),
    )
    .route(
      "/chain/kinds/{key}/resolve",
      axum::routing::get(
        move |Route(key): Route<String>, Query(_asked): Query<HashMap<String, String>>| async move {
          axum::Json(match key.as_str() {
            "supply.organisation" => {
              json!({ "layers": [], "path": ["platform", "unit:3", "unit:4", "person:7"] })
            }
            "agency.own-agents" => {
              json!({ "value": false, "from": "unit:3", "layers": [{ "link": "unit:3", "value": false }] })
            }
            _ => json!({ "layers": [] }),
          })
        },
      ),
    );
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  (address, tokio::spawn(async move { axum::serve(listener, app).await.unwrap() }))
}

fn template(role: &str) -> RoleAgent {
  RoleAgent {
    declared: true,
    prompt: Some(format!("The {role} template's own words.")),
    added_at: 1,
    ..role_agent(&format!("{role}-01"), role)
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_supplied_set_is_the_declarations_with_each_seat_s_origin_and_the_person_s_change_stands_over_it()
 {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = account_service().await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);
  let ground = ground_with(scratch.db().clone(), home.path(), &vars);

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
           "line", "provider_order", "fold_ratio")
         VALUES ('making', 'Making', '[]', 1, 0, 1, 1, 'worker', '[]', 0.5),
                ('reading', 'Reading', '[]', 1, 1, 1, 1, 'worker', '[]', 0.5),
                ('checking', 'Checking', '[]', 1, 2, 1, 1, 'worker', '[]', 0.5)"#,
      vec![],
    )
    .await;

  // The platform's making declaration locks its role, so it supplies a seat; its reading and checking declarations
  // do not lock, so the units below stand for those roles instead.
  role_agents::write(
    scratch.db(),
    &RoleAgent {
      locked: true,
      ..template("making")
    },
  )
  .await
  .unwrap();
  role_agents::write(scratch.db(), &template("reading")).await.unwrap();
  role_agents::write(scratch.db(), &template("checking")).await.unwrap();

  let unit = |name: &str, role: &str, unit: i64, enabled: bool, at: i64, locked: bool| RoleAgent {
    name: name.to_owned(),
    owner_unit: Some(unit),
    enabled,
    added_at: at,
    locked,
    ..template(role)
  };

  // Unit 3 switches reading off for its people; unit 4's checking declarations lock, so they supply two seats.
  for row in [
    unit("reading-n3", "reading", 3, false, 2, false),
    unit("checking-n4", "checking", 4, true, 2, true),
    unit("checking-n4-2", "checking", 4, true, 3, true),
  ] {
    role_agents::write(scratch.db(), &row).await.unwrap();
  }

  let supply = own_agents::supply(&ground, PERSON).await.unwrap();
  let seats: Vec<(&str, &str, Option<&str>)> = supply
    .iter()
    .flat_map(|role| role.supplied.iter())
    .map(|seat: &Supplied| (seat.role.as_str(), seat.name.as_str(), seat.from.as_deref()))
    .collect();

  assert_eq!(
    seats,
    [
      ("making", "making-u7", Some("platform")),
      ("checking", "checking-u7", Some("unit:4")),
      ("checking", "checking-u7-2", Some("unit:4"))
    ],
    "the platform's declaration supplies a role no unit declares, a unit's declarations their own, and a role off none"
  );

  let reading = supply.iter().find(|role| role.role.name == "reading").unwrap();

  assert!(reading.off);
  assert_eq!(reading.off_from.as_deref(), Some("unit:3"));

  let add = own_agents::may_add(&ground, PERSON).await.unwrap();
  let road = own_agents::may_choose_road(&ground, PERSON).await.unwrap();

  assert!(!add.allowed);
  assert_eq!(add.from.as_deref(), Some("unit:3"));
  assert!(road.allowed, "a permission nobody set stands allowed");
  assert_eq!(
    add.required("own-agents-withheld", "add agents").unwrap_err().code(),
    "own-agents-withheld"
  );

  let making = supply.iter().find(|role| role.role.name == "making").unwrap();
  let seat = &making.supplied[0];
  let mut agent = own_agents::seat_of(&ground, seat, PERSON).await.unwrap();

  assert_eq!(agent.owner_account, Some(7));
  assert_eq!(agent.declared_from.as_deref(), Some("making-01"));
  assert!(!agent.declared);
  assert_eq!(
    agent.place.as_deref(),
    Some("todo"),
    "a seat supplied to a person stands in the global place, so an unnamed run of its role is let in on it"
  );
  assert!(
    agent.rest,
    "and at rest, so it asks for no item of its own until somebody sets its switch"
  );
  assert_eq!(agent.prompt.as_deref(), Some("The making template's own words."));
  assert!(own_agents::as_supplied(&agent, seat));
  assert_eq!(
    (agent.peak_rest, agent.peak_work_until),
    (false, None),
    "a supplied seat starts not resting at peak"
  );

  agent.enabled = false;
  assert!(!own_agents::as_supplied(&agent, seat), "a seat switched off is the person's own change");
  assert_eq!(own_agents::next_name(&ground, making, PERSON).await.unwrap(), "making-u7-2");

  serving.abort();
}

// An unlocked declaration is the role's initial setting, not a fixed supply: it supplies no seat and stands in no
// list, yet its settings are what an agent the person adds of the role carries (docs/role-agents.md, 「The agents an
// account is given」).
#[tokio::test(flavor = "multi_thread")]
async fn an_unlocked_declaration_supplies_no_seat_and_stands_as_the_roles_initial_setting() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = account_service().await;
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

  let mut unlocked = template("making");
  unlocked.locked = false;
  role_agents::write(scratch.db(), &unlocked).await.unwrap();

  let supply = own_agents::supply(&ground, PERSON).await.unwrap();
  let making = supply.iter().find(|role| role.role.name == "making").unwrap();

  assert!(
    making.supplied.is_empty(),
    "an unlocked declaration supplies no seat, so the role shows no agent of it"
  );
  assert!(
    making.template.as_ref().is_some_and(|template| template.name == "making-01"),
    "the unlocked declaration stands as the role's initial setting, the settings an added agent carries"
  );

  serving.abort();
}

// An agent added with no name is numbered among its owner's own agents of the role alone (docs/role-agents.md,
// 「Changing the agents」): a person's as their seat is named, and the platform's by the first number no agent of the
// role holds.
#[test]
fn an_agent_added_with_no_name_is_numbered_among_its_owner_s_own() {
  let held: Vec<String> = ["worker-01", "worker-02", "worker-u60", "worker-u67", "worker-g3"]
    .map(str::to_owned)
    .to_vec();

  assert_eq!(role_agents::free_name("worker", Some(65), &held), "worker-u65");
  assert_eq!(role_agents::free_name("worker", Some(67), &held), "worker-u67-2");
  assert_eq!(role_agents::free_name("worker", None, &held), "worker-03");
}

// Putting a seat back lays every group of its declaration, so the person's settings on it are gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_seat_put_back_stands_as_its_declaration_in_every_group() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = account_service().await;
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
  role_agents::write(
    scratch.db(),
    &RoleAgent {
      locked: true,
      provider: Some("claude-code".to_owned()),
      model: Some("claude-opus-5".to_owned()),
      thinking: Some("on".to_owned()),
      ..template("making")
    },
  )
  .await
  .unwrap();

  let supply = own_agents::supply(&ground, PERSON).await.unwrap();
  let seat = &supply.iter().find(|role| role.role.name == "making").unwrap().supplied[0];
  let mut agent = own_agents::seat_of(&ground, seat, PERSON).await.unwrap();

  assert_eq!(
    agent.thinking.as_deref(),
    Some("on"),
    "a seat made carries its declaration's road whole"
  );
  assert!(own_agents::as_supplied(&agent, seat));

  agent.prompt = Some("Mine.".to_owned());
  agent.skills = Some(Vec::new());
  assert!(!own_agents::as_supplied(&agent, seat));
  role_agents::write(scratch.db(), &agent).await.unwrap();

  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new("secret".to_owned(), Arc::new(ground)).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let answer = reqwest::Client::new()
    .post(format!("http://127.0.0.1:{port}/own-agents/{PERSON}/making-u7/back"))
    .bearer_auth("secret")
    .send()
    .await
    .unwrap();

  assert_eq!(answer.status().as_u16(), 200);
  assert_eq!(answer.json::<Value>().await.unwrap()["changed"], json!(false));

  let back = role_agents::named(scratch.db(), "making-u7").await.unwrap().unwrap();

  assert_eq!(back.prompt.as_deref(), Some("The making template's own words."));
  assert_eq!(back.skills, None);
  serving.abort();
}
