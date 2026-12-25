//! A send's usage windows kept and said: one `usage.changed` naming the provider once they stand in the store,
//! and none for an answer that kept nothing (docs/usage-windows.md, 「Where readings come from」).

use agency_server::door::record::{AccountWindow, Reply, ReplyWindow};
use agency_server::events::Bus;
use agency_server::usage_windows::{LoginRenewals, READING_MOVED, keep_reply, keeping};
use harness_providers::Machine;
use serde_json::json;
use usage_windows::{Keeping, Slot};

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
