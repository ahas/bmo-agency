//! A room's files on an isolation node (docs/account-isolation.md, 「A room's files on the node」): each file a send
//! names that the node's link would send is written at the path the link reads it at, and the words name that path
//! in its place; a file under the credential directory, outside the roots the link sends from, missing, or a
//! symbolic link stays where the words name it; a file already laid at its length is not written again; and a node
//! that is no isolation node, or no node at all, leaves the words as they are. The account's user is stood in for
//! by `env`, which runs the write as this machine's user. A room send to the supervisor of an account that is not the
//! administrator's lays the files it names on that account's node before it goes out.

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use crate::support::grounds::deployment;
use agency_server::Service;
use agency_server::config::Config;
use agency_server::herdr_backend::HerdrSessions;
use agency_server::places::{Ground as Placing, Places};
use agency_server::watches::links::spec_file;
use agency_server::word_files::{fetched_from, laid, placed_on};
use agent_session::{FileUse, Scope, Send, SendContext, Sessions, Start};
use node_link::spec::{Local, Spec};

use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;

/// A data root with an isolation node `account-7` whose link reads the data root under `node/data`.
struct Ground {
  dir: tempfile::TempDir,
}

impl Ground {
  fn new(local: bool) -> Self {
    Self::named("account-7", local)
  }

  fn named(node: &str, local: bool) -> Self {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let there = dir.path().join("node").join("data");
    let spec = Spec {
      node: node.into(),
      rewrite: vec![(data.display().to_string(), there.display().to_string())],
      follow: vec![data.display().to_string()],
      withheld: vec![data.join("env")],
      local: local.then(|| Local {
        run_as: vec!["env".into()],
        herdr: dir.path().join("herdr.sock"),
      }),
      ..Spec::default()
    };
    let record = spec_file(&data, node);

    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    std::fs::write(&record, serde_json::to_string(&spec).unwrap()).unwrap();
    Self { dir }
  }

  fn data(&self) -> std::path::PathBuf {
    self.dir.path().join("data")
  }

  // A file of `text` at `relative` under the data root, by its whole path.
  fn file(&self, relative: &str, text: &str) -> String {
    let path = self.data().join(relative);

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path.display().to_string()
  }

  fn on_node(&self, relative: &str) -> std::path::PathBuf {
    self.dir.path().join("node").join("data").join(relative)
  }
}

fn said(path: &str) -> String {
  format!("[attached file report.xlsx saved at {path}]")
}

#[tokio::test]
async fn a_room_file_is_laid_on_the_isolation_node_and_named_there() {
  let ground = Ground::new(true);
  let name = "collected/42/Quarterly plan é ü.xlsx";
  let file = ground.file(name, "sheet bytes");

  let words = laid(&ground.data(), Some("account-7"), &said(&file), std::slice::from_ref(&file)).await;
  let there = ground.on_node(name);

  assert_eq!(words, said(&there.display().to_string()));
  assert_eq!(std::fs::read_to_string(&there).unwrap(), "sheet bytes");
  assert!(!Path::new(&format!("{}.laying", there.display())).exists());
}

#[tokio::test]
async fn a_file_already_laid_at_its_length_is_not_written_again() {
  let ground = Ground::new(true);
  let file = ground.file("images/42/a.png", "fresh");
  let there = ground.on_node("images/42/a.png");

  std::fs::create_dir_all(there.parent().unwrap()).unwrap();
  std::fs::write(&there, "stale").unwrap();

  let words = laid(&ground.data(), Some("account-7"), &said(&file), std::slice::from_ref(&file)).await;

  assert_eq!(words, said(&there.display().to_string()));
  assert_eq!(std::fs::read_to_string(&there).unwrap(), "stale");
}

#[tokio::test]
async fn a_file_the_link_would_not_send_stays_where_the_words_name_it() {
  let ground = Ground::new(true);
  let withheld = ground.file("env/secret", "key");
  let outside = ground.dir.path().join("elsewhere.txt");
  let missing = ground.data().join("collected/42/gone.pptx").display().to_string();
  let target = ground.file("collected/42/real.txt", "real");
  let linked = ground.data().join("collected/42/link.txt");

  std::fs::write(&outside, "outside").unwrap();
  std::os::unix::fs::symlink(&target, &linked).unwrap();

  let files = [withheld, outside.display().to_string(), missing, linked.display().to_string()];
  let words = files.join(" ");

  assert_eq!(laid(&ground.data(), Some("account-7"), &words, &files).await, words);
  assert!(!ground.on_node("env/secret").exists());
  assert!(!ground.on_node("collected/42/link.txt").exists());
}

#[tokio::test]
async fn a_file_is_placed_on_the_node_and_what_is_written_there_is_read_back() {
  let ground = Ground::new(true);
  let data = ground.data();
  let note = "handoffs/supervisor-a/1.md";
  let file = ground.data().join(note).display().to_string();
  let there = ground.on_node(note);
  let at_node = there.display().to_string();

  // A file to write is given its folder alone, so the program's first write meets no file and an older one never
  // comes back as the new.
  std::fs::create_dir_all(there.parent().unwrap()).unwrap();
  std::fs::write(&there, "an older note").unwrap();
  assert_eq!(placed_on(&data, "account-7", &file, FileUse::Write).await, Ok(at_node.clone()));
  assert!(there.parent().unwrap().is_dir() && !there.exists());

  std::fs::write(&there, "the note é\n").unwrap();
  assert_eq!(fetched_from(&data, "account-7", &file).await, Ok("the note é\n".to_owned()));

  // A copy to read is written over one of the same length.
  ground.file(note, "the note É\n");
  assert_eq!(placed_on(&data, "account-7", &file, FileUse::Read).await, Ok(at_node));
  assert_eq!(std::fs::read_to_string(&there).unwrap(), "the note É\n");
}

#[tokio::test]
async fn a_file_the_node_may_not_hold_or_give_back_is_refused_with_why() {
  let ground = Ground::new(true);
  let data = ground.data();
  let withheld = ground.file("env/secret", "key");
  let outside = ground.dir.path().join("elsewhere.txt").display().to_string();
  let target = ground.file("collected/42/real.txt", "real");
  let linked = data.join("collected/42/link.txt");

  std::fs::write(&outside, "outside").unwrap();
  std::os::unix::fs::symlink(&target, &linked).unwrap();

  for path in [&withheld, &outside, &linked.display().to_string()] {
    assert!(placed_on(&data, "account-7", path, FileUse::Read).await.is_err(), "{path}");
  }

  assert!(fetched_from(&data, "account-7", &withheld).await.is_err());
  assert!(placed_on(&data, "account-8", &target, FileUse::Read).await.is_err());

  let unwritten = data.join("handoffs/supervisor-a/1.md").display().to_string();
  let there = ground.on_node("handoffs/supervisor-a/1.md");

  assert!(fetched_from(&data, "account-7", &unwritten).await.is_err());
  std::fs::create_dir_all(there.parent().unwrap()).unwrap();
  std::fs::write(&there, [0xff, 0xfe]).unwrap();
  assert!(fetched_from(&data, "account-7", &unwritten).await.is_err());

  let most = policy::account_isolation::ACCOUNT_ISOLATION.fetch_bytes;

  std::fs::write(&there, vec![b'a'; most as usize + 1]).unwrap();
  assert!(fetched_from(&data, "account-7", &unwritten).await.is_err());
}

#[tokio::test]
async fn what_a_node_prints_past_the_bound_is_not_taken_in() {
  let ground = Ground::new(true);
  let data = ground.data();
  let note = data.join("handoffs/supervisor-a/1.md").display().to_string();
  let tools = ground.dir.path().join("tools");
  // A node whose reader does not stop at the count it is given.
  let head = tools.join("head");
  let record = spec_file(&data, "account-7");
  let mut spec = Spec::read(&record).unwrap();

  std::fs::create_dir_all(&tools).unwrap();
  std::fs::write(&head, "#!/bin/sh\nexec yes\n").unwrap();
  std::fs::set_permissions(&head, std::fs::Permissions::from_mode(0o755)).unwrap();
  spec.local.as_mut().unwrap().run_as =
    vec!["env".into(), format!("PATH={}:/usr/bin:/bin", tools.display())];
  std::fs::write(&record, serde_json::to_string(&spec).unwrap()).unwrap();
  std::fs::create_dir_all(ground.on_node("handoffs/supervisor-a")).unwrap();
  std::fs::write(ground.on_node("handoffs/supervisor-a/1.md"), "short").unwrap();

  let refused = fetched_from(&data, "account-7", &note).await.unwrap_err();

  assert!(refused.contains("longer than"), "{refused}");
}

#[tokio::test]
async fn a_node_that_is_no_isolation_node_or_none_leaves_the_words() {
  let ground = Ground::new(false);
  let file = ground.file("collected/42/a.xlsx", "x");
  let files = std::slice::from_ref(&file);

  assert_eq!(laid(&ground.data(), Some("account-7"), &said(&file), files).await, said(&file));
  assert_eq!(laid(&ground.data(), None, &said(&file), files).await, said(&file));
  assert!(!ground.on_node("collected/42/a.xlsx").exists());
}

#[tokio::test]
async fn a_room_send_to_another_account_s_supervisor_lays_the_files_it_names_on_that_account_s_node() {
  let scratch = Scratch::new().await;
  let ground = Ground::named(&agency_server::account_isolation::node_name("7"), true);
  let at = |path: &Path| path.display().to_string();
  let machine = harness_providers::Machine::with_env(
    [
      ("HOME".to_owned(), at(ground.dir.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ],
    ground.data(),
  );
  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
  supervisor(scratch.db(), "u7", &[("session_scope", "room".into()), ("owner_account", 7i64.into())]).await;

  let sessions = HerdrSessions::new(Places::new(Placing::new(&service, &machine, None), Arc::default()));
  let session = sessions
    .start(Start {
      agent: "u7".into(),
      scope: Scope::Room("-5".into()),
    })
    .await
    .unwrap();
  let file = ground.file("collected/-5/deck.pptx", "slides");

  // The send goes nowhere on a machine with no herdr; its files were laid before it went.
  let _ = sessions
    .send(Send {
      session: session.id.clone(),
      prompt: said(&file),
      context: SendContext {
        files: vec![file.clone()],
        ..SendContext::default()
      },
    })
    .await;

  assert_eq!(std::fs::read_to_string(ground.on_node("collected/-5/deck.pptx")).unwrap(), "slides");

  // The same session is given its place there, and one of a supervisor on this machine the file where it stands.
  supervisor(scratch.db(), "platform", &[("serves_platform", 1i64.into())]).await;

  let here = sessions
    .start(Start {
      agent: "platform".into(),
      scope: Scope::Room("-6".into()),
    })
    .await
    .unwrap();

  assert_eq!(
    sessions.place_file(&session.id, &file, FileUse::Read).await.unwrap(),
    Ok(ground.on_node("collected/-5/deck.pptx").display().to_string())
  );
  assert_eq!(sessions.place_file(&here.id, &file, FileUse::Read).await.unwrap(), Ok(file.clone()));
  assert!(sessions.fetch_file(&here.id, &file).await.unwrap().is_err());
}
