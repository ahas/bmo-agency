//! A supervisor and a repository of one name are two places (docs/agents.md, 「Two axes」; docs/agent-control.md,
//! 「A place's key」): each lookup answers its own kind alone, each keeps its places under its own key, a
//! repository's name is taken only by another repository's, a checkout's home takes over no workspace the
//! supervisor's name marks, and the records a supervisor's own readings take leave the checkout's out.

use agency_server::control::supervisor_reset::rows::runs_of;
use agency_server::places::{AgentRow, checkout_key, checkout_of_key};
use agency_server::queue::workers::taken_names;
use agency_server::run_ledger;
use agency_server::run_ledger::Opening;
use agency_server::run_log::lines::Line;
use agency_server::run_log::{AgentKind, RunLog, Target};
use herdr::{Herdr, Snapshot, Workspace};
use serde_json::json;

use crate::support::grounds::ground_on;
use crate::support::rows;
use crate::support::scratch::Scratch;

// A workspace carrying an agent's token, of the data root a home names where it names one.
fn workspace(id: &str, token: &str, data: Option<&str>) -> Workspace {
  let tokens = match data {
    None => json!({ "agent": token }),
    Some(data) => json!({ "agent": token, "data": data }),
  };

  Workspace {
    workspace_id: Some(id.to_owned()),
    number: Some(1),
    label: Some(id.to_owned()),
    tokens: tokens.as_object().cloned(),
  }
}

#[tokio::test]
async fn a_supervisor_and_a_checkout_of_one_name_are_two_places_each_under_its_own_key() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let path = home.path().to_string_lossy().into_owned();

  rows::supervisor(db, "same", &[]).await;
  rows::supervisor(db, "only-supervisor", &[]).await;
  rows::repository(db, "same", &path, &[]).await;
  rows::repository(db, "only-repository", &path, &[]).await;

  let supervisor = AgentRow::supervisor_named(db, "same").await.unwrap().unwrap();
  let checkout = AgentRow::checkout_named(db, "same").await.unwrap().unwrap();

  assert!(!supervisor.is_checkout() && checkout.is_checkout());
  assert_eq!((supervisor.key(), checkout.key()), ("same".to_owned(), checkout_key("same")));
  assert_eq!(checkout_of_key(&checkout.key()), Some("same"));
  assert_eq!(checkout_of_key("same"), None, "a supervisor's key names no checkout");
  assert!(AgentRow::checkout_named(db, "only-supervisor").await.unwrap().is_none());
  assert!(AgentRow::supervisor_named(db, "only-repository").await.unwrap().is_none());

  let taken = taken_names(db).await.unwrap();

  assert!(taken.contains(&"same".to_owned()) && taken.contains(&"only-repository".to_owned()));
  assert!(
    !taken.contains(&"only-supervisor".to_owned()),
    "a supervisor's name takes no repository's"
  );

  // A checkout's home stands under its key; it takes over a workspace its bare name marks only where no
  // supervisor holds that name.
  let mut ground = ground_on(db.clone(), home.path());

  ground.herdr = Some(Herdr::there(home.path().join("herdr.sock")));

  let shared = ground.checkout_home("same").await.unwrap().unwrap();
  let own = ground.checkout_home("only-repository").await.unwrap().unwrap();
  let data = shared.data.as_deref();
  let seen = Snapshot {
    workspaces: vec![
      workspace("supervisor's", "same", data),
      workspace("bare", "only-repository", data),
      workspace("keyed", &checkout_key("same"), data),
    ],
    panes: vec![],
  };

  assert_eq!(shared.agent, checkout_key("same"));
  assert_eq!((shared.adopts.as_deref(), own.adopts.as_deref()), (None, Some("only-repository")));
  assert_eq!(shared.candidates(&seen), ["keyed"]);
  assert_eq!(own.candidates(&seen), ["bare"]);
}

#[tokio::test]
async fn a_supervisors_own_records_leave_a_checkout_of_its_name_out() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  rows::supervisor(db, "same", &[("owner_account", 7i64.into())]).await;

  let opening = |kind| Opening {
    agent: "same".into(),
    kind,
    chat_id: None,
    work_unit: "unit".into(),
    depth: 0,
    cap_ms: None,
    started_at: 1,
    started_by: None,
    search_id: None,
    round: None,
    message_id: None,
    title: None,
    stage: None,
    carried: false,
  };
  let owner = |id: i64| {
    let db = db.clone();
    async move {
      let row = store::one(&db, r#"SELECT "owner_account" FROM "runs" WHERE "id" = $1"#, vec![id.into()])
        .await
        .unwrap()
        .unwrap();

      row.try_get::<Option<i64>>("", "owner_account").unwrap()
    }
  };
  let supervisors = run_ledger::open(db, &opening(AgentKind::Supervisor)).await.unwrap();
  let checkouts = run_ledger::open(db, &opening(AgentKind::Checkout)).await.unwrap();

  assert_eq!(owner(supervisors).await, Some(7));
  assert_eq!(owner(checkouts).await, None, "a checkout's run stands under no supervisor's owner");

  for (kind, run) in [(AgentKind::Supervisor, "supervisor-run"), (AgentKind::Checkout, "checkout-run")] {
    RunLog::new(Target {
      agent: "same".into(),
      kind,
      run: run.into(),
      chat_id: None,
      job_id: None,
    })
    .write(db, Line::note("a line"))
    .await
    .unwrap();
  }

  assert_eq!(runs_of(db, "same").await.unwrap(), ["supervisor-run"]);
}
