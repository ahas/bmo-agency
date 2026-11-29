//! An agent is shown by its label, apart from the key every reference names it by (docs/role-agents.md, 「What
//! an agent row holds」): no two agents of one owner are shown alike, case aside, while another owner's agent
//! may be shown by the same name.

use agency_server::role_agents::{self, RoleAgent};

use crate::support::scratch::Scratch;

fn agent(name: &str, label: Option<&str>, owner_account: Option<i64>) -> RoleAgent {
  RoleAgent {
    name: name.to_owned(),
    label: label.map(str::to_owned),
    role: "coder".to_owned(),
    owner_account,
    owner_unit: None,
    home_node: None,
    provider: None,
    model: None,
    effort: None,
    thinking: None,
    answer_tokens: None,
    advisor: None,
    enabled: true,
    keeps_cache: false,
    sessions: Default::default(),
    fold_ratio: None,
    prompt: None,
    bundles: None,
    skills: None,
    added_at: 0,
    follows_asker: None,
    fallbacks: Vec::new(),
  }
}

#[tokio::test]
async fn no_two_agents_of_one_owner_are_shown_alike() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
           "line", "provider_order", "fold_ratio")
         VALUES ('coder', 'Coder', '[]', 1, 0, 1, 1, 'worker', '[]', 0.5)"#,
      vec![],
    )
    .await;
  role_agents::write(db, &agent("coder-01", Some("BL/Q38FN"), None)).await.unwrap();
  role_agents::write(db, &agent("coder-02", None, None)).await.unwrap();

  let read = role_agents::named(db, "coder-01").await.unwrap().unwrap();

  assert_eq!(read.label.as_deref(), Some("BL/Q38FN"), "a label keeps a slash");
  assert_eq!(read.shown(), "BL/Q38FN");

  let twin = |name: &str, label: Option<&str>, owner: Option<i64>| {
    let asked = agent(name, label, owner);

    async move { role_agents::shown_twin(db, &asked).await.unwrap().map(|twin| twin.name) }
  };

  assert_eq!(
    twin("coder-03", Some("bl/q38fn"), None).await.as_deref(),
    Some("coder-01"),
    "case aside"
  );
  assert_eq!(
    twin("coder-03", Some("coder-02"), None).await.as_deref(),
    Some("coder-02"),
    "another's key"
  );
  assert_eq!(
    twin("bl/q38fn", Some("Other"), None).await.as_deref(),
    Some("coder-01"),
    "a key another is shown by, case aside"
  );
  assert_eq!(twin("coder-01", Some("BL/Q38FN"), None).await, None, "its own name is its own");
  assert_eq!(twin("coder-03", Some("BL/Q38FN"), Some(7)).await, None, "another owner's agent");
}
