//! The worker ask's calls on the gate and the receiver: agency's key presented first, one call under the unit's old
//! token where it refuses the key 401 or 403, and no second call where it takes the key.

use std::collections::BTreeMap;

use tool_call::Session;
use worker_ask_tool::english;
use worker_ask_tool::ground::Reach;

use crate::support::bearers::{Callee, KEY, OLD, carrying, data_root_with_key};

fn bare(_: &str) -> Option<String> {
  None
}

// What a callee is asked under: the key alone where it takes it, else the key and then the old token.
async fn callees() -> [(Callee, Vec<Option<String>>); 3] {
  [
    (Callee::new().await, carrying(&[KEY])),
    (Callee::old(401).await, carrying(&[KEY, OLD])),
    (Callee::old(403).await, carrying(&[KEY, OLD])),
  ]
}

#[tokio::test]
async fn the_gate_is_asked_under_the_key_first_for_the_person_the_session_acts_for() {
  // Words in another script, their letters counted out.
  let words: String = (0..5).map(|at| char::from_u32(0x3b1 + at).unwrap()).collect();

  for (callee, bearers) in callees().await {
    let root = data_root_with_key();
    let token = root.path().join("gate.token");

    std::fs::write(&token, format!("{OLD}\n")).unwrap();

    let session = Session {
      variables: BTreeMap::from([
        ("BMO_DATA_DIR".to_owned(), root.path().display().to_string()),
        ("BMO_GATE_URL".to_owned(), callee.address.clone()),
        ("BMO_GATE_TOKEN_FILE".to_owned(), token.display().to_string()),
      ]),
      owner_account: Some("7".to_owned()),
      ..Session::default()
    };

    english(&session, &words).await;

    assert_eq!(callee.bearers(), bearers);
  }
}

#[tokio::test]
async fn the_receiver_is_asked_under_the_key_first() {
  for (callee, bearers) in callees().await {
    let root = data_root_with_key();
    let session = Session {
      variables: BTreeMap::from([
        ("BMO_DATA_DIR".to_owned(), root.path().display().to_string()),
        ("BMO_TURN_AGENT".to_owned(), "agent-a".to_owned()),
        ("RECEIVER_ADDRESS".to_owned(), callee.address.clone()),
        ("RECEIVER_TOKEN".to_owned(), OLD.to_owned()),
      ]),
      owner_account: Some("60".to_owned()),
      ..Session::default()
    };

    // The stand-in names no folder, so the reach itself is refused; only what was asked is read.
    assert!(Reach::of(&session, &bare).await.is_err());
    assert_eq!(callee.bearers(), bearers);
  }
}
