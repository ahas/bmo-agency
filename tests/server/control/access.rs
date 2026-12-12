//! Who may read or change agent management (docs/api.md, 「Who a caller acts for」): a person changes the rows
//! they hold `editor` on in the account service's relations, which the stand-in answers from the store's owners, the
//! roles none, and work stands only on a repository of its holder's side. A platform administrator is a person the
//! relations answer `admin` on the platform, never a key the `Owner-Role` header calls one: they reach their own rows
//! and the platform's, and another account's no more than a member does; a caller carrying no key keeps every row.
//! An empty control token is no token, and a repository's owner works on it by the owner relation written alone.

use std::sync::Arc;

use agency_server::access::works_on;
use agency_server::control::{Front, router};
use agency_server::relations::{Kind, Relation, Subject, Tuple};
use serde_json::{Value, json};

use crate::support::access::{TOKEN, granted, ground, rows, send};
use crate::support::grounds::ground_on;
use crate::support::relations::Stub;
use crate::support::rows;
use crate::support::scratch::Scratch;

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

async fn member(port: u16, method: reqwest::Method, path: &str) -> (u16, Value) {
  call(port, method, path, Some("7"), Some("member")).await
}

#[tokio::test]
async fn who_owns_a_registration_is_not_a_member_s_to_set_even_with_the_models_write() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _stub) = granted(&scratch, home.path()).await;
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
  let (port, _stub) = granted(&scratch, home.path()).await;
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
  let (port, stub) = granted(&scratch, home.path()).await;

  stub.admin(9);

  let (administrator, _) = call(port, reqwest::Method::POST, "/roles", Some("9"), Some("member")).await;
  let (nobody, _) = call(port, reqwest::Method::POST, "/roles", None, None).await;

  assert_ne!(
    administrator, 403,
    "the administrator's account changes the roles, whatever the header says"
  );
  assert_ne!(nobody, 403, "a unit's own call keeps the route's present behaviour");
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
  let (port, _stub) = granted(&scratch, home.path()).await;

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
async fn every_account_s_rows_are_the_keyless_caller_s_and_a_platform_administrator_s_and_a_member_changes_its_own()
 {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, stub) = granted(&scratch, home.path()).await;

  rows(&scratch, home.path()).await;
  stub.admin(7);

  for side in ["platform", "seven"] {
    for (path, body) in changes(side) {
      let (administrator, answer) =
        send(port, reqwest::Method::PATCH, &path, Some("7"), Some("member"), body).await;

      assert_eq!(administrator, 200, "the administrator's account changes {path}: {answer}");
    }
  }

  // A platform administrator governs every account's rows, as the account service's rules give `admin` on every
  // object to each of them; the deployment's own call changes them as well.
  for (path, body) in changes("eight") {
    let (administrator, answer) =
      send(port, reqwest::Method::PATCH, &path, Some("7"), Some("member"), body.clone()).await;

    assert_eq!(administrator, 200, "a platform administrator changes {path}: {answer}");

    let (keyless, answer) = send(port, reqwest::Method::PATCH, &path, None, None, body).await;

    assert_eq!(keyless, 200, "the deployment's own call changes {path}: {answer}");
  }

  // A member is refused another account's rows.
  for (path, body) in changes("seven") {
    let (member, answer) =
      send(port, reqwest::Method::PATCH, &path, Some("8"), Some("administrator"), body).await;

    assert_eq!((member, &answer["code"]), (403, &json!("forbidden")), "{path}: {answer}");
    assert!(answer["error"].as_str().unwrap().contains("another account"), "{path}: {answer}");
  }

  // A key the relations do not answer `admin` on the platform is a member's, the header claiming otherwise.
  for (path, body) in changes("platform") {
    let (claimed, answer) =
      send(port, reqwest::Method::PATCH, &path, Some("8"), Some("administrator"), body).await;

    assert_eq!((claimed, &answer["code"]), (403, &json!("forbidden")), "{path}: {answer}");
  }
}

#[tokio::test]
async fn the_administrator_files_the_platform_s_repository_under_his_account_and_a_member_files_none_under_another()
 {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, stub) = granted(&scratch, home.path()).await;

  rows(&scratch, home.path()).await;
  stub.admin(7);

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
  let (port, stub) = granted(&scratch, home.path()).await;

  rows(&scratch, home.path()).await;
  stub.admin(7);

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
  let (port, _stub) = granted(&scratch, home.path()).await;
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
  let (port, stub) = granted(&scratch, home.path()).await;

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

  stub.admin(7);

  let (administrator, answer) = role("7").await;

  assert_eq!(administrator, 200, "{answer}");
}

#[tokio::test]
async fn a_unit_s_repository_is_changed_by_its_heads_as_the_authority_says() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _stub) = granted(&scratch, home.path()).await;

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
  let (port, stub) = granted(&scratch, home.path()).await;

  stub.admin(7);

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
  let (port, stub) = granted(&scratch, home.path()).await;

  rows(&scratch, home.path()).await;

  // A role alone names nobody.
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

  // Nor where the relations answer account 7 `admin` on the platform: a role names no account.
  stub.admin(7);

  for (method, path) in [
    (reqwest::Method::PATCH, "/supervisors/sup-platform"),
    (reqwest::Method::GET, "/supervisors"),
  ] {
    let (status, answer) =
      send(port, method.clone(), path, None, Some("administrator"), json!({ "label": "X" })).await;

    assert_eq!((status, &answer["code"]), (403, &json!("forbidden")), "{method} {path}: {answer}");
  }
}

// A front whose control token is empty answers a call carrying an empty Bearer as one carrying none. The call is
// handed to the router itself, since a header's trailing space does not cross the wire.
#[tokio::test]
async fn an_empty_control_token_matches_no_call() {
  use hyper::service::Service as _;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = ground(&scratch, home.path()).await;
  let front = hyper_util::service::TowerToHyperService::new(router(Arc::new(
    Front::new(String::new(), ground).unwrap(),
  )));
  let request = axum::http::Request::get("/supervisors")
    .header("authorization", "Bearer ")
    .body(axum::body::Body::empty())
    .unwrap();

  assert_eq!(front.call(request).await.unwrap().status(), 401);
}

// The store's owner column alone lets no work stand on a repository: its owner works on it by the owner relation
// the account service holds, and not at all where the service does not answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_repository_s_owner_works_on_it_by_the_owner_relation_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let stub = Stub::new().await;

  stub.name_to(&home.path().join("data"));
  rows::repository(db, "tools", "/repos/tools", &[("owner_account", 7i64.into())]).await;

  let ground = ground_on(db.clone(), home.path());
  let refused = works_on(&ground, Some(7), "tools").await.unwrap_err();

  assert_eq!((refused.status.as_u16(), refused.code.as_deref()), (403, Some("foreign-repository")));

  stub.grant(Tuple::new(Subject::User(7), Relation::Owner, Kind::Repository.object("tools")));
  works_on(&ground, Some(7), "tools").await.unwrap();
  stub.answering(false);

  let refused = works_on(&ground, Some(7), "tools").await.unwrap_err();

  assert_eq!((refused.status.as_u16(), refused.code.as_deref()), (503, Some("access-unchecked")));
}
