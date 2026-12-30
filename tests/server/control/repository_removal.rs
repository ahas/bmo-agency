//! A repository removed in a confirmed step of two calls, by the owner alone (docs/repositories.md, 「Removing a
//! repository」): `bmo-agency repository remove` carries the route's first answer, what the removal would take and
//! its token, and its second, the removal; a token that does not stand for the removal, a caller that is not the
//! owner and a job holding a checkout are each refused, and nothing on disk is touched.

use std::path::Path;
use std::process::{Command, Output, Stdio};

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::support::minted::assert_minted;
use crate::support::rows::repository;
use crate::support::scratch::Scratch;
use crate::support::{binary, standing};

const TOKEN: &str = "secret";

/// The verb run with the control token, or with a run's session token where `session` names one.
fn remove(port: u16, home: &Path, data: &Path, session: Option<&str>, words: &[&str]) -> Output {
  let mut command = Command::new(binary::path("bmo-agency"));

  command
    .args(["repository", "remove"])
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

fn said(output: &Output) -> String {
  format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// The token the first call's last line names.
fn token_of(output: &Output) -> String {
  let stdout = String::from_utf8_lossy(&output.stdout);
  let line = stdout
    .lines()
    .find(|line| line.contains("--confirm "))
    .unwrap_or_else(|| panic!("{stdout}"));

  line.rsplit(' ').next().unwrap().to_owned()
}

async fn count(scratch: &Scratch, name: &str) -> i64 {
  scratch
    .count(r#"SELECT COUNT(*) FROM "repositories" WHERE "name" = $1"#, vec![name.into()])
    .await
}

async fn choice(scratch: &Scratch, key: &str) -> i64 {
  scratch
    .count(r#"SELECT COUNT(*) FROM "agent_base_prompts" WHERE "agent" = $1"#, vec![key.into()])
    .await
}

// A tool host on the socket given answering session records to the issuer token alone: one of the owner's
// supervisors, holding the capability, a job's, holding none, and two supervisors' issued without it.
fn session_host(socket: &Path) {
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let app = axum::Router::new().route(
    "/tool-sessions/{token}",
    axum::routing::get(
      |headers: axum::http::HeaderMap, axum::extract::Path(token): axum::extract::Path<String>| async move {
        let issuer =
          headers.get("authorization").and_then(|value| value.to_str().ok()) == Some("Bearer issuer");
        let record = match token.as_str() {
          "owner-token" => Some(("owner-supervisor", json!(["repositories.remove"]))),
          "job-token" => Some(("worker", json!([]))),
          // Records issued before the capability existed: the owner's supervisor's, and a person's supervisor's.
          "stale-token" => Some(("platform-bmo", json!(["deploy"]))),
          "person-token" => Some(("person-bmo", json!([]))),
          _ => None,
        };

        if !issuer {
          let refused = json!({ "code": "unauthorized", "error": "the token is not one the host knows" });

          return (StatusCode::UNAUTHORIZED, axum::Json(refused));
        }

        match record {
          Some((holder, capabilities)) => (
            StatusCode::OK,
            axum::Json(json!({
              "id": "record", "holderName": holder, "namespaces": [], "capabilities": capabilities,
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

#[tokio::test(flavor = "multi_thread")]
async fn a_removal_answers_what_goes_and_removes_only_at_the_call_naming_its_token() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  repository(scratch.db(), "free", "/checkouts/free", &[]).await;
  repository(scratch.db(), "other", "/checkouts/other", &[]).await;
  repository(scratch.db(), "held", "/checkouts/held", &[]).await;
  // Each repository chose a base prompt under its checkout key; the removal takes its own choice with it.
  scratch
    .run(
      r#"INSERT INTO "agent_base_prompts" ("agent", "prompt")
         VALUES ('checkout_free', 'p'), ('checkout_other', 'p')"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
                             "state", "started_at", "prompt")
         VALUES (1, 20, 7, 'harness', 1, 'held', 'running', $1, 'work')"#,
      vec![agency_server::now_ms().into()],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let (port, home, data) = (server.port, home.path(), data.as_path());

  // A job holds the repository's base checkout, so not even the first call answers a token.
  let refused = remove(port, home, data, None, &["held"]);

  assert!(!refused.status.success(), "a held repository is not removed");
  assert!(said(&refused).contains("A job holds held, a checkout of held."), "{}", said(&refused));
  assert_eq!(count(&scratch, "held").await, 1);

  // The first call lists the checkout that goes and the token, and removes nothing.
  let first = remove(port, home, data, None, &["free"]);

  assert!(first.status.success(), "{}", said(&first));
  assert!(said(&first).contains("nothing is removed yet"), "{}", said(&first));
  assert!(said(&first).contains("base checkout free: /checkouts/free"), "{}", said(&first));
  assert_eq!(count(&scratch, "free").await, 1);

  let token = token_of(&first);

  assert_minted(&token);

  // A token another repository's first call answered, or one no call answered, removes nothing and says what to
  // do instead.
  let theirs = token_of(&remove(port, home, data, None, &["other"]));

  for wrong in [theirs.as_str(), "made-up"] {
    let mismatch = remove(port, home, data, None, &["free", "--confirm", wrong]);

    assert!(!mismatch.status.success(), "{}", said(&mismatch));
    assert!(said(&mismatch).contains("does not stand for removing free"), "{}", said(&mismatch));
    assert!(said(&mismatch).contains("naming no confirmation"), "{}", said(&mismatch));
  }

  assert_eq!((count(&scratch, "free").await, count(&scratch, "other").await), (1, 1));

  // The call naming its own token removes it, and the token is spent.
  let removed = remove(port, home, data, None, &["free", "--confirm", &token]);

  assert!(removed.status.success(), "{}", said(&removed));
  assert!(said(&removed).contains("removed free"), "{}", said(&removed));
  assert_eq!(count(&scratch, "free").await, 0);
  assert_eq!(choice(&scratch, "checkout_free").await, 0, "its base prompt choice went with the row");
  assert_eq!(choice(&scratch, "checkout_other").await, 1, "another repository's choice stands");

  let gone = remove(port, home, data, None, &["free", "--confirm", &token]);

  assert!(!gone.status.success());
  assert!(said(&gone).contains("There is no repository free."), "{}", said(&gone));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repository_leaves_its_node_only_while_no_job_holds_a_checkout_of_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  repository(scratch.db(), "far", "/checkouts/far", &[("node", "node-a".into())]).await;
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
                             "state", "started_at", "prompt")
         VALUES (1, 20, 7, 'harness', 1, 'far', 'running', $1, 'work')"#,
      vec![agency_server::now_ms().into()],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let brought_back = || async {
    reqwest::Client::new()
      .patch(format!("http://127.0.0.1:{}/repositories/far", server.port))
      .bearer_auth(TOKEN)
      .json(&json!({ "nodeName": null }))
      .send()
      .await
      .unwrap()
      .status()
      .as_u16()
  };
  let placed = r#"SELECT COUNT(*) FROM "repositories" WHERE "name" = 'far' AND "node" = 'node-a'"#;

  assert_eq!(brought_back().await, 409);
  assert_eq!(scratch.count(placed, vec![]).await, 1);

  scratch.run(r#"UPDATE "jobs" SET "state" = 'done'"#, vec![]).await;

  assert_eq!(brought_back().await, 200);
  assert_eq!(scratch.count(placed, vec![]).await, 0);
}

// A run of each agent open in the ledger, and the tuple that stands for it as its owner's.
pub(super) async fn open_runs(scratch: &Scratch, stub: &crate::support::relations::Stub, agents: &[&str]) {
  use agency_server::relations::{Relation, Subject, Tuple};

  for agent in agents {
    let id = agency_server::run_ledger::open(
      scratch.db(),
      &agency_server::run_ledger::Opening {
        agent: (*agent).to_owned(),
        kind: agency_server::run_log::AgentKind::Supervisor,
        chat_id: None,
        work_unit: format!("unit-{agent}"),
        depth: 0,
        cap_ms: None,
        started_at: agency_server::now_ms(),
        started_by: None,
        search_id: None,
        round: None,
        message_id: None,
        title: None,
        stage: None,
        carried: false,
      },
    )
    .await
    .unwrap();
    let owner = scratch
      .count(r#"SELECT "owner_account" FROM "runs" WHERE "id" = $1"#, vec![id.into()])
      .await;

    stub.grant(Tuple::new(Subject::Run(id), Relation::ActFor, format!("agency/user:{owner}")));
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_owner_removes_a_repository() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let host = home.path().join("mcp-host.sock");

  std::fs::create_dir_all(&data).unwrap();
  session_host(&host);
  // Account 1 a platform administrator in the relations the account service answers.
  let stub = crate::support::relations::Stub::on(scratch.db(), &data).await;

  stub.admin(1);
  repository(scratch.db(), "kept", "/checkouts/kept", &[]).await;
  repository(scratch.db(), "mine", "/checkouts/mine", &[]).await;
  scratch
    .run(r#"UPDATE "repositories" SET "owner_account" = 5 WHERE "name" = 'mine'"#, vec![])
    .await;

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

  // The supervisors the tokens stand for each have a run open that acts for its owner, as the run's opening writes it.
  crate::support::rows::supervisor(scratch.db(), "owner-supervisor", &[]).await;
  crate::support::rows::supervisor(scratch.db(), "platform-bmo", &[]).await;
  crate::support::rows::supervisor(scratch.db(), "person-bmo", &[("owner_account", 5i64.into())]).await;
  open_runs(&scratch, &stub, &["owner-supervisor", "platform-bmo", "person-bmo"]).await;

  // A job's session holds no capability to remove, and is told who may and what to do.
  let job = remove(port, home, data, Some("job-token"), &["kept"]);

  assert!(!job.status.success(), "{}", said(&job));
  assert!(
    said(&job).contains("Removing a repository is the platform's operator's alone"),
    "{}",
    said(&job)
  );
  assert!(said(&job).contains("Ask the platform's operator"), "{}", said(&job));

  // A supervisor's record keeps what it was issued with, so the holder is read again: a platform administrator's
  // supervisor whose record was issued before the capability existed is answered the confirmation, and a person's
  // is refused.
  let stale = remove(port, home, data, Some("stale-token"), &["kept"]);

  assert!(said(&stale).contains("--confirm "), "{}", said(&stale));

  let person = remove(port, home, data, Some("person-token"), &["kept"]);

  assert!(
    said(&person).contains("Removing a repository is the platform's operator's alone"),
    "{}",
    said(&person)
  );

  // A member is refused even the repository filed under their own account.
  let answer = reqwest::Client::new()
    .delete(format!("http://127.0.0.1:{port}/repositories/mine"))
    .bearer_auth(TOKEN)
    .header("Owner-Key", "5")
    .header("Owner-Role", "member")
    .send()
    .await
    .unwrap();
  let status = answer.status().as_u16();
  let body: Value = answer.json().await.unwrap();

  assert_eq!((status, body["code"].as_str()), (403, Some("removal-withheld")), "{body}");
  assert!(body["whoMay"].is_string() && body["next"].is_string(), "{body}");

  // A platform administrator is an account the relations answer `admin` on the platform, never a key the header
  // calls one: account 5 claiming the role is refused even its own repository. Account 9, whatever it claims, is
  // answered the confirmation for the platform's repository and for another account's, a platform administrator
  // governing every row as the account service's rules say.
  stub.admin(9);

  let asked = |name: &'static str, key: &'static str, role: &'static str| async move {
    let answer = reqwest::Client::new()
      .delete(format!("http://127.0.0.1:{port}/repositories/{name}"))
      .bearer_auth(TOKEN)
      .header("Owner-Key", key)
      .header("Owner-Role", role)
      .send()
      .await
      .unwrap();
    let status = answer.status().as_u16();
    let body: Value = answer.json().await.unwrap();

    (status, body["code"].as_str().map(str::to_owned), body)
  };

  for (name, key, role, expected) in [
    ("mine", "5", "administrator", (403, "removal-withheld")),
    ("kept", "9", "member", (428, "confirmation-required")),
    ("mine", "9", "member", (428, "confirmation-required")),
  ] {
    let (status, code, body) = asked(name, key, role).await;

    assert_eq!((status, code.as_deref()), (expected.0, Some(expected.1)), "{name} by {key}: {body}");
  }

  // A token one caller was answered stands for that caller alone: the job cannot spend the deployment's.
  let first = remove(port, home, data, None, &["kept"]);
  let token = token_of(&first);
  let spent = remove(port, home, data, Some("owner-token"), &["kept", "--confirm", &token]);

  assert!(said(&spent).contains("does not stand for removing kept"), "{}", said(&spent));
  assert_eq!(count(&scratch, "kept").await, 1);

  // The owner's supervisor, holding the capability, removes it in its two calls.
  let first = remove(port, home, data, Some("owner-token"), &["kept"]);
  let token = token_of(&first);
  let removed = remove(port, home, data, Some("owner-token"), &["kept", "--confirm", &token]);

  assert!(removed.status.success(), "{}", said(&removed));
  assert_eq!((count(&scratch, "kept").await, count(&scratch, "mine").await), (0, 1));
}
