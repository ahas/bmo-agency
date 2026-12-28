//! A program stood afresh only between its sends (docs/agent-control.md, 「The command is the program's
//! identity」): a program whose command changed while its record says a send works is left standing, the
//! send asking for it going in as it stands, and its record saying the send ended lets the next stand
//! replace it.

use std::collections::HashMap;
use std::time::Duration;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::door::inbox::run_working;
use agency_server::door::stand::stand_resident;
use agency_server::lines::place::{Place, Program};
use agency_server::lines::token::TOKEN_VARIABLE;
use agency_server::places::Ground;
use agent_host::identity::ProcessIdentity;
use agent_host::place::ResidentCommand;
use harness_providers::Machine;
use serde_json::json;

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
