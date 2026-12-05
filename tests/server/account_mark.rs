//! A supervisor of an account keeps its prompt apart (docs/agent-ownership.md, 「What the supervisor's row
//! carries」): its system prompt is led by a mark made from its account alone, another account's by another mark,
//! and a supervisor filed under no account carries none. Its program holds the account it acts for, which the prompt
//! never does.

use crate::support::scratch::Scratch;
use agency_server::supervisors::{
  ACCOUNT_VARIABLE, DEPLOYMENT_RUN_VARIABLE, UNIT_VARIABLE, account_led, account_mark, own_variables,
};

async fn supervisor(scratch: &Scratch, name: &str, account: Option<i64>) {
  scratch
    .run(
      r#"INSERT INTO "supervisors" ("name", "session_scope", "turn_shape", "owner_account", "created_at", "updated_at")
         VALUES ($1, 'room', 'pieces', $2, 0, 0)"#,
      vec![name.into(), account.into()],
    )
    .await;
}

#[tokio::test]
async fn an_accounts_supervisor_leads_its_prompt_with_its_accounts_mark_alone() {
  let scratch = Scratch::new().await;

  supervisor(&scratch, "agent-a", Some(7)).await;
  supervisor(&scratch, "agent-b", Some(8)).await;
  supervisor(&scratch, "agent-c", None).await;

  let led = account_led(scratch.db(), "agent-a", "the prompt".to_owned()).await;

  assert_eq!(led, format!("{}\nthe prompt", account_mark(7)));
  assert!(!account_mark(7).contains("account"), "the mark says nothing of the account: {led}");
  assert_ne!(
    account_led(scratch.db(), "agent-b", "the prompt".to_owned()).await.lines().next(),
    led.lines().next()
  );
  assert_eq!(account_led(scratch.db(), "agent-c", "the prompt".to_owned()).await, "the prompt");
  assert_eq!(account_led(scratch.db(), "nobody", "the prompt".to_owned()).await, "the prompt");
}

// A supervisor of an account's program holds the account's user id, which what it writes names and what it reads is
// held to, and nothing more where the account is the administrator's, marked as the deployment's own run where the
// supervisor serves the platform (docs/supervisors.md, 「Serving the platform」); one filed under a unit
// holds that unit and no account; one filed under neither is refused, whatever administrator the store records, and
// a name the store holds no supervisor under holds nothing.
#[tokio::test]
async fn a_supervisors_program_holds_the_account_it_acts_for() {
  let scratch = Scratch::new().await;

  supervisor(&scratch, "agent-a", Some(7)).await;
  supervisor(&scratch, "agent-c", None).await;
  supervisor(&scratch, "agent-u", None).await;
  scratch
    .run(r#"UPDATE "supervisors" SET "owner_unit" = 3 WHERE "name" = 'agent-u'"#, vec![])
    .await;

  assert_eq!(
    own_variables(scratch.db(), "agent-a").await.unwrap(),
    vec![(ACCOUNT_VARIABLE.to_owned(), "7".to_owned())]
  );

  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ($1, '7')
         ON CONFLICT ("key") DO UPDATE SET "value" = EXCLUDED."value""#,
      vec![store::settings::ADMINISTRATOR.into()],
    )
    .await;

  assert_eq!(
    own_variables(scratch.db(), "agent-a").await.unwrap(),
    vec![(ACCOUNT_VARIABLE.to_owned(), "7".to_owned())]
  );

  scratch
    .run(r#"UPDATE "supervisors" SET "serves_platform" = 1 WHERE "name" = 'agent-a'"#, vec![])
    .await;

  assert_eq!(
    own_variables(scratch.db(), "agent-a").await.unwrap(),
    vec![
      (ACCOUNT_VARIABLE.to_owned(), "7".to_owned()),
      (DEPLOYMENT_RUN_VARIABLE.to_owned(), "1".to_owned())
    ]
  );
  assert_eq!(
    own_variables(scratch.db(), "agent-u").await.unwrap(),
    vec![(UNIT_VARIABLE.to_owned(), "3".to_owned())]
  );
  assert_eq!(own_variables(scratch.db(), "agent-c").await.unwrap_err().code, "no-owner");
  assert!(own_variables(scratch.db(), "nobody").await.unwrap().is_empty());
}
