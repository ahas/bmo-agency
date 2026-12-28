//! The pane claims: none where no consumer registered, the consumer's own where one did, and an idle one
//! taken down only while no send holds its agent.

use std::collections::HashMap;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::hooks::Hooks;
use agency_server::lines::place::Place;
use agency_server::places::claims::{PaneClaim, PaneClaims};
use agency_server::places::locks::{agent_lock_path, try_hold};
use agency_server::places::{Ground, retire_idle};
use harness_providers::Machine;

use crate::support::scratch::Scratch;

#[tokio::test]
async fn nothing_is_claimed_until_a_consumer_claims_its_panes() {
  let hooks = Hooks::default();

  assert!(hooks.ask::<PaneClaims>(()).await.is_empty());

  hooks.register::<PaneClaims, _, _>(|()| async {
    vec![PaneClaim {
      agent: "slot-1".into(),
      label: "slot 1".into(),
      idle: true,
    }]
  });

  let claimed = hooks.ask::<PaneClaims>(()).await;

  assert_eq!(claimed.len(), 1);
  assert!(claimed[0].idle);
}

#[tokio::test]
async fn a_pane_claimed_idle_stands_while_a_send_holds_its_agent() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let service = Service::new(
    scratch.db().clone(),
    Config::read(|name| HashMap::<String, String>::new().get(name).cloned()).unwrap(),
  );
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ],
    home.path().join("data"),
  );
  let ground = Ground::new(&service, &machine, None);

  ground.hooks.register::<PaneClaims, _, _>(|()| async {
    vec![PaneClaim {
      agent: "slot-1".into(),
      label: "slot 1".into(),
      idle: true,
    }]
  });

  let place = Place::of(&ground.roots.data, "slot-1");
  let program = place.path.join("program.json");

  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(&program, "{}").unwrap();

  let held = try_hold(&agent_lock_path(&ground.roots.data, "slot-1")).expect("the agent is free");

  retire_idle(&ground).await;
  assert!(program.exists(), "a send holds the agent");

  drop(held);
  retire_idle(&ground).await;
  assert!(!program.exists(), "nothing runs in the agent");
}
