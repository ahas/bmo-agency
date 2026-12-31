//! A handoff on an isolation node (docs/account-isolation.md, 「A room's files on the node」): a handoff send
//! names a file not written yet at its path on the node, and what is written there comes back to the path
//! the caller reads. The account's user is stood in for by words that run each command as this machine's
//! user.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use super::word_files::Ground;
use crate::support::grounds::deployment;
use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;
use agency_server::Service;
use agency_server::account_isolation::node_name;
use agency_server::config::Config;
use agency_server::handoff_files::{before_send, named_there};
use agency_server::herdr_backend::{HerdrSessions, id_of};
use agency_server::places::{Ground as Placing, Places};
use agency_server::watches::links::spec_file;
use agency_server::word_files::laid;
use agent_session::{FaultKind, Outcome, Scope, Send, SendContext, SessionId, Sessions};
use node_link::spec::Spec;

const HANDOFF: &str = "handoffs/u7/1.md";

const WRITTEN: &str = "what was done";

// A handoff file not written yet, its folder made, by its whole path.
fn handoff(ground: &Ground) -> String {
  let path = ground.data().join(HANDOFF);

  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  path.display().to_string()
}

fn asked(path: &str) -> String {
  format!("write your handoff to {path}")
}

fn respecified(ground: &Ground, node: &str, change: impl FnOnce(&mut Spec)) {
  let record = spec_file(&ground.data(), node);
  let mut spec = Spec::read(&record).unwrap();

  change(&mut spec);
  std::fs::write(record, serde_json::to_string(&spec).unwrap()).unwrap();
}

// The node's user standing in for the session too, which writes its handoff once the folder stands and no
// file does; a command that finds the file standing goes on to `then`.
fn writing(ground: &Ground, then: &str) {
  let line = format!(
    r#"there=$1; shift; "$@"; ended=$?
if [ -d "${{there%/*}}" ] && [ ! -e "$there" ]; then printf '{WRITTEN}' > "$there"; else :; {then}
fi; exit $ended"#
  );
  let there = ground.on_node(HANDOFF).display().to_string();

  respecified(ground, &node_name("7"), |spec| {
    spec.local.as_mut().unwrap().run_as =
      ["/bin/sh", "-c", &line, "session", &there].map(str::to_owned).to_vec();
  });
}

// The supervisor `u7` of an account whose isolation node stands. No account service is named, so no login
// is found for a send and it ends failed once it is under way.
async fn supervised() -> (Scratch, Ground, Placing) {
  let scratch = Scratch::new().await;
  let ground = Ground::named(&node_name("7"), true);
  let machine = harness_providers::Machine::with_env(
    [
      ("HOME".to_owned(), ground.dir.path().display().to_string()),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ],
    ground.data(),
  );
  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
  supervisor(scratch.db(), "u7", &[("owner_account", 7i64.into())]).await;

  let placing = Placing::new(&service, &machine, None);

  (scratch, ground, placing)
}

fn naming(session: &SessionId, file: &str, handoff: bool) -> Send {
  Send {
    session: session.clone(),
    prompt: asked(file),
    context: SendContext {
      files: vec![file.to_owned()],
      handoff,
      ..SendContext::default()
    },
  }
}

#[tokio::test]
async fn what_is_written_at_the_node_path_comes_back_and_is_named_there_again() {
  let ground = Ground::new(true);
  let file = handoff(&ground);
  let files = std::slice::from_ref(&file);
  let there = ground.on_node(HANDOFF);

  let (words, owed) = named_there(&ground.data(), Some("account-7"), &asked(&file), files).await;

  assert_eq!(words, asked(&there.display().to_string()));
  assert!(!there.exists());
  std::fs::write(&there, "what was done").unwrap();
  owed.brought().await;

  assert_eq!(std::fs::read_to_string(&file).unwrap(), "what was done");
  assert_eq!(
    laid(&ground.data(), Some("account-7"), &asked(&file), files).await,
    asked(&there.display().to_string())
  );
  assert_eq!(std::fs::read_to_string(&there).unwrap(), "what was done");
}

#[tokio::test]
async fn a_file_that_is_no_handoff_file_is_neither_named_on_the_node_nor_written_here() {
  let ground = Ground::new(true);

  for relative in [
    "collected/-5/deck.pptx",
    "collected/-5/1.md",
    "handoffs/1.md",
    "handoffs/u7/deeper/1.md",
    "handoffs/u7/latest.md",
    "handoffs/u7/.md",
    "handoffs/u7/1.txt",
  ] {
    let file = ground.data().join(relative);
    let there = ground.on_node(relative);

    // Both folders stand, so only the refusal keeps the node's file from coming back.
    for folder in [&file, &there] {
      std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
    }

    let words = asked(&file.display().to_string());
    let (named, owed) =
      named_there(&ground.data(), Some("account-7"), &words, &[file.display().to_string()]).await;

    std::fs::write(&there, "from the node").unwrap();
    owed.brought().await;

    assert_eq!(named, words);
    assert!(!file.exists(), "{relative}");
  }
}

#[tokio::test]
async fn a_file_left_at_the_node_path_before_the_send_does_not_come_back() {
  let ground = Ground::new(true);
  let file = handoff(&ground);
  let there = ground.on_node(HANDOFF);

  std::fs::create_dir_all(there.parent().unwrap()).unwrap();
  std::fs::write(&there, "an older handoff").unwrap();

  let (words, owed) =
    named_there(&ground.data(), Some("account-7"), &asked(&file), std::slice::from_ref(&file)).await;

  owed.brought().await;

  assert_eq!(words, asked(&there.display().to_string()));
  assert!(!Path::new(&file).exists());
}

#[tokio::test]
async fn a_handoff_the_link_would_not_send_or_a_node_not_isolated_leaves_words_and_files() {
  let ground = Ground::new(true);
  let file = handoff(&ground);

  respecified(&ground, "account-7", |spec| spec.withheld.push(ground.data().join("handoffs")));

  let (named, _) =
    named_there(&ground.data(), Some("account-7"), &asked(&file), std::slice::from_ref(&file)).await;

  assert_eq!(named, asked(&file));
  assert!(!ground.on_node("handoffs").exists());

  let ground = Ground::new(false);
  let file = handoff(&ground);

  for node in [Some("account-7"), None] {
    let (named, _) = named_there(&ground.data(), node, &asked(&file), std::slice::from_ref(&file)).await;

    assert_eq!(named, asked(&file));
  }

  assert!(!ground.on_node("handoffs").exists());
}

#[tokio::test]
async fn an_empty_file_or_one_past_the_limit_does_not_come_back() {
  let ground = Ground::new(true);

  for text in [String::new(), "x".repeat(1024 * 1024 + 1)] {
    let file = handoff(&ground);
    let (_, owed) =
      named_there(&ground.data(), Some("account-7"), &asked(&file), std::slice::from_ref(&file)).await;

    std::fs::write(ground.on_node(HANDOFF), text).unwrap();
    owed.brought().await;

    assert!(!Path::new(&file).exists());
  }
}

#[tokio::test]
async fn a_handoff_send_brings_the_node_s_file_back_though_it_fails_and_no_other_send_does() {
  let (_scratch, ground, placing) = supervised().await;
  let sessions = HerdrSessions::new(Places::new(placing, Arc::default()));
  let session = id_of("u7", &Scope::Agent).unwrap();
  let file = handoff(&ground);

  writing(&ground, "");

  for handoff in [false, true] {
    let end = sessions.send(naming(&session, &file, handoff)).await.unwrap();

    assert_eq!(end.outcome, Outcome::Failed);
    assert_eq!(std::fs::read_to_string(&file).ok().as_deref(), handoff.then_some(WRITTEN));
  }
}

#[tokio::test]
async fn only_a_session_across_rooms_or_of_an_own_room_is_named_the_node_s_path() {
  let (_scratch, ground, placing) = supervised().await;
  let file = handoff(&ground);
  let there = asked(&ground.on_node(HANDOFF).display().to_string());
  let context = SendContext {
    files: vec![file.clone()],
    handoff: true,
    ..SendContext::default()
  };

  for (scope, named) in [
    (Scope::Agent, true),
    (Scope::OwnRoom("-5".into()), true),
    (Scope::Room("-5".into()), false),
    (Scope::LiveTalk("-5".into()), false),
  ] {
    let mut words = asked(&file);

    before_send(&placing, "u7", &scope, &context, &mut words).await;

    assert_eq!(words, if named { there.clone() } else { asked(&file) }, "{scope:?}");
  }
}

#[tokio::test]
async fn a_send_refused_as_busy_leaves_the_handoff_of_the_send_under_way() {
  let (_scratch, ground, placing) = supervised().await;
  let sessions = HerdrSessions::new(Places::new(placing, Arc::default()));
  let file = handoff(&ground);
  let there = ground.on_node(HANDOFF);
  let over = ground.dir.path().join("over");

  // The first send stands in its reading back until the file `over` is there.
  writing(&ground, &format!("while [ ! -e '{}' ]; do sleep 0.02; done", over.display()));

  let session = id_of("u7", &Scope::Agent).unwrap();
  let second = async {
    tokio::time::timeout(Duration::from_secs(30), async {
      while std::fs::read_to_string(&there).ok().as_deref() != Some(WRITTEN) {
        tokio::time::sleep(Duration::from_millis(10)).await;
      }
    })
    .await
    .expect("the first send readies the path");
    std::fs::write(&there, "of the send under way").unwrap();

    let refused = sessions.send(naming(&session, &file, true)).await;
    let left = std::fs::read_to_string(&there).ok();

    std::fs::write(&over, "").unwrap();
    (refused, left)
  };
  let (_, (refused, left)) = tokio::join!(sessions.send(naming(&session, &file, true)), second);

  assert_eq!(refused.unwrap_err().kind, FaultKind::Busy);
  assert_eq!(left.as_deref(), Some("of the send under way"));
}
