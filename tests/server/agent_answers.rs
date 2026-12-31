//! An agent answering one question (docs/own-llm.md, 「An agent answers as a model」): the caller's request on the
//! agent's road as it came, the refusals a caller reads, and the next road taken where one is refused for its
//! limit.

use std::sync::{Arc, Mutex};

use crate::support::grounds::deployment;
use agency_server::Service;
use agency_server::agent_answers::{Marks, Picture, Reply, Said, answer, said, standing, told};
use agency_server::agent_functions::{Choice, choose};
use agency_server::config::Config;
use agency_server::places::Ground;
use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::Sse;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use futures_util::StreamExt;
use harness_providers::Machine;
use policy::roles::ROLES;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::Notify;

use crate::server::role_roads::trial_reply;
use crate::server::translate::{answers_in_pane, comes_to, ends_in_pane, session_of};
use crate::support::common::herdr::HerdrModel;
use crate::support::resident::ground_over_herdr;
use crate::support::scratch::Scratch;

/// Every request the gateway's stand-in was asked, with its headers.
type Asked = Arc<Mutex<Vec<(Value, HeaderMap)>>>;

// How the gateway's stand-in answers a model: its flash model as `flash` says, every other model with words.
#[derive(Clone, Copy, PartialEq)]
enum Flash {
  Answers,
  Limited,
  Fails,
  Refuses,
  Empty,
}

#[derive(Clone)]
struct Gateway {
  asked: Asked,
  flash: Arc<Mutex<Flash>>,
  // What a stream's last piece waits for.
  held: Arc<Notify>,
}

async fn completed(
  State(gateway): State<Gateway>,
  headers: HeaderMap,
  Json(body): Json<Value>,
) -> Response {
  if let Some(reply) = trial_reply(&body) {
    return Json(reply).into_response();
  }

  let model = body["model"].as_str().unwrap().to_owned();
  let streams = body["stream"] == true;
  let flash = if model.split('@').next() == Some("deepseek-flash") {
    *gateway.flash.lock().unwrap()
  } else {
    Flash::Answers
  };

  gateway.asked.lock().unwrap().push((body, headers));

  let status =
    |code: StatusCode, why: &str| (code, Json(json!({ "error": { "message": why } }))).into_response();

  match flash {
    Flash::Limited => status(StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded"),
    Flash::Fails => status(StatusCode::INTERNAL_SERVER_ERROR, "the engine fell over"),
    Flash::Refuses => status(StatusCode::BAD_REQUEST, "no such field"),
    _ => {
      let words = if flash == Flash::Empty { String::new() } else { format!("from {model}") };

      if !streams {
        let choice = json!({ "message": { "content": words } });

        return ([("x-bmo-waited-ms", "7"), ("x-bmo-beside", "2")], Json(json!({ "choices": [choice] })))
          .into_response();
      }

      let event = |data: String| format!("data: {data}\n\n");
      let delta = |delta: Value| event(json!({ "choices": [{ "delta": delta }] }).to_string());
      let first = [delta(json!({ "role": "assistant" })), delta(json!({ "content": words }))].concat();
      let held = gateway.held.clone();
      let rest = async move {
        held.notified().await;

        Ok::<_, std::io::Error>(event("[DONE]".to_owned()))
      };
      let pieces = futures_util::stream::iter([Ok(first)]).chain(futures_util::stream::once(rest));

      ([("content-type", "text/event-stream")], Body::from_stream(pieces)).into_response()
    }
  }
}

struct World {
  scratch: Scratch,
  _home: tempfile::TempDir,
  ground: Arc<Ground>,
  asked: Asked,
  flash: Arc<Mutex<Flash>>,
  held: Arc<Notify>,
}

impl World {
  // The translator's one seat on DeepSeek's flash model, with its pro model beside it.
  async fn new(flash: Flash) -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");

    crate::support::grounds::standalone(&data);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked: Asked = Arc::default();
    let held = Arc::new(Notify::new());
    let answers = Arc::new(Mutex::new(flash));
    let app = axum::Router::new().route("/v1/chat/completions", post(completed)).with_state(Gateway {
      asked: asked.clone(),
      flash: answers.clone(),
      held: held.clone(),
    });

    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    crate::support::grounds::deepseek_road(home.path());

    let members = data.join("llm-gateway/members.json");
    let listed = std::fs::read_to_string(&members).unwrap();
    let mut both: Vec<Value> = serde_json::from_str(&listed).unwrap();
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
    let ground = Arc::new(Ground::new(&service, &machine, None));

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
      flash: answers,
      held,
    }
  }

  async fn answered(&self, request: &Value) -> Value {
    match answer(&self.ground, request, Marks::default())
      .await
      .map_err(|refusal| refusal.code)
      .unwrap()
      .reply
    {
      Reply::Whole(answered) => answered,
      Reply::Streamed(_) => panic!("a stream was answered"),
    }
  }

  async fn said_back(&self, request: &Value) -> String {
    self.answered(request).await["choices"][0]["message"]["content"]
      .as_str()
      .unwrap()
      .to_owned()
  }

  fn models_asked(&self) -> Vec<Value> {
    self.asked.lock().unwrap().iter().map(|(body, _)| body["model"].clone()).collect()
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
    let asked = json!({ "model": model, "messages": [] });
    let Err(refused) = answer(&self.ground, &asked, Marks::default()).await else {
      panic!("answered")
    };

    (refused.status.as_u16(), refused.code)
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_goes_out_on_the_agent_s_road_as_it_came_but_for_the_model() {
  let world = World::new(Flash::Answers).await;
  let mut request = json!({
    "model": "agent:translator",
    "temperature": 0.1,
    "messages": [{ "role": "user", "content": "is a red kite a bird" }],
    "response_format": { "type": "json_schema", "json_schema": { "name": "a", "schema": { "type": "object" } } },
  });
  let background = Marks {
    background: true,
    ..Marks::default()
  };

  answer(&world.ground, &request, background)
    .await
    .map_err(|refusal| refusal.code)
    .unwrap();
  request["model"] = "deepseek-flash".into();

  let asked = world.asked.lock().unwrap();

  assert_eq!(asked.len(), 1);
  assert_eq!(asked[0].0, request);
  assert_eq!(asked[0].1["x-bmo-background"], "1");
  assert_eq!(asked[0].1["authorization"], "Bearer a key");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_with_no_agent_to_answer_it_is_refused_with_its_reason() {
  let world = World::new(Flash::Answers).await;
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
  let world = World::new(Flash::Limited).await;

  world.seats(r#""fallbacks" = '[{"provider":"deepseek","model":"deepseek-pro"}]'"#).await;

  let request = json!({ "model": "agent:translator", "messages": [] });

  assert_eq!(world.said_back(&request).await, "from deepseek-pro");
  assert_eq!(world.models_asked(), ["deepseek-flash", "deepseek-pro"]);
}

const PRO: &str = r#""fallbacks" = '[{"provider":"deepseek","model":"deepseek-pro"}]'"#;

#[tokio::test(flavor = "multi_thread")]
async fn a_road_that_fails_or_answers_nothing_is_left_for_the_next() {
  for flash in [Flash::Fails, Flash::Empty] {
    let world = World::new(flash).await;

    world.seats(PRO).await;

    let request = json!({ "model": "agent:translator", "messages": [] });

    assert_eq!(world.said_back(&request).await, "from deepseek-pro");
    assert_eq!(world.models_asked(), ["deepseek-flash", "deepseek-pro"]);
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_the_road_refuses_for_itself_ends_the_ask() {
  let world = World::new(Flash::Refuses).await;

  world.seats(PRO).await;

  assert_eq!(world.refused("agent:translator").await, (502, "no-answer".to_owned()));
  assert_eq!(world.models_asked(), ["deepseek-flash"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stream_s_first_piece_comes_before_the_answer_ends() {
  let world = World::new(Flash::Answers).await;
  let request = json!({ "model": "agent:translator", "messages": [], "stream": true });
  let answered = answer(&world.ground, &request, Marks::default())
    .await
    .map_err(|refusal| refusal.code)
    .unwrap();
  let Reply::Streamed(events) = answered.reply else { panic!("a whole answer") };
  let mut body = Sse::new(events).into_response().into_body().into_data_stream();
  let mut read = String::new();
  let bound = std::time::Duration::from_secs(30);

  while !read.contains("from deepseek-flash") {
    let piece = tokio::time::timeout(bound, body.next()).await.expect("a piece").unwrap().unwrap();

    read.push_str(std::str::from_utf8(&piece).unwrap());
  }

  assert!(!read.contains("[DONE]"), "{read}");
  world.held.notify_one();

  while let Some(piece) = tokio::time::timeout(bound, body.next()).await.expect("the end") {
    read.push_str(std::str::from_utf8(&piece.unwrap()).unwrap());
  }

  assert!(read.ends_with("data: [DONE]\n\n"), "{read}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_watch_is_told_on_and_the_line_it_stood_in_told_back() {
  let world = World::new(Flash::Answers).await;
  let request = json!({ "model": "agent:translator", "messages": [] });
  let watch = Marks {
    watch: true,
    ..Marks::default()
  };
  let answered = answer(&world.ground, &request, watch).await.map_err(|refusal| refusal.code).unwrap();
  let line: Vec<(&str, &str)> =
    answered.line.iter().map(|(name, value)| (*name, value.to_str().unwrap())).collect();

  assert_eq!(line, [("x-bmo-waited-ms", "7"), ("x-bmo-beside", "2")]);
  assert_eq!(world.asked.lock().unwrap()[0].1["x-bmo-watch"], "1");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_for_the_owner_s_engines_goes_to_no_other_provider() {
  let world = World::new(Flash::Answers).await;
  let own = Marks {
    own_engine: true,
    ..Marks::default()
  };

  world.seats(r#""fallbacks" = '[{"provider":"openrouter","model":"qwen"}]'"#).await;

  let request = json!({ "model": "agent:translator", "messages": [] });
  let Err(refused) = answer(&world.ground, &request, own).await else {
    panic!("answered")
  };

  assert_eq!(refused.code, "no-road");
  assert!(world.asked.lock().unwrap().is_empty());
}

// The readiness route's word for the translator: the provider it would answer on, or the refusal's code.
async fn ready_on(ground: &Ground, marks: Marks) -> String {
  match standing(ground, "translator-01", marks).await {
    Ok((provider, _)) => provider,
    Err(refused) => format!("{}: {}", refused.code, refused.detail),
  }
}

const OWN: Marks = Marks {
  background: false,
  watch: false,
  own_engine: true,
};

#[tokio::test(flavor = "multi_thread")]
async fn a_question_kept_off_hosted_services_passes_over_claude_code() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let app = axum::Router::new().route("/v1/chat/completions", post(completed)).with_state(Gateway {
    asked: Asked::default(),
    flash: Arc::new(Mutex::new(Flash::Fails)),
    held: Arc::default(),
  });

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let order = r#"[{"provider":"claude-code","model":"claude-opus-5-5"}]"#;
  let (herdr, ground, login) = on_claude_code(&scratch, home.path(), order, Some(base)).await;

  crate::support::grounds::deepseek_road(home.path());
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
           "thinking", "walked", "added_at", "keeps_research", "card_service", "role_files", "owner_account")
         VALUES ('deepseek-flash', 'own', 'served', 32768, 2048, 0, 0, 1, 0, 'gguf', 0, $1)"#,
      vec![crate::support::grounds::SEED_OWNER.into()],
    )
    .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'registered', "model" = 'deepseek-flash',
           "fallbacks" = '[{"provider":"claude-code","model":"claude-sonnet-5-5"}]'
         WHERE "role" = 'translator'"#,
      vec![],
    )
    .await;

  assert_eq!(ready_on(&ground, OWN).await, "registered");
  assert_eq!(ready_on(&ground, Marks::default()).await, "registered");

  let request = json!({ "model": "agent:translator-01", "messages": [{ "role": "user", "content": "?" }] });
  let Err(refused) = answer(&ground, &request, OWN).await else { panic!("answered") };

  assert_eq!(refused.code, "no-answer");
  assert!(refused.detail.contains("the engine fell over"), "{}", refused.detail);
  assert!(herdr.prompts().is_empty(), "nothing left for a hosted service");

  let played = tokio::spawn(answers_in_pane(herdr.clone(), login, "from claude"));
  let answered =
    tokio::time::timeout(std::time::Duration::from_secs(60), answer(&ground, &request, Marks::default()))
      .await
      .expect("the answer comes within its bound")
      .map_err(|refusal| refusal.detail)
      .unwrap();

  drop(played.await.unwrap());

  let Reply::Whole(answered) = answered.reply else { panic!("a stream") };

  assert_eq!(answered["choices"][0]["message"]["content"], "from claude");

  // With no road of the deployment's own, both routes refuse the marked question and take the other.
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'claude-code', "model" = 'claude-opus-5-5', "fallbacks" = '[]'
         WHERE "role" = 'translator'"#,
      vec![],
    )
    .await;

  assert!(ready_on(&ground, OWN).await.starts_with("no-road:"));
  assert_eq!(ready_on(&ground, Marks::default()).await, "claude-code");
  let Err(refused) = answer(&ground, &request, OWN).await else { panic!("answered") };
  assert_eq!(refused.code, "no-road");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owned_agent_goes_out_on_its_owner_s_call_key_and_own_member() {
  let world = World::new(Flash::Answers).await;
  let owner = crate::support::grounds::SEED_OWNER;

  world.seats(&format!(r#""owner_account" = {owner}"#)).await;

  let agent = world.seat_name().await;
  let request = json!({ "model": format!("agent:{agent}"), "messages": [] });

  world.answered(&request).await;

  let key =
    std::fs::read_to_string(agency_server::call_keys::path(&world.ground.roots.data, owner)).unwrap();
  let asked = world.asked.lock().unwrap();

  assert_eq!(asked[0].0["model"], format!("deepseek-flash@u{owner}"));
  assert_eq!(asked[0].1["authorization"], format!("Bearer {}", key.trim()));
}

#[test]
fn a_run_apart_is_asked_the_words_the_schema_and_the_pictures_sent_as_data() {
  let picture = |url: &str| {
    json!({ "messages": [{ "role": "user", "content": [
      { "type": "text", "text": "one" },
      { "type": "image_url", "image_url": { "url": url } },
    ] }] })
  };
  let mut request = picture("data:image/png;base64,AAEC");

  request["messages"]
    .as_array_mut()
    .unwrap()
    .insert(0, json!({ "role": "system", "content": "judge each" }));
  request["response_format"] =
    json!({ "type": "json_schema", "json_schema": { "schema": { "type": "array" } } });

  assert_eq!(
    said(&request),
    Some(Said {
      system: "judge each\n\nAnswer with this JSON alone, matching the schema:\n{\"type\":\"array\"}"
        .to_owned(),
      input: "one\n[picture-1.png]".to_owned(),
      pictures: vec![Picture {
        name: "picture-1.png".to_owned(),
        bytes: vec![0, 1, 2],
      }],
      json: true,
    })
  );
  assert_eq!(said(&picture("https://example.com/a.png")), None);
  assert_eq!(said(&picture("data:text/html;base64,AAEC")), None);
}

#[tokio::test]
async fn the_seeded_reviewer_answers_on_the_road_it_is_given() {
  let world = World::new(Flash::Answers).await;

  agency_server::role_roads::give(&world.ground).await.unwrap();

  let asked = json!({ "model": "agent:reviewer", "messages": [{ "role": "user", "content": "?" }] });

  assert_eq!(world.said_back(&asked).await, "from deepseek-flash");
}

#[tokio::test]
async fn a_reviewer_given_a_person_s_own_key_answers_on_that_key() {
  let world = World::new(Flash::Answers).await;
  let person = crate::support::supply::PERSON;

  crate::support::supply::personal_key(world.scratch.db(), "deepseek").await;
  agency_server::role_roads::give(&world.ground).await.unwrap();

  world
    .answered(&json!({ "model": "agent:reviewer", "messages": [{ "role": "user", "content": "?" }] }))
    .await;

  assert_eq!(world.asked.lock().unwrap()[0].0["model"], format!("deepseek-flash@u{person}"));
}

// A translator seated on the roads of `order` on Claude Code, over a stand-in herdr: its ground and login.
async fn on_claude_code(
  scratch: &Scratch,
  home: &std::path::Path,
  order: &str,
  gateway: Option<String>,
) -> (HerdrModel, Arc<Ground>, std::path::PathBuf) {
  let db = scratch.db();
  let login = home.join("work-login");
  let bin = home.join("bin");

  crate::support::grounds::owned_machine_login(db, home).await;
  crate::support::grounds::signed_in(&login);
  scratch
    .run(
      r#"UPDATE "claude_accounts" SET "credential_path" = $1"#,
      vec![login.to_string_lossy().into_owned().into()],
    )
    .await;
  std::fs::create_dir_all(&bin).unwrap();
  crate::support::common::executable(&bin.join("claude"), "#!/bin/sh\nexit 0\n");

  let path = format!("{}:/usr/bin:/bin", bin.display());
  let mut env = vec![("PATH".to_owned(), path)];

  env.extend(gateway.map(|url| ("BMO_LLM_GATEWAY_URL".to_owned(), url)));

  let (herdr, ground) = ground_over_herdr(scratch, home, "translator", env);
  let ground = Arc::new(ground);

  store::seed::settle(db, &deployment(&ground.machine())).await.unwrap();
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = $1::jsonb WHERE "name" = 'translator'"#,
      vec![order.into()],
    )
    .await;
  crate::support::rows::reseated(db).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_account" = $1 WHERE "role" = 'translator'"#,
      vec![crate::support::grounds::SEED_OWNER.into()],
    )
    .await;

  (herdr, ground, login)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_on_claude_code_is_read_from_a_folder_the_run_alone_works_in_and_then_loses() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let order = r#"[{"provider":"claude-code","model":"claude-opus-5-5"}]"#;
  let (herdr, ground, login) = on_claude_code(&scratch, home.path(), order, None).await;

  let played = {
    let (herdr, login) = (herdr.clone(), login);

    tokio::spawn(async move {
      comes_to("the pane stands", || herdr.panes().iter().any(|pane| session_of(pane).is_some())).await;

      let pane = herdr.panes().into_iter().find(|pane| session_of(pane).is_some()).unwrap();
      let folder = std::path::PathBuf::from(pane.cwd.clone().unwrap());
      let held = std::fs::read(folder.join("picture-1.png")).unwrap();
      let program = answers_in_pane(herdr.clone(), login, "a red kite").await;

      (program, pane.command.unwrap(), folder, held, herdr.prompts()[0].1.clone())
    })
  };
  let request = json!({ "model": "agent:translator-01", "messages": [{ "role": "user", "content": [
    { "type": "image_url", "image_url": { "url": "data:image/png;base64,AAEC" } },
  ] }] });
  let answered =
    tokio::time::timeout(std::time::Duration::from_secs(60), answer(&ground, &request, Marks::default()))
      .await
      .expect("the answer comes within its bound")
      .map_err(|refusal| refusal.detail)
      .unwrap();
  let (program, args, folder, held, prompt) = played.await.unwrap();

  drop(program);

  let Reply::Whole(answered) = answered.reply else { panic!("a stream") };
  let after = |flag: &str| args.iter().position(|word| word == flag).map(|at| args[at + 1].as_str());

  assert_eq!(answered["choices"][0]["message"]["content"], "a red kite");
  assert_eq!(
    (after("--tools"), after("--allowedTools")),
    (Some("Read"), Some("Read(./**)")),
    "{args:?}"
  );
  assert_eq!(held, [0, 1, 2]);
  assert!(prompt.contains(&folder.join("picture-1.png").display().to_string()), "{prompt}");
  assert!(!folder.exists(), "{}", folder.display());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_claude_code_refuses_for_itself_ends_the_ask() {
  // By its status, and by the program's word for the error alone.
  for (words, kind) in
    [("API Error: 400 no such field", None), ("Prompt is too long", Some("invalid_request"))]
  {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let order = r#"[{"provider":"claude-code","model":"claude-opus-5-5"}]"#;
    let (herdr, ground, login) = on_claude_code(&scratch, home.path(), order, None).await;

    scratch
      .run(
        r#"UPDATE "role_agents" SET "fallbacks" = '[{"provider":"claude-code","model":"claude-sonnet-5-5"}]'
           WHERE "role" = 'translator'"#,
        vec![],
      )
      .await;

    let refusal = json!({ "type": "assistant", "isApiErrorMessage": true, "error": kind, "message": {
      "id": "e", "model": "<synthetic>", "content": [{ "type": "text", "text": words }] } });
    let played = tokio::spawn(ends_in_pane(herdr.clone(), login, refusal));
    let request =
      json!({ "model": "agent:translator-01", "messages": [{ "role": "user", "content": "?" }] });
    let answered =
      tokio::time::timeout(std::time::Duration::from_secs(60), answer(&ground, &request, Marks::default()))
        .await
        .expect("no other road is waited on");

    drop(played.await.unwrap());

    let Err(refused) = answered else { panic!("answered") };

    assert_eq!((refused.code.as_str(), herdr.prompts().len()), ("no-answer", 1), "{}", refused.detail);
    assert!(refused.detail.contains(words), "{}", refused.detail);
  }
}

#[tokio::test]
async fn a_model_of_another_owner_is_passed_over_and_told_so() {
  let world = World::new(Flash::Answers).await;
  let members = world._home.path().join("data/llm-gateway/members.json");
  let mut held: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&members).unwrap()).unwrap();

  held[0]["account"] = 9.into();
  std::fs::write(&members, json!(held).to_string()).unwrap();
  world.seats(r#""fallbacks" = '[{"provider":"deepseek","model":"deepseek-pro"}]'"#).await;

  let seat = world.seat_name().await;
  let asked = json!({ "model": format!("agent:{seat}"), "messages": [{ "role": "user", "content": "?" }] });
  let going = standing(&world.ground, &seat, Marks::default()).await.unwrap();

  assert_eq!(going, ("deepseek".to_owned(), "deepseek-pro".to_owned()));
  assert_eq!(world.said_back(&asked).await, "from deepseek-pro");
  assert_eq!(world.models_asked(), [json!("deepseek-pro")]);
}

#[tokio::test]
async fn a_feature_is_told_the_model_that_answered_until_the_failed_road_answers_again() {
  let world = World::new(Flash::Fails).await;

  world.seats(r#""fallbacks" = '[{"provider":"deepseek","model":"deepseek-pro"}]'"#).await;

  let seat = world.seat_name().await;
  let function = ROLES.function("picture-reader").unwrap();

  choose(world.scratch.db(), function, &Choice::Agent(seat)).await.unwrap();

  let asked = json!({ "model": "agent:picture-reader", "messages": [{ "role": "user", "content": "?" }] });
  let passed = async || {
    let told = told(&world.ground, function).await;
    let passed: Vec<(String, &str)> = told.passed.into_iter().map(|one| (one.model, one.code)).collect();

    (told.taken.map_err(|why| why.code).unwrap().map(|(_, model)| model), passed)
  };

  assert_eq!(world.said_back(&asked).await, "from deepseek-pro");
  assert_eq!(
    passed().await,
    (Some("deepseek-pro".to_owned()), vec![("deepseek-flash".to_owned(), "failed")])
  );

  *world.flash.lock().unwrap() = Flash::Answers;
  // The road passed over for its failure is asked first again, and its record goes with its answer.
  assert_eq!(world.said_back(&asked).await, "from deepseek-flash");
  assert_eq!(passed().await, (Some("deepseek-flash".to_owned()), vec![]));
}
