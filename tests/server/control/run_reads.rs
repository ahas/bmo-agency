//! What a run's session token reads (docs/api.md, 「The control port」): a supervisor's run acts for its
//! supervisor's account alone, whatever headers it sends, and changes nothing of the roles, agents and
//! supervisors.

use reqwest::Method;
use serde_json::{Value, json};

use super::repository_addition::{chain, session_host};
use super::repository_removal::open_runs;
use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";

/// A server over the rows of two accounts: 5, whose supervisor's session token is `person-token`, and 7.
struct Stood {
  _scratch: Scratch,
  _home: tempfile::TempDir,
  server: standing::Standing,
}

impl Stood {
  async fn new() -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    let host = home.path().join("mcp-host.sock");

    std::fs::create_dir_all(&data).unwrap();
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

    for (name, account) in [("person-bmo", Some(5)), ("other-bmo", Some(7)), ("platform-bmo", None::<i64>)]
    {
      crate::support::rows::supervisor(scratch.db(), name, &[("owner_account", account.into())]).await;
    }

    for (name, account) in [("mine", 5i64), ("theirs", 7)] {
      crate::support::rows::repository(
        scratch.db(),
        name,
        "/checkouts",
        &[("owner_account", account.into())],
      )
      .await;
      store::run(
        scratch.db(),
        r#"INSERT INTO "role_agents" ("name", "role", "owner_account") VALUES ($1, 'worker', $2)"#,
        vec![format!("worker-{name}").into(), account.into()],
      )
      .await
      .unwrap();
    }

    open_runs(&scratch, &stub, &["person-bmo"]).await;

    Self {
      _scratch: scratch,
      _home: home,
      server,
    }
  }

  /// The status and body of a call under `session`, naming the account given as its caller's.
  async fn call(&self, session: &str, method: Method, path: &str, keyed: Option<i64>) -> (u16, Value) {
    let mut request = reqwest::Client::new()
      .request(method, format!("http://127.0.0.1:{}{path}", self.server.port))
      .bearer_auth(session)
      .json(&json!({}));

    if let Some(account) = keyed {
      request = request.header("owner-key", account.to_string()).header("owner-role", "administrator");
    }

    let answer = request.send().await.unwrap();
    let status = answer.status().as_u16();

    (status, answer.json().await.unwrap_or(Value::Null))
  }

  async fn read(&self, path: &str, keyed: Option<i64>) -> (u16, Value) {
    self.call("person-token", Method::GET, path, keyed).await
  }
}

fn names(listed: &Value) -> Vec<&str> {
  listed.as_array().into_iter().flatten().filter_map(|row| row["name"].as_str()).collect()
}

fn seats(roles: &Value) -> Vec<&str> {
  roles.as_array().into_iter().flatten().flat_map(|role| names(&role["agents"])).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisors_run_reads_its_own_accounts_rows_alone() {
  let stood = Stood::new().await;

  // Another account named in the headers, as its administrator, widens nothing.
  for keyed in [None, Some(7), Some(1)] {
    for (path, own) in [
      ("/repositories", "mine"),
      ("/role-agents", "worker-mine"),
      ("/supervisors", "person-bmo"),
    ] {
      let (status, body) = stood.read(path, keyed).await;

      assert_eq!((status, names(&body["items"])), (200, vec![own]), "{path} {keyed:?}: {body}");
    }

    let (status, body) = stood.read("/roles", keyed).await;

    assert_eq!((status, seats(&body["roles"])), (200, vec!["worker-mine"]), "{keyed:?}: {body}");

    let (status, body) = stood.read("/roles/worker", keyed).await;

    assert_eq!((status, names(&body["agents"])), (200, vec!["worker-mine"]), "{keyed:?}: {body}");

    for path in ["/repositories/mine", "/supervisors/person-bmo", "/role-agents/worker-mine"] {
      let (status, body) = stood.read(path, keyed).await;

      assert_eq!(status, 200, "{path} {keyed:?}: {body}");
      assert!(path.ends_with(body["name"].as_str().unwrap_or("none")), "{body}");
    }

    for path in ["/repositories/theirs", "/supervisors/other-bmo", "/role-agents/worker-theirs"] {
      let (status, body) = stood.read(path, keyed).await;

      assert_eq!(status, 404, "{path} {keyed:?}: {body}");
    }
  }

  let (status, body) = stood.read("/roles/worker?askedBy=other-bmo", None).await;

  assert_eq!((status, body["code"].as_str()), (422, Some("unknown-supervisor")), "{body}");

  let (status, body) = stood.read("/roles/worker?askedBy=person-bmo", None).await;

  assert_eq!((status, names(&body["agents"])), (200, vec!["worker-mine"]), "{body}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_of_no_accounts_supervisor_reads_nothing_and_no_run_changes_roles_agents_or_supervisors() {
  let stood = Stood::new().await;

  for session in ["job-token", "platform-token"] {
    for path in [
      "/repositories",
      "/repositories/mine",
      "/roles",
      "/roles/worker",
      "/role-agents",
      "/role-agents/worker-mine",
      "/supervisors",
      "/supervisors/person-bmo",
    ] {
      let (status, body) = stood.call(session, Method::GET, path, Some(5)).await;

      assert_eq!((status, body["code"].as_str()), (403, Some("run-withheld")), "{session} {path}: {body}");
    }
  }

  for (method, path) in [
    (Method::POST, "/roles"),
    (Method::PATCH, "/roles/worker"),
    (Method::DELETE, "/roles/worker"),
    (Method::POST, "/role-agents"),
    (Method::PATCH, "/role-agents/worker-mine"),
    (Method::DELETE, "/role-agents/worker-mine"),
    (Method::POST, "/supervisors"),
    (Method::PATCH, "/supervisors/person-bmo"),
    (Method::DELETE, "/supervisors/person-bmo"),
  ] {
    let (status, body) = stood.call("person-token", method.clone(), path, None).await;

    // The route takes no run token, so the token is judged as a unit's key, which the account service does not know.
    assert_eq!((status, body["code"].as_str()), (403, Some("forbidden")), "{method} {path}: {body}");
    assert_eq!(body["error"], "The key names no unit the account service knows", "{method} {path}");
  }
}
