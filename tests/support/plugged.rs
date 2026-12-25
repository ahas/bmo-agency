//! What plugs into the lines of a deployment with every service: the tool host's part of each line, as its placed
//! tools state it, and the server files its services write.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use agency_server::lines::plugged::{HarnessServer, Lines};
use serde_json::{Value, json};

fn web_reading() -> Value {
  json!({
    "namespaces": ["eye", "research", "web"],
    "shown": ["eye/see", "research/rulebook", "web/research", "web/web_fetch", "web/web_search"],
    "branches": ["web/research"],
    "capabilities": ["room.tools"],
    "held": {},
  })
}

fn answer(line: &str) -> Value {
  let none = json!({ "namespaces": [], "shown": [], "branches": [], "capabilities": [], "held": {} });

  match line {
    "chat" => json!({
      "namespaces": ["ear", "eye", "research", "voice"],
      "shown": [],
      "branches": [],
      "capabilities": ["research.ask", "room.tools"],
      "held": {
        "documents.file": {
          "namespaces": ["artifact"],
          "shown": ["artifact/artifact_publish", "artifact/artifact_search", "artifact/artifact_share"],
          "branches": [],
          "capabilities": ["documents.file"],
        },
        "web.pages": {
          "namespaces": ["web"],
          "shown": ["web/web_fetch", "web/web_search"],
          "branches": [],
          "capabilities": ["web.read"],
        },
      },
    }),
    "search" | "browse" => web_reading(),
    "worker" => json!({
      "namespaces": ["bmo", "web"],
      "shown": ["web/web_fetch", "web/web_search"],
      "branches": [],
      "capabilities": ["node.exec"],
      "held": {},
    }),
    "administrator" => json!({
      "namespaces": ["research"],
      "shown": [],
      "branches": [],
      "capabilities": ["research.owner"],
      "held": {},
    }),
    _ => none,
  }
}

const ARTIFACT: &str = r#"command = "/opt/bmo-artifact"
args = []
held = "documents.file"
owner = true

[env]
BMO_ARTIFACT_TOKEN_FILE = "/data/env/artifact.token"
HOME = "/home/tester"
"#;

const EXPLORER: &str = r#"command = "/opt/bmo-explorer"
args = ["mcp", "--data-root", "/data"]
held = "web.pages"
hosted_at_home = true

[env]
HOME = "/home/tester"
"#;

/// The server files written into a data root.
pub fn server_files(data_root: &Path) {
  let folder = data_root.join("env/harness-servers");

  std::fs::create_dir_all(&folder).unwrap();
  std::fs::write(folder.join("artifact.toml"), ARTIFACT).unwrap();
  std::fs::write(folder.join("explorer.toml"), EXPLORER).unwrap();
}

fn servers() -> Vec<HarnessServer> {
  let home = tempfile::tempdir().unwrap();

  server_files(home.path());
  agency_server::lines::plugged::servers(home.path())
}

/// The lines with every service plugged in.
pub fn every_service() -> Arc<Lines> {
  let parts: BTreeMap<String, Value> = ["chat", "search", "browse", "worker", "administrator"]
    .map(|line| (line.to_owned(), answer(line)))
    .into();
  let parts = serde_json::from_value(serde_json::to_value(parts).unwrap()).unwrap();

  Arc::new(Lines::new(parts, servers()))
}

/// A tool host answering each line's part on a socket.
pub fn line_host(socket: &Path) {
  let _ = std::fs::remove_file(socket);
  let listener = tokio::net::UnixListener::bind(socket).unwrap();

  tokio::spawn(async move { axum::serve(listener, routes()).await.unwrap() });
}

/// The route a stand-in tool host answers the lines' parts on.
pub fn routes() -> axum::Router {
  axum::Router::new().route(
    "/lines/{line}",
    axum::routing::get(|axum::extract::Path(line): axum::extract::Path<String>| async move {
      axum::Json(answer(&line))
    }),
  )
}
