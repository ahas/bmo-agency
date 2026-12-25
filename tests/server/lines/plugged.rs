//! What plugs into the lines (docs/launch-lines.md, 「What plugs into a line」): with every service plugged in the
//! lines take what they took while the policy named those services, and with none they take the core's alone.

use std::collections::HashMap;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::lines::plugged::{self, Lines};
use agency_server::places::Ground;
use agency_server::supervisor_limits::{Limits, offered};
use harness_providers::Machine;

use crate::support::plugged::{every_service, line_host, server_files};

fn sorted(names: Vec<String>) -> Vec<String> {
  let mut names = names;

  names.sort();
  names
}

fn same(taken: Vec<String>, expected: &[&str]) {
  assert_eq!(sorted(taken), sorted(expected.iter().map(|one| (*one).to_owned()).collect()));
}

#[test]
fn with_every_service_plugged_in_each_line_takes_what_it_took_before() {
  let lines = every_service();

  same(lines.namespaces("chat"), &["bmo", "gate", "eye", "ear", "testbed", "voice", "research"]);
  same(
    lines.capabilities("chat"),
    &["room.tools", "gate.translate", "gate.reference", "research.ask"],
  );
  same(lines.namespaces("worker"), &["web", "worker", "bmo"]);
  same(lines.capabilities("worker"), &["node.exec"]);
  same(lines.shown("worker"), &["web/web_fetch", "web/web_search", "worker/todo_show"]);
  same(lines.capabilities("search"), &["room.chat", "room.tools"]);

  for line in ["search", "browse"] {
    same(lines.namespaces(line), &["bmo", "web", "eye", "research"]);
    same(
      lines.shown(line),
      &[
        "bmo/brain_learn",
        "bmo/brain_similar",
        "research/rulebook",
        "web/research",
        "web/web_fetch",
        "web/web_search",
        "eye/see",
      ],
    );
  }

  same(lines.administrator_capabilities(), &["research.owner"]);
  assert!(
    ["web.pages", "documents.file", "research.ask", "research.owner"]
      .iter()
      .all(|capability| offered(&lines).iter().any(|one| one == capability))
  );

  let home = Limits::open().over(lines.clone());

  assert!(home.keeps_server("explorer") && home.keeps_server("artifact"));
  assert!(home.namespaces("chat").contains(&"web".to_owned()));
  assert!(!home.namespaces("chat").contains(&"artifact".to_owned()));
  assert_eq!(
    home.shown("chat"),
    lines.shown("chat"),
    "nothing beside a server is shown by name at home"
  );

  let node = Limits::open().over(lines.clone()).standing_on_node(true);

  assert!(!node.keeps_server("explorer") && !node.keeps_server("artifact"));
  assert!(
    ["web", "artifact"]
      .iter()
      .all(|one| node.namespaces("chat").contains(&(*one).to_owned()))
  );
  assert!(node.shown("chat").contains(&"artifact/artifact_publish".to_owned()));
}

#[test]
fn with_nothing_plugged_in_the_lines_take_the_cores_alone() {
  let lines = Lines::default();

  same(lines.namespaces("chat"), &["bmo", "gate", "testbed"]);
  same(lines.capabilities("chat"), &["room.tools", "gate.translate", "gate.reference"]);
  same(lines.namespaces("worker"), &["worker", "bmo"]);
  same(lines.namespaces("search"), &["bmo"]);
  assert!(lines.servers().is_empty() && lines.administrator_capabilities().is_empty());
}

#[tokio::test]
async fn the_lines_are_read_from_the_tool_host_and_the_server_files_and_kept_while_the_host_is_gone() {
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let data = home.path().join("data");

  server_files(&data);
  line_host(&socket);

  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
      ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
    ],
    data,
  );
  let variables: HashMap<String, String> = HashMap::new();
  let service = Service::new(
    sea_orm::DatabaseConnection::Disconnected,
    Config::read(|name| variables.get(name).cloned()).unwrap(),
  );
  let ground = Ground::new(&service, &machine, None);
  let read = plugged::current(&ground).await;

  assert_eq!(*read, *every_service());

  std::fs::remove_file(&socket).unwrap();
  assert_eq!(plugged::current(&ground).await, read);
}
