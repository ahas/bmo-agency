//! What a run's session token reads and changes (docs/api.md, 「The control port」): a supervisor's run acts for
//! its supervisor's account alone, whatever headers it sends, changes that account's repositories in the fields a
//! run may set and its agents, and changes nothing of the roles and supervisors.

use std::process::{Command, Stdio};

use reqwest::Method;
use serde_json::{Value, json};

use super::repository_addition::{chain, session_host};
use super::repository_removal::open_runs;
use crate::support::scratch::Scratch;
use crate::support::{binary, standing};

const TOKEN: &str = "secret";

/// A server over the rows of two accounts: 5, whose supervisor's session token is `person-token`, and 7.
struct Stood {
  scratch: Scratch,
  home: tempfile::TempDir,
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
      scratch,
      home,
      server,
    }
  }

  /// The status and body of a call under `session`, naming the account given as its caller's.
  async fn call(&self, session: &str, method: Method, path: &str, keyed: Option<i64>) -> (u16, Value) {
    self.send(session, method, path, keyed, &json!({})).await
  }

  async fn send(
    &self,
    session: &str,
    method: Method,
    path: &str,
    keyed: Option<i64>,
    body: &Value,
  ) -> (u16, Value) {
    let mut request = reqwest::Client::new()
      .request(method, format!("http://127.0.0.1:{}{path}", self.server.port))
      .bearer_auth(session)
      .json(body);

    if let Some(account) = keyed {
      request = request.header("owner-key", account.to_string()).header("owner-role", "administrator");
    }

    let answer = request.send().await.unwrap();
    let status = answer.status().as_u16();

    (status, answer.json().await.unwrap_or(Value::Null))
  }

  /// The shell verb run with the session token `person-token` and no control token: whether it succeeded, what it
  /// printed and what it refused with.
  fn verb(&self, words: &[&str]) -> (bool, String, String) {
    let output = Command::new(binary::path("bmo-agency"))
      .args(words)
      .env_clear()
      .env("HOME", self.home.path())
      .env("PATH", std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_owned()))
      .env("BMO_DATA_DIR", self.home.path().join("data"))
      .env("AGENCY_CONTROL_PORT", self.server.port.to_string())
      .env("BMO_MCP_TOKEN", "person-token")
      .stdin(Stdio::null())
      .output()
      .unwrap();
    let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();

    (output.status.success(), said(&output.stdout), said(&output.stderr))
  }

  async fn read(&self, path: &str, keyed: Option<i64>) -> (u16, Value) {
    self.call("person-token", Method::GET, path, keyed).await
  }

  async fn change(&self, session: &str, name: &str, body: Value) -> (u16, Value) {
    self.send(session, Method::PATCH, &format!("/repositories/{name}"), None, &body).await
  }

  /// The owner an agent's row is filed under and its label, none where no row stands.
  async fn agent(&self, name: &str) -> Option<(Option<i64>, Option<String>)> {
    store::one(
      self.scratch.db(),
      r#"SELECT "owner_account", "label" FROM "role_agents" WHERE "name" = $1"#,
      vec![name.into()],
    )
    .await
    .unwrap()
    .map(|row| (row.try_get("", "owner_account").unwrap(), row.try_get("", "label").unwrap()))
  }

  /// What the row keeps of the fields a change may or may not write.
  async fn row(&self, name: &str) -> Value {
    let row = store::one(
      self.scratch.db(),
      r#"SELECT "owner_account", "path", "label", "preamble", "dev_command", "prefix_documents", "host"
         FROM "repositories" WHERE "name" = $1"#,
      vec![name.into()],
    )
    .await
    .unwrap()
    .unwrap();
    let text = |column: &str| row.try_get::<Option<String>>("", column).unwrap();

    json!({
      "owner": row.try_get::<Option<i64>>("", "owner_account").unwrap(),
      "path": text("path"),
      "label": text("label"),
      "preamble": text("preamble"),
      "devCommand": text("dev_command"),
      "prefixDocuments": text("prefix_documents"),
      "host": row.try_get::<i64>("", "host").unwrap(),
    })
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

  // Seats on a road no login answers: the reasons a run reads name the seats its account reaches alone.
  stood
    .scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'claude-code', "model" = 'claude-opus-5-5'"#,
      vec![],
    )
    .await;

  let (status, body) = stood.read("/roles/worker", None).await;
  let why = body["waitingFor"].as_str().unwrap_or_default();

  assert_eq!(status, 200, "{body}");
  assert!(why.contains("worker-mine: ") && !why.contains("worker-theirs"), "{body}");

  let (status, body) = stood.read("/roles/worker?askedBy=other-bmo", None).await;

  assert_eq!((status, body["code"].as_str()), (422, Some("unknown-supervisor")), "{body}");

  let (status, body) = stood.read("/roles/worker?askedBy=person-bmo", None).await;

  assert_eq!((status, names(&body["agents"])), (200, vec!["worker-mine"]), "{body}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_of_no_accounts_supervisor_reads_nothing_and_no_run_changes_roles_or_supervisors() {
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

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisors_run_adds_changes_and_removes_its_own_accounts_agents_alone() {
  let stood = Stood::new().await;

  store::run(
    stood.scratch.db(),
    r#"INSERT INTO "role_agents" ("name", "role", "owner_account") VALUES ('worker-platform', 'worker', NULL)"#,
    vec![],
  )
  .await
  .unwrap();
  stood
    .scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account")
         VALUES ('five', 'five', 1, 1, 'directory', '/logins/five', 0, 5)"#,
      vec![],
    )
    .await;

  // An add naming no owner is filed under the run's account, whose own login its road may then name.
  for (name, road) in [
    ("added", json!({})),
    (
      "roaded",
      json!({ "provider": "claude-code", "model": "claude-opus-5", "account": "five" }),
    ),
  ] {
    let mut body = road;

    body["name"] = name.into();
    body["role"] = "worker".into();

    let (status, answered) = stood.send("person-token", Method::POST, "/role-agents", None, &body).await;

    assert_eq!(status, 201, "{name}: {answered}");
    assert_eq!(stood.agent(name).await.map(|row| row.0), Some(Some(5)), "{name}");
  }

  let theirs = json!({ "name": "refused", "role": "worker", "ownerAccount": 7 });
  let (status, body) = stood.send("person-token", Method::POST, "/role-agents", Some(1), &theirs).await;

  assert_eq!(status, 403, "{body}");
  assert_eq!(stood.agent("refused").await, None);

  let change = json!({ "label": "Changed" });

  for (name, owner) in [("worker-theirs", Some(7)), ("worker-platform", None)] {
    for method in [Method::PATCH, Method::DELETE] {
      let path = format!("/role-agents/{name}");
      let (status, body) = stood.send("person-token", method.clone(), &path, Some(1), &change).await;

      assert_eq!((status, body["code"].as_str()), (403, Some("forbidden")), "{method} {name}: {body}");
      assert_eq!(stood.agent(name).await, Some((owner, None)), "{method} {name}");
    }
  }

  let added = json!({ "name": "refused", "role": "worker" });

  for session in ["job-token", "platform-token"] {
    for (method, path) in [
      (Method::POST, "/role-agents"),
      (Method::PATCH, "/role-agents/worker-mine"),
      (Method::DELETE, "/role-agents/worker-mine"),
    ] {
      let (status, body) = stood.send(session, method.clone(), path, Some(5), &added).await;

      assert_eq!(
        (status, body["code"].as_str()),
        (403, Some("run-withheld")),
        "{session} {method}: {body}"
      );
    }
  }

  assert_eq!(stood.agent("refused").await, None);
  assert_eq!(stood.agent("worker-mine").await, Some((Some(5), None)));

  let (status, body) = stood.send("person-token", Method::PATCH, "/role-agents/added", None, &change).await;

  assert_eq!(status, 200, "{body}");
  assert_eq!(stood.agent("added").await, Some((Some(5), Some("Changed".to_owned()))));

  let (status, body) = stood.call("person-token", Method::DELETE, "/role-agents/added", None).await;

  assert_eq!(status, 204, "{body}");
  assert_eq!(stood.agent("added").await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisors_run_changes_its_own_accounts_repository_in_the_fields_a_run_may_set() {
  let stood = Stood::new().await;
  let data = stood.home.path().join("data");
  let work = data.join("agent-workspaces/person-bmo/scratch");
  let outside = stood.home.path().join("outside");

  std::fs::create_dir_all(work.join("checkout")).unwrap();
  std::fs::create_dir_all(&outside).unwrap();
  std::os::unix::fs::symlink(&outside, work.join("link")).unwrap();

  let (status, body) = stood
    .change("person-token", "mine", json!({ "label": "Mine", "preamble": "Read the notes." }))
    .await;

  assert_eq!(
    (status, body["label"].as_str(), body["preamble"].as_str()),
    (200, Some("Mine"), Some("Read the notes.")),
    "{body}"
  );

  let (status, body) = stood.change("person-token", "mine", json!({ "path": work.join("checkout") })).await;
  let real = std::fs::canonicalize(work.join("checkout")).unwrap();

  assert_eq!((status, body["path"].as_str()), (200, real.to_str()), "{body}");

  let kept = stood.row("mine").await;

  for path in [outside.clone(), work.join("link"), work.join("missing")] {
    let (status, body) = stood.change("person-token", "mine", json!({ "path": path })).await;

    assert_eq!((status, body["code"].as_str()), (403, Some("path-outside-ground")), "{path:?}: {body}");
  }

  for (field, value) in [
    ("host", json!(true)),
    ("ownerAccount", json!(7)),
    ("ownerUnit", json!(1)),
    ("nodeName", Value::Null),
    ("nodeCheckouts", json!([])),
    ("pin", Value::Null),
    ("sampling", json!({})),
    ("downgradeHeal", json!(false)),
    ("bench", json!(true)),
    ("devCommand", json!("cat /etc/hostname")),
    ("prefixDocuments", json!(["/etc/hostname"])),
  ] {
    let mut asked = json!({ "label": "Refused" });

    asked[field] = value;

    let (status, body) = stood.change("person-token", "mine", asked).await;

    assert_eq!((status, body["field"].as_str()), (400, Some(field)), "{body}");
    assert!(
      body["error"].as_str().unwrap().ends_with(&format!("set {field} from the console.")),
      "{body}"
    );
  }

  for (session, name, code) in [
    ("person-token", "theirs", "forbidden"),
    ("job-token", "mine", "addition-withheld"),
    ("platform-token", "mine", "addition-withheld"),
  ] {
    let before = stood.row(name).await;
    let (status, body) = stood.change(session, name, json!({ "label": "Refused" })).await;

    assert_eq!((status, body["code"].as_str()), (403, Some(code)), "{session} {name}: {body}");
    assert_eq!(stood.row(name).await, before, "{session} {name}");
  }

  assert_eq!(stood.row("mine").await, kept, "a refused change writes nothing");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shell_verbs_of_a_supervisors_run_take_the_steps_its_session_token_takes() {
  let stood = Stood::new().await;

  for (words, printed) in [
    (&["repository", "list"][..], "mine"),
    (&["repository", "show", "mine"], r#""name": "mine""#),
    (&["repository", "set", "mine", "--set", "label=Shell"], r#""label": "Shell""#),
    (&["role", "list"], "worker"),
    (&["role", "show", "worker"], r#""name": "worker-mine""#),
    (&["role-agent", "list"], "worker-mine"),
    (&["role-agent", "show", "worker-mine"], r#""name": "worker-mine""#),
    (&["role-agent", "add", "shell", "--set", "role=worker"], r#""name": "shell""#),
    (&["role-agent", "set", "shell", "--set", "label=Shelled"], r#""label": "Shelled""#),
    (&["role-agent", "remove", "shell"], "shell"),
    (&["supervisor", "list"], "person-bmo"),
    (&["supervisor", "show", "person-bmo"], r#""name": "person-bmo""#),
  ] {
    let (ran, out, refused) = stood.verb(words);

    assert!(ran, "{words:?}: {refused}");
    assert!(out.contains(printed), "{words:?}: {out}");
    assert!(!out.contains("theirs") && !out.contains("other-bmo"), "{words:?}: {out}");
  }

  assert_eq!(stood.row("mine").await["label"], "Shell");

  for words in [
    &["role", "set", "worker", "--set", "label=Refused"][..],
    &["role", "add", "extra"],
    &["role", "remove", "worker"],
    &["role", "move", "worker", "0"],
    &["role-agent", "road", "remove", "worker-mine", "0"],
    &["supervisor", "set", "person-bmo", "--set", "label=Refused"],
  ] {
    let (ran, out, refused) = stood.verb(words);

    assert!(!ran, "{words:?}: {out}");
    assert!(
      refused.contains(
        "a session token does not take this step; it is the console's or the platform operator's."
      ),
      "{words:?}: {refused}"
    );
  }
}
