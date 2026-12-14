//! `bmo-agency repository add` (docs/repositories.md, 「What a repository row holds」): a registration
//! written through the server's own route, the row printed as `bmo agents` prints one, and the route's
//! refusals carried back to the caller; nothing on disk is touched. One repository at most is marked to take
//! host work. A run's session token adds one only as a supervisor of an account, for that account, at a path on
//! the account's own ground unless the account is a platform administrator's.

use std::path::Path;
use std::process::{Command, Output, Stdio};

use axum::http::StatusCode;
use serde_json::{Value, json};

use super::repository_removal::open_runs;
use crate::support::scratch::Scratch;
use crate::support::{binary, standing};

const TOKEN: &str = "secret";

/// The verb run with the control token, or with a run's session token where `session` names one.
fn add(port: u16, home: &Path, data: &Path, session: Option<&str>, words: &[&str]) -> Output {
  let mut command = Command::new(binary::path("bmo-agency"));

  command
    .arg("repository")
    .arg("add")
    .args(words)
    .env_clear()
    .env("HOME", home)
    .env("PATH", std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_owned()))
    .env("BMO_DATA_DIR", data)
    .env("AGENCY_CONTROL_PORT", port.to_string())
    .stdin(Stdio::null());

  match session {
    Some(session) => command.env("BMO_MCP_TOKEN", session),
    None => command.env("AGENCY_CONTROL_TOKEN", TOKEN),
  };

  command.output().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repository_is_added_through_the_route_and_its_refusals_are_carried_back() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);

  // The row is written, and printed as `bmo agents` prints a repository.
  let added = add(
    server.port,
    home.path(),
    &data,
    None,
    &["repo", "--path", "/checkouts/repo", "--label", "Repo"],
  );

  assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
  assert!(
    String::from_utf8_lossy(&added.stdout).contains("repository repo: /checkouts/repo"),
    "{}",
    String::from_utf8_lossy(&added.stdout)
  );

  let row = store::one(
    scratch.db(),
    r#"SELECT "path", "label" FROM "repositories" WHERE "name" = 'repo'"#,
    vec![],
  )
  .await
  .unwrap()
  .unwrap();

  assert_eq!(row.try_get::<String>("", "path").unwrap(), "/checkouts/repo");
  assert_eq!(row.try_get::<Option<String>>("", "label").unwrap().as_deref(), Some("Repo"));

  // A name already taken is refused in the route's words, and nothing is written beside it.
  let taken = add(server.port, home.path(), &data, None, &["repo", "--path", "/checkouts/other"]);

  assert!(!taken.status.success(), "a taken name is refused");
  assert!(
    String::from_utf8_lossy(&taken.stderr).contains("The name repo is taken."),
    "{}",
    String::from_utf8_lossy(&taken.stderr)
  );
  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "repositories" WHERE "name" = 'repo'"#, vec![])
      .await,
    1
  );

  // A name outside the route's shape is refused in the route's words.
  let shaped = add(server.port, home.path(), &data, None, &["Bad_Name", "--path", "/checkouts/bad"]);

  assert!(!shaped.status.success(), "an ill-shaped name is refused");
  assert!(
    String::from_utf8_lossy(&shaped.stderr)
      .contains("A repository's name is lowercase letters, digits and hyphens."),
    "{}",
    String::from_utf8_lossy(&shaped.stderr)
  );

  // A repository names its path: an empty one is refused in the route's words, and no row is written.
  let pathless = add(server.port, home.path(), &data, None, &["pathless", "--path", ""]);

  assert!(!pathless.status.success(), "a repository without a path is refused");
  assert!(
    String::from_utf8_lossy(&pathless.stderr).contains("A repository names its path."),
    "{}",
    String::from_utf8_lossy(&pathless.stderr)
  );
  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "repositories" WHERE "name" = 'pathless'"#, vec![])
      .await,
    0
  );

  // An umbrella is added like any repository, marked as one.
  let umbrella =
    add(server.port, home.path(), &data, None, &["tree", "--path", "/checkouts", "--umbrella"]);

  assert!(umbrella.status.success(), "{}", String::from_utf8_lossy(&umbrella.stderr));
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "repositories" WHERE "name" = 'tree' AND "umbrella" = 1"#,
        vec![]
      )
      .await,
    1
  );

  // Host work goes to one repository at most: marking another takes the mark off the first.
  for name in ["repo", "tree"] {
    let marked = reqwest::Client::new()
      .patch(format!("http://127.0.0.1:{}/repositories/{name}", server.port))
      .bearer_auth(TOKEN)
      .json(&serde_json::json!({ "host": true }))
      .send()
      .await
      .unwrap();

    assert_eq!(marked.status().as_u16(), 200, "{}", marked.text().await.unwrap());
  }

  let hosts = store::all(scratch.db(), r#"SELECT "name" FROM "repositories" WHERE "host" = 1"#, vec![])
    .await
    .unwrap()
    .iter()
    .map(|row| row.try_get::<String>("", "name").unwrap())
    .collect::<Vec<_>>();

  assert_eq!(hosts, ["tree"]);
}

// A tool host on the socket given answering session records to the issuer token alone: a job's, and those of the
// supervisors of three accounts and of one of no account.
pub(super) fn session_host(socket: &Path) {
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let app = axum::Router::new().route(
    "/tool-sessions/{token}",
    axum::routing::get(
      |headers: axum::http::HeaderMap, axum::extract::Path(token): axum::extract::Path<String>| async move {
        let issuer =
          headers.get("authorization").and_then(|value| value.to_str().ok()) == Some("Bearer issuer");
        let holder = match token.as_str() {
          "job-token" => Some("worker"),
          "person-token" => Some("person-bmo"),
          "admin-token" => Some("admin-bmo"),
          "barred-token" => Some("barred-bmo"),
          "platform-token" => Some("platform-bmo"),
          _ => None,
        };

        if !issuer {
          let refused = json!({ "code": "unauthorized", "error": "the token is not one the host knows" });

          return (StatusCode::UNAUTHORIZED, axum::Json(refused));
        }

        match holder {
          Some(holder) => (
            StatusCode::OK,
            axum::Json(json!({
              "id": "record", "holderName": holder, "namespaces": [], "capabilities": [],
              "grants": [], "shown": [], "variables": [], "labels": {}, "expiresAt": null, "createdAt": 0,
              "connected": [],
            })),
          ),
          None => (
            StatusCode::NOT_FOUND,
            axum::Json(json!({ "code": "not-found", "error": "no session stands for that token" })),
          ),
        }
      },
    ),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
}

// The chain answering account 6 that its organisation withholds every setting asked, and saying nothing of others.
pub(super) fn chain() -> axum::Router {
  axum::Router::new().route(
    "/chain/kinds/{key}/resolve",
    axum::routing::get(
      |axum::extract::Query(asked): axum::extract::Query<std::collections::HashMap<String, String>>| async move {
        match asked.get("person").map(String::as_str) {
          Some("6") => (StatusCode::OK, axum::Json(json!({ "value": false }))),
          _ => (StatusCode::NOT_FOUND, axum::Json(Value::Null)),
        }
      },
    ),
  )
}

/// The account a repository's row is filed under and the path it keeps, none where no row stands.
async fn row(scratch: &Scratch, name: &str) -> Option<(Option<i64>, String)> {
  store::one(
    scratch.db(),
    r#"SELECT "owner_account", "path" FROM "repositories" WHERE "name" = $1"#,
    vec![name.into()],
  )
  .await
  .unwrap()
  .map(|row| (row.try_get("", "owner_account").unwrap(), row.try_get("", "path").unwrap()))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisor_adds_a_repository_for_its_account_on_that_accounts_ground() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let host = home.path().join("mcp-host.sock");
  let work = data.join("agent-workspaces/person-bmo/scratch");
  let outside = home.path().join("outside");

  std::fs::create_dir_all(work.join("checkout")).unwrap();
  std::fs::create_dir_all(&outside).unwrap();
  std::os::unix::fs::symlink(&outside, work.join("link")).unwrap();
  session_host(&host);

  let stub = crate::support::relations::Stub::serving(scratch.db(), "chain-token", chain()).await;

  stub.name_to(&data);
  stub.admin(1);

  let server = standing::stand_server_with(
    home.path(),
    &data,
    &scratch.address(),
    TOKEN,
    &[
      ("BMO_MCP_HOST_SOCKET", &host.to_string_lossy()),
      ("BMO_MCP_HOST_ISSUER_TOKEN", "issuer"),
    ],
  );
  let (port, home, data) = (server.port, home.path(), data.as_path());
  let supervisors = [
    ("person-bmo", Some(5)),
    ("admin-bmo", Some(1)),
    ("barred-bmo", Some(6)),
    ("platform-bmo", None::<i64>),
  ];

  for (name, account) in supervisors {
    crate::support::rows::supervisor(scratch.db(), name, &[("owner_account", account.into())]).await;
  }

  open_runs(&scratch, &stub, &["person-bmo", "admin-bmo", "barred-bmo"]).await;

  let asked = |session: &str, name: &str, path: &Path| {
    let output = add(port, home, data, Some(session), &[name, "--path", &path.to_string_lossy()]);

    (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned())
  };

  // The row is filed under the supervisor's account, so filing work on it goes on at once.
  let (added, said) = asked("person-token", "mine", &work.join("checkout"));
  let real = std::fs::canonicalize(work.join("checkout")).unwrap();

  assert!(added, "{said}");
  assert_eq!(row(&scratch, "mine").await, Some((Some(5), real.to_string_lossy().into_owned())));

  // A path off the account's ground, one linked out of it and one that does not stand are refused in one sentence.
  let refusals: Vec<String> = [outside.clone(), work.join("link"), work.join("missing")]
    .iter()
    .map(|path| {
      let (added, said) = asked("person-token", "theirs", path);

      assert!(!added, "{said}");
      said
    })
    .collect();

  assert!(refusals[0].contains("not on your account's own ground"), "{}", refusals[0]);
  assert!(refusals.iter().all(|said| *said == refusals[0]), "{refusals:?}");

  for session in ["job-token", "platform-token"] {
    let (added, said) = asked(session, "theirs", &work.join("checkout"));

    assert!(!added, "{said}");
    assert!(said.contains("the token of a supervisor of an account"), "{session}: {said}");
    assert!(said.contains("the console's repository tab"), "{session}: {said}");
  }

  // The route's own answer, which the verb prints the sentence of.
  let posted = |session: &'static str, body: Value| async move {
    let answer = reqwest::Client::new()
      .post(format!("http://127.0.0.1:{port}/repositories"))
      .bearer_auth(session)
      .json(&body)
      .send()
      .await
      .unwrap();
    let status = answer.status().as_u16();
    let body: Value = answer.json().await.unwrap();

    (status, body)
  };
  let path = work.join("checkout");

  for (session, code) in [
    ("person-token", "path-outside-ground"),
    ("job-token", "addition-withheld"),
    ("platform-token", "addition-withheld"),
    ("barred-token", "repositories-withheld"),
  ] {
    let (status, body) = posted(session, json!({ "name": "theirs", "path": outside })).await;

    assert_eq!((status, body["code"].as_str()), (403, Some(code)), "{session}: {body}");
  }

  for field in ["host", "ownerAccount", "ownerUnit", "nodeName"] {
    let mut body = json!({ "name": "theirs", "path": path });

    body[field] = Value::Null;

    let (status, body) = posted("person-token", body).await;

    assert_eq!((status, body["field"].as_str()), (400, Some(field)), "{body}");
  }

  assert_eq!(row(&scratch, "theirs").await, None, "a refused add writes nothing");

  // A platform administrator's account keeps any path.
  let (added, said) = asked("admin-token", "anywhere", &outside);

  assert!(added, "{said}");
  assert_eq!(row(&scratch, "anywhere").await, Some((Some(1), outside.to_string_lossy().into_owned())));
}
