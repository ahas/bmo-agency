//! A program stood afresh only between its sends (docs/agent-control.md, 「The command is the program's
//! identity」): a program whose command changed while its record says a send works is left standing, the
//! send asking for it going in as it stands, and its record saying the send ended lets the next stand
//! replace it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::door::inbox::run_working;
use agency_server::door::stand::{end_program, stand_resident};
use agency_server::lines::place::{Place, Program};
use agency_server::lines::token::TOKEN_VARIABLE;
use agency_server::places::Ground;
use agency_server::watches::links::mark_place_node;
use agency_testing::herdr::HerdrModel;
use agent_host::identity::ProcessIdentity;
use agent_host::place::ResidentCommand;
use harness_providers::Machine;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

fn record(place: &Place, lines: &[serde_json::Value]) {
  let text: String = lines.iter().map(|line| format!("{line}\n")).collect();

  std::fs::write(place.path.join("loop.jsonl"), text).unwrap();
}

fn program(identity: &str, cwd: &std::path::Path) -> Program {
  Program {
    identity: identity.to_owned(),
    command: ResidentCommand {
      args: vec!["term-client".into(), identity.into()],
      cwd: cwd.to_path_buf(),
      env: Default::default(),
      login_file: None,
    },
    restart: None,
    opened: None,
  }
}

#[tokio::test]
async fn a_changed_program_is_not_ended_while_its_record_says_a_send_works() {
  let home = tempfile::tempdir().unwrap();
  let variables: HashMap<String, String> = HashMap::new();
  let service = Service::new(
    sea_orm::DatabaseConnection::Disconnected,
    Config::read(|name| variables.get(name).cloned()).unwrap(),
  );
  let machine = Machine::with_env(
    [("HOME".to_owned(), home.path().to_string_lossy().into_owned())],
    home.path().join("data"),
  );
  let herdr = herdr::Herdr::here(home.path().join("herdr.sock"), home.path().join("silences.jsonl"));
  let ground = Ground::new(&service, &machine, Some(herdr));
  let home_of = ground.home_of("agent-a", "agent-a").unwrap();
  let place = Place::of(&ground.roots.data, "agent-a");
  let mut standing = std::process::Command::new("sleep").arg("30").spawn().unwrap();
  let identity = ProcessIdentity::of(standing.id() as i32).unwrap();

  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("program.json"),
    serde_json::to_string(&program("old", home.path())).unwrap(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": 1, "paneId": "pane-1", "recent": [] })
    .to_string(),
  )
  .unwrap();
  record(
    &place,
    &[json!({ "kind": "start", "id": "t", "name": "a person's line", "typed": true, "at": 1 })],
  );

  assert!(run_working(&place.path));

  let stood = stand_resident(
    &ground,
    &place,
    &home_of,
    &program("new", home.path()),
    &std::collections::BTreeMap::new(),
    "chat",
    None,
    None,
    Duration::from_millis(10),
    || async { false },
  )
  .await
  .unwrap();

  assert_eq!((stood.pane.as_str(), stood.restarted), ("pane-1", false));
  assert_eq!(place.program().unwrap().identity, "old", "the working program is left as it stands");
  assert!(ProcessIdentity::of(standing.id() as i32).is_some_and(|alive| alive.alive()));

  // Once its record says the send ended, the program is between sends and the next stand replaces it.
  record(
    &place,
    &[
      json!({ "kind": "start", "id": "t", "name": "a person's line", "typed": true, "at": 1 }),
      json!({ "kind": "answer", "id": "t", "text": "done" }),
      json!({ "kind": "end", "id": "t" }),
    ],
  );
  assert!(!run_working(&place.path));

  let _ = standing.kill();
  let _ = standing.wait();
}

const FAKE_BMO: &str = r#"#!/bin/sh
[ "$2" = bmo/brain_recall ] && cat "$BMO_AGENT_PLACE/session-variables.json" >> "$FAKE/keys"
printf '{"block":""}'
"#;

#[tokio::test]
async fn a_live_talk_s_first_prompt_is_asked_under_the_new_session_before_its_program_starts() {
  let home = tempfile::tempdir().unwrap();
  let variables: HashMap<String, String> = HashMap::new();
  let service = Service::new(
    sea_orm::DatabaseConnection::Disconnected,
    Config::read(|name| variables.get(name).cloned()).unwrap(),
  );
  let machine = Machine::with_env(
    [("HOME".to_owned(), home.path().to_string_lossy().into_owned())],
    home.path().join("data"),
  );
  let herdr = herdr::Herdr::here(home.path().join("herdr.sock"), home.path().join("silences.jsonl"));
  let ground = Ground::new(&service, &machine, Some(herdr));
  let fake = home.path().join("bin/bmo");

  std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
  std::fs::write(&fake, FAKE_BMO).unwrap();
  std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

  for (agent, asks) in [("agent-a", false), ("live--100_agent-a", true)] {
    let home_of = ground.home_of(agent, "agent-a").unwrap();
    let place = Place::of(&ground.roots.data, agent);
    let mut program = program("same", home.path());

    program.command.env = [
      ("PATH", format!("{}:/usr/bin:/bin", home.path().join("bin").display())),
      ("FAKE", home.path().to_string_lossy().into_owned()),
      ("BMO_AGENT_PLACE", place.path.to_string_lossy().into_owned()),
      (TOKEN_VARIABLE, "a-token".to_owned()),
    ]
    .map(|(name, value)| (name.to_owned(), value))
    .into();
    std::fs::create_dir_all(&place.path).unwrap();
    std::fs::write(place.path.join("program.json"), serde_json::to_string(&program).unwrap()).unwrap();

    // No herdr answers here, so no program ever starts.
    let stood = stand_resident(
      &ground,
      &place,
      &home_of,
      &program,
      &std::collections::BTreeMap::new(),
      "chat",
      None,
      Some(("[chat:-100][user:7] opened this talk and speaks in it.", "session-new")),
      Duration::from_millis(10),
      || async { true },
    )
    .await;

    assert!(stood.is_err());
    assert_eq!(place.path.join("step-recall").exists(), asks, "{agent}");
  }

  let keys = home.path().join("keys");

  for _ in 0..600 {
    if std::fs::read_to_string(&keys).is_ok_and(|keys| keys.contains("session-new")) {
      return;
    }

    tokio::time::sleep(Duration::from_millis(20)).await;
  }

  panic!("nothing was asked under the new session's key");
}

// A place on the node `u4` whose head already recorded the program `same`, and the ground whose herdr for that
// node is a socket nothing answers until a test stands one.
struct OnNode {
  home: tempfile::TempDir,
  ground: Ground,
  place: Place,
  standing: std::process::Child,
}

impl OnNode {
  fn new() -> Self {
    let home = tempfile::tempdir().unwrap();
    let variables: HashMap<String, String> = HashMap::new();
    let service = Service::new(
      sea_orm::DatabaseConnection::Disconnected,
      Config::read(|name| variables.get(name).cloned()).unwrap(),
    );
    let machine = Machine::with_env(
      [("HOME".to_owned(), home.path().to_string_lossy().into_owned())],
      home.path().join("data"),
    );
    let herdr = herdr::Herdr::here(home.path().join("herdr.sock"), home.path().join("silences.jsonl"));
    let ground = Ground::new(&service, &machine, Some(herdr));
    let place = Place::of(&ground.roots.data, "agent-a");
    let standing = std::process::Command::new("sleep").arg("30").spawn().unwrap();
    let identity = ProcessIdentity::of(standing.id() as i32).unwrap();
    let mut program = program("same", home.path());

    program.command.env = [(TOKEN_VARIABLE.to_owned(), "a-token".to_owned())].into();
    std::fs::create_dir_all(&place.path).unwrap();
    mark_place_node(&place.path, Some("u4")).unwrap();
    std::fs::write(place.path.join("program.json"), serde_json::to_string(&program).unwrap()).unwrap();
    std::fs::write(
      place.path.join("running.json"),
      json!({ "identity": "same", "pid": identity.pid, "birth": identity.birth, "loop": identity,
              "starts": 1, "startedAt": 1, "paneId": "pane-1", "recent": [] })
      .to_string(),
    )
    .unwrap();

    Self {
      home,
      ground,
      place,
      standing,
    }
  }

  fn link(&self, state: &str) {
    self.link_since(state, 1);
  }

  fn link_since(&self, state: &str, since: i64) {
    let folder = self.ground.roots.data.join("nodes/u4");
    let said = json!({ "state": state, "since": since, "heard": agency_server::now_ms(), "pid": std::process::id() });

    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("link-state.json"), said.to_string()).unwrap();
  }

  async fn stand(&self, stopped: impl Fn() -> bool) -> Result<(), herdr::Fault> {
    // The herdr of the node's is this one's socket, so the test decides when it answers.
    let home_of = self.ground.home_of("agent-a", "agent-a").unwrap();
    let home_of = agency_server::places::home::Home {
      herdr: herdr::Herdr::here(
        self.home.path().join("node.sock"),
        self.home.path().join("silences.jsonl"),
      ),
      ..home_of
    };

    stand_resident(
      &self.ground,
      &self.place,
      &home_of,
      &program("same", self.home.path()),
      &std::collections::BTreeMap::new(),
      "chat",
      None,
      None,
      Duration::from_millis(10),
      || std::future::ready(stopped()),
    )
    .await
    .map(drop)
  }

  fn node_herdr(&self) -> HerdrModel {
    HerdrModel::stand(self.home.path().join("node.sock"))
  }
}

impl Drop for OnNode {
  fn drop(&mut self) {
    let _ = self.standing.kill();
    let _ = self.standing.wait();
  }
}

#[tokio::test]
async fn a_send_stands_once_the_node_s_refused_connection_comes_back() {
  let node = OnNode::new();

  node.link("down");

  let looks = std::cell::Cell::new(0);
  let herdr = std::cell::OnceCell::new();

  node
    .stand(|| {
      looks.set(looks.get() + 1);

      if looks.get() == 3 {
        herdr.get_or_init(|| node.node_herdr());
        node.link("connected");
      }

      false
    })
    .await
    .unwrap();

  assert!(looks.get() >= 3, "it waited for the link");
}

#[tokio::test]
async fn a_stop_ends_the_wait_for_a_node_s_link() {
  let node = OnNode::new();

  node.link("down");

  let refused = node.stand(|| true).await.unwrap_err();

  assert_eq!(refused.code, "stopped");
}

#[tokio::test]
async fn a_send_on_a_node_whose_link_stands_goes_on_at_the_first_try() {
  let node = OnNode::new();
  let _herdr = node.node_herdr();
  let looks = std::cell::Cell::new(0);

  node.link("connected");
  node
    .stand(|| {
      looks.set(looks.get() + 1);
      false
    })
    .await
    .unwrap();

  assert_eq!(looks.get(), 0, "nothing was waited for");
}

#[tokio::test]
async fn a_program_on_a_node_whose_link_is_not_heard_is_not_waited_on_to_end() {
  let node = OnNode::new();

  node.link("down");

  let ended = tokio::time::timeout(Duration::from_secs(10), end_program(&node.place)).await;

  assert_eq!(ended.ok(), Some(true));
}

#[tokio::test]
async fn a_link_made_again_between_two_looks_is_told_the_old_program_s_end_again() {
  let node = OnNode::new();
  let running = node.place.path.join("running.json");
  let mut old: serde_json::Value = serde_json::from_slice(&std::fs::read(&running).unwrap()).unwrap();
  let pid = old["pid"].as_i64().unwrap();

  old["identity"] = json!("old");
  std::fs::write(&running, old.to_string()).unwrap();
  node.link("connected");

  let signalled = Arc::new(Mutex::new(Vec::new()));
  let stood = std::cell::OnceCell::new();

  // The first signal finds no socket of the link's, and the link is made again before anything sees it gone.
  node
    .stand(|| {
      stood.get_or_init(|| {
        let listener =
          tokio::net::UnixListener::bind(node.ground.roots.data.join("nodes/u4/control.sock")).unwrap();

        tokio::spawn(end_as_told(listener, node.place.path.clone(), signalled.clone()));
        node.link_since("connected", 2);
        node.node_herdr()
      });

      false
    })
    .await
    .unwrap();

  assert_eq!(*signalled.lock().unwrap(), [pid]);
}

// The node's end of a signal: the program signalled is gone, and the new one, this process, stands in its place.
async fn end_as_told(listener: tokio::net::UnixListener, place: PathBuf, signalled: Arc<Mutex<Vec<i64>>>) {
  while let Ok((stream, _)) = listener.accept().await {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();

    stream.read_line(&mut line).await.unwrap();

    let asked: serde_json::Value = serde_json::from_str(&line).unwrap();
    let own = ProcessIdentity::own();

    signalled.lock().unwrap().push(asked["signal"]["pid"].as_i64().unwrap());
    std::fs::write(
      place.join("node-alive.json"),
      json!({ "at": agency_server::now_ms(), "alive": [own] }).to_string(),
    )
    .unwrap();
    std::fs::write(
      place.join("running.json"),
      json!({ "identity": "same", "pid": own.pid, "birth": own.birth, "loop": own,
              "starts": 2, "startedAt": 2, "paneId": "pane-1", "recent": [] })
      .to_string(),
    )
    .unwrap();
    stream.write_all(b"{}\n").await.unwrap();
  }
}
