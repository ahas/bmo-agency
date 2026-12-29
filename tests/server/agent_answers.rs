//! An agent answering one question (docs/own-llm.md, 「An agent answers as a model」): the caller's request on the
//! agent's road as it came, the refusals a caller reads, and the next road taken where one is refused for its
//! limit.

use std::sync::{Arc, Mutex};

use agency_server::Service;
use agency_server::agent_answers::{Said, answer, said};
use agency_server::config::Config;
use agency_server::places::Ground;
use agency_server::seeds::deployment;
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use harness_providers::Machine;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::scratch::Scratch;

/// Every request the gateway's stand-in was asked, with the background header and the bearer it carried.
type Asked = Arc<Mutex<Vec<(Value, Option<String>, String)>>>;

// A gateway whose flash model has met its limit where `limited` says, and which answers every other request.
async fn completed(
  State((asked, limited)): State<(Asked, bool)>,
  headers: HeaderMap,
  Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
  let background = headers.get("x-bmo-background").map(|value| value.to_str().unwrap().to_owned());
  let model = body["model"].as_str().unwrap().to_owned();

  let bearer = headers["authorization"].to_str().unwrap().to_owned();

  asked.lock().unwrap().push((body, background, bearer));
  if limited && model == "deepseek-flash" {
    return (
      StatusCode::TOO_MANY_REQUESTS,
      Json(json!({ "error": { "message": "rate limit exceeded" } })),
    );
  }

  (
    StatusCode::OK,
    Json(json!({ "choices": [{ "message": { "content": format!("from {model}") } }] })),
  )
}

struct World {
  scratch: Scratch,
  _home: tempfile::TempDir,
  ground: Ground,
  asked: Asked,
}

impl World {
  // The translator's one seat on DeepSeek's flash model, with its pro model beside it.
  async fn new(limited: bool) -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");

    crate::support::grounds::standalone(&data);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked: Asked = Arc::default();
    let app = axum::Router::new()
      .route("/v1/chat/completions", post(completed))
      .with_state((asked.clone(), limited));

    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    crate::support::grounds::deepseek_road(home.path());

    let members = data.join("llm-gateway/members.json");
    let flash = std::fs::read_to_string(&members).unwrap();
    let mut both: Vec<Value> = serde_json::from_str(&flash).unwrap();
    let mut pro = both[0].clone();

    pro["name"] = "deepseek-pro".into();
    pro["model"] = "deepseek-pro".into();
    both.push(pro);
    std::fs::write(&members, json!(both).to_string()).unwrap();

    let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
    let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
    let machine = Machine::with_env(
      [
        ("HOME".to_owned(), at(home.path())),
        ("PATH".to_owned(), "/nowhere".to_owned()),
        ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
        ("BMO_LLM_GATEWAY_URL".to_owned(), base),
      ],
      data,
    );
    let ground = Ground::new(&service, &machine, None);

    store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
    scratch
      .run(
        r#"UPDATE "roles" SET "provider_order" = '[{"provider":"deepseek","model":"deepseek-flash"}]'
           WHERE "name" = 'translator'"#,
        vec![],
      )
      .await;
    crate::support::rows::reseated(scratch.db()).await;

    Self {
      scratch,
      _home: home,
      ground,
      asked,
    }
  }

  async fn seats(&self, set: &str) {
    self
      .scratch
      .run(&format!(r#"UPDATE "role_agents" SET {set} WHERE "role" = 'translator'"#), vec![])
      .await;
  }

  async fn seat_name(&self) -> String {
    store::one(
      self.scratch.db(),
      r#"SELECT "name" FROM "role_agents" WHERE "role" = 'translator'"#,
      vec![],
    )
    .await
    .unwrap()
    .unwrap()
    .try_get("", "name")
    .unwrap()
  }

  async fn refused(&self, model: &str) -> (u16, String) {
    let refused = answer(&self.ground, &json!({ "model": model, "messages": [] }), false)
      .await
      .expect_err("refused");

    (refused.status.as_u16(), refused.code)
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_goes_out_on_the_agent_s_road_as_it_came_but_for_the_model() {
  let world = World::new(false).await;
  let mut request = json!({
    "model": "agent:translator",
    "temperature": 0.1,
    "messages": [{ "role": "user", "content": "is a red kite a bird" }],
    "response_format": { "type": "json_schema", "json_schema": { "name": "a", "schema": { "type": "object" } } },
  });
  let answered = answer(&world.ground, &request, true).await.unwrap();

  assert_eq!(answered["choices"][0]["message"]["content"], "from deepseek-flash");
  request["model"] = "deepseek-flash".into();
  assert_eq!(
    *world.asked.lock().unwrap(),
    [(request, Some("1".to_owned()), "Bearer a key".to_owned())]
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_with_no_agent_to_answer_it_is_refused_with_its_reason() {
  let world = World::new(false).await;
  let is = |status: u16, code: &str| (status, code.to_owned());

  assert_eq!(world.refused("agent:nobody").await, is(404, "unknown-agent"));
  world.seats(r#""enabled" = 0"#).await;
  assert_eq!(world.refused("agent:translator").await, is(409, "agent-off"));
  world
    .seats(r#""enabled" = 1, "provider" = NULL, "model" = NULL, "fallbacks" = '[]'"#)
    .await;
  assert_eq!(world.refused("agent:translator").await, is(409, "no-road"));
  // Claude Code is not on this machine, so the road cannot answer.
  world.seats(r#""provider" = 'claude-code', "model" = 'claude-opus-5-5'"#).await;
  assert_eq!(world.refused("agent:translator").await, is(503, "road-closed"));
  assert!(world.asked.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_refused_for_its_limit_is_left_for_the_next() {
  let world = World::new(true).await;

  world.seats(r#""fallbacks" = '[{"provider":"deepseek","model":"deepseek-pro"}]'"#).await;

  let request = json!({ "model": "agent:translator", "messages": [] });
  let answered = answer(&world.ground, &request, false).await.unwrap();

  assert_eq!(answered["choices"][0]["message"]["content"], "from deepseek-pro");

  let asked: Vec<Value> =
    world.asked.lock().unwrap().iter().map(|(body, ..)| body["model"].clone()).collect();

  assert_eq!(asked, ["deepseek-flash", "deepseek-pro"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owned_agent_goes_out_on_its_owner_s_call_key_and_own_member() {
  let world = World::new(false).await;
  let owner = crate::support::grounds::SEED_OWNER;

  world.seats(&format!(r#""owner_account" = {owner}"#)).await;

  let agent = world.seat_name().await;
  let request = json!({ "model": format!("agent:{agent}"), "messages": [] });

  answer(&world.ground, &request, false).await.unwrap();

  let key =
    std::fs::read_to_string(agency_server::call_keys::path(&world.ground.roots.data, owner)).unwrap();
  let asked = world.asked.lock().unwrap();

  assert_eq!(asked[0].0["model"], format!("deepseek-flash@u{owner}"));
  assert_eq!(asked[0].2, format!("Bearer {}", key.trim()));
}

#[test]
fn a_run_apart_is_asked_the_words_and_the_schema_and_no_picture() {
  let request = json!({
    "messages": [
      { "role": "system", "content": "judge each" },
      { "role": "user", "content": [{ "type": "text", "text": "one" }] },
    ],
    "response_format": { "type": "json_schema", "json_schema": { "schema": { "type": "array" } } },
  });

  assert_eq!(
    said(&request),
    Some(Said {
      system: "judge each\n\nAnswer with this JSON alone, matching the schema:\n{\"type\":\"array\"}"
        .to_owned(),
      input: "one".to_owned(),
      json: true,
    })
  );
  assert_eq!(
    said(&json!({ "messages": [{ "role": "user", "content": [{ "type": "image_url" }] }] })),
    None
  );
}

#[tokio::test]
async fn the_seeded_reviewer_answers_on_the_road_it_is_given() {
  let world = World::new(false).await;

  agency_server::reviewer_seat::give(&world.ground).await.unwrap();

  let answered = answer(
    &world.ground,
    &json!({ "model": "agent:reviewer", "messages": [{ "role": "user", "content": "?" }] }),
    true,
  )
  .await
  .map_err(|refusal| refusal.code)
  .unwrap();

  assert_eq!(answered["choices"][0]["message"]["content"], "from deepseek-flash");
}

#[tokio::test]
async fn a_reviewer_given_a_person_s_own_key_answers_on_that_key() {
  let world = World::new(false).await;
  let person = crate::support::supply::PERSON;

  crate::support::supply::personal_key(world.scratch.db(), "deepseek").await;
  agency_server::reviewer_seat::give(&world.ground).await.unwrap();

  answer(
    &world.ground,
    &json!({ "model": "agent:reviewer", "messages": [{ "role": "user", "content": "?" }] }),
    true,
  )
  .await
  .map_err(|refusal| refusal.code)
  .unwrap();

  assert_eq!(world.asked.lock().unwrap()[0].0["model"], format!("deepseek-flash@u{person}"));
}
