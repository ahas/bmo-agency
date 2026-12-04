//! A supervisor's tools on a node and the capabilities that operate the platform (docs/person-nodes.md, 「A
//! supervisor's tools on a node」 and 「Who reaches a node」): a person's supervisor, whose program stands on a node,
//! is handed the tool host's namespaces carrying the work of the servers that run with this machine's addresses and
//! secrets, and holds none of `deploy`, `research.owner`, `agents.manage`, `nodes.manage`, `accounts.manage` and
//! `repositories.remove`; the administrator's supervisors and the deployment's own keep their servers and hold all
//! six, their records naming the role agent tools' namespace. Beside the servers a supervisor runs at home stands
//! the tool host's `web` namespace, the one carrying entries its own servers do not
//! (docs/supervisors.md, 「What each capability stands for」).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use agency_server::lines::Trees;
use agency_server::lines::chat::mcp_config;
use agency_server::places::Ground;
use agency_server::supervisor_limits::Limits;
use serde_json::{Value, json};

use crate::support::grounds::seeded_with;
use crate::support::rows;
use crate::support::scratch::Scratch;

// A tool host standing in on `socket` that answers every record it is asked to issue and keeps it.
fn issuing_host(socket: &Path) -> Arc<Mutex<Vec<Value>>> {
  let issued = Arc::new(Mutex::new(Vec::new()));
  let kept = issued.clone();
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let app = axum::Router::new().route(
    "/tool-sessions",
    axum::routing::post(move |axum::Json(mut record): axum::Json<Value>| {
      let kept = kept.clone();

      async move {
        kept.lock().unwrap().push(record.clone());
        record["token"] = json!("a-token");
        for (field, empty) in [("shown", json!([])), ("variables", json!({})), ("labels", json!({}))] {
          if record.get(field).is_none() {
            record[field] = empty;
          }
        }
        record["createdAt"] = json!(1);
        record["expiresAt"] = Value::Null;

        (axum::http::StatusCode::CREATED, axum::Json(record))
      }
    }),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  issued
}

// A ground whose tool host keeps every record it is asked to issue, on a deployment naming the chat line's own
// servers beside that host.
async fn issuing_ground(scratch: &Scratch, home: &Path) -> (Ground, Arc<Mutex<Vec<Value>>>) {
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let socket = home.join("mcp-host.sock");
  let issued = issuing_host(&socket);
  let more = BTreeMap::from([
    ("BMO_MCP_HOST_SOCKET".to_owned(), at(&socket)),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
    ("BMO_JOB_PLUGIN".to_owned(), "/opt/bmo-job".to_owned()),
    ("BMO_JOB_URL".to_owned(), "http://[::1]:1".to_owned()),
    ("BMO_AGENCY_URL".to_owned(), "http://[::1]:2".to_owned()),
    ("BMO_EXPLORER_PLUGIN".to_owned(), "/opt/bmo-explorer".to_owned()),
    ("BMO_DATA_DIR".to_owned(), at(&home.join("data"))),
  ]);

  (seeded_with(scratch.db(), home, &more).await, issued)
}

// The record a chat run of `agent` is issued, as the standing-in tool host kept it.
async fn issued_for(ground: &Ground, issued: &Arc<Mutex<Vec<Value>>>, agent: &'static str) -> Value {
  let env = BTreeMap::from([("BMO_TURN_AGENT".to_owned(), agent.to_owned())]);

  agency_server::lines::token::issue_for_run(ground, "chat", agent, "/tmp", &env, None, u64::MAX)
    .await
    .unwrap();

  issued.lock().unwrap().pop().expect("a record was issued")
}

fn words(record: &Value, field: &str) -> Vec<String> {
  record[field]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|word| word.as_str().map(str::to_owned))
    .collect()
}

// "a person's supervisor holds no capability that operates the platform, and its program on a node is handed the
// tool host's namespaces in place of the servers it could not start there; the administrator's and the deployment's
// own supervisors hold every such capability and keep their servers"
#[tokio::test]
async fn a_member_s_record_reaches_the_hosted_tools_and_holds_no_capability_that_operates_the_platform() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let (ground, issued) = issuing_ground(&scratch, home.path()).await;

  scratch
    .run(r#"INSERT INTO "settings" ("key", "value") VALUES ('users_administrator', '9')"#, vec![])
    .await;
  rows::supervisor(db, "u60", &[("owner_account", 60i64.into())]).await;
  rows::supervisor(db, "u9", &[("owner_account", 9i64.into())]).await;
  rows::supervisor(db, "keeper", &[]).await;
  rows::supervisor(db, "unit-keeper", &[("owner_unit", 5i64.into())]).await;
  scratch
    .run(
      r#"INSERT INTO "person_nodes" ("owner_account", "node", "co_owned", "set_at") VALUES ('60', 'u60', false, 1)"#,
      vec![],
    )
    .await;

  let issue = |agent: &'static str| issued_for(&ground, &issued, agent);

  let member = issue("u60").await;
  let capabilities = words(&member, "capabilities");
  let namespaces = words(&member, "namespaces");
  let shown = words(&member, "shown");

  for operating in [
    "deploy",
    "research.owner",
    "agents.manage",
    "nodes.manage",
    "accounts.manage",
    "repositories.remove",
  ] {
    assert!(!capabilities.contains(&operating.to_owned()), "{operating}: {member}");
  }
  for hosted in ["jobs.file", "documents.file", "web.read", "room.tools"] {
    assert!(capabilities.contains(&hosted.to_owned()), "{hosted}: {member}");
  }
  for namespace in ["agency", "artifact", "web", "bmo"] {
    assert!(namespaces.contains(&namespace.to_owned()), "{namespace}: {member}");
  }
  for entry in ["agency/file_item", "artifact/artifact_publish", "web/web_fetch", "bmo/say"] {
    assert!(shown.contains(&entry.to_owned()), "{entry}: {member}");
  }
  assert!(member["grants"].as_array().is_none_or(Vec::is_empty), "{member}");

  // A supervisor filed under an organisation unit names no account, yet is the unit's, never the administrator's.
  let unit = issue("unit-keeper").await;

  for operating in &policy::person_nodes::PERSON_NODES.administrator_capabilities {
    assert!(!words(&unit, "capabilities").contains(operating), "{operating}: {unit}");
  }
  for namespace in &policy::person_nodes::PERSON_NODES.administrator_namespaces {
    assert!(!words(&unit, "namespaces").contains(namespace), "{namespace}: {unit}");
  }
  assert!(unit["grants"].as_array().is_none_or(Vec::is_empty), "{unit}");

  for agent in ["u9", "keeper"] {
    let record = issue(agent).await;
    let capabilities = words(&record, "capabilities");
    let namespaces = words(&record, "namespaces");

    for operating in [
      "deploy",
      "research.owner",
      "agents.manage",
      "nodes.manage",
      "accounts.manage",
      "repositories.remove",
    ] {
      assert!(capabilities.contains(&operating.to_owned()), "{agent} {operating}: {record}");
    }
    assert!(!capabilities.contains(&"jobs.file".to_owned()), "{agent}: {record}");
    assert!(!namespaces.contains(&"artifact".to_owned()), "{agent} artifact: {record}");
    // The tool host's `web` namespace stands beside the explorer server, which the record's own servers keep at
    // home, and is reached with `bmo use`: shown by no name, so its search and fetch are not shown twice.
    assert!(namespaces.contains(&"web".to_owned()), "{agent} web: {record}");
    assert!(capabilities.contains(&"web.read".to_owned()), "{agent} web.read: {record}");
    assert!(
      !words(&record, "shown").iter().any(|entry| entry.starts_with("web/")),
      "{agent}: {record}"
    );
    // The role agent tools' namespace, which the record names beside the line's while its program keeps agency's
    // own server under the same name.
    assert!(namespaces.contains(&"agency".to_owned()), "{agent}: {record}");
  }

  // The configuration of the member's program, which stands on its node, names the tool host's namespaces in place
  // of the servers that run with this machine's addresses and secrets; the deployment's own keeps those servers.
  let config = |agent: &'static str| {
    let ground = &ground;

    async move {
      let limits = Limits::of(&ground.db, agent).await.unwrap();
      let path = mcp_config(ground, &Trees::of(ground), agent, agent, &limits, &[]).unwrap();
      let config: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

      config["mcpServers"].clone()
    }
  };
  let on_node = config("u60").await;

  for server in ["job", "explorer"] {
    assert!(on_node[server].is_null(), "{server}: {on_node}");
  }
  for namespace in ["agency", "web", "artifact"] {
    assert_eq!(on_node[namespace]["type"], "http", "{namespace}: {on_node}");
    assert!(
      on_node[namespace]["url"].as_str().unwrap().ends_with(&format!("/mcp/{namespace}")),
      "{on_node}"
    );
  }

  let at_home = config("keeper").await;

  assert_eq!(at_home["agency"]["type"], "stdio", "{at_home}");
  assert!(at_home["job"].is_object() && at_home["explorer"].is_object(), "{at_home}");
  assert_eq!(at_home["web"]["type"], "http", "{at_home}");
  assert!(at_home["web"]["url"].as_str().unwrap().ends_with("/mcp/web"), "{at_home}");

  // A tool limit closes what stands in on a node as it closes the servers at home.
  let limited = Limits::new(true, true, Some(vec!["web.pages".to_owned()])).standing_on_node(true);

  assert_eq!(limited.namespaces("chat").iter().filter(|name| *name == "web").count(), 1);
  assert!(!limited.namespaces("chat").contains(&"agency".to_owned()));
  assert!(!limited.keeps_server("explorer") && !limited.keeps_server("agency"));
}

// A supervisor standing at home holds the tool host's `web` namespace and the `web.read` capability with a limit
// naming `web.pages`, and neither with one leaving it out, its record showing nothing under the namespace either
// way (docs/supervisors.md, 「What each capability stands for」).
#[tokio::test]
async fn a_supervisor_at_home_holds_the_web_namespace_only_with_web_pages() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, issued) = issuing_ground(&scratch, home.path()).await;

  for (name, allowed, holds) in [
    ("web-held", ["web.pages"].to_vec(), true),
    ("web-closed", ["room.chat"].to_vec(), false),
  ] {
    // Of the owner's own account, so its program stands at home and not on an isolation node.
    rows::supervisor(scratch.db(), name, &[]).await;

    agency_server::control::supervisor_settings::saved(
      scratch.db(),
      &json!({ "agent": name, "toolsAllowed": allowed }),
      "tester",
    )
    .await
    .unwrap();

    let record = issued_for(&ground, &issued, name).await;

    assert_eq!(words(&record, "namespaces").contains(&"web".to_owned()), holds, "{name}: {record}");
    assert_eq!(
      words(&record, "capabilities").contains(&"web.read".to_owned()),
      holds,
      "{name}: {record}"
    );
    assert!(
      !words(&record, "shown").iter().any(|entry| entry.starts_with("web/")),
      "{name}: nothing under the namespace is shown by name: {record}"
    );
  }
}
