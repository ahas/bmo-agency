//! A supervisor's reset by range on agency's own server (docs/supervisors.md, 「Starting it afresh」; docs/api.md,
//! 「Agents」). Each supervisor stood here has a room it answers alone and one it shares, their room sessions,
//! run log lines and runs, and the records its harness keeps of the sessions run in its home and in its brain
//! folder. What it remembers is the brain's, so the brain is a stand-in that writes down what it was asked.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::extract::Request;
use axum::http::Method;
use axum::response::Json;
use policy::control_words::CONTROL_WORDS;
use policy::fill_marks;
use serde_json::{Value, json};
use store::{all, one};

use crate::support::scratch::Scratch;
use crate::support::standing::{Standing, stand_server_with};

const TOKEN: &str = "secret";
const BRAIN_ID: i64 = 7;

type Asks = Arc<Mutex<Vec<String>>>;

// A brain holding one member for whichever agent is asked after, each ask kept as its method and address.
async fn brain() -> (String, Asks) {
  let asks = Asks::default();
  let kept = asks.clone();
  let answer = move |request: Request| {
    let kept = kept.clone();

    async move {
      let uri = request.uri().to_string();
      let key = request.uri().query().and_then(|query| {
        query.split('&').find_map(|pair| pair.strip_prefix("agentKey=")).map(str::to_owned)
      });

      kept.lock().unwrap().push(format!("{} {uri}", request.method()));

      let member = json!({ "id": BRAIN_ID, "accountKey": "1", "agentKey": key.unwrap_or_default(),
        "name": "tester", "createdAt": 1 });

      Json(if request.method() == Method::GET {
        json!({ "items": [member], "more": false })
      } else {
        member
      })
    }
  };
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}/", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, axum::Router::new().fallback(answer)).await.unwrap() });

  (address, asks)
}

struct Stage {
  scratch: Scratch,
  home: tempfile::TempDir,
  server: Standing,
  asks: Asks,
}

// A supervisor stood with what a reset takes of it.
struct Stood {
  agent: &'static str,
  alone: i64,
  shared: i64,
  home: Vec<PathBuf>,
  brain_folder: Vec<PathBuf>,
}

// The transcript and the folder one session run in `cwd` leaves under a configuration home.
fn records_under(config: &Path, cwd: &Path, session: &str) -> [PathBuf; 2] {
  let slug: String = cwd
    .to_string_lossy()
    .chars()
    .map(|one| if one.is_ascii_alphanumeric() { one } else { '-' })
    .collect();
  let project = config.join("projects").join(slug);
  let records = [project.join(format!("{session}.jsonl")), project.join(session)];

  std::fs::create_dir_all(&records[1]).unwrap();
  std::fs::write(&records[0], "{}\n").unwrap();

  records
}

impl Stage {
  fn data(&self) -> PathBuf {
    self.home.path().join("data")
  }

  // The records of a session run in `cwd` on the registered road, and of another run there on a login.
  fn records(&self, cwd: &Path, session: &str) -> Vec<PathBuf> {
    let road = self.data().join("claude-roads").join("registered").join("m");
    let login = self.data().join("env").join("tester-login");

    [
      records_under(&road, cwd, session),
      records_under(&login, cwd, &format!("{session}-login")),
    ]
    .concat()
  }

  async fn stand(&self, agent: &'static str, rooms: i64) -> Stood {
    let (alone, shared) = (-rooms, -rooms - 1);
    let folder = format!("agents/{agent}");

    self
      .scratch
      .run(
        r#"INSERT INTO "supervisors" ("name", "label", "session_scope", "prompt_shape", "brain_folder", "created_at", "updated_at")
           VALUES ($1, 'Tester', 'room', 'pieces', $2, 1, 1)"#,
        vec![agent.into(), folder.clone().into()],
      )
      .await;

    for chat in [alone, shared] {
      self
        .scratch
        .run(
          r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at", "harness_session", "harness_road")
             VALUES ($1, $2, 1, 1, $3, 'registered::m')"#,
          vec![agent.into(), chat.into(), format!("s-{agent}-{chat}").into()],
        )
        .await;
    }

    // Its own line in the lone room, another agent's there, whose room's whole log goes with it, and another
    // agent's in the shared room, which stays. Each is written now: the server's log pass takes old lines.
    let now = agency_server::now_ms();

    for (who, chat, run) in [(agent, alone, 1), ("other", alone, 2), ("other", shared, 3)] {
      self
        .scratch
        .run(
          r#"INSERT INTO "agent_log" ("agent", "run", "chat_id", "at", "kind", "text") VALUES ($1, $2, $3, $4, 'prompt', 'x')"#,
          vec![who.into(), format!("chat:{chat}:{run}").into(), chat.into(), now.into()],
        )
        .await;
    }

    for (who, chat) in [(agent, alone), (agent, shared), ("other", alone), ("other", shared)] {
      self
        .scratch
        .run(
          r#"INSERT INTO "runs" ("agent", "chat_id", "work_unit", "depth", "started_at") VALUES ($1, $2, $3, 0, 1)"#,
          vec![who.into(), chat.into(), format!("unit-{who}-{chat}").into()],
        )
        .await;
    }

    Stood {
      agent,
      alone,
      shared,
      home: self.records(&self.data().join("supervisor-homes").join(agent), &format!("s-{agent}")),
      brain_folder: self.records(&self.data().join("brain").join(folder), &format!("r-{agent}")),
    }
  }

  async fn count(&self, from: &str) -> i64 {
    let sql = format!("SELECT count(*) AS \"n\" FROM {from}");

    one(self.scratch.db(), &sql, vec![]).await.unwrap().unwrap().try_get("", "n").unwrap()
  }

  async fn post(&self, agent: &str, token: &str, body: Value) -> (u16, Value) {
    let answered = reqwest::Client::new()
      .post(format!("http://127.0.0.1:{}/supervisors/{agent}/resets", self.server.port))
      .bearer_auth(token)
      .json(&body)
      .send()
      .await
      .unwrap();

    (answered.status().as_u16(), answered.json().await.unwrap_or(Value::Null))
  }

  async fn done(&self, agent: &str, body: Value) -> Value {
    let (status, answer) = self.post(agent, TOKEN, body).await;

    assert_eq!(status, 200, "{answer}");

    answer
  }

  // A supervisor's reset marks in the order asked: the room, who asked, why, and whether it is done.
  async fn reset_marks(&self, agent: &str) -> Vec<(i64, String, String, bool)> {
    let sql = r#"SELECT "chat_id", "asked_by", "reason", "done_at" FROM "session_resets" WHERE "agent" = $1 ORDER BY "id""#;

    all(self.scratch.db(), sql, vec![agent.into()])
      .await
      .unwrap()
      .iter()
      .map(|row| {
        (
          row.try_get("", "chat_id").unwrap(),
          row.try_get("", "asked_by").unwrap(),
          row.try_get("", "reason").unwrap(),
          row.try_get::<Option<i64>>("", "done_at").unwrap().is_some(),
        )
      })
      .collect()
  }

  fn asked(&self) -> Vec<String> {
    std::mem::take(&mut *self.asks.lock().unwrap())
  }
}

// The rows an answer counts, by table, those of none left out.
fn rows_of(answer: &Value) -> Value {
  answer["rows"]
    .as_array()
    .unwrap()
    .iter()
    .filter(|one| one["rows"].as_i64() > Some(0))
    .map(|one| (one["table"].as_str().unwrap().to_owned(), one["rows"].clone()))
    .collect::<serde_json::Map<_, _>>()
    .into()
}

fn files_of(answer: &Value) -> Vec<PathBuf> {
  let mut files: Vec<PathBuf> = answer["files"]
    .as_array()
    .unwrap()
    .iter()
    .map(|one| one.as_str().unwrap().into())
    .collect();

  files.sort();
  files
}

fn sorted(files: &[&[PathBuf]]) -> Vec<PathBuf> {
  let mut files = files.concat();

  files.sort();
  files
}

fn stand_of(paths: &[PathBuf]) -> usize {
  paths.iter().filter(|path| path.exists()).count()
}

async fn a_preview_changes_nothing(stage: &Stage) {
  let stood = stage.stand("tester-show", 710).await;
  let both = stage
    .done(
      stood.agent,
      json!({ "dryRun": true, "conversation": "true", "person": "true",
      "alone": stood.alone.to_string(), "shared": stood.shared.to_string() }),
    )
    .await;

  assert_eq!(both["ranges"], json!(["conversation", "person"]));
  assert_eq!(rows_of(&both), json!({ "agent_log": 2, "runs": 3, "room_sessions": 2 }));
  assert_eq!(files_of(&both), sorted(&[&stood.home, &stood.brain_folder]));
  assert_eq!(both["brain"], json!({ "took": { "brains": 1 }, "couldNot": [] }));
  assert_eq!(stage.asked(), [format!("GET /brains?kind=agent&agentKey={}&limit=1", stood.agent)]);

  let talk = stage
    .done(
      stood.agent,
      json!({ "dryRun": true, "conversation": "1", "alone": stood.alone.to_string() }),
    )
    .await;

  assert_eq!(files_of(&talk), sorted(&[&stood.home]));
  assert_eq!(talk["brain"], Value::Null);
  assert_eq!(stage.count(r#""room_sessions" WHERE "agent" = 'tester-show'"#).await, 2);
  assert_eq!(stage.count(r#""agent_log" WHERE "chat_id" = -710"#).await, 2);
  assert_eq!(stand_of(&sorted(&[&stood.home, &stood.brain_folder])), 8);
}

async fn the_conversation_range_keeps_what_it_remembers(stage: &Stage) {
  let stood = stage.stand("tester-talk", 720).await;

  stage
    .scratch
    .run(
      r#"INSERT INTO "session_resets" ("agent", "chat_id", "asked_by", "asked_at", "reason")
         VALUES ($1, $2, 'tester', 1, 'generation settings saved')"#,
      vec![stood.agent.into(), stood.alone.into()],
    )
    .await;

  let done = stage
    .done(
      stood.agent,
      json!({ "by": "tester", "conversation": true, "alone": [stood.alone], "shared": [stood.shared] }),
    )
    .await;

  assert_eq!(rows_of(&done), json!({ "agent_log": 2, "runs": 3, "room_sessions": 2 }));
  assert_eq!(done["failures"], json!([]));
  assert_eq!(stage.count(r#""room_sessions" WHERE "agent" = 'tester-talk'"#).await, 0);
  assert_eq!(stage.count(r#""agent_log" WHERE "chat_id" = -720"#).await, 0);
  assert_eq!(stage.count(r#""agent_log" WHERE "chat_id" = -721"#).await, 1);
  assert_eq!(stage.count(r#""runs" WHERE "chat_id" IN (-720, -721)"#).await, 1);
  assert_eq!(stage.count(r#""runs" WHERE "agent" = 'other' AND "chat_id" = -721"#).await, 1);
  assert_eq!((stand_of(&stood.home), stand_of(&stood.brain_folder)), (0, 4));
  assert_eq!((done["brain"].clone(), stage.asked()), (Value::Null, vec![]));
  assert_eq!(
    stage.reset_marks(stood.agent).await,
    [
      (stood.alone, "tester".to_owned(), "generation settings saved".to_owned(), true),
      (stood.shared, "tester".to_owned(), "supervisor reset".to_owned(), true),
      (stood.alone, "tester".to_owned(), "supervisor reset".to_owned(), true),
    ]
  );
}

async fn the_person_range_keeps_the_conversation(stage: &Stage) {
  let stood = stage.stand("tester-mind", 730).await;
  let done = stage
    .done(
      stood.agent,
      json!({ "by": "tester", "person": true, "alone": stood.alone.to_string(),
      "shared": stood.shared.to_string() }),
    )
    .await;

  assert_eq!(done["rows"], json!([]));
  assert_eq!(files_of(&done), sorted(&[&stood.brain_folder]));
  assert_eq!(done["brain"], json!({ "took": { "brains": 1 }, "couldNot": [] }));
  assert_eq!(done["failures"], json!([]));
  assert_eq!(
    stage.asked(),
    [
      format!("GET /brains?kind=agent&agentKey={}&limit=1", stood.agent),
      format!("DELETE /brains/{BRAIN_ID}")
    ]
  );
  assert_eq!((stand_of(&stood.home), stand_of(&stood.brain_folder)), (4, 0));
  assert_eq!(stage.count(r#""room_sessions" WHERE "agent" = 'tester-mind'"#).await, 2);
  assert_eq!(stage.count(r#""runs" WHERE "agent" = 'tester-mind'"#).await, 2);
  assert_eq!(stage.count(r#""session_resets" WHERE "agent" = 'tester-mind'"#).await, 0);
}

async fn a_refused_ask_takes_nothing(stage: &Stage) {
  let stood = stage.stand("tester-none", 740).await;
  let words = &CONTROL_WORDS.supervisor_reset;

  stage
    .scratch
    .run(
      r#"INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "brain_folder", "created_at", "updated_at")
         VALUES ('root-held', 'agent', 'window', '', 1, 1)"#,
      vec![],
    )
    .await;

  for (agent, token, body, status, error) in [
    (
      "root-held",
      TOKEN,
      json!({ "conversation": true }),
      400,
      Some(fill_marks(&words.brain_root, &[("agent", "root-held")])),
    ),
    (
      "nobody",
      TOKEN,
      json!({ "conversation": true }),
      404,
      Some(fill_marks(&words.not_supervisor, &[("agent", "nobody")])),
    ),
    (
      stood.agent,
      TOKEN,
      json!({ "conversation": false, "person": false }),
      400,
      Some(words.no_range.clone()),
    ),
    (stood.agent, "wrong", json!({ "dryRun": true, "conversation": true }), 401, None),
  ] {
    let (answered, answer) = stage.post(agent, token, body).await;

    assert_eq!(answered, status, "{agent}: {answer}");

    if let Some(error) = error {
      assert_eq!(answer["error"], json!(error));
    }
  }

  assert_eq!(stage.count(r#""room_sessions" WHERE "agent" = 'tester-none'"#).await, 2);
  assert_eq!(stand_of(&sorted(&[&stood.home, &stood.brain_folder])), 8);
  assert_eq!(stage.asked(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reset_takes_the_ranges_asked_and_nothing_else() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let (address, asks) = brain().await;

  std::fs::create_dir_all(&data).unwrap();

  let server =
    stand_server_with(home.path(), &data, &scratch.address(), TOKEN, &[("AGENCY_BRAIN_URL", &address)]);
  let stage = Stage {
    scratch,
    home,
    server,
    asks,
  };

  stage
    .scratch
    .run(
      r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at")
         VALUES ('tester-login', 'tester-login', 9, 0, 'directory', $1, 1)"#,
      vec![data.join("env").join("tester-login").to_string_lossy().into_owned().into()],
    )
    .await;

  a_preview_changes_nothing(&stage).await;
  the_conversation_range_keeps_what_it_remembers(&stage).await;
  the_person_range_keeps_the_conversation(&stage).await;
  a_refused_ask_takes_nothing(&stage).await;
}
