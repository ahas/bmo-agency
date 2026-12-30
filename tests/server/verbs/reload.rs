//! What a reload sorts the documents named by: which ship with the code, and which a chat session's system
//! prompt carries. Agency holds no persona, so no persona file is one of its documents. What moved is told to
//! the running server, and said to be told only where the server took it.

use std::path::Path;
use std::process::{Command, Output, Stdio};

use agency_server::verbs::reload::{Places, is_chat_prompt_document, tree_documents};
use policy::chat_line::CHAT_LINE;
use serde_json::{Value, json};

use crate::support::scratch::Scratch;
use crate::support::{binary, standing};

const TOKEN: &str = "secret";

#[test]
fn only_the_rulebooks_and_the_agent_documents_ship_with_the_code() {
  let named = [
    "prompts/rules/answer-shape.md",
    "prompts/agents/chat/system.md",
    "prompts/harness.md",
    "prompts/persona/base.md",
    "prompts/rules/notes.txt",
    "prompts/base/dsh.md",
  ]
  .map(str::to_owned);

  assert_eq!(
    tree_documents(&named),
    ["prompts/rules/answer-shape.md", "prompts/agents/chat/system.md", "prompts/harness.md"]
  );
}

#[test]
fn a_chat_session_is_given_its_system_documents() {
  assert!(is_chat_prompt_document("prompts/rules/answer-shape.md"));
  assert!(is_chat_prompt_document("prompts/agents/chat/system.md"));
  // The platform's harness opening opens the chat session's system prompt.
  assert!(is_chat_prompt_document("prompts/harness.md"));
  assert!(!is_chat_prompt_document("prompts/persona/base.md"));
  // The rulebook of a stored document the session files or rewrites is read into its system prompt.
  assert!(is_chat_prompt_document("prompts/rules/document-writing.md"));
  assert!(is_chat_prompt_document("prompts/maintainer/supervisor.md"));
  assert!(!is_chat_prompt_document("prompts/maintainer/roles/scout.md"));
}

// Every rulebook the chat line's policy names for a session stands among the documents whose move marks a
// chat prompt moved, so a rulebook added to the line tells the sessions reading it.
#[test]
fn every_rulebook_the_chat_line_names_moves_a_chat_prompt() {
  for (folder, names) in [
    ("rules", &CHAT_LINE.system.rulebooks),
    ("platform", &CHAT_LINE.system.platform),
    ("rules", &CHAT_LINE.system.account),
  ] {
    for name in names {
      assert!(is_chat_prompt_document(&format!("prompts/{folder}/{name}.md")), "{name}");
    }
  }
}

#[test]
fn a_document_of_the_deploy_tree_is_named_alike_through_its_link_and_its_release() {
  let places = Places {
    tree: "/releases/one".into(),
    brain: "/data/brain".into(),
    deploy: "/installed/deploy".into(),
    checkouts: vec![],
    here: "/elsewhere".into(),
  };

  assert_eq!(places.named("/installed/deploy/prompts/harness.md"), "prompts/harness.md");
  assert_eq!(places.named("/releases/one/prompts/harness.md"), "prompts/harness.md");
  assert_eq!(places.named("/data/brain/knowledge/index.md"), "/data/brain/knowledge/index.md");
}

fn reload(port: u16, home: &Path, data: &Path, store: &str, token: &str, document: &str) -> Output {
  Command::new(binary::path("bmo-agency"))
    .args(["reload", "--path", document])
    .env_clear()
    .env("HOME", home)
    .env("PATH", std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_owned()))
    .env("BMO_DATA_DIR", data)
    .env("BMO_ARCHIVE_URL", store)
    .env("AGENCY_CONTROL_PORT", port.to_string())
    .env("AGENCY_CONTROL_TOKEN", token)
    .stdin(Stdio::null())
    .output()
    .unwrap()
}

// A run that did not reach the server's taking of the move: it fails, names the document, and claims nothing.
fn assert_untold(output: &Output, document: &str) {
  let said = String::from_utf8_lossy(&output.stdout);
  let refused = String::from_utf8_lossy(&output.stderr);

  assert!(!output.status.success(), "{said}");
  assert!(!said.contains("told agency") && !said.contains("nothing told"), "{said}");
  assert!(refused.contains(document), "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_is_said_to_be_told_only_where_the_server_took_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let document = data.join("brain/knowledge/index.md").to_string_lossy().into_owned();
  let run = |port, token| reload(port, home.path(), &data, &scratch.address(), token, &document);
  let told = run(server.port, TOKEN);
  let said = String::from_utf8_lossy(&told.stdout);

  assert!(told.status.success(), "{}", String::from_utf8_lossy(&told.stderr));
  assert!(said.contains(&format!("reload: told agency {document} moved")), "{said}");

  let kept: Value = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{}/events?after=0&kinds=document-move.created", server.port))
    .bearer_auth(TOKEN)
    .header("accept", "application/json")
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();

  assert_eq!(kept["items"][0]["data"]["paths"], json!([document]), "{kept}");

  // A server that refuses the call, and a port nothing listens on.
  assert_untold(&run(server.port, "another"), &document);

  let unheard = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();

  assert_untold(&run(unheard, TOKEN), &document);
}
