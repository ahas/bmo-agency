//! What an item's `role`, `agent`, `model` and `ordered-by` labels may name, published to the job service
//! (docs/agent-control.md, 「A label agency does not hold is refused as it is set」): every role, every agent
//! switched on or off, every model an agent's road names by its name and as `<provider>/<model>`, and `auto`
//! under each, and every supervisor's name under `ordered-by`; each key put where it differs from what was last published, and nothing put where none does.

use std::sync::Arc;
use std::time::Duration;

use agency_server::control::{Front, router};
use agency_server::job_listener::AgentsChanged;
use agency_server::label_values::{publish, values};
use agency_server::queue::orderer::JobService;
use agency_server::role_agents::RoleAgent;
use serde_json::{Value, json};

use crate::support::agents::role_agent;
use crate::support::grounds::{ground_on, standalone};
use crate::support::peers::stand;
use crate::support::requests::{delete, post};
use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;

fn agent(name: &str, role: &str, road: Option<(&str, &str)>, enabled: bool) -> RoleAgent {
  RoleAgent {
    provider: road.map(|(provider, _)| provider.to_owned()),
    model: road.map(|(_, model)| model.to_owned()),
    enabled,
    ..role_agent(name, role)
  }
}

fn seats() -> usize {
  policy::job_review::JOB_REVIEW
    .pipeline
    .node
    .iter()
    .filter(|node| node.holds_seat())
    .count()
}

#[test]
fn a_label_may_name_every_role_every_agent_on_or_off_every_model_a_road_names_and_auto() {
  let roles = ["worker".to_owned(), "coder".to_owned()];
  let agents = [
    agent("coder-a", "coder", Some(("claude-code", "opus")), true),
    agent("coder-b", "coder", Some(("codex", "gpt")), false),
    agent("worker-01", "worker", None, true),
  ];
  let held = values(&roles, &agents, &["supervisor-a".to_owned()]);

  assert_eq!(held["ordered-by"], ["supervisor-a"], "a supervisor's name alone, and no `auto`");

  assert_eq!(held["role"], ["auto", "coder", "worker"]);
  assert_eq!(held["agent"], ["auto", "coder-a", "coder-b", "worker-01"], "switched off as much as on");
  assert_eq!(
    held["model"],
    ["auto", "claude-code/opus", "codex/gpt", "gpt", "opus"],
    "by name and by provider, a road that names none adding nothing"
  );
  // Every stage names its own agent and model under the label its key names.
  for stage in policy::job_review::JOB_REVIEW.pipeline.node.iter().filter(|node| node.holds_seat()) {
    assert_eq!(
      held[&agency_server::repositories::stage_agent_label(&stage.key)],
      held["agent"],
      "stage {} names the agents `agent` names",
      stage.key
    );
    assert_eq!(
      held[&agency_server::repositories::stage_model_label(&stage.key)],
      held["model"],
      "stage {} names the models `model` names",
      stage.key
    );
  }
  assert_eq!(held.len(), 4 + 2 * seats());
}

#[tokio::test]
async fn each_key_is_put_to_the_job_service_once_and_again_only_where_it_changed() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let (peers, vars) = stand().await;
  let service = JobService::of(&vars).unwrap();

  supervisor(db, "supervisor-a", &[]).await;
  publish(db, &service).await.unwrap();

  let held = values(
    &agency_server::agent_roles::names(db).await.unwrap(),
    &agency_server::role_agents::every(db).await.unwrap(),
    &["supervisor-a".to_owned()],
  );
  let put = peers.lock().unwrap().label_values();
  let expected: Vec<(String, Value)> =
    held.iter().map(|(key, values)| (key.clone(), json!(values))).collect();

  assert_eq!(put, expected, "each key put with the store's values");

  publish(db, &service).await.unwrap();
  assert_eq!(peers.lock().unwrap().label_values().len(), held.len(), "nothing changed, nothing put");

  // An agent added: the agent keys alone are put again, every stage's among them.
  scratch
    .run(r#"INSERT INTO "role_agents" ("name", "role") VALUES ('extra-01', 'worker')"#, vec![])
    .await;
  publish(db, &service).await.unwrap();

  let put = peers.lock().unwrap().label_values();
  let added = &put[held.len()..];

  assert_eq!(added.len(), 1 + seats(), "the agent keys alone are put again: {put:?}");

  for (key, values) in added {
    assert!(key == "agent" || key.starts_with("agent-"), "`{key}` is no agent key: {put:?}");
    assert!(
      values.as_array().unwrap().contains(&json!("extra-01")),
      "`{key}` names the agent added: {put:?}"
    );
  }

  // A supervisor added: the orderers' key alone is put again.
  let before = put.len();

  supervisor(db, "supervisor-b", &[]).await;
  publish(db, &service).await.unwrap();

  let put = peers.lock().unwrap().label_values();

  assert_eq!(put[before..], [("ordered-by".to_owned(), json!(["supervisor-a", "supervisor-b"]))]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisor_registered_or_ended_has_the_names_published_at_once() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  standalone(&home.path().join("data"));

  let ground = ground_on(scratch.db().clone(), home.path());
  let (told, mut changes) = tokio::sync::mpsc::unbounded_channel();

  ground.hooks.register::<AgentsChanged, _, _>(move |()| {
    let told = told.clone();

    async move {
      let _ = told.send(());
    }
  });

  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new("secret".to_owned(), Arc::new(ground)).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let added = json!({ "name": "supervisor-a", "label": "Supervisor A", "provider": "claude-code",
                      "model": "m", "ownerAccount": 7 });
  let (status, registered) = post(port, "secret", "/supervisors", added).await;

  assert_eq!(status, 201, "{registered}");
  tokio::time::timeout(Duration::from_secs(30), changes.recv()).await.unwrap();

  let (status, ended) = delete(port, "secret", "/supervisors/supervisor-a").await;

  assert_eq!(status, 204, "{ended}");
  tokio::time::timeout(Duration::from_secs(30), changes.recv()).await.unwrap();
}
