//! A job's calls on a paid key as the verb permits them (docs/paid-calls.md): only the account's own paid models
//! are asked for, a job opens nothing of its own, no key exists before the grant, and a closed permit holds none.

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use agency_server::call_keys::digest;
use agency_server::paid_calls::keys;
use agency_server::places::Ground;
use agency_server::verbs::paid_calls::{Caller, PaidCallsAsked, paid_calls};
use agency_server::verbs::{Answer, VerbError};
use harness_machine::members;

use crate::support::grounds::ground_on;
use crate::support::scratch::Scratch;

const NOW: i64 = 1_000_000;

const MEMBERS: &str = r#"[
  {"name": "paid-mine", "provider": "deepseek", "model": "deepseek-chat", "key_file": "mine.key", "account": 7, "road": "deepseek"},
  {"name": "paid-other", "provider": "anthropic", "model": "claude-x", "key_file": "other.key", "account": 8},
  {"name": "paid-platform", "provider": "anthropic", "model": "claude-y", "key_file": "platform.key"},
  {"name": "free-mine", "provider": "openrouter", "model": "some/model:free", "key_file": "mine.key", "account": 7}
]"#;

// A job of the run `job-run` for account 7's agent, and the members the gateway serves.
async fn standing(scratch: &Scratch, home: &Path) -> Ground {
  let data = home.join("data");

  std::fs::create_dir_all(data.join("llm-gateway")).unwrap();
  std::fs::write(data.join("llm-gateway/members.json"), MEMBERS).unwrap();
  scratch
    .run(
      r#"INSERT INTO "role_agents" ("name", "role", "owner_account") VALUES ('seven', 'worker', 7)"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "jobs" ("item_id", "lease_id", "holder_name", "assignment_id", "worker_name", "state",
           "started_at", "prompt", "run_name", "item_agent")
         VALUES (41, 1, 'h', 1, 'w', 'running', 1, 'p', 'job-run', 'seven')"#,
      vec![],
    )
    .await;

  ground_on(scratch.db().clone(), home)
}

fn job() -> Caller {
  Caller::Job("job-run".into())
}

fn asking(model: &str) -> PaidCallsAsked {
  PaidCallsAsked {
    ask: true,
    model: Some(model.into()),
    calls: Some(2),
    purpose: Some("measure the user's prompt".into()),
    ..Default::default()
  }
}

fn granting(permit: i64) -> PaidCallsAsked {
  PaidCallsAsked {
    grant: Some(permit),
    ..Default::default()
  }
}

async fn run(ground: &Ground, caller: &Caller, asked: &PaidCallsAsked) -> Result<Answer, VerbError> {
  paid_calls(ground, caller, asked, NOW).await
}

fn key(home: &Path) -> std::path::PathBuf {
  home.join("data/env/llm-gateway-permits/1.key")
}

#[tokio::test]
async fn only_the_account_s_own_paid_models_are_asked_for() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = standing(&scratch, home.path()).await;

  let Err(VerbError::Refused(said)) = run(&ground, &job(), &asking("claude-unserved")).await else {
    panic!("a model the gateway does not serve is asked for");
  };

  assert!(said.contains("bmo job ask --item 41 "), "{said}");

  for model in ["paid-other", "paid-platform", "free-mine"] {
    assert!(run(&ground, &job(), &asking(model)).await.is_err(), "{model}");
  }

  for asked in [
    PaidCallsAsked {
      calls: None,
      ..asking("paid-mine")
    },
    PaidCallsAsked {
      calls: Some(0),
      ..asking("paid-mine")
    },
    PaidCallsAsked {
      usd: Some(f64::NAN),
      ..asking("paid-mine")
    },
  ] {
    assert!(run(&ground, &job(), &asked).await.is_err(), "{asked:?}");
  }

  assert!(run(&ground, &Caller::Outside, &asking("paid-mine")).await.is_err());
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "paid_call_permits""#, vec![]).await, 0);

  // A member of a road on a key of the account's own is the account's, on another's key is not.
  scratch
    .run(
      r#"INSERT INTO "personal_supply" ("id", "owner_account", "road", "secret", "place", "added_at")
         OVERRIDING SYSTEM VALUE VALUES (5, 7, 'deepseek', 'key', 1, 0)"#,
      vec![],
    )
    .await;
  assert!(run(&ground, &job(), &asking("paid-mine@u8")).await.is_err());

  for model in ["paid-mine@k5", "paid-mine@u7"] {
    run(&ground, &job(), &asking(model)).await.unwrap();
  }
}

#[tokio::test]
async fn the_question_the_job_is_handed_reads_as_one_a_job_may_ask() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = standing(&scratch, home.path()).await;

  let answer = run(&ground, &job(), &asking("paid-mine")).await.unwrap();
  let words = shlex::split(&answer.lines[1]).unwrap();
  let after = |flag: &str| {
    words
      .windows(2)
      .filter(|pair| pair[0] == flag)
      .map(|pair| pair[1].clone())
      .collect::<Vec<_>>()
  };

  assert_eq!(words[..3], ["bmo", "job", "ask"]);
  assert_eq!(after("--item"), ["41"]);
  assert_eq!(after("--recommend"), ["2"]);

  let question = &after("--question")[0];

  assert!(
    question.contains("env/mine.key") && question.contains("measure the user's prompt"),
    "{question}"
  );
  // bmo-job's bounds on a question and its options.
  assert!(question.chars().count() <= 500 && question.lines().count() <= 5, "{question}");
  assert!(after("--option").iter().all(|option| option.chars().count() <= 160));
}

#[tokio::test]
async fn a_key_exists_only_once_granted_outside_the_job_and_goes_with_the_close() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = standing(&scratch, home.path()).await;

  let list = PaidCallsAsked {
    list: true,
    ..Default::default()
  };
  let listed = async |caller: Caller| run(&ground, &caller, &list).await.unwrap().lines.join("\n");

  run(&ground, &job(), &asking("paid-mine")).await.unwrap();
  assert!(run(&ground, &job(), &granting(1)).await.is_err());
  assert!(!key(home.path()).exists());
  assert!(listed(job()).await.contains("bmo paid-calls --grant 1"));
  assert!(!listed(Caller::Job("another".into())).await.contains("paid-mine"));

  let granted = run(&ground, &Caller::Outside, &granting(1)).await.unwrap();
  let value = std::fs::read_to_string(key(home.path())).unwrap();

  assert_eq!(std::fs::metadata(key(home.path())).unwrap().permissions().mode() & 0o777, 0o600);
  assert!(!granted.lines.join("\n").contains(value.trim()));
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "paid_call_permits" WHERE "key_hash" = $1"#,
        vec![digest(&value).into()]
      )
      .await,
    1
  );
  assert!(run(&ground, &Caller::Outside, &granting(1)).await.is_err(), "granted once");
  assert_eq!(std::fs::read_to_string(key(home.path())).unwrap(), value);

  scratch
    .run(
      r#"INSERT INTO "paid_calls" ("permit", "sent_at", "cost_at", "cost_micros") VALUES (1, 1, 2, 1500), (1, 1, 2, NULL)"#,
      vec![],
    )
    .await;

  let spent = listed(Caller::Outside).await;

  assert!(
    spent.contains("spent")
      && spent.contains("2 of at most 2 calls")
      && spent.contains("USD 0.0015 (1 of unknown price)"),
    "{spent}"
  );
  assert!(!spent.contains(value.trim()));

  let close = PaidCallsAsked {
    close: Some(1),
    ..Default::default()
  };

  assert!(run(&ground, &Caller::Job("another".into()), &close).await.is_err());
  assert!(key(home.path()).exists());
  run(&ground, &job(), &close).await.unwrap();
  assert!(!key(home.path()).exists());
  assert!(
    run(&ground, &Caller::Outside, &granting(1)).await.is_err(),
    "a closed permit stays closed"
  );
}

#[tokio::test]
async fn every_paid_key_the_store_and_the_members_name_is_known_by_its_file_under_env() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  standing(&scratch, home.path()).await;
  scratch
    .run(
      r#"INSERT INTO "claude_accounts" ("id", "name", "place", "credential_kind", "credential_path", "key_file",
           "added_at")
         VALUES ('keyed', 'keyed', 1, 'api-key', '/tmp/home', $1, 1)"#,
      vec![data.join("env/account.key").to_string_lossy().into_owned().into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "personal_supply" ("owner_account", "road", "secret", "place", "enabled", "added_at")
         VALUES (7, 'deepseek', 'own.key', 1, false, 1)"#,
      vec![],
    )
    .await;

  let members = members::read(&members::path(&data)).unwrap();
  let known: Vec<(String, Vec<String>)> = keys(Some(scratch.db()), &members, &data)
    .await
    .into_iter()
    .map(|key| (key.file, key.models))
    .collect();
  let held =
    |file: &str, models: &[&str]| (file.to_owned(), models.iter().map(|&one| one.to_owned()).collect());

  assert_eq!(
    known,
    [
      held("account.key", &[]),
      held("mine.key", &["paid-mine"]),
      held("other.key", &["paid-other"]),
      held("platform.key", &["paid-platform"]),
      held("users/7/own.key", &["paid-mine"]),
    ]
  );
}
