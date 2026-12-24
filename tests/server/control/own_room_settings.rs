//! What a room keeps over a supervisor's settings, through the front (docs/api.md, 「own-room-settings」): who may
//! add and who may only take away, what a person not allowed to add is shown, and the changes refused.

use std::collections::BTreeMap;

use agency_server::control::moved_routes;
use agency_server::personal_apps::POCKET_VARIABLE;
use agency_server::supervisor_run::room_settings;
use bmo_agency_client::OwnRoomSettingsChange;
use reqwest::Method;
use serde_json::{Value, json};

use crate::support::access;
use crate::support::grounds::{empty_registry, seeded_with};
use crate::support::relations::Stub;
use crate::support::rows;
use crate::support::scratch::Scratch;

const PATH: &str = "/own-room-settings/5/sup";
const OWNER: &str = "7";
const MANAGER: &str = "8";

// The account service's chain standing in: every permission left to its default.
fn chain() -> axum::Router {
  axum::Router::new().route(
    "/chain/kinds/{key}/resolve",
    axum::routing::get(|| async { axum::Json(json!({ "layers": [] })) }),
  )
}

struct Stood {
  scratch: Scratch,
  _home: tempfile::TempDir,
  port: u16,
}

impl Stood {
  // A supervisor of account 7 handed one skill of the two its owner's account holds, and account 8, who manages
  // the room and may not change the supervisor.
  async fn new() -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    let registry = BTreeMap::from([(POCKET_VARIABLE.to_owned(), empty_registry(home.path()))]);
    let ground = seeded_with(scratch.db(), home.path(), &registry).await;
    let stub = Stub::serving(scratch.db(), "chain-token", chain()).await;

    stub.name_to(&data);
    rows::supervisor(scratch.db(), "sup", &[("owner_account", 7i64.into())]).await;

    for skill in ["kept", "spare"] {
      let folder = data.join(format!("agency/skills/7/{skill}"));

      std::fs::create_dir_all(&folder).unwrap();
      std::fs::write(folder.join("SKILL.md"), format!("---\nname: {skill}\ndescription: {skill}\n---\n"))
        .unwrap();
    }

    scratch
      .run(
        r#"INSERT INTO "agent_attachments" VALUES ('7', 'supervisor', 'sup', 'skill', 'kept', 1)"#,
        vec![],
      )
      .await;

    let port = access::front(std::sync::Arc::new(ground)).await;

    Self {
      scratch,
      _home: home,
      port,
    }
  }

  async fn get(&self, path: &str, person: &str) -> (u16, Value) {
    access::call(self.port, Method::GET, path, Some(person), Some("member")).await
  }

  async fn change(&self, person: &str, body: Value) -> (u16, Value) {
    access::send(self.port, Method::PATCH, PATH, Some(person), Some("member"), body).await
  }

  async fn kept(&self) -> Option<room_settings::RoomSettings> {
    room_settings::kept(self.scratch.db(), "sup", 5).await.unwrap()
  }
}

fn skill(name: &str) -> Value {
  json!({ "name": name, "builtIn": false })
}

fn names(view: &Value) -> Vec<&str> {
  view["skills"]
    .as_array()
    .unwrap()
    .iter()
    .filter_map(|item| item["name"].as_str())
    .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_manager_takes_away_and_gives_back_and_only_who_may_change_the_supervisor_adds() {
  let stood = Stood::new().await;
  let adding = json!({ "skills": { "added": [skill("spare")] } });

  let (status, refused) = stood.change(MANAGER, adding.clone()).await;

  assert_eq!(status, 403, "{refused}");
  assert_eq!(stood.kept().await, None, "a refused change writes nothing");

  let (status, shown) = stood.get(PATH, MANAGER).await;

  assert_eq!(status, 200, "{shown}");
  assert_eq!(shown["mayAdd"], json!(false));
  assert!(names(&shown).contains(&"kept") && !names(&shown).contains(&"spare"), "{shown}");

  let (status, shown) = stood.get(PATH, OWNER).await;

  assert_eq!(status, 200, "{shown}");
  assert!(names(&shown).contains(&"spare"), "{shown}");

  let (status, added) = stood.change(OWNER, adding).await;

  assert_eq!(status, 200, "{added}");
  assert_eq!(added["origins"]["skills"], json!("own"));

  let narrowed = json!({ "skills": { "added": [skill("spare")], "removed": [skill("kept")] } });
  let (status, narrowed) = stood.change(MANAGER, narrowed).await;

  assert_eq!(status, 200, "{narrowed}");

  let (status, listed) = stood.get("/own-room-settings/5", MANAGER).await;

  assert_eq!(status, 200, "{listed}");
  assert_eq!(listed["supervisors"], json!([{ "supervisor": "sup", "apart": ["skills"] }]));

  let (status, returned) = stood.change(MANAGER, json!({ "skills": null })).await;

  assert_eq!(status, 200, "{returned}");
  assert_eq!(returned["origins"]["skills"], json!("supervisor"));
  assert_eq!(stood.kept().await, None, "a room that sets nothing keeps no row");

  let (status, written) = stood.change(MANAGER, json!({ "instructions": "Answer briefly." })).await;

  assert_eq!(status, 200, "{written}");
  assert_eq!(written["instructions"], json!("Answer briefly."));

  let (status, forgotten) =
    access::call(stood.port, Method::DELETE, "/own-room-settings/5", Some(MANAGER), Some("member")).await;

  assert_eq!(status, 200, "{forgotten}");
  assert_eq!(forgotten["supervisors"], json!([]));
  assert_eq!(stood.kept().await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_one_side_is_not_supplied_and_a_change_naming_no_person_are_refused() {
  let stood = Stood::new().await;

  rows::own_key(stood.scratch.db(), 7, "deepseek").await;
  rows::own_key(stood.scratch.db(), 8, "deepseek").await;

  let (status, offered) = stood.get(&format!("{PATH}/models"), MANAGER).await;

  assert_eq!(status, 200, "{offered}");

  let model = offered["providers"]
    .as_array()
    .unwrap()
    .iter()
    .find(|provider| provider["provider"] == json!("deepseek"))
    .and_then(|provider| provider["models"][0]["id"].as_str())
    .unwrap_or_else(|| panic!("both are supplied a DeepSeek model: {offered}"))
    .to_owned();
  let change = json!({ "provider": "deepseek", "model": model });

  for without in [7i64, 8] {
    stood
      .scratch
      .run(r#"DELETE FROM "personal_supply" WHERE "owner_account" = $1"#, vec![without.into()])
      .await;

    let (status, refused) = stood.change(MANAGER, change.clone()).await;

    assert_eq!(
      (status, &refused["code"]),
      (409, &json!("road-not-supplied")),
      "without {without}'s: {refused}"
    );
    rows::own_key(stood.scratch.db(), without, "deepseek").await;
  }

  let (status, refused) = access::send(stood.port, Method::PATCH, PATH, None, None, change.clone()).await;

  assert_eq!(status, 403, "{refused}");
  assert_eq!(stood.kept().await, None);

  let (status, changed) = stood.change(MANAGER, change).await;

  assert_eq!(status, 200, "{changed}");
  assert_eq!(changed["model"]["value"]["provider"], json!("deepseek"));
}

#[test]
fn a_run_s_session_token_takes_none_of_these_routes() {
  let routes: Vec<bool> = moved_routes()
    .filter(|route| route.path().starts_with("/own-room-settings/"))
    .map(|route| route.takes_run_token())
    .collect();

  assert_eq!(routes, [false; 6]);
}

// A field sent as null is deleted by the server, so one left out must stay out of the body.
#[test]
fn a_change_sends_only_the_fields_it_names_and_keeps_null_apart_from_left_out() {
  let change = OwnRoomSettingsChange {
    effort: Some(Some("high".into())),
    model: Some(None),
    ..Default::default()
  };

  let sent = serde_json::to_value(&change).unwrap();

  assert_eq!(sent, json!({ "model": null, "effort": "high" }));
  assert_eq!(serde_json::from_value::<OwnRoomSettingsChange>(sent).unwrap(), change);
}
