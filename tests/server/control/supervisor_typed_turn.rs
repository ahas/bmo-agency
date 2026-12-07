//! The turn a person typed into a supervisor's program, read (docs/api.md, 「supervisors」; docs/agent-control.md,
//! 「A person's typed turn, read」): answered only while the record holds the typed turn open, the program
//! recorded is alive and its pane reads working or waiting on a question, with the administrator's account as the
//! one that reaches a pane on this machine.

use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::door::place_run::record_call;
use agency_server::lines::place::Place;
use agency_server::places::Places;
use agent_host::identity::ProcessIdentity;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::integration::common::herdr::HerdrModel;
use crate::support::grounds::seeded;
use crate::support::rows::{ADMINISTRATOR, supervisor};
use crate::support::scratch::Scratch;

const TOKEN: &str = "control";
const AGENT: &str = "chat-typed";

// A program standing in the place: a process of the test's own, ended and waited on as the guard goes.
struct Program(std::process::Child);

impl Drop for Program {
  fn drop(&mut self) {
    let _ = self.0.kill();
    let _ = self.0.wait();
  }
}

async fn read(port: u16, name: &str) -> (u16, Value) {
  let answer = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{port}/supervisors/{name}/typed-turn"))
    .bearer_auth(TOKEN)
    .send()
    .await
    .unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_turn_is_answered_only_while_its_program_is_alive_and_on_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let mut ground = seeded(scratch.db(), home.path()).await;
  let herdr = HerdrModel::stand(home.path().join("herdr.sock"));

  ground.herdr = Some(herdr::Herdr::there(herdr.socket.clone()));
  // A supervisor serving the platform stands here, on this machine, as every other stands on its account's
  // isolation node.
  supervisor(scratch.db(), AGENT, &[("serves_platform", 1i64.into())]).await;
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('users_administrator', $1) ON CONFLICT ("key") DO NOTHING"#,
      vec![ADMINISTRATOR.to_string().into()],
    )
    .await;

  let place = Place::of(&ground.roots.data, AGENT);
  let places = Places::new(ground, Arc::default());
  let front =
    Arc::new(Front::new(TOKEN.to_owned(), places.ground.clone()).unwrap().with_places(places, None));
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();

  tokio::spawn(async move { axum::serve(listener, router(front)).await.unwrap() });

  let (_, pane) = herdr.workspace("typed", Value::Null, None);
  let mut program = Program(std::process::Command::new("sleep").arg("60").spawn().unwrap());
  let identity = ProcessIdentity::of(program.0.id() as i32).unwrap();

  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "one", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": 1, "recent": [], "paneId": pane })
    .to_string(),
  )
  .unwrap();

  assert_eq!(read(port, "nobody").await.0, 404);

  // No turn yet: nothing is answered, however the pane reads.
  herdr.agent_status(&pane, "working");
  assert_eq!(read(port, AGENT).await, (200, json!({ "turn": null })));

  // A typed line opens the turn, answered while the pane works or waits on a question.
  record_call(
    &place.path,
    "submit",
    &json!({ "prompt": "read my mail", "session_id": "s" }),
    10,
    false,
    None,
  )
  .unwrap();

  let open = json!({ "turn": { "startedAt": 10, "typedBy": ADMINISTRATOR } });

  assert_eq!(read(port, AGENT).await, (200, open.clone()));
  herdr.agent_status(&pane, "blocked");
  assert_eq!(read(port, AGENT).await, (200, open.clone()));

  // A pane at rest, as an Escape leaves it with no end recorded, answers none.
  herdr.agent_status(&pane, "idle");
  assert_eq!(read(port, AGENT).await, (200, json!({ "turn": null })));

  // A program that ended answers none, though its pane still read working.
  herdr.agent_status(&pane, "working");
  assert_eq!(read(port, AGENT).await, (200, open));
  let _ = program.0.kill();
  let _ = program.0.wait();
  assert_eq!(read(port, AGENT).await, (200, json!({ "turn": null })));
}
