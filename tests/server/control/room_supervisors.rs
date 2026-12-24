//! A supervisor of one room through the front (docs/api.md, 「room-supervisors」): made whole or not at all, added to
//! by its owner alone, and apart from every other supervisor.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use agency_server::config::Config;
use agency_server::peers::Peers;
use agency_server::personal_apps::POCKET_VARIABLE;
use axum::http::Method as HttpMethod;
use axum::response::{IntoResponse, Response};
use reqwest::Method;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::access;
use crate::support::grounds::{empty_registry, seeded_with};
use crate::support::relations::Stub;
use crate::support::rows;
use crate::support::scratch::Scratch;

const OWNER: &str = "7";
const MANAGER: &str = "8";

type Asked = Arc<Mutex<Vec<Value>>>;

// The account service's chain standing in: every permission left to its default.
fn chain() -> axum::Router {
  axum::Router::new().route(
    "/chain/kinds/{key}/resolve",
    axum::routing::get(|| async { axum::Json(json!({ "layers": [] })) }),
  )
}

// A brain standing in that makes every brain asked of it until told to fail, and keeps none already.
async fn brain(failing: Arc<AtomicBool>, asked: Asked) -> Peers {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}/", listener.local_addr().unwrap());
  let routes = axum::Router::new().fallback(move |method: HttpMethod, body: String| {
    let (failing, asked) = (failing.clone(), asked.clone());

    async move { answered(&failing, &asked, &method, &body) }
  });

  tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });

  Peers::of(
    &Config::read(|name| (name == "AGENCY_BRAIN_URL").then(|| address.clone()))
      .unwrap()
      .peers,
  )
}

fn answered(failing: &AtomicBool, made: &Asked, method: &HttpMethod, body: &str) -> Response {
  if method == HttpMethod::GET {
    return axum::Json(json!({ "items": [], "more": false })).into_response();
  }
  if failing.load(Ordering::SeqCst) {
    return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response();
  }

  let asked: Value = serde_json::from_str(body).unwrap_or_default();

  made.lock().unwrap().push(asked.clone());

  axum::Json(json!({
    "id": 1, "accountKey": asked["accountKey"], "agentKey": asked["agentKey"], "name": asked["name"], "createdAt": 1,
  }))
  .into_response()
}

struct Stood {
  scratch: Scratch,
  _home: tempfile::TempDir,
  port: u16,
  brain_fails: Arc<AtomicBool>,
  brains_asked: Asked,
}

impl Stood {
  // Account 7 holding the skill `spare`, and it and account 8 each supplied DeepSeek's road.
  async fn new() -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    let registry = BTreeMap::from([(POCKET_VARIABLE.to_owned(), empty_registry(home.path()))]);
    let mut ground = seeded_with(scratch.db(), home.path(), &registry).await;
    let stub = Stub::serving(scratch.db(), "chain-token", chain()).await;
    let brain_fails = Arc::new(AtomicBool::new(false));

    stub.name_to(&data);
    let brains_asked = Asked::default();

    ground.peers = brain(brain_fails.clone(), brains_asked.clone()).await;

    let folder = data.join("agency/skills/7/spare");

    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("SKILL.md"), "---\nname: spare\ndescription: spare\n---\n").unwrap();
    rows::own_key(scratch.db(), 7, "deepseek").await;
    rows::own_key(scratch.db(), 8, "deepseek").await;

    let port = access::front(Arc::new(ground)).await;

    Self {
      scratch,
      _home: home,
      port,
      brain_fails,
      brains_asked,
    }
  }

  async fn get(&self, path: &str, person: &str) -> (u16, Value) {
    access::call(self.port, Method::GET, path, Some(person), Some("member")).await
  }

  async fn send(&self, method: Method, path: &str, person: &str, body: Value) -> (u16, Value) {
    access::send(self.port, method, path, Some(person), Some("member"), body).await
  }

  async fn body(&self) -> Value {
    let (status, choices) = self.get("/room-supervisors/choices", OWNER).await;

    assert_eq!(status, 200, "{choices}");

    let model = choices["providers"]
      .as_array()
      .unwrap()
      .iter()
      .find(|provider| provider["provider"] == json!("deepseek"))
      .and_then(|provider| provider["models"][0]["id"].as_str())
      .unwrap_or_else(|| panic!("a DeepSeek model is supplied: {choices}"))
      .to_owned();

    json!({ "room": -7, "label": "Helper", "provider": "deepseek", "model": model })
  }

  // One made by its owner with a limit of one capability, answered by its path.
  async fn made(&self) -> String {
    let mut body = self.body().await;

    body["toolsAllowed"] = json!(["jobs.file"]);

    let (status, made) = self.send(Method::POST, "/room-supervisors", OWNER, body).await;

    assert_eq!(status, 201, "{made}");
    format!("/room-supervisors/{}", made["supervisor"]["name"].as_str().unwrap())
  }

  async fn rows(&self) -> i64 {
    let mut all = 0;

    for table in ["supervisors", "supervisor_settings", "agent_attachments"] {
      all += self.scratch.count(&format!(r#"SELECT COUNT(*) FROM "{table}""#), vec![]).await;
    }

    all
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_made_of_one_room_and_owned_by_who_made_it() {
  let stood = Stood::new().await;
  let path = stood.made().await;
  let (status, shown) = stood.get(&path, OWNER).await;

  assert_eq!(status, 200, "{shown}");
  assert_eq!(
    (&shown["boundRoom"], &shown["mayAdd"], &shown["toolsAllowed"]),
    (&json!(-7), &json!(true), &json!(["jobs.file"])),
    "{shown}"
  );
  assert_eq!(shown["resting"], json!(false), "{shown}");
  assert_eq!(stood.brains_asked.lock().unwrap()[0]["listed"], json!(false));

  let mut body = stood.body().await;

  body["toolsAllowed"] = json!(["program.shell"]);

  let before = stood.rows().await;
  let (status, refused) = stood.send(Method::POST, "/room-supervisors", OWNER, body).await;

  assert_eq!(status, 403, "{refused}");
  assert_eq!(stood.rows().await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_row_is_left_where_its_brain_is_not_made() {
  let stood = Stood::new().await;
  let mut body = stood.body().await;

  body["persona"] = json!("Short answers.");
  body["skills"] = json!([{ "name": "spare", "builtIn": false }]);
  stood.brain_fails.store(true, Ordering::SeqCst);

  let before = stood.rows().await;
  let (status, refused) = stood.send(Method::POST, "/room-supervisors", OWNER, body).await;

  assert_eq!(status, 502, "{refused}");
  assert_eq!(stood.rows().await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_its_owner_adds_to_what_it_is_handed_and_a_field_left_out_stands() {
  let stood = Stood::new().await;
  let path = stood.made().await;

  let (status, refused) = stood
    .send(Method::PATCH, &path, OWNER, json!({ "toolsAllowed": ["program.shell"] }))
    .await;

  assert_eq!(status, 403, "{refused}");

  for adding in [
    json!({ "toolsAllowed": null }),
    json!({ "toolsAllowed": ["jobs.file", "web.pages"] }),
    json!({ "skills": [{ "name": "spare", "builtIn": false }] }),
  ] {
    let (status, refused) = stood.send(Method::PATCH, &path, MANAGER, adding.clone()).await;

    assert_eq!(status, 403, "{adding}: {refused}");
  }

  let (status, taken) = stood.send(Method::PATCH, &path, MANAGER, json!({ "toolsAllowed": [] })).await;

  assert_eq!(status, 200, "{taken}");
  assert_eq!(taken["toolsAllowed"], json!([]));

  let (status, changed) = stood.send(Method::PATCH, &path, MANAGER, json!({ "persona": "Brief." })).await;

  assert_eq!(status, 200, "{changed}");

  for field in ["label", "icon", "model", "toolsAllowed", "skills", "mcp", "liveOn"] {
    assert_eq!(changed[field], taken[field], "{field}");
  }

  let adding = json!({ "skills": [{ "name": "spare", "builtIn": false }] });
  let (status, added) = stood.send(Method::PATCH, &path, OWNER, adding).await;

  assert_eq!(status, 200, "{added}");
  assert!(
    added["skills"]
      .as_array()
      .unwrap()
      .contains(&json!({ "name": "spare", "builtIn": false }))
  );
  assert_eq!(added["persona"], json!("Brief."));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_of_one_kind_gives_back_nothing_of_the_other() {
  let stood = Stood::new().await;
  let path = stood.made().await;

  // A tool set it is held off that the tool host does not list now.
  stood
    .scratch
    .run(r#"UPDATE "supervisors" SET "mcp_off" = '["unlisted"]'"#, vec![])
    .await;

  let adding = json!({ "skills": [{ "name": "spare", "builtIn": false }] });
  let (status, changed) = stood.send(Method::PATCH, &path, OWNER, adding).await;

  assert_eq!(status, 200, "{changed}");

  let held_off = stood
    .scratch
    .count(r#"SELECT COUNT(*) FROM "supervisors" WHERE "mcp_off" = '["unlisted"]'"#, vec![])
    .await;

  assert_eq!(held_off, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisor_of_no_one_room_is_none_of_these_routes() {
  let stood = Stood::new().await;

  rows::supervisor(stood.scratch.db(), "free", &[("owner_account", 7i64.into())]).await;

  let path = "/room-supervisors/free";

  assert_eq!(stood.get(path, OWNER).await.0, 404);
  assert_eq!(stood.send(Method::PATCH, path, OWNER, json!({ "label": "Taken" })).await.0, 404);
  assert_eq!(
    stood
      .send(Method::PUT, &format!("{path}/rest"), OWNER, json!({ "resting": true }))
      .await
      .0,
    404
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn resting_turns_its_sleep_off_and_keeps_its_hour() {
  let stood = Stood::new().await;
  let path = stood.made().await;
  let name = path.rsplit('/').next().unwrap().to_owned();

  stood
    .scratch
    .run(
      r#"INSERT INTO "supervisor_sleep" ("agent", "on", "hour") VALUES ($1, true, 3)"#,
      vec![name.into()],
    )
    .await;

  for resting in [true, false] {
    let (status, shown) = stood
      .send(Method::PUT, &format!("{path}/rest"), MANAGER, json!({ "resting": resting }))
      .await;

    assert_eq!(status, 200, "{shown}");
    assert_eq!(shown["resting"], json!(resting));
  }

  let kept = stood
    .scratch
    .count(r#"SELECT COUNT(*) FROM "supervisor_sleep" WHERE "on" AND "hour" = 3"#, vec![])
    .await;

  assert_eq!(kept, 1);
}
