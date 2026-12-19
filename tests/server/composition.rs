//! The agents an account is given (docs/role-agents.md, 「The agents an account is given」): what stands for a role
//! read off the declarations of the person's path, and the agents made for a person — one of each locked declaration
//! of the nearest link declaring the role, a role off where that link switches every declaration of it off, and
//! nothing made twice; a link locking a role standing over every link below; and a locked declaration reaching every
//! person who holds agents at once, an unlocked one reaching no one.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use agency_server::control::declarations::reach;
use agency_server::organisation::composition::compose;
use agency_server::organisation::declared::{locked_above, role_off, standing};
use agency_server::role_agents;
use agency_server::role_agents::RoleAgent;
use agency_server::supply::sources::path_for;
use axum::extract::{Path as Route, Query};
use axum::response::IntoResponse;
use serde_json::{Value, json};

use crate::support::grounds::ground_with;
use crate::support::scratch::Scratch;

const PERSON: i64 = 7;

// A declaration of `role` by `unit`, none for the platform's, made at `at`.
fn declared(name: &str, role: &str, unit: Option<i64>, at: i64) -> RoleAgent {
  RoleAgent {
    name: name.to_owned(),
    owner_unit: unit,
    added_at: at,
    ..template(role)
  }
}

#[test]
fn a_role_stands_as_the_nearest_link_declaring_it_and_is_off_where_that_link_switches_it_off() {
  let off = RoleAgent {
    enabled: false,
    ..declared("reading-n3", "reading", Some(3), 1)
  };
  let rows = vec![
    declared("making-p", "making", None, 1),
    declared("reading-p", "reading", None, 1),
    off,
    declared("making-n4-2", "making", Some(4), 3),
    declared("making-n4", "making", Some(4), 2),
    declared("making-n9", "making", Some(9), 1),
  ];
  // The path nearest first: unit 4, then unit 3.
  let stood = standing(&rows, &[4, 3]);
  let making = &stood["making"];

  assert_eq!(making.from, "unit:4");
  assert_eq!(
    making.giving().map(|row| row.name.as_str()).collect::<Vec<_>>(),
    ["making-n4", "making-n4-2"],
    "the nearest link's declarations, the oldest first; another unit's are not the person's"
  );
  assert!(!making.off());
  assert_eq!(stood["reading"].from, "unit:3");
  assert!(
    stood["reading"].off(),
    "a unit's declaration switched off stands the role off over the platform's"
  );
  assert_eq!(standing(&rows, &[])["making"].from, "platform");
}

async fn account_service(path: Value) -> (String, tokio::task::JoinHandle<()>) {
  account_service_while(path, Arc::new(AtomicBool::new(true))).await
}

// The same, answering 503 while `answering` is false.
async fn account_service_while(
  path: Value,
  answering: Arc<AtomicBool>,
) -> (String, tokio::task::JoinHandle<()>) {
  let app = axum::Router::new().route(
    "/chain/kinds/{key}/resolve",
    axum::routing::get(move |Route(_key): Route<String>, Query(_asked): Query<HashMap<String, String>>| {
      let path = path.clone();
      let answering = answering.load(Ordering::SeqCst);

      async move {
        match answering {
          true => axum::Json(json!({ "layers": [], "path": path })).into_response(),
          false => axum::http::StatusCode::SERVICE_UNAVAILABLE.into_response(),
        }
      }
    }),
  );
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  (address, tokio::spawn(async move { axum::serve(listener, app).await.unwrap() }))
}

// The three roles the declarations are made of, `reading` declared by none.
async fn roles(scratch: &Scratch) {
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
}

// A declaration that locks its role, so it supplies a seat and makes an agent (docs/role-agents.md, 「The agents an
// account is given」).
fn locked(name: &str, role: &str, unit: Option<i64>, at: i64) -> RoleAgent {
  RoleAgent {
    locked: true,
    ..declared(name, role, unit, at)
  }
}

fn template(role: &str) -> RoleAgent {
  RoleAgent {
    account: None,
    name: format!("{role}-01"),
    label: None,
    role: role.to_owned(),
    provider: None,
    model: None,
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
    enabled: true,
    keeps_cache: true,
    place: Some("todo".to_owned()),
    rest: false,
    peak_rest: false,
    peak_work_until: None,
    project_use: true,
    declared: true,
    editable: true,
    fixed: Vec::new(),
    locked: false,
    withdrawn: false,
    mcp_off: Vec::new(),
    declared_from: None,
    declared_by: None,
    copied_from: None,
    sessions: policy::roles::Sessions::default(),
    fold_ratio: None,
    prompt: Some(format!("The {role} template's own words.")),
    bundles: None,
    skills: None,
    added_at: 1,
    owner_account: None,
    owner_unit: None,
    home_node: None,
    follows_asker: None,
    fallbacks: Vec::new(),
    road_in_use: None,
    overrides: Vec::new(),
    ending: false,
  }
}

async fn made_for(platform: &[RoleAgent], units: &[RoleAgent], path: Value) -> Vec<RoleAgent> {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = account_service(path).await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);
  let ground = ground_with(scratch.db().clone(), home.path(), &vars);

  roles(&scratch).await;

  for row in platform.iter().chain(units) {
    role_agents::write(scratch.db(), row).await.unwrap();
  }

  let made = compose(&ground, PERSON).await.unwrap();

  assert!(compose(&ground, PERSON).await.unwrap().is_empty(), "asked again, nothing is made twice");
  serving.abort();
  made
}

#[tokio::test(flavor = "multi_thread")]
async fn with_the_platform_alone_declaring_every_declared_role_gives_one_agent_carrying_its_settings() {
  let made = made_for(
    &[locked("making-p", "making", None, 1), locked("checking-p", "checking", None, 1)],
    &[],
    json!(["platform", "person:7"]),
  )
  .await;
  let named: Vec<(&str, &str)> =
    made.iter().map(|agent| (agent.role.as_str(), agent.name.as_str())).collect();

  assert_eq!(named, [("making", "making-u7"), ("checking", "checking-u7")]);
  assert_eq!(made[0].owner_account, Some(7));
  assert_eq!(made[0].prompt.as_deref(), Some("The making template's own words."));
  assert_eq!(made[0].declared_from.as_deref(), Some("making-p"));
  assert!(made[0].keeps_cache);
  assert!(!made[0].declared && made[0].owner_unit.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_unit_switching_its_declaration_off_turns_the_role_off_for_its_people() {
  // The platform's making declaration is no lock, so the unit's own — switched off — stands the role off; its
  // checking declaration locks, so checking is still given.
  let made = made_for(
    &[declared("making-p", "making", None, 1), locked("checking-p", "checking", None, 1)],
    &[RoleAgent {
      enabled: false,
      ..declared("making-n3", "making", Some(3), 2)
    }],
    json!(["platform", "unit:3", "person:7"]),
  )
  .await;
  let named: Vec<&str> = made.iter().map(|agent| agent.name.as_str()).collect();

  assert_eq!(named, ["checking-u7"]);
}

// A path the chain answered is not kept past its silence: once it stops answering, the person's path stands empty
// and whether a role is off for them is refused rather than read off the path it gave before.
#[tokio::test(flavor = "multi_thread")]
async fn a_path_the_chain_stops_answering_is_not_kept_and_a_role_s_standing_is_refused() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let answering = Arc::new(AtomicBool::new(true));
  let (address, serving) =
    account_service_while(json!(["platform", "unit:3", "person:7"]), answering.clone()).await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);
  let ground = ground_with(scratch.db().clone(), home.path(), &vars);
  let off = RoleAgent {
    enabled: false,
    ..declared("making-n3", "making", Some(3), 2)
  };

  roles(&scratch).await;
  role_agents::write(scratch.db(), &off).await.unwrap();

  assert_eq!(path_for(&ground, PERSON).await, [3]);
  assert!(role_off(&ground, PERSON, "making").await.unwrap());

  answering.store(false, Ordering::SeqCst);

  let refused = role_off(&ground, PERSON, "making").await.unwrap_err();

  assert_eq!((refused.status.as_u16(), refused.code.as_deref()), (503, Some("access-unchecked")));
  assert!(path_for(&ground, PERSON).await.is_empty());
  serving.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_unit_s_declarations_give_one_agent_each_numbered_from_the_second() {
  let own = |name: &str, at: i64| RoleAgent {
    locked: true,
    prompt: Some("The unit's own words.".to_owned()),
    ..declared(name, "checking", Some(4), at)
  };
  let made = made_for(
    &[declared("checking-p", "checking", None, 1)],
    &[own("checking-n4", 2), own("checking-n4-2", 3)],
    json!(["platform", "unit:4", "person:7"]),
  )
  .await;
  let checking: Vec<(&str, Option<&str>)> = made
    .iter()
    .filter(|agent| agent.role == "checking")
    .map(|agent| (agent.name.as_str(), agent.declared_from.as_deref()))
    .collect();

  assert_eq!(
    checking,
    [("checking-u7", Some("checking-n4")), ("checking-u7-2", Some("checking-n4-2"))]
  );
  assert!(
    made
      .iter()
      .filter(|agent| agent.role == "checking")
      .all(|agent| agent.prompt.as_deref() == Some("The unit's own words."))
  );
}

#[test]
fn a_link_locking_a_role_stands_for_it_over_every_link_below_and_refuses_their_declarations() {
  let locking = |name: &str, role: &str, unit: Option<i64>| RoleAgent {
    locked: true,
    ..declared(name, role, unit, 1)
  };
  let rows = vec![
    locking("making-p", "making", None),
    declared("making-n4", "making", Some(4), 2),
    declared("reading-p", "reading", None, 1),
    locking("reading-n3", "reading", Some(3)),
    declared("reading-n4", "reading", Some(4), 2),
  ];
  let stood = standing(&rows, &[4, 3]);

  assert_eq!(
    stood["making"].from, "platform",
    "the platform's lock stands over the unit's own declaration"
  );
  assert_eq!(stood["reading"].from, "unit:3", "a unit's lock stands over the units below it");
  assert_eq!(locked_above(&rows, "making", &[3]), Some("platform".to_owned()));
  assert_eq!(locked_above(&rows, "reading", &[3]), Some("unit:3".to_owned()));
  assert_eq!(locked_above(&rows, "checking", &[3]), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declaration_reaches_every_person_at_once_and_a_seat_it_no_longer_gives_is_switched_off() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = account_service(json!(["platform", "unit:4", "person:7"])).await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);
  let ground = ground_with(scratch.db().clone(), home.path(), &vars);
  let own = |name: &str, at: i64| RoleAgent {
    locked: true,
    prompt: Some("The unit's own words.".to_owned()),
    ..declared(name, "checking", Some(4), at)
  };

  roles(&scratch).await;

  for row in [own("checking-n4", 2), own("checking-n4-2", 3)] {
    role_agents::write(scratch.db(), &row).await.unwrap();
  }

  compose(&ground, PERSON).await.unwrap();

  // An agent of the person's own, given of no declaration, beside the seats.
  let mine = RoleAgent {
    name: "checking-u7-3".to_owned(),
    declared: false,
    owner_account: Some(PERSON),
    declared_from: None,
    copied_from: None,
    ..template("checking")
  };

  role_agents::write(scratch.db(), &mine).await.unwrap();
  // The platform locks checking, and declares reading for the first time.
  role_agents::write(
    scratch.db(),
    &RoleAgent {
      locked: true,
      ..declared("checking-p", "checking", None, 1)
    },
  )
  .await
  .unwrap();
  role_agents::write(scratch.db(), &locked("reading-p", "reading", None, 4))
    .await
    .unwrap();

  let written = reach(&ground).await.unwrap();
  let agent = |name: &'static str| {
    let db = scratch.db().clone();

    async move { role_agents::named(&db, name).await.unwrap().unwrap() }
  };
  let first = agent("checking-u7").await;

  assert_eq!(
    (first.declared_from.as_deref(), first.prompt.as_deref(), first.enabled),
    (Some("checking-p"), Some("The checking template's own words."), true),
    "the seat is laid on the locking declaration at once"
  );
  assert!(
    !agent("checking-u7-2").await.enabled,
    "the unit's second seat no longer stands, so it is off"
  );
  assert!(agent("checking-u7-3").await.enabled, "the person's own agent is left as it is");
  assert_eq!(agent("reading-u7").await.declared_from.as_deref(), Some("reading-p"));
  assert!(
    reach(&ground).await.unwrap().is_empty(),
    "reached again, nothing is written: {written:?}"
  );

  // The locking declaration removed as its route removes it: the unit's declarations stand for the role again, and
  // the seat it gave is laid on the unit's first at once, kept on.
  role_agents::remove(scratch.db(), "checking-p").await.unwrap();
  reach(&ground).await.unwrap();

  let first = agent("checking-u7").await;

  assert_eq!(
    (first.declared_from.as_deref(), first.prompt.as_deref(), first.enabled),
    (Some("checking-n4"), Some("The unit's own words."), true)
  );
  assert!(
    agent("checking-u7-2").await.enabled,
    "the seat the lock switched off is switched on once its declaration gives it again"
  );

  // A seat its person switched off stays off, though its declaration gives it.
  role_agents::write(
    scratch.db(),
    &RoleAgent {
      enabled: false,
      ..agent("checking-u7-2").await
    },
  )
  .await
  .unwrap();
  reach(&ground).await.unwrap();
  assert!(!agent("checking-u7-2").await.enabled, "the person's own switch is left as it is");

  // The unit's first declaration removed in turn: whatever reach lays the seat on, it never switches it off.
  role_agents::remove(scratch.db(), "checking-n4").await.unwrap();
  reach(&ground).await.unwrap();
  assert!(
    agent("checking-u7").await.enabled,
    "a seat of a removed declaration no other gives is never switched off"
  );
  serving.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_s_seat_stands_for_none_of_the_person_s_own() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = account_service(json!(["platform", "person:7"])).await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);
  let ground = ground_with(scratch.db().clone(), home.path(), &vars);
  let copy = RoleAgent {
    name: "making-u7-9".to_owned(),
    declared: false,
    owner_account: Some(PERSON),
    place: Some("project-3".to_owned()),
    ..template("making")
  };

  roles(&scratch).await;

  for row in [locked("making-p", "making", None, 1), copy] {
    role_agents::write(scratch.db(), &row).await.unwrap();
  }

  let made = compose(&ground, PERSON).await.unwrap();

  assert_eq!(made.iter().map(|agent| agent.name.as_str()).collect::<Vec<_>>(), ["making-u7"]);
  serving.abort();
}
