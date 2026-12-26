//! The Claude accounts: a setting read as a whole number, a credential's stated end, a login closed by a
//! window of its own agency keeps read full — until the reset it names, or while its reading stands where
//! it names none — and never while its usage credits pay, the chosen account serving only while it can answer, and each account's view carrying
//! its own two headline windows whichever road the chat stands on.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use agency_server::control::claude_accounts::*;
use agency_server::now_ms;
use policy::fill_marks;
use policy::providers::claude_code::CLAUDE_CODE;
use usage_windows::reader::Passing;
use usage_windows::{Keeping, Reader, Slot, Window};

use crate::support::grounds::{ground_on, signed_in};
use crate::support::scratch::Scratch;

/// A reader of Claude Code's windows whose reading stands for half an hour, and which passes over nothing.
struct HalfHour;

impl Reader for HalfHour {
  fn mode(&self) -> &str {
    "claude-code"
  }

  fn cadence(&self) -> Duration {
    Duration::from_secs(300)
  }

  fn fresh(&self) -> Duration {
    Duration::from_secs(1800)
  }

  fn pass<'a>(&'a self, _keeping: &'a Keeping, _now_ms: i64) -> Passing<'a> {
    Box::pin(async {})
  }
}

const SPARE: Slot<'static> = Slot {
  mode: "claude-code",
  account: "spare",
};

// A full window that names its reset closes its login until that reset however old its reading is, since
// only a newer reading can say it came back early; one that names none closes it only while its reading
// stands (docs/cache-fallback.md, 「The account judgement」).
#[tokio::test]
async fn a_login_rests_until_a_full_window_s_reset_and_on_one_naming_none_only_while_its_reading_stands() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let ground_home = tempfile::tempdir().unwrap();
  let ground = &ground_on(db.clone(), ground_home.path());
  let now = now_ms() / 1000;
  let resets_at = now + 600;
  let read = Keeping::new(db.clone(), vec![Arc::new(HalfHour)]);
  let five_hour = |used: f64, resets_at: Option<i64>| Window {
    name: "five_hour".into(),
    utilization: used,
    resets_at,
    duration_minutes: Some(300),
    limit_name: None,
  };
  let rest = |windows| async move {
    rest_until(
      Judging {
        ground,
        db,
        windows,
        data_root: Path::new("/nonexistent"),
      },
      "spare",
    )
    .await
    .unwrap()
  };

  read.replace(SPARE, &[five_hour(1.0, Some(resets_at))], now - 10).await.unwrap();

  assert_eq!(rest(&read).await, Some(resets_at));

  read.mark_unread("spare", now - 10).await.unwrap();

  assert_eq!(
    rest(&read).await,
    Some(resets_at),
    "an unread mark does not reopen a window full until its reset"
  );

  read.lift_unread("spare").await.unwrap();
  read.replace(SPARE, &[five_hour(1.0, Some(resets_at))], now - 3600).await.unwrap();

  assert_eq!(
    rest(&read).await,
    Some(resets_at),
    "a reading past its span still closes it until its reset"
  );

  read.replace(SPARE, &[five_hour(1.0, Some(now - 60))], now - 3600).await.unwrap();

  assert_eq!(rest(&read).await, None, "a window whose reset has passed closes nothing");

  read.replace(SPARE, &[five_hour(1.0, None)], now - 10).await.unwrap();

  assert!(
    rest(&read).await.is_some_and(|until| until > now),
    "a fresh full window naming no reset closes it"
  );

  read.replace(SPARE, &[five_hour(1.0, None)], now - 3600).await.unwrap();

  assert_eq!(rest(&read).await, None, "a stale full window naming no reset closes nothing");

  read.replace(SPARE, &[five_hour(0.995, Some(resets_at))], now - 10).await.unwrap();

  assert_eq!(rest(&read).await, None, "a newer reading short of full, half a percent left, opens it");

  read.replace(SPARE, &[five_hour(1.0, Some(resets_at))], now - 10).await.unwrap();
  read.mark_credits("spare", true, now - 10).await.unwrap();

  assert_eq!(rest(&read).await, None, "a full window closes no login whose usage credits pay");

  read.mark_credits("spare", true, now - 3600).await.unwrap();

  assert_eq!(
    rest(&read).await,
    Some(resets_at),
    "credits a reading past its span found paying open nothing"
  );

  read.mark_credits("spare", true, now - 10).await.unwrap();
  read.mark_unread("spare", now - 5).await.unwrap();

  assert_eq!(rest(&read).await, Some(resets_at), "credits found before the unread mark open nothing");

  read.lift_unread("spare").await.unwrap();
  read.mark_credits("spare", false, now - 10).await.unwrap();

  assert_eq!(rest(&read).await, Some(resets_at), "a reading that finds them spent closes it again");

  scratch.run(r#"DROP TABLE "usage_windows""#, vec![]).await;

  assert_eq!(rest(&read).await, None, "a keeping that cannot be read closes nothing");
}

// A limit's rest a run wrote closes its login until its moment, but a reading of the login seen after it,
// standing, with no window full, opens it at once, since a provider may give a quota back before the reset it
// named; a reading before it, a full one, a refused login's rest and a rest that names no writing moment open
// nothing (docs/cache-fallback.md, 「The account judgement」).
#[tokio::test]
async fn a_limit_s_rest_is_lifted_by_a_later_reading_that_finds_no_window_full() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let ground_home = tempfile::tempdir().unwrap();
  let ground = &ground_on(db.clone(), ground_home.path());
  let now = now_ms() / 1000;
  let until = now + 36_000;
  let written = now - 600;
  let read = Keeping::new(db.clone(), vec![Arc::new(HalfHour)]);
  let week = |used: f64| Window {
    name: "seven_day".into(),
    utilization: used,
    resets_at: Some(until),
    duration_minutes: None,
    limit_name: None,
  };
  let rest = |windows| async move {
    rest_until(
      Judging {
        ground,
        db,
        windows,
        data_root: Path::new("/nonexistent"),
      },
      "spare",
    )
    .await
    .unwrap()
  };
  let write = |value: String| {
    let scratch = &scratch;

    async move {
      scratch.run(r#"DELETE FROM "settings" WHERE "key" = 'rest_until:spare'"#, vec![]).await;
      scratch
        .run(
          r#"INSERT INTO "settings" ("key", "value") VALUES ('rest_until:spare', $1)"#,
          vec![value.into()],
        )
        .await;
    }
  };

  write(format!("{until} limit {written}")).await;
  read.replace(SPARE, &[week(0.4)], written - 60).await.unwrap();

  assert_eq!(rest(&read).await, Some(until), "a reading before the rest opens nothing");

  read.replace(SPARE, &[week(1.0)], now - 10).await.unwrap();

  assert_eq!(
    rest(&read).await,
    Some(until),
    "a later reading that finds a window full keeps it closed"
  );

  read.replace(SPARE, &[week(0.0)], now - 10).await.unwrap();

  assert_eq!(rest(&read).await, None, "a later reading short of full opens it");

  read.mark_unread("spare", now - 5).await.unwrap();

  assert_eq!(rest(&read).await, Some(until), "a reading before the unread mark opens nothing");

  read.lift_unread("spare").await.unwrap();
  write(format!("{until} refused {written}")).await;

  assert_eq!(rest(&read).await, Some(until), "a refused login's rest is lifted by no reading");

  write(until.to_string()).await;

  assert_eq!(
    rest(&read).await,
    Some(until),
    "a rest that names no writing moment is lifted by no reading"
  );
}

#[tokio::test]
async fn each_account_s_view_carries_its_own_headline_windows_and_an_endpoint_account_none() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let ground_home = tempfile::tempdir().unwrap();
  let ground = ground_on(db.clone(), ground_home.path());
  let windows = Keeping::new(db.clone(), vec![Arc::new(HalfHour)]);
  let window = |name: &str, used: f64| Window {
    name: name.into(),
    utilization: used,
    resets_at: None,
    duration_minutes: None,
    limit_name: None,
  };

  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at",
            "endpoint_url", "key_file")
         VALUES ('main', 'one', 1, 1, 'directory', '/logins/one', 0, NULL, NULL),
                ('spare', 'two', 2, 0, 'token', '/logins/two.token', 0, NULL, NULL),
                ('paid', 'three', 3, 1, 'endpoint', '/logins/paid', 0, 'https://endpoint.invalid', '/keys/paid')"#,
      vec![],
    )
    .await;
  windows
    .replace(
      Slot {
        mode: "claude-code",
        account: "main",
      },
      &[window("five_hour", 0.25), window("seven_day", 0.5)],
      100,
    )
    .await
    .unwrap();
  windows.replace(SPARE, &[window("seven_day", 0.75)], 100).await.unwrap();
  windows
    .replace(
      Slot {
        mode: "claude-code",
        account: "paid",
      },
      &[window("five_hour", 1.0)],
      100,
    )
    .await
    .unwrap();

  let views = views(Judging {
    ground: &ground,
    db,
    windows: &windows,
    data_root: Path::new("/nonexistent"),
  })
  .await
  .unwrap();
  let of = |id: &str| views.iter().find(|view| view["id"] == id).unwrap();

  assert_eq!(of("main")["session"]["utilization"], 0.25);
  assert_eq!(of("main")["session"]["seenAt"], 100);
  assert_eq!(of("main")["week"]["utilization"], 0.5);
  assert_eq!(
    of("spare")["session"],
    serde_json::Value::Null,
    "an account off still answers what it holds"
  );
  assert_eq!(of("spare")["week"]["utilization"], 0.75);
  assert_eq!(of("paid")["session"], serde_json::Value::Null, "an endpoint account holds no windows");
  assert_eq!(of("paid")["week"], serde_json::Value::Null);
}

// An account's reported windows are its answering login's alone: none read at or before its unread mark or
// its mark of waiting for a person, its own back once a reading follows, and none kept once its home is
// pointed elsewhere (docs/usage-windows.md, 「What reads the windows」).
#[tokio::test]
async fn an_account_reports_only_the_windows_of_the_login_answering_for_it() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let ground_home = tempfile::tempdir().unwrap();
  let ground = ground_on(db.clone(), ground_home.path());
  let now = now_ms() / 1000;
  let windows = Keeping::new(db.clone(), vec![Arc::new(HalfHour)]);
  let data = tempfile::tempdir().unwrap();
  let judging = Judging {
    ground: &ground,
    db,
    windows: &windows,
    data_root: data.path(),
  };
  let week = |used: f64| Window {
    name: "seven_day".into(),
    utilization: used,
    resets_at: Some(now + 86_400),
    duration_minutes: None,
    limit_name: None,
  };
  let reported = || async {
    views(judging)
      .await
      .unwrap()
      .into_iter()
      .map(|view| (view["id"].as_str().unwrap_or_default().to_owned(), view["week"]["utilization"].clone()))
      .collect::<Vec<_>>()
  };
  let slot = |account| Slot {
    mode: "claude-code",
    account,
  };

  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "needs_login_at")
         VALUES ('main', 'main', 1, 1, 'directory', '/logins/main', 0, NULL),
                ('sub', 'sub', 2, 1, 'directory', '/logins/sub', 0, $1)"#,
      vec![(now - 60).into()],
    )
    .await;
  windows.replace(slot("main"), &[week(0.97)], now - 120).await.unwrap();
  windows.replace(slot("sub"), &[week(0.2)], now - 120).await.unwrap();
  windows.mark_unread("main", now - 90).await.unwrap();

  assert_eq!(
    reported().await,
    vec![
      ("main".to_owned(), serde_json::Value::Null),
      ("sub".to_owned(), serde_json::Value::Null)
    ],
    "a token found expired and a login waiting for a person each hide what was read before"
  );

  let sub_account = accounts(db).await.unwrap().remove(1);
  let token = sub_account.node_token_file(data.path()).unwrap();

  std::fs::create_dir_all(token.parent().unwrap()).unwrap();
  std::fs::write(&token, "node-token").unwrap();

  let carried = views(judging).await.unwrap().remove(1);

  assert_eq!(
    (&carried["week"]["utilization"], &carried["week"]["seenAt"]),
    (&serde_json::json!(0.2), &serde_json::json!(now - 120)),
    "an account carrying on by its token shows what was read before the mark, with when"
  );
  std::fs::remove_file(token).unwrap();

  windows.replace(slot("main"), &[week(0.5)], now - 10).await.unwrap();
  windows.lift_unread("main").await.unwrap();

  assert_eq!(
    reported().await[0],
    ("main".to_owned(), serde_json::json!(0.5)),
    "its own reading comes back"
  );

  // Pointed at another home, the account keeps none of the windows the login before it was read with.
  let elsewhere = tempfile::tempdir().unwrap();

  agency_server::control::claude_account_changes::update(
    db,
    "main",
    None,
    Some(&agency_server::control::claude_account_changes::CredentialGiven {
      kind: None,
      path: Some(elsewhere.path().to_string_lossy().into_owned()),
      endpoint: None,
      key_file: None,
      models: None,
    }),
    None,
    agency_server::control::claude_account_changes::BasePromptGiven::Keep,
  )
  .await
  .unwrap();

  assert!(windows.read(slot("main")).await.unwrap().windows.is_empty());
  assert_eq!(windows.read(slot("sub")).await.unwrap().windows.len(), 1, "another account's stay");
}

#[test]
fn a_setting_reads_as_parseint_would() {
  assert_eq!(leading_integer("1790000000"), Some(1_790_000_000));
  assert_eq!(leading_integer(" 12abc"), Some(12));
  assert_eq!(leading_integer("-5"), Some(-5));
  assert_eq!(leading_integer("x1"), None);
}

#[test]
fn the_earliest_moment_under_an_expiring_name_answers_in_milliseconds() {
  let dir = tempfile::tempdir().unwrap();
  let account = Account {
    workspace: None,
    id: "a".into(),
    name: "a".into(),
    place: 1,
    enabled: true,
    credential: Credential::Directory {
      home: dir.path().into(),
    },
    needs_login_at: Some(1),
    owner_account: None,
    owner_unit: None,
    node: None,
    base_prompt: None,
    node_token_gone: None,
  };

  std::fs::write(
    dir.path().join(CREDENTIAL_FILE),
    r#"{"claudeAiOauth":{"expiresAt":1790000000000,"refreshToken":"r"},"other":{"tokenExpiry":1780000000},"small":{"expires":5}}"#,
  )
  .unwrap();

  assert_eq!(credential_expiry(&account), Some(1_780_000_000_000.0));
}

// The list tells a login as the account judgement holds it: a directory account whose CLI was never signed
// in here is `none`, never `standing`, and stands once its credentials file does (docs/cache-fallback.md,
// 「A login that is about to end」).
#[tokio::test]
async fn an_account_never_signed_in_here_is_listed_as_holding_no_login() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let ground_home = tempfile::tempdir().unwrap();
  let ground = ground_on(db.clone(), ground_home.path());
  let windows = Keeping::new(db.clone(), vec![Arc::new(HalfHour)]);
  let judging = Judging {
    ground: &ground,
    db,
    windows: &windows,
    data_root: Path::new("/nonexistent"),
  };
  let logins = tempfile::tempdir().unwrap();
  let home = logins.path().join("fresh");

  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at")
         VALUES ('fresh', 'fresh', 1, 1, 'directory', $1, 0)"#,
      vec![home.to_string_lossy().into_owned().into()],
    )
    .await;

  let view = || async { views(judging).await.unwrap().remove(0) };
  let never = view().await;

  assert_eq!(never["login"], "none", "a CLI never signed in holds no login");
  assert_eq!(never["loginCommand"], serde_json::Value::Null);

  signed_in(&home);

  let held = view().await;
  let path = home.to_string_lossy();

  assert_eq!(held["login"], "standing", "a credentials file that stands is a login");
  assert_eq!(
    held["loginCommand"],
    fill_marks(&CLAUDE_CODE.login.directory_command, &[("path", &path)])
  );
  assert_eq!(held["nodeToken"], serde_json::Value::Null);
  assert_eq!(
    held["nodeTokenCommand"],
    fill_marks(
      &CLAUDE_CODE.node_login.command,
      &[("deploy", &ground.roots.deploy.to_string_lossy()), ("name", "fresh")],
    )
  );
  assert_eq!(held["nodeTokenEndsAt"], serde_json::Value::Null);

  let data = tempfile::tempdir().unwrap();
  let tokens = data.path().join("env").join(&CLAUDE_CODE.node_login.token_dir);

  std::fs::create_dir_all(&tokens).unwrap();
  std::fs::write(tokens.join("fresh"), "token").unwrap();

  let carried = views(Judging {
    data_root: data.path(),
    ..judging
  })
  .await
  .unwrap()
  .remove(0);
  let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64;

  assert!(
    carried["nodeTokenEndsAt"].as_i64().unwrap() > now + 300 * 24 * 60 * 60,
    "a token just made stands for its year"
  );
}
