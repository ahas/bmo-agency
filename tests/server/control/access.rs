//! Who may read or change agent management (docs/api.md, 「Who a caller acts for」): a member's five kinds of
//! route asked with the console's permission for the section of each, read and write apart, and the agent list
//! read under any of the five; the administrator and a caller carrying no key unchecked; and a permission that
//! could not be read refused, never guessed. A member's write reaches the rows of their own account alone, the
//! roles none, and work stands only on a repository of its holder's side. The administrator is the account the
//! store records as the administrator's, never a key the `Owner-Role` header calls one: that account reaches its
//! own rows and the platform's, and another account's no more than a member does.

use std::sync::{Arc, Mutex};

use agency_server::control::{Front, router};
use agency_server::places::Ground;
use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::seeded;
use crate::support::scratch::Scratch;

const TOKEN: &str = "secret";

/// One section a stub grants: its name, its read and its write.
type Grant = (&'static str, bool, bool);

#[derive(Clone)]
struct Stub {
  grants: Arc<Mutex<Vec<Grant>>>,
  status: StatusCode,
  asked: Arc<Mutex<usize>>,
}

async fn sections(
  State(stub): State<Stub>,
  Path(user): Path<String>,
  headers: HeaderMap,
) -> (StatusCode, Json<Value>) {
  *stub.asked.lock().unwrap() += 1;

  assert_eq!(headers.get("owner-key").unwrap(), user.as_str());
  assert_eq!(headers.get("owner-role").unwrap(), "member");
  assert_eq!(headers.get("authorization").unwrap(), format!("Bearer {TOKEN}").as_str());

  // The retired `agents` section stands granted beside every answer, so a gate still reading it passes a call
  // the tests expect refused.
  let rows = [("live", true, true), ("agents", true, true)]
    .into_iter()
    .chain(stub.grants.lock().unwrap().iter().copied())
    .map(|(section, read, write)| json!({ "section": section, "read": read, "write": write }))
    .collect::<Vec<_>>();

  (stub.status, Json(json!({ "sections": rows })))
}

/// What a test holds of its account service: the sections it grants, which the test may change between calls,
/// and how often it was asked.
struct Granting {
  grants: Arc<Mutex<Vec<Grant>>>,
  asked: Arc<Mutex<usize>>,
}

impl Granting {
  fn asked(&self) -> usize {
    *self.asked.lock().unwrap()
  }
}

// The account service on a loopback port of its own, answering one user's sections as the test says.
async fn account_service(grants: &[Grant], status: StatusCode) -> (String, Granting) {
  let granting = Granting {
    grants: Arc::new(Mutex::new(grants.to_vec())),
    asked: Arc::new(Mutex::new(0)),
  };
  let state = Stub {
    grants: granting.grants.clone(),
    status,
    asked: granting.asked.clone(),
  };
  let app = Router::new().route("/users/{user}/sections", get(sections)).with_state(state);
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (format!("http://127.0.0.1:{port}"), granting)
}

// A ground seeded as the deployment seeds it, with the account service named in the data root's env file.
async fn ground(scratch: &Scratch, home: &std::path::Path, address: &str) -> Arc<Ground> {
  let served = seeded(scratch.db(), home).await;
  let env = home.join("data/env");

  std::fs::create_dir_all(&env).unwrap();
  std::fs::write(env.join("web.env"), format!("WEB_ADDRESS={address}\nWEB_TOKEN={TOKEN}\n")).unwrap();

  Arc::new(served)
}

async fn front(ground: Arc<Ground>) -> u16 {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  port
}

async fn call(
  port: u16,
  method: reqwest::Method,
  path: &str,
  key: Option<&str>,
  role: Option<&str>,
) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(TOKEN);

  if let Some(key) = key {
    request = request.header("Owner-Key", key);
  }

  if let Some(role) = role {
    request = request.header("Owner-Role", role);
  }

  let answer = request.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

// The front on a fresh ground whose account service grants a member what the test says.
async fn granted(scratch: &Scratch, home: &std::path::Path, grants: &[Grant]) -> (u16, Granting) {
  let (address, granting) = account_service(grants, StatusCode::OK).await;

  (front(ground(scratch, home, &address).await).await, granting)
}

async fn member(port: u16, method: reqwest::Method, path: &str) -> (u16, Value) {
  call(port, method, path, Some("7"), Some("member")).await
}

// The store names `account` as the administrator's account, as the deployment's data move records it.
async fn administrator_is(scratch: &Scratch, account: &str) {
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('users_administrator', $1)
         ON CONFLICT ("key") DO UPDATE SET "value" = EXCLUDED."value""#,
      vec![account.into()],
    )
    .await;
}

#[tokio::test]
async fn who_owns_a_registration_is_not_a_member_s_to_set_even_with_the_models_write() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &[("models", true, true)]).await;
  let answer = reqwest::Client::new()
    .patch(format!("http://127.0.0.1:{port}/models/registered::made"))
    .bearer_auth(TOKEN)
    .header("Owner-Key", "7")
    .header("Owner-Role", "member")
    .json(&json!({ "account": 7 }))
    .send()
    .await
    .unwrap();
  let status = answer.status().as_u16();
  let body: Value = answer.json().await.unwrap();

  assert_eq!((status, &body["code"]), (403, &json!("forbidden")), "{body}");
}

#[tokio::test]
async fn where_a_registration_is_served_is_not_a_member_s_to_set_even_with_the_models_write() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &[("models", true, true)]).await;
  let answer = reqwest::Client::new()
    .put(format!("http://127.0.0.1:{port}/models/registered::made/addresses/n1"))
    .bearer_auth(TOKEN)
    .header("Owner-Key", "7")
    .header("Owner-Role", "member")
    .json(&json!({ "url": "http://[::1]:9/v1/chat/completions", "keyFile": "made-key" }))
    .send()
    .await
    .unwrap();
  let status = answer.status().as_u16();
  let body: Value = answer.json().await.unwrap();

  assert_eq!((status, &body["code"]), (403, &json!("forbidden")), "{body}");
}

#[tokio::test]
async fn the_administrator_and_a_caller_carrying_no_key_are_not_checked() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, granting) = granted(&scratch, home.path(), &[]).await;

  administrator_is(&scratch, "9").await;

  let (administrator, _) = call(port, reqwest::Method::POST, "/roles", Some("9"), Some("member")).await;
  let (nobody, _) = call(port, reqwest::Method::POST, "/roles", None, None).await;

  assert_ne!(
    administrator, 403,
    "the administrator's account changes the roles, whatever the header says"
  );
  assert_ne!(nobody, 403, "a unit's own call keeps the route's present behaviour");
  assert_eq!(granting.asked(), 0, "neither is asked of the account service");
}

/// A member's write of every part a test of rows changes.
const ROW_WRITES: [Grant; 3] =
  [("supervisors", true, true), ("repositories", true, true), ("roles", true, true)];

/// The rows of three sides a test of ownership changes: member 7's, member 8's and the platform's, each a
/// supervisor, a repository and a role agent of the worker role.
async fn rows(scratch: &Scratch, home: &std::path::Path) {
  for (side, account) in [("seven", Some(7i64)), ("eight", Some(8)), ("platform", None)] {
    scratch
      .run(
        r#"INSERT INTO "supervisors" ("name", "label", "session_scope", "turn_shape", "owner_account",
             "created_at", "updated_at")
           VALUES ($1, $1, 'room', 'pieces', $2, 0, 0)"#,
        vec![format!("sup-{side}").into(), account.into()],
      )
      .await;
    scratch
      .run(
        r#"INSERT INTO "repositories" ("name", "path", "owner_account", "created_at", "updated_at")
           VALUES ($1, $2, $3, 0, 0)"#,
        vec![
          format!("repo-{side}").into(),
          home.join(format!("repo-{side}")).to_string_lossy().into_owned().into(),
          account.into(),
        ],
      )
      .await;
    scratch
      .run(
        r#"INSERT INTO "role_agents" ("name", "role", "owner_account") VALUES ($1, 'worker', $2)"#,
        vec![format!("worker-{side}").into(), account.into()],
      )
      .await;
  }
}

async fn send(
  port: u16,
  method: reqwest::Method,
  path: &str,
  key: Option<&str>,
  role: Option<&str>,
  body: Value,
) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(TOKEN)
    .json(&body);

  if let Some(key) = key {
    request = request.header("Owner-Key", key);
  }

  if let Some(role) = role {
    request = request.header("Owner-Role", role);
  }

  let answer = request.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

/// A harmless change of each kind of row a member may own, by the path that names it.
fn changes(side: &str) -> [(String, Value); 3] {
  [
    (format!("/supervisors/sup-{side}"), json!({ "label": "Renamed" })),
    (format!("/repositories/repo-{side}"), json!({ "label": "Renamed" })),
    (format!("/role-agents/worker-{side}"), json!({ "enabled": false })),
  ]
}

#[tokio::test]
async fn a_member_changes_the_supervisors_repositories_and_role_agents_of_their_own_account_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &ROW_WRITES).await;

  rows(&scratch, home.path()).await;

  for (path, body) in changes("seven") {
    let (status, answer) = send(port, reqwest::Method::PATCH, &path, Some("7"), Some("member"), body).await;

    assert_eq!(status, 200, "member 7 changes its own {path}: {answer}");
  }

  for (side, whose) in [("eight", "another account"), ("platform", "the platform's")] {
    for (path, body) in changes(side) {
      let (status, answer) =
        send(port, reqwest::Method::PATCH, &path, Some("7"), Some("member"), body).await;

      assert_eq!((status, &answer["code"]), (403, &json!("forbidden")), "{path}: {answer}");
      assert!(answer["error"].as_str().unwrap().contains(whose), "{path}: {answer}");
    }
  }

  for path in ["/supervisors/sup-eight", "/repositories/repo-platform", "/role-agents/worker-eight"] {
    let (status, answer) = member(port, reqwest::Method::DELETE, path).await;

    assert_eq!(status, 403, "{path} is not removed: {answer}");
  }

  let left = scratch
    .count(
      r#"SELECT COUNT(*) FROM "supervisors" WHERE "name" = 'sup-eight' AND "label" = 'sup-eight'"#,
      vec![],
    )
    .await;

  assert_eq!(left, 1, "another account's supervisor stands as it stood");
}

#[tokio::test]
async fn every_account_s_rows_are_the_keyless_caller_s_and_the_administrator_changes_its_own_and_the_platform_s()
 {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, granting) = granted(&scratch, home.path(), &[]).await;

  rows(&scratch, home.path()).await;
  administrator_is(&scratch, "7").await;

  for side in ["platform", "seven"] {
    for (path, body) in changes(side) {
      let (administrator, answer) =
        send(port, reqwest::Method::PATCH, &path, Some("7"), Some("member"), body).await;

      assert_eq!(administrator, 200, "the administrator's account changes {path}: {answer}");
    }
  }

  for (path, body) in changes("eight") {
    let (administrator, answer) =
      send(port, reqwest::Method::PATCH, &path, Some("7"), Some("administrator"), body.clone()).await;

    assert_eq!((administrator, &answer["code"]), (403, &json!("forbidden")), "{path}: {answer}");
    assert!(answer["error"].as_str().unwrap().contains("another account"), "{path}: {answer}");

    let (keyless, answer) = send(port, reqwest::Method::PATCH, &path, None, None, body).await;

    assert_eq!(keyless, 200, "the deployment's own call changes {path}: {answer}");
  }

  // A key the store does not name as the administrator's is a member's, the header claiming otherwise.
  for (path, body) in changes("platform") {
    let (claimed, answer) =
      send(port, reqwest::Method::PATCH, &path, Some("8"), Some("administrator"), body).await;

    assert_eq!((claimed, &answer["code"]), (403, &json!("forbidden")), "{path}: {answer}");
  }

  assert_eq!(granting.asked(), 0, "no row of a unit is asked of the account service");
}

#[tokio::test]
async fn the_administrator_files_the_platform_s_repository_under_his_account_and_a_member_files_none_under_another()
 {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &ROW_WRITES).await;

  rows(&scratch, home.path()).await;
  administrator_is(&scratch, "7").await;

  let owner = |name: &'static str| {
    let scratch = &scratch;

    async move {
      scratch
        .count(
          r#"SELECT COUNT(*) FROM "repositories" WHERE "name" = $1 AND "owner_account" = 7"#,
          vec![name.into()],
        )
        .await
    }
  };

  // The administrator files the platform's repository under his own account, and back under the platform.
  let (status, answer) = send(
    port,
    reqwest::Method::PATCH,
    "/repositories/repo-platform",
    Some("7"),
    Some("administrator"),
    json!({ "ownerAccount": 7 }),
  )
  .await;

  assert_eq!((status, &answer["ownerAccount"]), (200, &json!(7)), "{answer}");
  assert_eq!(owner("repo-platform").await, 1);

  let (status, answer) = send(
    port,
    reqwest::Method::PATCH,
    "/repositories/repo-platform",
    Some("7"),
    Some("administrator"),
    json!({ "ownerAccount": null }),
  )
  .await;

  assert_eq!((status, &answer["ownerAccount"]), (200, &Value::Null), "{answer}");

  // A member files nothing under another account, nor under the platform, nor under both owners at once.
  for (body, code) in [
    (json!({ "ownerAccount": 9 }), 403),
    (json!({ "ownerAccount": null }), 400),
    (json!({ "ownerAccount": 7, "ownerUnit": 3 }), 400),
  ] {
    let (status, answer) = send(
      port,
      reqwest::Method::PATCH,
      "/repositories/repo-eight",
      Some("8"),
      Some("member"),
      body.clone(),
    )
    .await;

    assert_eq!(status, code, "{body}: {answer}");
  }
}

#[tokio::test]
async fn the_administrator_lists_its_own_rows_and_the_platform_s_and_no_other_account_s() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &ROW_WRITES).await;

  rows(&scratch, home.path()).await;
  administrator_is(&scratch, "7").await;

  for (path, head) in [("/supervisors", "sup"), ("/repositories", "repo"), ("/role-agents", "worker")] {
    let names = |answer: &Value| -> Vec<String> {
      let mut names: Vec<String> = answer["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["name"].as_str())
        .filter(|name| ["platform", "seven", "eight"].iter().any(|side| *name == format!("{head}-{side}")))
        .map(str::to_owned)
        .collect();

      names.sort();
      names
    };
    let (status, answer) = call(port, reqwest::Method::GET, path, Some("7"), Some("administrator")).await;

    assert_eq!(status, 200, "{path}: {answer}");
    assert_eq!(names(&answer), [format!("{head}-platform"), format!("{head}-seven")], "{path}");

    let (status, answer) = call(port, reqwest::Method::GET, path, Some("8"), Some("administrator")).await;

    assert_eq!(status, 200, "{path}: {answer}");
    assert_eq!(names(&answer), [format!("{head}-eight")], "{path}: the header widens no member's list");
  }
}

#[tokio::test]
async fn a_member_adds_under_their_own_account_and_never_under_another_s() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &ROW_WRITES).await;
  let as_member = |path: &'static str, body: Value| {
    send(port, reqwest::Method::POST, path, Some("7"), Some("member"), body)
  };

  let (status, agent) = as_member("/role-agents", json!({ "role": "worker", "name": "worker-mine" })).await;

  assert_eq!((status, &agent["ownerAccount"]), (201, &json!(7)), "{agent}");

  // An agent added with no label stands by its role's, numbered past the owner's others of that name.
  let (_, second) = as_member("/role-agents", json!({ "role": "worker", "name": "worker-mine-two" })).await;
  let shown = |agent: &Value| agent["label"].as_str().unwrap_or_default().to_lowercase();

  assert!(!shown(&agent).is_empty(), "{agent}");
  assert_eq!(shown(&second), format!("{} 2", shown(&agent)), "{second}");

  let path = home.path().join("mine").to_string_lossy().into_owned();
  let (status, repository) = as_member("/repositories", json!({ "name": "mine", "path": path })).await;

  assert_eq!((status, &repository["ownerAccount"]), (201, &json!(7)), "{repository}");

  for (path, body) in [
    ("/role-agents", json!({ "role": "worker", "name": "worker-theirs", "ownerAccount": 8 })),
    ("/repositories", json!({ "name": "theirs", "path": path, "ownerAccount": 8 })),
    ("/supervisors", json!({ "name": "theirs", "label": "Theirs", "ownerAccount": 8 })),
  ] {
    let (status, answer) = as_member(path, body).await;

    assert_eq!((status, &answer["code"]), (403, &json!("forbidden")), "{path}: {answer}");
    assert!(answer["error"].as_str().unwrap().contains("under another account"), "{path}: {answer}");
  }

  // A member's change cannot move its own agent to another account.
  let (status, answer) = send(
    port,
    reqwest::Method::PATCH,
    "/role-agents/worker-mine",
    Some("7"),
    Some("member"),
    json!({ "ownerAccount": "8" }),
  )
  .await;

  assert_eq!(status, 403, "{answer}");
}

#[tokio::test]
async fn the_roles_are_the_platform_s_and_a_role_s_agents_stand_under_the_roles_section() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &ROW_WRITES).await;

  rows(&scratch, home.path()).await;

  for (method, path) in [
    (reqwest::Method::POST, "/roles"),
    (reqwest::Method::PATCH, "/roles/worker"),
    (reqwest::Method::DELETE, "/roles/worker"),
  ] {
    let (status, answer) = member(port, method, path).await;

    assert_eq!((status, &answer["code"]), (403, &json!("forbidden")), "{path}: {answer}");
    assert!(answer["error"].as_str().unwrap().contains("platform's presets"), "{path}: {answer}");
  }

  let role = |key: &'static str| {
    send(
      port,
      reqwest::Method::PATCH,
      "/roles/worker",
      Some(key),
      Some("administrator"),
      json!({ "description": "Works an item." }),
    )
  };
  let (claimed, answer) = role("7").await;

  assert_eq!(
    (claimed, &answer["code"]),
    (403, &json!("forbidden")),
    "the header makes no administrator: {answer}"
  );

  administrator_is(&scratch, "7").await;

  let (administrator, answer) = role("7").await;

  assert_eq!(administrator, 200, "{answer}");
}

#[tokio::test]
async fn work_stands_only_on_a_repository_of_its_holder_s_side() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &[]).await;

  rows(&scratch, home.path()).await;

  let assign = |id: i64, holder: &str, assignee: &str| json!({ "itemId": id, "holderName": holder, "assigneeName": assignee, "item": { "title": "t", "labels": {} } });
  let ask = |body: Value| send(port, reqwest::Method::POST, "/assignments", None, None, body);

  for (id, holder, repository) in [
    (71, "sup-eight", "repo-seven"),
    (72, "sup-seven", "repo-platform"),
    (73, "sup-platform", "repo-seven"),
    (74, "worker-eight", "repo-seven"),
  ] {
    let (status, answer) = ask(assign(id, holder, repository)).await;

    assert_eq!(
      (status, &answer["code"]),
      (403, &json!("foreign-repository")),
      "{holder} on {repository}: {answer}"
    );
  }

  let (status, own) = ask(assign(75, "sup-seven", "repo-seven")).await;

  assert_eq!(status, 201, "{own}");

  let (status, answer) = ask(assign(76, "sup-platform", "repo-platform")).await;

  assert_eq!(status, 201, "the platform's supervisor on the platform's repository: {answer}");

  // A launch lending another account's repository beside its own is refused, nothing written.
  let item =
    json!({ "title": "t", "labels": { "agent": "worker-seven", "repositories": "repo-seven,repo-eight" } });
  let (status, answer) = send(
    port,
    reqwest::Method::POST,
    "/jobs",
    None,
    None,
    json!({ "assignmentId": own["id"], "itemId": 75, "leaseId": 1, "holderName": "sup-seven", "item": item }),
  )
  .await;

  assert_eq!((status, &answer["code"]), (403, &json!("foreign-repository")), "{answer}");
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "jobs""#, vec![]).await, 0);

  // A supervisor carrying a turn files no item on another account's repository.
  agency_server::turn_marks::carrying(
    "sup-eight",
    "run-foreign",
    agency_server::turn_marks::Mark {
      chat_id: -8,
      privileged: true,
      answers: Vec::new(),
    },
  );

  let filing = |repository: &str| json!({ "agentName": "sup-eight", "title": "t", "goal": "b", "queueName": "todo", "repository": repository });
  let (status, answer) =
    send(port, reqwest::Method::POST, "/item-filings", None, None, filing("repo-seven")).await;

  assert_eq!((status, &answer["code"]), (403, &json!("foreign-repository")), "{answer}");

  let (status, answer) =
    send(port, reqwest::Method::POST, "/item-filings", None, None, filing("repo-eight")).await;

  assert_ne!(
    answer["code"], "foreign-repository",
    "its own repository passes the check: {status} {answer}"
  );

  agency_server::turn_marks::ended("sup-eight", "run-foreign");
}

#[tokio::test]
async fn a_unit_s_repository_is_changed_by_its_heads_as_the_authority_says() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &[("repositories", true, false)]).await;

  scratch
    .run(
      r#"INSERT INTO "repositories" ("name", "path", "owner_unit", "created_at", "updated_at")
         VALUES ('repo-unit', $1, 40, 0, 0)"#,
      vec![home.path().join("repo-unit").to_string_lossy().into_owned().into()],
    )
    .await;
  rows(&scratch, home.path()).await;

  // The stand-in authority answers no head of unit 40: a change of its repository, or an add under it, is refused.
  for (method, path, body) in [
    (reqwest::Method::PATCH, "/repositories/repo-unit", json!({ "label": "Renamed" })),
    (
      reqwest::Method::POST,
      "/repositories",
      json!({ "name": "added-unit", "path": "/nowhere", "ownerUnit": 40 }),
    ),
  ] {
    let (status, answer) = send(port, method.clone(), path, Some("7"), Some("member"), body).await;

    assert!(
      ["access-unchecked", "forbidden"].contains(&answer["code"].as_str().unwrap_or_default()),
      "{method} {path}: {status} {answer}"
    );
  }
}

#[tokio::test]
async fn a_person_s_own_routes_take_another_account_from_no_key_the_administrator_s_among_them() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &[]).await;

  administrator_is(&scratch, "7").await;

  for path in ["/own-agents/8", "/own-instructions/8", "/personal-skills/8", "/personal-apps/8"] {
    for (key, role) in [("7", "administrator"), ("9", "administrator")] {
      let (status, answer) = call(port, reqwest::Method::GET, path, Some(key), Some(role)).await;

      assert_eq!((status, &answer["code"]), (403, &json!("forbidden")), "{path} by {key}: {answer}");
    }
  }
}

#[tokio::test]
async fn a_console_login_naming_a_role_and_no_key_is_never_the_platform() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _granting) = granted(&scratch, home.path(), &[]).await;

  rows(&scratch, home.path()).await;

  // Where the store names no administrator's account, the role alone names nobody.
  for role in ["administrator", "member"] {
    let (status, answer) = send(
      port,
      reqwest::Method::PATCH,
      "/supervisors/sup-platform",
      None,
      Some(role),
      json!({ "label": "X" }),
    )
    .await;

    assert_eq!((status, &answer["code"]), (403, &json!("forbidden")), "{role}: {answer}");
  }

  administrator_is(&scratch, "7").await;

  // The administrator's own console login is the administrator's account: its rows and the platform's, no other.
  let (status, answer) = send(
    port,
    reqwest::Method::PATCH,
    "/supervisors/sup-platform",
    None,
    Some("administrator"),
    json!({ "label": "X" }),
  )
  .await;

  assert_eq!(status, 200, "{answer}");

  let (status, answer) = send(
    port,
    reqwest::Method::PATCH,
    "/supervisors/sup-eight",
    None,
    Some("administrator"),
    json!({ "label": "X" }),
  )
  .await;

  assert_eq!((status, &answer["code"]), (403, &json!("forbidden")), "{answer}");

  let (status, answer) =
    call(port, reqwest::Method::GET, "/supervisors", None, Some("administrator")).await;
  let names: Vec<&str> = answer["items"]
    .as_array()
    .unwrap()
    .iter()
    .filter_map(|item| item["name"].as_str())
    .collect();

  assert_eq!(status, 200, "{answer}");
  assert!(names.contains(&"sup-platform") && names.contains(&"sup-seven"), "{names:?}");
  assert!(!names.contains(&"sup-eight"), "{names:?}");

  let (status, answer) = call(port, reqwest::Method::GET, "/supervisors", None, Some("member")).await;

  assert_eq!(
    (status, &answer["code"]),
    (403, &json!("forbidden")),
    "a member's role alone names nobody: {answer}"
  );
}
