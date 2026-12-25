//! A runner line's configuration, the servers it names on the tool host; the directory its run goes out in;
//! and the prompt files the server sweeps as it starts.

use crate::support::plugged::every_service;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;
use std::time::{Duration, SystemTime};

use agency_server::lines::runner::*;
use agency_server::lines::{Trees, sweep_prompts, worker};
use agency_server::places::Ground;
use harness_providers::Machine;

use crate::support::common;
use crate::support::common::Scratch;

// A ground on the store whose agents root and data root stand under `home`, on this checkout's documents.
fn ground(scratch: &Scratch, home: &Path) -> Ground {
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home)),
      ("BMO_AGENTS_DIR".to_owned(), at(&home.join("agents"))),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.join("data"),
  );

  Ground::new(&common::service(scratch, &[]), &machine, None)
}

#[test]
fn a_line_names_its_namespaces_alone_on_the_host_behind_the_run_s_token() {
  let server = |namespace: &str| {
    format!(
      "  \"{namespace}\": {{\n    \"type\": \"http\",\n    \"url\": \"http://127.0.0.1:3290/mcp/{namespace}\",\n    \"headers\": {{\n      \"Authorization\": \"Bearer ${{BMO_MCP_TOKEN}}\"\n    }}\n  }}"
    )
  };

  // In the order the deployment's writer writes them, which the line's prefix is read off. The toolbook is
  // the host's own face `bmo use` asks, never a server named in a line's configuration.
  assert_eq!(
    servers_on(3290, &["web", "worker"]).pretty(),
    format!("{{\n{},\n{}\n}}", server("web"), server("worker"))
  );
  assert!(!servers_on(3290, &["web", "worker"]).pretty().contains("toolbook"));
}

#[tokio::test]
async fn a_line_s_configuration_is_written_again_only_where_the_file_holds_something_else() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, home.path());
  let written = || worker::mcp_config(&ground, &Trees::of(&ground), &every_service()).unwrap();

  let path = written();
  let composed = std::fs::read_to_string(&path).unwrap();

  std::fs::write(&path, r#"{ "mcpServers": { "old": {} } }"#).unwrap();
  written();
  assert_eq!(std::fs::read_to_string(&path).unwrap(), composed);

  let file = std::fs::metadata(&path).unwrap().ino();

  written();
  assert_eq!(std::fs::metadata(&path).unwrap().ino(), file, "the same words are not published again");
}

#[tokio::test]
async fn a_runner_line_s_run_finds_its_directory_made() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, home.path());

  let run = given_run(&ground, &Trees::of(&ground), "plain", "Say it.", ("m", "low", "standard"))
    .await
    .unwrap();

  assert_eq!(run.cwd, home.path().join("agents").join("plain"));
  assert!(run.cwd.is_dir());
}

#[test]
fn the_sweep_takes_old_prompt_files_no_written_program_names() {
  let home = tempfile::tempdir().unwrap();
  let agents = home.path().join("agents");
  let data = home.path().join("data");
  let prompts = agents.join("prompts");
  let place = data.join("agent-places").join("pal");

  std::fs::create_dir_all(&prompts).unwrap();
  std::fs::create_dir_all(&place).unwrap();

  let [flagged, needed, restarted, unnamed] =
    ["flagged.md", "needed.md", "restarted.md", "unnamed.md"].map(|name| prompts.join(name));

  for file in [&flagged, &needed, &restarted, &unnamed] {
    std::fs::write(file, "words\n").unwrap();
  }

  std::fs::write(
    place.join("program.json"),
    serde_json::json!({
      "identity": "one",
      "command": { "args": ["program", format!("instructions_file={}", flagged.display())], "cwd": "/" },
      "restart": { "args": ["program", restarted], "cwd": "/" },
      "needs": [needed],
    })
    .to_string(),
  )
  .unwrap();

  sweep_prompts(&agents, &data, SystemTime::now());
  assert!(unnamed.exists(), "a file written within the day stays");

  sweep_prompts(&agents, &data, SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60));
  assert_eq!(
    [&flagged, &needed, &restarted, &unnamed].map(|file| file.exists()),
    [true, true, true, false]
  );
}
