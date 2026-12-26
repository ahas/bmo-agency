//! The logins' watch: a moment written as JavaScript writes a number, and how an account's token
//! for the work nodes stands where it is told.

use agency_server::control::claude_accounts::{Account, Credential};
use agency_server::keepalive::logins::{
  AccountLoginNotice, NodeToken, mark_node_token_gone, moment_text, node_token_lead, node_token_standing,
  tell, tell_node_token,
};
use agency_server::now_ms;
use policy::providers::claude_code::CLAUDE_CODE;

use crate::support::grounds::ground_on;
use crate::support::scratch::Scratch;

fn account() -> Account {
  Account {
    workspace: None,
    id: "spare".into(),
    name: "spare login".into(),
    place: 1,
    enabled: true,
    credential: Credential::Directory {
      home: "/logins/spare".into(),
    },
    needs_login_at: None,
    owner_account: None,
    owner_unit: None,
    node: None,
    base_prompt: None,
    node_token_gone: None,
  }
}

#[test]
fn a_moment_is_written_as_the_typescript_side_writes_a_number() {
  assert_eq!(moment_text(1_712_345_678_901.0), "1712345678901");
  assert_eq!(moment_text(1_712_345_678_901.125), "1712345678901.125");
}

// A token's year is told as each lead before its end is crossed, the nearest lead standing for those it
// passed at once, and not before the furthest.
#[test]
fn a_token_s_year_is_told_at_each_lead_before_its_end() {
  let day = 24.0 * 3_600_000.0;
  let leads = &CLAUDE_CODE.node_login.notice_ahead_days;
  let furthest = *leads.iter().max().unwrap() as f64;
  let nearest = *leads.iter().min().unwrap();

  assert!(furthest >= 30.0, "a token is warned a month ahead at least");
  assert_eq!(node_token_lead((furthest + 1.0) * day), None);
  assert_eq!(node_token_lead(furthest * day), Some(furthest as i64));
  assert_eq!(node_token_lead(0.5 * day), Some(nearest));
  assert_eq!(node_token_lead(-day), Some(nearest));
}

// What the account's view and the watch's telling both read: a token never made or no longer answering where it
// is marked so, one inside a lead before its year's end, and nothing otherwise.
#[tokio::test]
async fn a_token_for_the_nodes_stands_missing_ending_gone_or_as_nothing_to_tell() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(db.clone(), home.path());
  let data = &ground.roots.data;
  let account = account();
  let day = 24 * 3_600_000_i64;
  let standing = |now: i64| {
    let account = &account;

    async move { node_token_standing(db, account, data, now).await.unwrap() }
  };

  assert_eq!(standing(0).await, None, "a token nobody found missing is nothing to tell of");

  mark_node_token_gone(db, &account, data).await.unwrap();

  let missing = standing(0).await.unwrap();

  assert_eq!((missing.stands, missing.end), (NodeToken::Missing, None));

  let file = account.node_token_file(data).unwrap();

  std::fs::create_dir_all(file.parent().unwrap()).unwrap();
  std::fs::write(&file, "token\n").unwrap();

  let written = account.node_token_written(data).unwrap() as i64;
  let end = account.node_token_end(data).unwrap();

  assert_eq!(standing(written).await, None, "a token made since stands clear of the mark");

  let ending = standing(end as i64 - day).await.unwrap();

  assert_eq!((ending.stands, ending.end), (NodeToken::Ending, Some(end)));

  let mut told = ground.events.subscribe::<AccountLoginNotice>();

  tell_node_token(db, &ground.events, &account, &ground.roots, end as i64 - day)
    .await
    .unwrap();

  assert_eq!(
    told.ready().map(|event| (event.name, event.stands)),
    Some((account.name.clone(), "ending"))
  );

  mark_node_token_gone(db, &account, data).await.unwrap();

  let gone = standing(written).await.unwrap();

  assert_eq!((gone.stands, gone.end), (NodeToken::Gone, Some(end)));
}

// A login ended or ending asks nobody to sign in while a token for the work nodes stands behind it, and is told as
// ever where none does or the one held is marked gone.
#[tokio::test]
async fn a_login_a_token_backs_is_not_told_as_ending_or_ended() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(db.clone(), home.path());
  let data = &ground.roots.data;
  let now = now_ms();
  let account = Account {
    credential: Credential::Directory {
      home: home.path().to_path_buf(),
    },
    ..account()
  };
  let ends = |end: i64| {
    let held = format!(r#"{{"claudeAiOauth":{{"expiresAt":{end}}}}}"#);

    std::fs::write(home.path().join(".credentials.json"), held).unwrap();
  };
  let token = account.node_token_file(data).unwrap();
  let mut told = ground.events.subscribe::<AccountLoginNotice>();

  std::fs::create_dir_all(token.parent().unwrap()).unwrap();

  for (end, stands) in [(now - 1_000, "gone"), (now + 3_600_000, "ending")] {
    ends(end);
    std::fs::write(&token, "token").unwrap();
    tell(db, &ground.events, &account, data, now).await.unwrap();
    assert_eq!(told.ready().map(|event| event.stands), None, "{stands}, a token behind it");

    let marked = Account {
      node_token_gone: Some(account.node_token_stamp(data)),
      ..account.clone()
    };

    tell(db, &ground.events, &marked, data, now).await.unwrap();
    assert_eq!(told.ready().map(|event| event.stands), Some(stands), "its token marked gone");

    std::fs::remove_file(&token).unwrap();
    ends(end + 1);
    tell(db, &ground.events, &account, data, now).await.unwrap();
    assert_eq!(told.ready().map(|event| event.stands), Some(stands), "no token");
  }
}

// A program that stood past its bound marks its login waiting for its person only where its screen asks for a login
// (docs/supply.md, 「Signing a person's login in」): a folder trust check or any other question leaves it standing.
#[test]
fn only_a_screen_asking_for_a_login_marks_the_login_gone() {
  use agency_server::keepalive::logins::asks_for_login;

  assert!(asks_for_login("Invalid API key · Please run /login"));
  assert!(asks_for_login("Select login method:\n  1. Claude account with subscription"));
  assert!(!asks_for_login(
    " Accessing workspace:\n\n /work/account/folder\n\n ❯ No, exit\n   Yes, I trust this folder\n"
  ));
  assert!(!asks_for_login(""));
}
