//! The translator runner (docs/launch-lines.md, 「Translate runner」; docs/api.md, 「translations」): its system
//! prompt is the translator role's prompt and then the purpose's instructions, its input the target's line and
//! the text, one request with thinking off on the registry's provider, its route refusing what is no
//! translation, and a translation on a registration naming a card service with no engine standing asking its
//! demand, waiting for the granted card's entry and going out on it, never moved off the registry; and a
//! translation on the registry naming no wait of its own, waited for however long the gateway takes; and a
//! translation on a gateway member's road asked of the gateway under the member.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::support::grounds::deployment;
use crate::support::grounds::{OrderEntry, set_provider_order};
use agency_server::Service;
use agency_server::config::Config;
use agency_server::control::harness::{missing, offered_registrations};
use agency_server::lines::Trees;
use agency_server::places::Ground;
use agency_server::queue::settings;
use agency_server::road;
use agency_server::road::Ask;
use agency_server::translate::{
  KEY, LINE, Purpose, Refused, gateway_request, input, noted_system, spent_of, system_prompt, too_large,
  translate,
};
use agency_server::translate::{Reviewer, reviewer};
use agency_testing::door::{answer, append, handed, send_end};
use agency_testing::herdr::ModelPane;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use bmo_agency_client::TranslationTerm;
use harness_machine::card_master::{Cards, MasterAddress};
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use policy::providers::registered::REGISTERED;
use policy::roles::ROLES;
use policy::run_lines::RUN_LINES;
use policy::work_keys::WORK_KEYS;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::common::herdr::HerdrModel;
use crate::support::resident::ground_over_herdr;
use crate::support::scratch::Scratch;
use crate::support::standing;

fn trees() -> Trees {
  let code = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));

  Trees {
    code: code.clone(),
    agents: code.join("prompts").join("agents"),
    source: code.clone(),
    data: code.clone(),
    home: code,
  }
}

#[test]
fn a_translation_s_prompt_is_the_role_s_then_its_purpose_s() {
  let role =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/prompts/roles/translator.md")).unwrap();

  for (purpose, file) in [
    (Purpose::Document, "instructions.md"),
    (Purpose::Worker, "worker.md"),
    (Purpose::Record, "record.md"),
  ] {
    let own =
      std::fs::read_to_string(format!("{}/prompts/agents/translator/{file}", env!("CARGO_MANIFEST_DIR")))
        .unwrap();
    let system = system_prompt(&trees(), Some(&role), purpose).unwrap();

    assert!(system.starts_with(role.trim()), "{purpose:?}");
    assert!(system.contains(own.trim()), "{purpose:?}");
  }

  assert!(system_prompt(&trees(), None, Purpose::Record).unwrap().contains("Plain writing"));
  assert!(
    system_prompt(&trees(), None, Purpose::Document).unwrap().starts_with(
      std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/prompts/agents/translator/instructions.md"
      ))
      .unwrap()
      .trim()
    )
  );
  assert_eq!(Purpose::read("document"), Some(Purpose::Document));
  assert_eq!(Purpose::read("gate"), None);
  assert_eq!(Purpose::read("aloud"), Some(Purpose::Aloud));
  // The words said aloud are asked under the narrator's prompt alone, on a line of their own, and no term turns
  // them into a translation.
  assert_eq!(
    system_prompt(&trees(), Some("the narrator's prompt\n"), Purpose::Aloud).unwrap(),
    "the narrator's prompt"
  );
  assert_eq!(
    input(
      Purpose::Aloud,
      " Korean ",
      "the text",
      &[TranslationTerm {
        source: "a term".into(),
        target: None
      }]
    ),
    "Say it in Korean.\n\nthe text"
  );
  assert_eq!(
    input(Purpose::Document, " Korean ", "the text", &[]),
    "Translate into Korean.\n\nthe text"
  );
  // The caller's terms stand first, as the translation model's reference translations, a term with no target
  // kept as written.
  let terms = [
    TranslationTerm {
      source: "38.6 tokens/s".into(),
      target: None,
    },
    TranslationTerm {
      source: "Reproduction plan".into(),
      target: Some("Reproduction plan".into()),
    },
    TranslationTerm {
      source: " ".into(),
      target: None,
    },
  ];
  assert_eq!(
    input(Purpose::Document, "Korean", "the text", &terms),
    "Reference the following translations:\n38.6 tokens/s translates to 38.6 tokens/s\nReproduction plan \
     translates to Reproduction plan\n\nTranslate the following text into Korean. Note that you must ONLY \
     output the translated result without any additional explanation:\n\nthe text"
  );
  // The caller's note stands in the system prompt, never in the input a translation model would render.
  assert_eq!(noted_system("the translator's prompt\n", None), "the translator's prompt\n");
  assert_eq!(
    noted_system("the translator's prompt\n", Some(" Keep it to one line. ")),
    "the translator's prompt\n\nA note on the part that follows, for you alone: Keep it to one line."
  );

  // A refusal for a part past the model's window is told apart from any other failure.
  assert!(too_large(
    "the gateway answered 400: \"This model's maximum context length is 32768 tokens\""
  ));
  assert!(too_large("Prompt is too long"));
  assert!(!too_large("the gateway answered no words"));
}

#[test]
fn the_translator_is_a_runner_with_a_role_of_its_own_and_a_line_of_its_own() {
  let role = ROLES.role(&ROLES.translate).expect("the translator role");

  assert!(role.bundles.is_empty(), "no web, no tool");
  assert_eq!(role.prompt.as_deref(), Some("translator.md"));

  let profile = WORK_KEYS.profile(KEY).expect("the translate key");

  assert_eq!((profile.kind.as_str(), profile.line.as_str()), ("runner", LINE));
  assert!(RUN_LINES.line(LINE).is_some());
}

#[test]
fn on_the_registry_s_provider_a_translation_is_one_request_with_thinking_off() {
  let request = gateway_request("a-model", "the system", "Translate into English.\n\nthe text");

  assert_eq!(request["model"], "a-model");
  assert_eq!(
    request["messages"],
    json!([
      { "role": "system", "content": "the system" },
      { "role": "user", "content": "Translate into English.\n\nthe text" },
    ])
  );
  assert_eq!(request["chat_template_kwargs"]["enable_thinking"], false);
  assert_eq!(request["max_tokens"], 2048);
  assert_eq!(request["temperature"], 0.3);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_route_refuses_what_is_no_translation() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let refused = |body: Value| {
    let port = server.port;

    async move {
      let answer = reqwest::Client::new()
        .post(format!("http://127.0.0.1:{port}/translation-runs"))
        .bearer_auth(token)
        .json(&body)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .unwrap();

      (answer.status().as_u16(), answer.json::<Value>().await.unwrap_or(Value::Null))
    }
  };

  let (status, said) = refused(json!({ "purpose": "gate", "language": "English", "text": "x" })).await;

  assert_eq!((status, said["code"].as_str()), (400, Some("bad-request")), "{said}");

  let (status, said) = refused(json!({ "purpose": "document", "language": "English", "text": " " })).await;

  assert_eq!((status, said["code"].as_str()), (400, Some("bad-request")), "{said}");
}

/// The stand-in master and gateway's memory: the demands asked, how often each was read before its grant,
/// the ones given back, how often the gateway was read after the grant before it lists the granted card's
/// entry, and every model a request named.
#[derive(Default)]
struct Engine {
  asked: Vec<Value>,
  reads: BTreeMap<i64, u32>,
  granted: bool,
  given_back: Vec<i64>,
  lists_after_grant: u32,
  sent: Vec<String>,
  inputs: Vec<String>,
}

type Shared = Arc<Mutex<Engine>>;

// How many reads a demand waits before its card is granted, and how many reads of the gateway's list the
// launcher's beat takes after the grant to lay the started instance into its table.
const GRANT_AFTER: u32 = 2;
const BEAT_AFTER: u32 = 2;

async fn ask(State(shared): State<Shared>, Json(body): Json<Value>) -> impl IntoResponse {
  let mut engine = shared.lock().unwrap();
  let id = engine.asked.len() as i64 + 1;

  engine.asked.push(body.clone());
  (
    StatusCode::ACCEPTED,
    Json(json!({
      "id": id, "serviceName": body["serviceName"], "count": 1, "cards": [], "state": "waiting",
      "reason": { "code": "starting", "text": "The engine is starting." }, "waitedMs": 0,
    })),
  )
}

async fn read(State(shared): State<Shared>, Path(id): Path<i64>) -> axum::response::Response {
  let mut engine = shared.lock().unwrap();

  if engine.given_back.contains(&id) || id > engine.asked.len() as i64 {
    return StatusCode::NOT_FOUND.into_response();
  }

  let reads = {
    let reads = engine.reads.entry(id).or_default();
    *reads += 1;
    *reads
  };

  if reads < GRANT_AFTER {
    return Json(json!({
      "id": id, "serviceName": "gguf", "count": 1, "cards": [], "state": "waiting",
      "reason": { "code": "starting", "text": "The engine is starting." }, "waitedMs": 0,
    }))
    .into_response();
  }

  engine.granted = true;
  Json(json!({
    "id": id, "serviceName": "gguf", "count": 1, "state": "granted",
    "cards": [{ "nodeName": "n1", "address": "http://[::1]:9/v1/chat/completions", "keyFile": null }],
  }))
  .into_response()
}

async fn give_back(State(shared): State<Shared>, Path(id): Path<i64>) -> StatusCode {
  shared.lock().unwrap().given_back.push(id);
  StatusCode::NO_CONTENT
}

// The gateway's list: nothing while no instance stands, the granted card's entry once the launcher's beat
// after the grant has laid it in.
async fn listed(State(shared): State<Shared>) -> Json<Value> {
  let mut engine = shared.lock().unwrap();

  if engine.granted {
    engine.lists_after_grant += 1;
  }

  Json(match engine.lists_after_grant > BEAT_AFTER {
    true => json!({ "data": [{ "id": "hy" }, { "id": "hy@n1" }] }),
    false => json!({ "data": [] }),
  })
}

// A request is answered only on an entry the gateway's table holds, as the gateway refuses any other.
async fn completed(State(shared): State<Shared>, Json(body): Json<Value>) -> axum::response::Response {
  let mut engine = shared.lock().unwrap();
  let model = body["model"].as_str().unwrap_or_default().to_owned();

  engine.sent.push(model.clone());
  engine
    .inputs
    .push(body["messages"][1]["content"].as_str().unwrap_or_default().to_owned());

  if engine.lists_after_grant <= BEAT_AFTER {
    return (
      StatusCode::BAD_REQUEST,
      Json(json!({ "error": format!("no deployment named {model}") })),
    )
      .into_response();
  }

  Json(json!({ "choices": [{ "message": { "content": "the text, rendered" } }] })).into_response()
}

async fn stand_in() -> (String, Shared) {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let shared: Shared = Arc::default();
  let app = axum::Router::new()
    .route("/demands", post(ask))
    .route("/demands/{id}", get(read).delete(give_back))
    .route("/v1/models", get(listed))
    .route("/v1/chat/completions", post(completed))
    .with_state(shared.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (base, shared)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_on_a_card_service_with_no_engine_standing_asks_its_demand_and_never_moves() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let (base, shared) = stand_in().await;
  let mut service = Service::new(db.clone(), Config::read(|_| None).unwrap());

  service.peers.cards = Cards::At(MasterAddress {
    url: base.parse().unwrap(),
    token: None,
  });
  let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/nowhere".to_owned()),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
      ("BMO_LLM_GATEWAY_URL".to_owned(), base.clone()),
    ],
    data.clone(),
  );
  let ground = Ground::new(&service, &machine, None);
  let key = data.join("env").join(&REGISTERED.presence.key_file);

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "a key\n").unwrap();
  std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
  store::seed::settle(db, &deployment(&machine)).await.unwrap();
  set_provider_order(
    db,
    &[
      OrderEntry {
        name: "claude-code".into(),
        enabled: true,
      },
      OrderEntry {
        name: "registered".into(),
        enabled: true,
      },
    ],
  )
  .await
  .unwrap();

  // The registry holds one registration, naming a card service and so no address of its own.
  scratch.run(r#"DELETE FROM "registered_models""#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
            "thinking", "walked", "added_at", "keeps_research", "card_service", "role_files")
         VALUES ('hy', 'hy', 'served', 32768, 2048, 0, 0, 1, 0, 'gguf', 0)"#,
      vec![],
    )
    .await;
  // The translator runs on the one registration its order names.
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"registered","model":"hy"}]' WHERE "name" = 'translator'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;

  // With no instance standing the registry still offers the registration and can answer for the key.
  let registered = agency_server::control::harness::named("registered").unwrap();

  assert_eq!(offered_registrations(db).await.unwrap(), ["hy"]);
  assert!(missing(db, &machine, registered).await.unwrap().is_none());

  let translator = agency_server::agent_roles::named(db, "translator").await.unwrap().unwrap();
  let resolution =
    road::resolve(&ground, &Ask::of(road::Row::Role("translator"), &translator.line, &translator.order))
      .await
      .unwrap();

  assert_eq!(
    resolution.road().map(|road| (road.provider.as_str(), road.model.as_str())),
    Some(("registered", "hy")),
    "{resolution:?}"
  );

  let terms = [TranslationTerm {
    source: "Thing-7B".into(),
    target: None,
  }];
  let translated = translate(
    &ground,
    agency_server::control::claude_accounts::Carrying::Own(crate::support::grounds::SEED_OWNER),
    "document",
    "English",
    (None, &terms),
    "the text",
  )
  .await
  .unwrap();

  assert_eq!(
    (translated.provider.as_str(), translated.model.as_str(), translated.text.as_str()),
    ("registered", "hy", "the text, rendered")
  );

  {
    let engine = shared.lock().unwrap();

    assert_eq!(engine.asked.len(), 1, "the translation asked its demand");
    assert_eq!(engine.asked[0]["serviceName"], "gguf");
    assert_eq!(
      engine.sent,
      ["hy@n1"],
      "sent once, to the granted card's entry, after the gateway held it"
    );
    assert_eq!(engine.given_back, [1], "the demand given back once the translation was answered");
    assert_eq!(
      engine.inputs.last().map(String::as_str),
      Some(input(Purpose::Document, "English", "the text", &terms).as_str()),
      "the caller's terms reach the model in its input"
    );
  }

  let kept = settings::get(db, &format!("road_kept:{KEY}")).await.unwrap();

  assert_eq!(kept, None, "the key's road never moved");
}

// The wait headers each request named to the stand-in gateway, and how long it takes to answer one.
type Named = Arc<Mutex<Vec<(String, String)>>>;

async fn slowly(State((named, slow)): State<(Named, Duration)>, headers: HeaderMap) -> Json<Value> {
  let header =
    |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default().to_owned();

  named
    .lock()
    .unwrap()
    .push((header("x-litellm-timeout"), header("x-litellm-stream-timeout")));
  tokio::time::sleep(slow).await;
  Json(json!({
    "choices": [{ "message": { "content": "the text, rendered" } }],
    "usage": { "prompt_tokens": 41, "completion_tokens": 7 },
  }))
}

// A gateway that answers each request only after `slow`.
async fn slow_gateway(slow: Duration) -> (String, Named) {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let named: Named = Arc::default();
  let app = axum::Router::new()
    .route("/v1/chat/completions", post(slowly))
    .with_state((named.clone(), slow));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (base, named)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_on_the_registry_names_no_wait_and_is_waited_for_however_long_the_gateway_takes() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let (base, named) = slow_gateway(Duration::from_millis(500)).await;
  let service = Service::new(db.clone(), Config::read(|_| None).unwrap());
  let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/nowhere".to_owned()),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
      ("BMO_LLM_GATEWAY_URL".to_owned(), base.clone()),
    ],
    data.clone(),
  );
  let ground = Ground::new(&service, &machine, None);
  let key = data.join("env").join(&REGISTERED.presence.key_file);

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "a key\n").unwrap();
  std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
  store::seed::settle(db, &deployment(&machine)).await.unwrap();
  set_provider_order(
    db,
    &[OrderEntry {
      name: "registered".into(),
      enabled: true,
    }],
  )
  .await
  .unwrap();

  // One registration on an address: its request wait is the gateway's entry's, never agency's, so the gateway
  // taking its time over the answer ends nothing here.
  scratch.run(r#"DELETE FROM "registered_models""#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
            "thinking", "walked", "added_at", "keeps_research")
         VALUES ('hy', 'hy', 'served', 32768, 2048, 0, 0, 1, 0)"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "registered_model_addresses" ("registration", "node", "position", "url", "key_file", "key_owned")
         VALUES ('hy', 'n1', 1, 'http://[::1]:9/v1/chat/completions', NULL, 0)"#,
      vec![],
    )
    .await;
  // The translator runs on the one registration its order names.
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"registered","model":"hy"}]' WHERE "name" = 'translator'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;

  let translated = translate(
    &ground,
    agency_server::control::claude_accounts::Carrying::Own(crate::support::grounds::SEED_OWNER),
    "document",
    "English",
    (None, &[]),
    "the text",
  )
  .await
  .unwrap();

  assert_eq!(translated.text, "the text, rendered", "waited for until the gateway answered");
  assert_eq!(*named.lock().unwrap(), [(String::new(), String::new())], "no wait named to the gateway");

  // The translation left a run of the translator role, closed with what the gateway counted, and its log
  // lines: the start, one note and the end, holding none of the text.
  let role = vec![ROLES.translate.clone().into()];

  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "runs" WHERE "agent" = $1 AND "work_unit" LIKE 'translate:%' AND "outcome" = 'answered'
             AND "finished_at" IS NOT NULL AND "input_tokens" = 41 AND "output_tokens" = 7"#,
        role.clone(),
      )
      .await,
    1
  );
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "agent_log" l JOIN "runs" r ON r."agent" = l."agent" AND r."work_unit" = l."run"
           WHERE l."agent" = $1 AND l."kind" IN ('start', 'note', 'end')"#,
        role.clone(),
      )
      .await,
    3
  );
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "agent_log" WHERE "agent" = $1 AND "text" LIKE '%the text%'"#,
        role.clone()
      )
      .await,
    0,
    "none of the text translated is written down"
  );
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "agent_log" WHERE "agent" = $1 AND "kind" = 'note'
             AND "text" = 'document · English · ' || $2 || ' characters in, 18 back'"#,
        vec![
          ROLES.translate.clone().into(),
          input(Purpose::Document, "English", "the text", &[]).chars().count().to_string().into()
        ],
      )
      .await,
    1
  );
}

#[test]
fn what_a_translation_spent_is_what_the_gateway_s_answer_counts() {
  let spent = spent_of(&json!({ "usage": { "prompt_tokens": 41, "completion_tokens": 7 } })).unwrap();

  assert_eq!((spent.input_tokens, spent.output_tokens, spent.total()), (Some(41), Some(7), 48));
  assert_eq!(
    (spent.cache_read_tokens, spent.cache_write_tokens),
    (None, None),
    "the gateway counts no cache, so neither kind is answered as 0"
  );
  assert_eq!(
    spent_of(&json!({ "usage": { "prompt_tokens": 3 } })).map(|spent| spent.total()),
    Some(3)
  );
  assert_eq!(spent_of(&json!({ "choices": [] })), None);
}

// The model each request named to the stand-in gateway.
type Models = Arc<Mutex<Vec<String>>>;

async fn named_model(State(models): State<Models>, Json(body): Json<Value>) -> Json<Value> {
  models.lock().unwrap().push(body["model"].as_str().unwrap_or_default().to_owned());
  Json(json!({
    "choices": [{ "message": { "content": "the text, rendered" } }],
    "usage": { "prompt_tokens": 41, "completion_tokens": 7 },
  }))
}

async fn kept_request(State(requests): State<Requests>, Json(body): Json<Value>) -> Json<Value> {
  requests.lock().unwrap().push(body);
  Json(json!({ "choices": [{ "message": { "content": "the text, said" } }] }))
}

type Requests = Arc<Mutex<Vec<Value>>>;

#[tokio::test(flavor = "multi_thread")]
async fn a_text_asked_aloud_goes_out_as_the_narrator_with_the_caller_s_note() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let requests: Requests = Arc::default();
  let app = axum::Router::new()
    .route("/v1/chat/completions", post(kept_request))
    .with_state(requests.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  crate::support::grounds::deepseek_road(home.path());

  let service = Service::new(db.clone(), Config::read(|_| None).unwrap());
  let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/nowhere".to_owned()),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
      ("BMO_LLM_GATEWAY_URL".to_owned(), base),
    ],
    home.path().join("data"),
  );
  let ground = Ground::new(&service, &machine, None);

  store::seed::settle(db, &deployment(&machine)).await.unwrap();
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"deepseek","model":"deepseek-flash"}]'
         WHERE "name" = 'narrator'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;

  let said = translate(
    &ground,
    agency_server::control::claude_accounts::Carrying::Own(crate::support::grounds::SEED_OWNER),
    "aloud",
    "Korean",
    (Some("a note on saying it"), &[]),
    "the text",
  )
  .await
  .unwrap();
  let prompt =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/prompts/roles/narrator.md")).unwrap();

  assert_eq!(said.text, "the text, said");
  assert_eq!(
    requests.lock().unwrap()[0]["messages"],
    json!([
      { "role": "system", "content": noted_system(prompt.trim(), Some("a note on saying it")) },
      { "role": "user", "content": "Say it in Korean.\n\nthe text" },
    ])
  );
  assert_eq!(
    scratch.count(r#"SELECT COUNT(*) FROM "runs" WHERE "agent" = 'narrator'"#, vec![]).await,
    1
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_on_a_gateway_member_s_road_is_one_request_to_the_gateway_under_the_member() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let models: Models = Arc::default();
  let app = axum::Router::new()
    .route("/v1/chat/completions", post(named_model))
    .with_state(models.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  crate::support::grounds::deepseek_road(home.path());

  let service = Service::new(db.clone(), Config::read(|_| None).unwrap());
  let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/nowhere".to_owned()),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
      ("BMO_LLM_GATEWAY_URL".to_owned(), base),
    ],
    data.clone(),
  );
  let ground = Ground::new(&service, &machine, None);

  store::seed::settle(db, &deployment(&machine)).await.unwrap();
  // The translator runs on DeepSeek's member alone, a provider whose program once carried no translation.
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"deepseek","model":"deepseek-flash"}]'
         WHERE "name" = 'translator'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;

  let translated = translate(
    &ground,
    agency_server::control::claude_accounts::Carrying::Own(crate::support::grounds::SEED_OWNER),
    "document",
    "English",
    (None, &[]),
    "the text",
  )
  .await
  .unwrap();

  assert_eq!(
    (translated.provider.as_str(), translated.model.as_str(), translated.text.as_str()),
    ("deepseek", "deepseek-flash", "the text, rendered")
  );
  assert_eq!(
    *models.lock().unwrap(),
    ["deepseek-flash"],
    "asked of the gateway under the member's name"
  );
}

// "a shared item's review goes out as the maker's own supervisor, the first of theirs by name, and none stands to
// review where the maker holds none and no research supervisor is in force"
#[tokio::test]
async fn a_shared_items_review_goes_out_as_the_makers_own_supervisor() {
  let scratch = crate::support::scratch::Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;

  for (name, account) in [("zed-own", 7i64), ("amy-own", 7), ("other-own", 8)] {
    crate::support::rows::supervisor(&ground.db, name, &[("owner_account", account.into())]).await;
  }

  assert_eq!(reviewer(&ground, Some(7), None).await, Ok(Reviewer::Supervisor("amy-own".to_owned())));
  assert_eq!(reviewer(&ground, Some(8), None).await, Ok(Reviewer::Supervisor("other-own".to_owned())));

  let none = reviewer(&ground, Some(9), None).await;

  assert!(none != Ok(Reviewer::Supervisor("amy-own".to_owned())), "{none:?}");
}

// A translation whose seat's first road cannot answer goes out on that seat's fallback road, as that road holds it:
// its provider's way, asked under its own model, and answered as that road's (docs/role-agents.md, 「An agent's
// fallback roads」).
#[tokio::test(flavor = "multi_thread")]
async fn a_translation_goes_out_on_its_seats_fallback_road_as_that_road_holds_it() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let models: Models = Arc::default();
  let app = axum::Router::new()
    .route("/v1/chat/completions", post(named_model))
    .with_state(models.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  crate::support::grounds::deepseek_road(home.path());

  let service = Service::new(db.clone(), Config::read(|_| None).unwrap());
  let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/nowhere".to_owned()),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
      ("BMO_LLM_GATEWAY_URL".to_owned(), base),
    ],
    data.clone(),
  );
  let ground = Ground::new(&service, &machine, None);

  store::seed::settle(db, &deployment(&machine)).await.unwrap();
  // The translator's seat stands on Claude Code, which this machine does not hold, and falls back on DeepSeek's
  // member.
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"claude-code","model":"claude-opus-5-5"}]'
         WHERE "name" = 'translator'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;
  scratch
    .run(
      r#"UPDATE "role_agents"
         SET "fallbacks" = '[{"provider":"deepseek","model":"deepseek-flash","effort":"low"}]'
         WHERE "role" = 'translator'"#,
      vec![],
    )
    .await;

  let translator = agency_server::agent_roles::named(db, "translator").await.unwrap().unwrap();
  let user = agency_server::control::claude_accounts::Carrying::Own(crate::support::grounds::SEED_OWNER);
  let walked = road::resolve(
    &ground,
    &Ask::of(road::Row::Role("translator"), &translator.line, &translator.order).carrying(user),
  )
  .await
  .unwrap();

  assert_eq!(
    walked.taken().map(|step| (step.entry.model.as_str(), step.entry.effort.as_deref())),
    Some(("deepseek-flash", Some("low"))),
    "the walk takes the fallback road with its own settings: {walked:?}"
  );

  let translated = translate(&ground, user, "document", "English", (None, &[]), "the text").await.unwrap();

  assert_eq!(
    (translated.provider.as_str(), translated.model.as_str(), translated.text.as_str()),
    ("deepseek", "deepseek-flash", "the text, rendered")
  );
  assert_eq!(
    *models.lock().unwrap(),
    ["deepseek-flash"],
    "asked of the gateway under the fallback's model"
  );
}

#[tokio::test]
async fn with_nothing_filling_the_cards_slot_a_registration_naming_a_card_service_is_refused() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let machine = Machine::with_env(
    [("HOME".to_owned(), home.path().to_string_lossy().into_owned())],
    home.path().join("data"),
  );
  let service = Service::new(db.clone(), Config::read(|_| None).unwrap());
  let ground = Ground::new(&service, &machine, None);

  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
            "thinking", "walked", "added_at", "keeps_research", "card_service", "role_files")
         VALUES ('hy', 'hy', 'served', 32768, 2048, 0, 0, 1, 0, 'gguf', 0)"#,
      vec![],
    )
    .await;

  let registration = agency_server::control::registry::registration(db, "hy").await.unwrap().unwrap();
  let refused = agency_server::cards::window(&ground, &registration, None).await.unwrap_err();

  assert!(refused.detail.contains("agency/cards"), "{}", refused.detail);
}

// A translation holds no seat and names no agent, so an agent of no place or of a project's takes none of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_translation_takes_no_road_of_an_agent_kept_for_the_runs_that_name_it() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let models: Models = Arc::default();
  let app = axum::Router::new()
    .route("/v1/chat/completions", post(named_model))
    .with_state(models.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  crate::support::grounds::deepseek_road(home.path());

  let members = data.join("llm-gateway").join("members.json");
  let mut held: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&members).unwrap()).unwrap();
  let mut other = held[0].clone();

  other["name"] = "deepseek-other".into();
  other["model"] = "deepseek-other".into();
  held.push(other);
  std::fs::write(&members, serde_json::to_string(&held).unwrap()).unwrap();

  let service = Service::new(db.clone(), Config::read(|_| None).unwrap());
  let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/nowhere".to_owned()),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
      ("BMO_LLM_GATEWAY_URL".to_owned(), base),
    ],
    data.clone(),
  );
  let ground = Ground::new(&service, &machine, None);

  store::seed::settle(db, &deployment(&machine)).await.unwrap();
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" =
           '[{"provider":"deepseek","model":"deepseek-flash"}]'
         WHERE "name" = 'translator'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "place" = NULL WHERE "role" = 'translator' AND "model" = 'deepseek-flash'"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "role_agents" ("name", "role", "provider", "model", "place")
         VALUES ('project-translator', 'translator', 'deepseek', 'deepseek-flash', 'a-project'),
                ('global-translator', 'translator', 'deepseek', 'deepseek-other', 'todo')"#,
      vec![],
    )
    .await;

  let user = agency_server::control::claude_accounts::Carrying::Own(crate::support::grounds::SEED_OWNER);
  let translated = translate(&ground, user, "document", "English", (None, &[]), "the text").await.unwrap();

  assert_eq!(translated.model, "deepseek-other");
  assert_eq!(*models.lock().unwrap(), ["deepseek-other"]);

  scratch
    .run(
      r#"DELETE FROM "role_agents" WHERE "role" = 'translator' AND "model" = 'deepseek-other'"#,
      vec![],
    )
    .await;

  let refused = translate(&ground, user, "document", "English", (None, &[]), "the text").await;

  assert!(matches!(refused, Err(Refused::Closed(_))), "{refused:?}");
  assert_eq!(models.lock().unwrap().len(), 1);
}

// A process standing for a pane's program, in a group of its own so its own processes go with it.
pub(crate) struct Standing(std::process::Child);

impl Drop for Standing {
  fn drop(&mut self) {
    // SAFETY: a signal sent to the process group this test started.
    unsafe {
      libc::kill(-(self.0.id() as i32), libc::SIGKILL);
    }

    let _ = self.0.wait();
  }
}

pub(crate) async fn comes_to(what: &str, held: impl Fn() -> bool) {
  for _ in 0..600 {
    if held() {
      return;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  panic!("{what}");
}

pub(crate) fn session_of(pane: &ModelPane) -> Option<String> {
  agency_server::door::endpoint::session_named(pane.command.as_deref()?).map(str::to_owned)
}

// The program of a translation's pane, played once, its record under the login it was launched on.
pub(crate) async fn answers_in_pane(
  herdr: HerdrModel,
  login: std::path::PathBuf,
  words: &'static str,
) -> Standing {
  ends_in_pane(herdr, login, answer(words)).await
}

// The same, the send ending on the record line `said`.
pub(crate) async fn ends_in_pane(herdr: HerdrModel, login: std::path::PathBuf, said: Value) -> Standing {
  comes_to("the translation's pane stands", || {
    herdr.panes().iter().any(|pane| session_of(pane).is_some())
  })
  .await;

  let pane = herdr.panes().into_iter().find(|pane| session_of(pane).is_some()).unwrap();
  let session = session_of(&pane).unwrap();
  let cwd = std::path::PathBuf::from(pane.cwd.unwrap());
  let record = ClaudeCode::records_under(&login, &cwd, &session).swap_remove(0);

  append(&record, &[]);

  let program = Standing(
    std::process::Command::new("bash")
      .args(["-c", "while :; do sleep 0.05; done", "--session-id", &session])
      .process_group(0)
      .stdin(std::process::Stdio::null())
      .stdout(std::process::Stdio::null())
      .stderr(std::process::Stdio::null())
      .spawn()
      .unwrap(),
  );

  herdr.agent_status(&pane.id, "idle");
  comes_to("the text goes in", || !herdr.prompts().is_empty()).await;
  herdr.agent_status(&pane.id, "working");
  append(&record, &[handed(&herdr.prompts()[0].1), said, send_end()]);
  herdr.agent_status(&pane.id, "idle");

  program
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_on_claude_code_goes_out_on_its_person_s_account() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let login = home.path().join("work-login");
  let bin = home.path().join("bin");

  crate::support::grounds::owned_machine_login(db, home.path()).await;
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
  let (herdr, ground) =
    ground_over_herdr(&scratch, home.path(), "translator", vec![("PATH".to_owned(), path)]);

  store::seed::settle(db, &deployment(&ground.machine())).await.unwrap();
  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"claude-code","model":"claude-opus-5-5"}]'
         WHERE "name" = 'translator'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;

  let played = tokio::spawn(answers_in_pane(herdr.clone(), login, "the text, rendered"));
  let user = agency_server::control::claude_accounts::Carrying::Own(crate::support::grounds::SEED_OWNER);
  let translated = tokio::time::timeout(
    Duration::from_secs(60),
    translate(&ground, user, "document", "English", (None, &[]), "the text"),
  )
  .await
  .expect("the translation ends within its bound")
  .unwrap();

  assert_eq!(
    (translated.provider.as_str(), translated.text.as_str()),
    ("claude-code", "the text, rendered")
  );
  drop(played.await.unwrap());

  let nobody = agency_server::control::claude_accounts::Carrying::Nobody;
  let refused = translate(&ground, nobody, "document", "English", (None, &[]), "the text").await;

  assert!(refused.is_err(), "{refused:?}");
}
