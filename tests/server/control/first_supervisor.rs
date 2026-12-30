//! The first supervisor of a deployment (docs/api.md, 「supervisors」 and 「greetings」): the deployment's agent
//! name is the administrator's to register, which writes it serving the platform with its persona and its
//! starting lessons, and the greeting asked before it leaves nothing registered.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use policy::chat_line::CHAT_LINE;
use policy::deployment::DEPLOYMENT;
use reqwest::Method;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::first_lessons;
use crate::support::access;
use crate::support::grounds::{deepseek_road, seeded_with};
use crate::support::relations::Stub;
use crate::support::rows;
use crate::support::scratch::Scratch;

const ADMINISTRATOR: &str = "9";
const MEMBER: &str = "8";

type Sent = Arc<Mutex<Vec<Value>>>;

async fn gateway() -> (String, Sent) {
  let sent: Sent = Arc::default();
  let heard = sent.clone();
  let routes = axum::Router::new().fallback(move |body: String| {
    let heard = heard.clone();

    async move {
      heard.lock().unwrap().push(serde_json::from_str(&body).unwrap_or_default());

      axum::Json(json!({ "choices": [{ "message": { "content": "Hello, I am Helper." } }] }))
    }
  });
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });

  (address, sent)
}

struct Stood {
  scratch: Scratch,
  _home: tempfile::TempDir,
  port: u16,
  brain: first_lessons::Held,
  sent: Sent,
}

impl Stood {
  async fn new() -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let (address, sent) = gateway().await;
    let variables = BTreeMap::from([("BMO_LLM_GATEWAY_URL".to_owned(), address)]);

    deepseek_road(home.path());

    let mut ground = seeded_with(scratch.db(), home.path(), &variables).await;
    let chain = axum::Router::new().route(
      "/chain/kinds/{key}/resolve",
      axum::routing::get(|| async { axum::Json(json!({ "layers": [] })) }),
    );
    let stub = Stub::serving(scratch.db(), "chain-token", chain).await;

    stub.name_to(&home.path().join("data"));
    stub.admin(9);
    rows::own_key(scratch.db(), 9, "deepseek").await;

    let (brain, peers) = first_lessons::stand(false, vec![]).await;

    ground.peers = peers;

    let port = access::front(Arc::new(ground)).await;

    Self {
      scratch,
      _home: home,
      port,
      brain,
      sent,
    }
  }

  async fn send(&self, method: Method, path: &str, person: &str, body: Value) -> (u16, Value) {
    access::send(self.port, method, path, Some(person), Some("member"), body).await
  }

  // A persona installed for `account`, as an installed plugin's piece stands.
  async fn installed(&self, account: &str, item: &str, text: &str) {
    store::run(
      self.scratch.db(),
      r#"INSERT INTO "catalogue_pieces" ("account", "item", "kind", "text", "version", "at")
         VALUES ($1, $2, 'persona', $3, '1', 0)"#,
      vec![account.into(), item.into(), text.into()],
    )
    .await
    .unwrap();
  }

  async fn supervisors(&self) -> Value {
    access::call(self.port, Method::GET, "/supervisors", Some(ADMINISTRATOR), Some("member"))
      .await
      .1["items"]
      .clone()
  }
}

fn registration() -> Value {
  json!({
    "name": DEPLOYMENT.agent_key, "label": "Helper", "provider": "deepseek", "model": "deepseek-flash",
    "persona": "Short answers.",
  })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_deployment_s_name_is_the_administrator_s_to_register() {
  let stood = Stood::new().await;

  let (status, refused) = stood.send(Method::POST, "/supervisors", MEMBER, registration()).await;

  assert_eq!(status, 403, "{refused}");
  assert_eq!(stood.supervisors().await, json!([]));

  let (status, added) = stood.send(Method::POST, "/supervisors", ADMINISTRATOR, registration()).await;

  assert_eq!(status, 201, "{added}");
  assert_eq!(added["supervisor"]["servesPlatform"], json!(true), "{added}");

  let path = format!("/supervisors/{}/settings", DEPLOYMENT.agent_key);
  let (status, shown) =
    access::call(stood.port, Method::GET, &path, Some(ADMINISTRATOR), Some("member")).await;

  assert_eq!(status, 200, "{shown}");
  assert_eq!(shown["settings"]["persona"], json!("Short answers."), "{shown}");

  let lessons = first_lessons::shipped().len();

  tokio::time::timeout(Duration::from_secs(30), async {
    let learned = stood.brain.lock().unwrap().learned.clone();

    while stood.brain.lock().unwrap().written.len() < lessons {
      learned.notified().await;
    }
  })
  .await
  .expect("the new brain is given its starting lessons");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_greeting_is_the_administrator_s_and_registers_nothing() {
  let stood = Stood::new().await;
  let ask = json!({
    "label": "Helper", "provider": "deepseek", "model": "deepseek-flash", "persona": "Short answers.",
    "language": "English",
  });

  let (status, refused) = stood.send(Method::POST, "/greeting-runs", MEMBER, ask.clone()).await;

  assert_eq!(status, 403, "{refused}");
  assert!(stood.sent.lock().unwrap().is_empty());

  let (status, said) = stood.send(Method::POST, "/greeting-runs", ADMINISTRATOR, ask).await;

  assert_eq!(status, 200, "{said}");
  assert_eq!(said["text"], json!("Hello, I am Helper."), "{said}");

  let system = stood.sent.lock().unwrap()[0]["messages"][0]["content"].clone();
  let carried = format!("{}\n\nShort answers.", CHAT_LINE.persona.header);

  assert!(system.as_str().unwrap().ends_with(&carried), "{system}");
  assert_eq!(stood.supervisors().await, json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_registration_chooses_the_owner_s_installed_persona_or_registers_nothing() {
  let stood = Stood::new().await;

  stood.installed(MEMBER, "theirs", "Another's words.").await;
  stood.installed(ADMINISTRATOR, "guide", "Patient words.").await;

  for item in ["missing", "theirs"] {
    let mut asked = registration();

    asked["personaItem"] = json!(item);

    let (status, refused) = stood.send(Method::POST, "/supervisors", ADMINISTRATOR, asked).await;

    assert_eq!((status, &refused["field"]), (400, &json!("personaItem")), "{refused}");
    assert_eq!(stood.supervisors().await, json!([]));
  }

  let mut asked = registration();

  asked["personaItem"] = json!("guide");

  let (status, added) = stood.send(Method::POST, "/supervisors", ADMINISTRATOR, asked).await;

  assert_eq!(status, 201, "{added}");

  let chosen: Vec<String> = store::all(
    stood.scratch.db(),
    r#"SELECT "item" FROM "supervisor_choices" WHERE "supervisor" = $1 AND "kind" = 'persona'"#,
    vec![DEPLOYMENT.agent_key.as_str().into()],
  )
  .await
  .unwrap()
  .iter()
  .map(|row| row.try_get("", "item").unwrap())
  .collect();

  assert_eq!(chosen, ["guide"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_greeting_is_said_in_the_asker_s_installed_persona() {
  let stood = Stood::new().await;

  stood.installed(MEMBER, "theirs", "Another's words.").await;
  stood.installed(ADMINISTRATOR, "guide", "Patient words.").await;

  let ask = |item: &str| {
    json!({
      "label": "Helper", "provider": "deepseek", "model": "deepseek-flash", "personaItem": item,
      "language": "English",
    })
  };
  let (status, refused) = stood.send(Method::POST, "/greeting-runs", ADMINISTRATOR, ask("theirs")).await;

  assert_eq!((status, &refused["code"]), (404, &json!("not-found")), "{refused}");
  assert!(stood.sent.lock().unwrap().is_empty());

  let (status, said) = stood.send(Method::POST, "/greeting-runs", ADMINISTRATOR, ask("guide")).await;

  assert_eq!(status, 200, "{said}");

  let system = stood.sent.lock().unwrap()[0]["messages"][0]["content"].clone();
  let carried = format!("{}\n\nPatient words.", CHAT_LINE.persona.header);

  assert!(system.as_str().unwrap().ends_with(&carried), "{system}");
}
