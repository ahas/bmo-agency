//! The model registry read out of the store in the registry's order (docs/own-llm.md, 「Registered
//! models」), an address a custom provider laid with its provider, protocol, most and the provider's headers
//! (docs/providers.md), and a registration marked as a reranker (docs/own-llm.md, 「A reranker」).

use store::open_read;
use store::registry::{RegisteredAddress, Registration, registrations};

use crate::support::scratch::Scratch;

// Written out of order, so the reading's own order is what the test sees.
const ROWS: [&str; 9] = [
  "INSERT INTO registered_models VALUES ('local-0-1', 'Local 0.1', 'ko2', 32768, 4096, 1, 0, 200, 1)",
  "INSERT INTO registered_models VALUES ('local-model', 'Local model', 'qwen', 65536, 8192, 0, 1, 100, 0)",
  "INSERT INTO registered_model_addresses VALUES ('local-0-1', 'bravo', 2, 'http://127.0.0.1:18023/v1/chat/completions', NULL, 0, NULL)",
  "INSERT INTO registered_model_addresses (registration, node, position, url, key_file, key_owned, placed_at, role_files) VALUES ('local-0-1', 'alpha', 1, 'http://127.0.0.1:18021/v1/chat/completions', 'alpha-llm.token', 0, 1700000000, 1)",
  "INSERT INTO registered_model_addresses VALUES ('local-model', 'example-node', 1, 'https://llm.example.com/v1/chat/completions', 'registered/local-model-example-node.key', 1, NULL)",
  "UPDATE registered_models SET most_runs = 2 WHERE name = 'local-0-1'",
  "UPDATE registered_models SET reranker = 1 WHERE name = 'local-0-1'",
  "UPDATE registered_model_addresses SET provider = 'lab', node = 'lab-bravo', protocol = 'anthropic', most_runs = 1, url = 'http://127.0.0.1:18023/v1/messages' WHERE node = 'bravo'",
  r#"INSERT INTO custom_providers (name, label, protocol, added_at, headers) VALUES ('lab', 'Lab', 'anthropic', 1, '{"x-engine-mode":"steady"}')"#,
];

fn expected() -> Vec<Registration> {
  vec![
    Registration {
      name: "local-model".into(),
      label: "Local model".into(),
      model: "qwen".into(),
      context_tokens: Some(65_536),
      answer_tokens: 8_192,
      thinking: false,
      walked: true,
      keeps_research: false,
      card_service: None,
      role_files: false,
      owner_account: None,
      owner_unit: None,
      most_runs: None,
      reranker: false,
      addresses: vec![RegisteredAddress {
        node: "example-node".into(),
        url: "https://llm.example.com/v1/chat/completions".into(),
        key_file: Some("registered/local-model-example-node.key".into()),
        key_owned: true,
        placed_at: None,
        role_files: false,
        reach_port: None,
        headers: Default::default(),
        protocol: "openai".into(),
        provider: None,
        provider_node: None,
        most_runs: None,
      }],
    },
    Registration {
      name: "local-0-1".into(),
      label: "Local 0.1".into(),
      model: "ko2".into(),
      context_tokens: Some(32_768),
      answer_tokens: 4_096,
      thinking: true,
      walked: false,
      keeps_research: true,
      card_service: None,
      role_files: false,
      owner_account: None,
      owner_unit: None,
      most_runs: Some(2),
      reranker: true,
      addresses: vec![
        RegisteredAddress {
          node: "alpha".into(),
          url: "http://127.0.0.1:18021/v1/chat/completions".into(),
          key_file: Some("alpha-llm.token".into()),
          key_owned: false,
          placed_at: Some(1_700_000_000),
          role_files: true,
          reach_port: None,
          headers: Default::default(),
          protocol: "openai".into(),
          provider: None,
          provider_node: None,
          most_runs: None,
        },
        RegisteredAddress {
          node: "lab-bravo".into(),
          url: "http://127.0.0.1:18023/v1/messages".into(),
          key_file: None,
          key_owned: false,
          placed_at: None,
          role_files: false,
          reach_port: None,
          headers: [("x-engine-mode".to_owned(), "steady".to_owned())].into(),
          protocol: "anthropic".into(),
          provider: Some("lab".into()),
          provider_node: Some("bravo".into()),
          most_runs: Some(1),
        },
      ],
    },
  ]
}

#[tokio::test]
async fn the_registry_is_read_out_of_the_store_in_its_order() {
  let scratch = Scratch::new().await;

  for row in ROWS {
    scratch.run(row, vec![]).await;
  }

  let mut store = open_read(&scratch.address()).await.unwrap();
  assert_eq!(registrations(&mut store).await.unwrap(), expected());
}

#[tokio::test]
async fn a_store_whose_registry_is_not_made_yet_is_an_error_and_not_an_empty_registry() {
  let scratch = Scratch::blank().await;

  let mut store = open_read(&scratch.address()).await.unwrap();
  assert!(registrations(&mut store).await.is_err());
}

#[tokio::test]
async fn a_store_not_yet_migrated_to_the_reranker_mark_reads_as_holding_no_reranker() {
  let scratch = Scratch::new().await;

  for row in ROWS.iter().filter(|row| !row.contains("reranker")) {
    scratch.run(row, vec![]).await;
  }
  scratch.run("ALTER TABLE registered_models DROP COLUMN reranker", vec![]).await;

  let mut store = open_read(&scratch.address()).await.unwrap();
  let read = registrations(&mut store).await.unwrap();
  assert_eq!(read.len(), 2);
  assert!(read.iter().all(|one| !one.reranker), "{read:?}");
}
