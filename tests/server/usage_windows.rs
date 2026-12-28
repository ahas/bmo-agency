//! A send's usage windows kept and said: one `usage.changed` naming the provider once they stand in the store,
//! and none for an answer that kept nothing (docs/usage-windows.md, 「Where readings come from」). An account
//! that runs by its token is kept off its sends' status readings.

use std::io::Write as _;
use std::path::Path;

use agency_server::control::claude_accounts::accounts;
use agency_server::door::place_run::record_call;
use agency_server::door::record::{AccountWindow, Reply, ReplyWindow};
use agency_server::door::resident::program_login;
use agency_server::events::Bus;
use agency_server::now_ms;
use agency_server::places::Ground;
use agency_server::usage_windows::{LoginRenewals, READING_MOVED, TokenReadings, keep_reply, keeping};
use harness_providers::Machine;
use serde_json::{Value, json};
use usage_windows::{Keeping, Slot};

use crate::support::common;
use crate::support::scratch::Scratch;

const PROVIDER: &str = "claude-code";
const SEEN_AT: i64 = 1_800_000_000;

fn windows_of(scratch: &Scratch, home: &tempfile::TempDir) -> Keeping {
  let machine = Machine::with_env([], home.path());

  keeping(scratch.db(), &machine, &LoginRenewals::default())
}

fn answered(account: Option<&str>, windows: Vec<ReplyWindow>) -> Reply {
  Reply {
    mode: PROVIDER.into(),
    account: account.map(str::to_owned),
    windows,
    ..Reply::default()
  }
}

fn window() -> AccountWindow {
  AccountWindow {
    name: "five_hour".into(),
    utilization: 0.4,
    resets_at: Some(SEEN_AT + 3_600),
    duration_minutes: None,
    limit_name: None,
  }
}

#[tokio::test]
async fn windows_kept_from_an_answer_are_said_once_with_their_provider_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let windows = windows_of(&scratch, &home);
  let events = Bus::default();
  let mut said = events.subscribe_wire(Some(vec![READING_MOVED.to_owned()]));
  let reply = answered(Some("account-a"), vec![ReplyWindow::Account(window())]);

  keep_reply(&windows, &events, &reply, SEEN_AT).await;

  let slot = Slot {
    mode: PROVIDER,
    account: "account-a",
  };
  let kept = windows.read(slot).await.unwrap().windows;

  assert_eq!(kept.into_iter().map(|kept| kept.window).collect::<Vec<_>>(), [window()]);
  assert_eq!(said.ready().map(|event| event.body), Some(json!({ "mode": PROVIDER })));
  assert_eq!(said.ready(), None);
}

#[tokio::test]
async fn an_answer_that_kept_no_windows_says_nothing() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let windows = windows_of(&scratch, &home);
  let events = Bus::default();
  let mut said = events.subscribe_wire(None);

  keep_reply(&windows, &events, &answered(Some("account-a"), vec![]), SEEN_AT).await;
  assert_eq!(said.ready(), None, "the answer read no windows");

  let nameless = answered(None, vec![ReplyWindow::Account(window())]);

  keep_reply(&windows, &events, &nameless, SEEN_AT).await;
  assert_eq!(said.ready(), None, "the answer names no login");

  scratch.run(r#"DROP TABLE "usage_windows""#, vec![]).await;

  let unwritten = answered(Some("account-a"), vec![ReplyWindow::Account(window())]);

  keep_reply(&windows, &events, &unwritten, SEEN_AT).await;
  assert_eq!(said.ready(), None, "the store refused the windows");
}

fn status(place: &Path, at: i64, login_home: &Path, used: u32) {
  let record: Value = json!({ "at": at, "login": { "configDir": login_home, "token": null },
    "payload": { "session_id": "s", "rate_limits": { "seven_day": { "used_percentage": used } } } });
  let mut file = std::fs::OpenOptions::new()
    .create(true)
    .append(true)
    .open(place.join("status.jsonl"))
    .unwrap();

  writeln!(file, "{record}").unwrap();
}

#[tokio::test]
async fn a_token_account_s_new_reading_is_kept_and_said_once_and_no_other_s() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let place = tempfile::tempdir().unwrap();
  let machine = Machine::with_env(
    [("HOME".to_owned(), home.path().to_string_lossy().into_owned())],
    home.path().join("data"),
  );
  let ground = Ground::new(&common::service(&scratch, &[]), &machine, None);
  let carried = home.path().join("carried");
  let signed_in = home.path().join("signed-in");

  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "needs_login_at")
         VALUES ('carried', 'carried', 1, 1, 'directory', $1, 0, 1),
                ('signed-in', 'signed-in', 2, 1, 'directory', $2, 0, NULL)"#,
      vec![carried.to_str().unwrap().into(), signed_in.to_str().unwrap().into()],
    )
    .await;

  for account in accounts(scratch.db()).await.unwrap() {
    let file = account.node_token_file(&ground.roots.data).unwrap();

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "node-token").unwrap();
  }

  let mut said = ground.events.subscribe_wire(Some(vec![READING_MOVED.to_owned()]));
  let slot = |account| Slot {
    mode: PROVIDER,
    account,
  };
  let began = now_ms();

  status(place.path(), began - 1, &carried, 40);

  let mut readings = TokenReadings::new(place.path().to_path_buf(), Some("s".into()), began);

  status(place.path(), began, &carried, 40);
  readings.look(&ground).await;
  assert_eq!(said.ready(), None, "nothing moved since the send began");

  status(place.path(), began + 2_000, &carried, 52);
  readings.look(&ground).await;
  readings.look(&ground).await;

  let kept = ground.windows.read(slot("carried")).await.unwrap().windows;

  assert_eq!(
    kept.iter().map(|kept| (kept.window.utilization, kept.seen_at)).collect::<Vec<_>>(),
    [(0.52, (began + 2_000) / 1000)]
  );
  assert!(said.ready().is_some());
  assert_eq!(said.ready(), None, "one reading is said once");

  status(place.path(), began + 3_000, &signed_in, 60);
  readings.look(&ground).await;
  assert!(ground.windows.read(slot("signed-in")).await.unwrap().windows.is_empty());
  assert_eq!(said.ready(), None, "a login that answers is the account reader's to read");
}

// A token account's sends are its only readings: one whose login carries its token is its own.
#[tokio::test]
async fn a_reading_carrying_a_token_account_s_token_is_kept_under_it_and_said_once() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let place = tempfile::tempdir().unwrap();
  let machine = Machine::with_env(
    [("HOME".to_owned(), home.path().to_string_lossy().into_owned())],
    home.path().join("data"),
  );
  let ground = Ground::new(&common::service(&scratch, &[]), &machine, None);
  let file = home.path().join("held.token");

  std::fs::write(&file, "made-up-token\n").unwrap();
  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at")
         VALUES ('held', 'held', 1, 1, 'token', $1, 0)"#,
      vec![file.to_str().unwrap().into()],
    )
    .await;

  let env = [("CLAUDE_CODE_OAUTH_TOKEN".to_owned(), "made-up-token".to_owned())].into();
  let login = program_login(&home.path().join("config"), &env);
  let mut said = ground.events.subscribe_wire(Some(vec![READING_MOVED.to_owned()]));
  let began = now_ms();
  let mut readings = TokenReadings::new(place.path().to_path_buf(), Some("s".into()), began);
  let reading = json!({ "session_id": "s", "rate_limits": { "seven_day": { "used_percentage": 30 } } });

  record_call(place.path(), "status", &reading, began + 1_000, false, Some(&login)).unwrap();
  readings.look(&ground).await;
  readings.look(&ground).await;

  let slot = Slot {
    mode: PROVIDER,
    account: "held",
  };
  let kept = ground.windows.read(slot).await.unwrap().windows;

  assert_eq!(kept.iter().map(|kept| kept.window.utilization).collect::<Vec<_>>(), [0.3]);
  assert!(said.ready().is_some());
  assert_eq!(said.ready(), None, "one reading is said once");
}
