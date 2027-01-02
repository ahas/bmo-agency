//! A role's first road (docs/agent-roles.md, 「A role's first road」): a light or a main model of the first
//! registered provider that can answer, given once, a picture role's model read for pictures first.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use agency_server::places::Ground;
use agency_server::queue::settings;
use agency_server::role_agents::{self, RoleAgent};
use agency_server::role_roads::{give, wanting};
use axum::Json;
use axum::extract::State;
use axum::routing::post;
use policy::role_trials::ROLE_TRIALS;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::{SEED_OWNER, deepseek_road, ground_on, ground_with, seeded, standalone};
use crate::support::scratch::Scratch;

async fn seat(scratch: &Scratch, role: &str) -> RoleAgent {
  role_agents::of_role(scratch.db(), role).await.unwrap().remove(0)
}

fn catalogue(home: &std::path::Path) {
  let dir = home.join(".claude/cache/model-catalog");

  std::fs::create_dir_all(&dir).unwrap();
  std::fs::write(
    dir.join("main-cc.json"),
    json!({
      "version": 2,
      "fetchedAt": 1_000,
      "staleAt": 3_601_000,
      "catalog": { "surface": "cc", "config": { "id": "cc", "models": [
        { "id": "claude-sonnet-5", "section": "main" },
        { "id": "claude-opus-5-5", "section": "main" },
        { "id": "claude-haiku-4-5", "section": "main" },
        { "id": "claude-haiku-5-5", "section": "main" },
        { "id": "claude-haiku-9", "section": "overflow" },
      ] } },
    })
    .to_string(),
  )
  .unwrap();
}

#[tokio::test]
async fn with_claude_code_alone_each_role_takes_its_own_tier_once_and_a_gateway_feature_none() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  standalone(&home.path().join("data"));
  let ground = ground_on(scratch.db().clone(), home.path());

  store::seed::settle(scratch.db(), &agency_server::seeds::deployment(&ground.machine()))
    .await
    .unwrap();
  crate::support::grounds::own_seeded_login(scratch.db()).await;
  crate::support::grounds::signed_in(&home.path().join(".claude"));
  scratch
    .run(
      r#"UPDATE "claude_accounts" SET "credential_path" = $1"#,
      vec![home.path().join(".claude").to_string_lossy().into_owned().into()],
    )
    .await;
  catalogue(home.path());
  give(&ground).await.unwrap();

  for (role, model, owner) in [
    ("reviewer", "claude-haiku-5-5", Some(SEED_OWNER)),
    ("picture-reader", "claude-haiku-5-5", Some(SEED_OWNER)),
    ("challenge-reader", "claude-haiku-5-5", Some(SEED_OWNER)),
    ("speech-mender", "claude-haiku-5-5", Some(SEED_OWNER)),
    ("narrator", "claude-haiku-5-5", None),
    ("voyager", "claude-opus-5-5", None),
    ("translator", "claude-opus-5-5", None),
  ] {
    let given = seat(&scratch, role).await;

    assert_eq!((given.model.as_deref(), given.owner_account), (Some(model), owner), "{role}");
  }

  assert_eq!(seat(&scratch, "screen-watcher").await.model, None);
  assert_eq!(seat(&scratch, "talk-listener").await.model, None);

  let declared = role_agents::named(scratch.db(), "platform-voyager").await.unwrap().unwrap();

  assert_eq!((declared.model.as_deref(), declared.owner_account), (Some("claude-opus-5-5"), None));

  // A road taken away is not given again, and one a person set is left as it is.
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = NULL, "model" = NULL WHERE "role" = 'picture-reader'"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'deepseek', "model" = 'deepseek-flash' WHERE "name" = 'screen-watcher-01'"#,
      vec![],
    )
    .await;
  give(&ground).await.unwrap();

  assert_eq!(seat(&scratch, "picture-reader").await.model, None);
  assert_eq!(seat(&scratch, "screen-watcher").await.model.as_deref(), Some("deepseek-flash"));
}

// A login the program never ran on keeps no catalogue: the published one is picked from, and only then.
#[tokio::test]
async fn a_login_with_no_catalogue_yet_gives_the_first_roads_from_the_published_one() {
  let asked = Arc::new(Mutex::new(0));
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let url = format!("http://{}/catalog.json", listener.local_addr().unwrap());
  let counted = Arc::clone(&asked);
  let served = tokio::spawn(async move {
    let app = axum::Router::new().route(
      "/catalog.json",
      axum::routing::get(move || {
        *counted.lock().unwrap() += 1;

        async {
          Json(json!({ "surfaces": { "cc": { "model_selector_config": [{ "models": [
            { "id": "claude-opus-7", "section": "main" },
            { "id": "claude-haiku-7", "section": "main" },
          ] }] } } }))
        }
      }),
    );

    axum::serve(listener, app).await.unwrap();
  });

  for (with_file, reviewer) in [(true, "claude-haiku-5-5"), (false, "claude-haiku-7")] {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();

    standalone(&home.path().join("data"));
    let ground = ground_with(
      scratch.db().clone(),
      home.path(),
      &BTreeMap::from([("BMO_CLAUDE_CATALOG_URL".to_owned(), url.clone())]),
    );

    store::seed::settle(scratch.db(), &agency_server::seeds::deployment(&ground.machine()))
      .await
      .unwrap();
    crate::support::grounds::own_seeded_login(scratch.db()).await;
    crate::support::grounds::signed_in(&home.path().join(".claude"));
    scratch
      .run(
        r#"UPDATE "claude_accounts" SET "credential_path" = $1"#,
        vec![home.path().join(".claude").to_string_lossy().into_owned().into()],
      )
      .await;

    if with_file {
      catalogue(home.path());
    }

    give(&ground).await.unwrap();

    assert_eq!(seat(&scratch, "reviewer").await.model.as_deref(), Some(reviewer));
    assert_eq!(*asked.lock().unwrap() > 0, !with_file, "asked only where no file stands");
  }

  served.abort();
}

#[tokio::test]
async fn with_no_provider_no_role_is_given_a_road() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  standalone(&home.path().join("data"));
  let ground = ground_on(scratch.db().clone(), home.path());

  store::seed::settle(scratch.db(), &agency_server::seeds::deployment(&ground.machine()))
    .await
    .unwrap();
  give(&ground).await.unwrap();

  assert_eq!(seat(&scratch, "reviewer").await.provider, None);
  assert_eq!(seat(&scratch, "voyager").await.provider, None);
}

#[tokio::test]
async fn a_store_that_already_held_agents_keeps_every_road_it_had() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  standalone(&home.path().join("data"));
  let ground = seeded(scratch.db(), home.path()).await;

  catalogue(home.path());
  // The store as it stood before the features: none of their roles, and roads of the deployment's own.
  for sql in [
    r#"DELETE FROM "role_agents" WHERE "role" IN ('picture-reader', 'challenge-reader', 'screen-watcher', 'talk-listener', 'speech-mender', 'research-reviewer')"#,
    r#"UPDATE "role_agents" SET "provider" = NULL, "model" = NULL WHERE "role" IN ('narrator', 'seeker')"#,
  ] {
    scratch.run(sql, vec![]).await;
  }

  let held = r#"SELECT "name" || ' ' || COALESCE("provider", '-') || ' ' || COALESCE("model", '-') || ' '
      || COALESCE("owner_account"::text, '-') AS "text" FROM "role_agents" ORDER BY "name""#;
  let before = texts(&scratch, held).await;

  scratch
    .run(include_str!("../../crates/store/src/migration/agent_functions.sql"), vec![])
    .await;
  give(&ground).await.unwrap();

  let after = texts(&scratch, held).await;
  // The reviewer alone had no road and no mark, and is given one as before.
  let changed: Vec<&String> =
    before.iter().filter(|row| !after.contains(row) && !row.contains("reviewer")).collect();

  assert!(changed.is_empty(), "{changed:?} -> {after:?}");
  assert_eq!(
    agency_server::queue::settings::get(scratch.db(), "agent_function:screen-watcher")
      .await
      .unwrap(),
    Some("off".to_owned())
  );
}

async fn texts(scratch: &Scratch, sql: &str) -> Vec<String> {
  store::all(scratch.db(), sql, vec![])
    .await
    .unwrap()
    .iter()
    .map(|row| row.try_get("", "text").unwrap())
    .collect()
}

/// What a model able to take every role answers a trial's question with; none for any other request.
pub fn trial_reply(body: &Value) -> Option<Value> {
  let system = body["messages"][0]["content"].as_str()?;
  let asked = body["messages"][1]["content"].as_str()?;
  let trials = &ROLE_TRIALS;
  let message = if system.starts_with(&trials.judgement.system) {
    let line = trials.judgement.lines.iter().find(|line| asked.ends_with(&line.said))?;

    json!({ "content": json!({ "verdict": line.verdict }).to_string() })
  } else if system == trials.tool.system {
    json!({ "tool_calls": [{ "function": { "name": trials.tool.name, "arguments": "{}" } }] })
  } else if system == trials.translation.system {
    json!({ "content": trials.translation.holds.join(" ") })
  } else {
    return None;
  };

  Some(json!({ "choices": [{ "message": message }] }))
}

type Probed = Arc<Mutex<Vec<String>>>;

async fn looked(State(probed): State<Probed>, Json(body): Json<Value>) -> Json<Value> {
  if let Some(reply) = trial_reply(&body) {
    return Json(reply);
  }

  let model = body["model"].as_str().unwrap().to_owned();
  let words = if model == "seeing" { "K7 M4." } else { "I see no picture." };

  probed.lock().unwrap().push(model);

  Json(json!({ "choices": [{ "message": { "content": words } }] }))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_registered_model_no_rule_names_is_asked_once_whether_it_reads_pictures() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  standalone(&home.path().join("data"));
  deepseek_road(home.path());

  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let gateway = format!("http://{}", listener.local_addr().unwrap());
  let probed: Probed = Arc::default();
  let app = axum::Router::new()
    .route("/v1/chat/completions", post(looked))
    .with_state(probed.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let variables = BTreeMap::from([("BMO_LLM_GATEWAY_URL".to_owned(), gateway)]);
  let ground = ground_with(scratch.db().clone(), home.path(), &variables);

  store::seed::settle(scratch.db(), &agency_server::seeds::deployment(&ground.machine()))
    .await
    .unwrap();

  for (name, added) in [("blind", 1), ("seeing", 2)] {
    scratch
      .run(
        r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
             "thinking", "walked", "added_at", "keeps_research")
           VALUES ($1, $1, $1, 32768, 2048, 0, 0, $2, 0)"#,
        vec![name.into(), added.into()],
      )
      .await;
    scratch
      .run(
        r#"INSERT INTO "registered_model_addresses" ("registration", "node", "position", "url")
           VALUES ($1, 'here', 1, 'http://127.0.0.1:1/v1/chat/completions')"#,
        vec![name.into()],
      )
      .await;
  }

  give(&ground).await.unwrap();

  assert_eq!(seat(&scratch, "picture-reader").await.model.as_deref(), Some("seeing"));
  assert_eq!(seat(&scratch, "challenge-reader").await.model.as_deref(), Some("seeing"));
  assert_eq!(seat(&scratch, "reviewer").await.model.as_deref(), Some("blind"));
  assert_eq!(*probed.lock().unwrap(), ["blind", "seeing"]);
}

/// The models a trial's question reached, in order.
type Tried = Arc<Mutex<Vec<String>>>;

// `interpreter` translates whatever it is asked; every other model does any role's work.
async fn mixed(State(tried): State<Tried>, Json(body): Json<Value>) -> Json<Value> {
  let model = body["model"].as_str().unwrap().to_owned();

  tried.lock().unwrap().push(model.clone());

  if model == "interpreter" {
    return Json(json!({ "choices": [{ "message": { "content": "Die Bibliothek ist am Montag zu." } }] }));
  }

  // Any other request is the picture probe, which neither model reads.
  Json(trial_reply(&body).unwrap_or_else(|| json!({ "choices": [{ "message": { "content": "none" } }] })))
}

struct Registered {
  scratch: Scratch,
  _home: tempfile::TempDir,
  ground: Ground,
  tried: Tried,
}

impl Registered {
  // A deployment whose registered models are `names`, the first registered first.
  async fn new(names: &[&str]) -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();

    standalone(&home.path().join("data"));
    deepseek_road(home.path());
    std::fs::write(home.path().join("data/llm-gateway/members.json"), "[]").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway = format!("http://{}", listener.local_addr().unwrap());
    let tried: Tried = Arc::default();
    let app = axum::Router::new().route("/v1/chat/completions", post(mixed)).with_state(tried.clone());

    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let variables = BTreeMap::from([("BMO_LLM_GATEWAY_URL".to_owned(), gateway)]);
    let ground = ground_with(scratch.db().clone(), home.path(), &variables);

    store::seed::settle(scratch.db(), &agency_server::seeds::deployment(&ground.machine()))
      .await
      .unwrap();

    let world = Self {
      scratch,
      _home: home,
      ground,
      tried,
    };

    for (added, name) in names.iter().enumerate() {
      world.register(name, added as i64 + 1).await;
    }

    world
  }

  async fn register(&self, name: &str, added: i64) {
    self
      .scratch
      .run(
        r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
             "thinking", "walked", "added_at", "keeps_research")
           VALUES ($1, $1, $1, 32768, 2048, 0, 0, $2, 0)"#,
        vec![name.into(), added.into()],
      )
      .await;
    self
      .scratch
      .run(
        r#"INSERT INTO "registered_model_addresses" ("registration", "node", "position", "url")
           VALUES ($1, 'here', 1, 'http://127.0.0.1:1/v1/chat/completions')"#,
        vec![name.into()],
      )
      .await;
  }

  async fn model_of(&self, name: &str) -> Option<String> {
    role_agents::named(self.scratch.db(), name).await.unwrap().unwrap().model
  }

  async fn wanting(&self, role: &str) -> Option<Vec<(String, String)>> {
    let waiting = wanting(self.scratch.db()).await.unwrap();

    waiting
      .into_iter()
      .find(|(one, _)| one.name == role)
      .map(|(_, models)| models.into_iter().map(|one| (one.model, one.code)).collect())
  }

  // An agent as the rule that tried nothing left it, then changed by `set`.
  async fn seated(&self, name: &str, model: &str, set: &str) {
    self
      .scratch
      .run(
        &format!(
          r#"UPDATE "role_agents" SET "provider" = 'registered', "model" = $2, "thinking" = 'off'{set}
             WHERE "name" = $1"#
        ),
        vec![name.into(), model.into()],
      )
      .await;
  }

  async fn marked_given(&self, role: &str) {
    settings::set(self.scratch.db(), &format!("{role}_road_given"), &format!("{role}-01"))
      .await
      .unwrap();
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_takes_only_a_model_that_does_its_work_and_is_tried_once() {
  let world = Registered::new(&["interpreter", "general"]).await;

  give(&world.ground).await.unwrap();

  assert_eq!(world.model_of("talk-listener-01").await.as_deref(), Some("general"));
  assert_eq!(world.model_of("reviewer-01").await.as_deref(), Some("general"));
  assert_eq!(world.model_of("translator-01").await.as_deref(), Some("interpreter"));

  let asked = world.tried.lock().unwrap().len();

  give(&world.ground).await.unwrap();

  assert_eq!(world.tried.lock().unwrap().len(), asked);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_no_model_can_take_waits_with_its_reason_until_one_can() {
  let world = Registered::new(&["interpreter"]).await;

  give(&world.ground).await.unwrap();

  assert_eq!(world.model_of("talk-listener-01").await, None);
  assert_eq!(
    world.wanting("talk-listener").await,
    Some(vec![("interpreter".to_owned(), "wrong-answer".to_owned())])
  );

  world.register("general", 2).await;
  give(&world.ground).await.unwrap();

  assert_eq!(world.model_of("talk-listener-01").await.as_deref(), Some("general"));
  assert_eq!(world.wanting("talk-listener").await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_given_untried_is_taken_back_only_where_no_person_changed_it() {
  let world = Registered::new(&["interpreter", "general"]).await;

  for role in ["talk-listener", "reviewer", "narrator"] {
    world.marked_given(role).await;
  }
  world.seated("talk-listener-01", "interpreter", "").await;
  world.seated("platform-talk-listener", "interpreter", "").await;
  // Changed by a person: an effort set, and another model picked over the declared one.
  world.seated("reviewer-01", "interpreter", r#", "effort" = 'high'"#).await;
  world.seated("narrator-01", "general", "").await;
  world.seated("platform-narrator", "interpreter", "").await;

  give(&world.ground).await.unwrap();

  assert_eq!(world.model_of("talk-listener-01").await.as_deref(), Some("general"));
  assert_eq!(world.model_of("platform-talk-listener").await.as_deref(), Some("general"));
  assert_eq!(world.model_of("reviewer-01").await.as_deref(), Some("interpreter"));
  assert_eq!(world.model_of("narrator-01").await.as_deref(), Some("general"));
  assert_eq!(world.model_of("platform-narrator").await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_s_own_model_goes_to_the_roles_asked_under_their_key() {
  let world = Registered::new(&["general"]).await;

  world
    .scratch
    .run(r#"UPDATE "registered_models" SET "owner_account" = $1"#, vec![SEED_OWNER.into()])
    .await;
  give(&world.ground).await.unwrap();

  assert_eq!(world.model_of("talk-listener-01").await.as_deref(), Some("general"));
  assert_eq!(
    world.wanting("translator").await,
    Some(vec![("general".to_owned(), "not-owner".to_owned())])
  );
}
