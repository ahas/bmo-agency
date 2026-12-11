use harness_providers::Provider;
use harness_providers::claude_code::ClaudeCode;

use agency_server::lines::standing::{fold_share_within, gateway_headers, threshold_share};

#[test]
fn a_run_on_the_gateway_names_its_sampling_and_its_programs_long_tools_and_no_wait() {
  let tools = ClaudeCode.long_tools();

  assert_eq!(tools, ["Bash", "Agent", "Task", "WebFetch", "WebSearch"]);
  assert_eq!(
    gateway_headers(Some(r#"{"top_k":20}"#), tools, None, None),
    [
      r#"x-bmo-sampling: {"top_k":20}"#,
      "x-bmo-long-tools: Bash,Agent,Task,WebFetch,WebSearch",
    ]
  );
  assert_eq!(
    gateway_headers(None, &[], None, Some(32_000)),
    ["x-bmo-thinking-budget: 32000"],
    "a road's thinking budget goes to the gateway on every request"
  );
  assert!(gateway_headers(None, &[], None, None).is_empty(), "a request names no wait");
  assert_eq!(
    gateway_headers(None, &[], Some("chat"), None),
    ["x-bmo-role: chat"],
    "a run whose work key names a role says it on every request"
  );
}

#[test]
fn a_seat_s_threshold_lowers_the_fold_share_and_never_raises_it() {
  assert_eq!(fold_share_within(524_288, 16_000, Some(0.48)), "48.0000");
  assert_eq!(fold_share_within(524_288, 16_000, Some(0.99)), "96.9482");
  assert_eq!(fold_share_within(524_288, 16_000, None), "96.9482");
}

#[test]
fn a_threshold_is_the_percent_claude_code_reads_rounded_to_its_fraction() {
  assert_eq!(threshold_share(0.16), "16.0000");
  assert_eq!(threshold_share(0.48), "48.0000");
  assert_eq!(threshold_share(0.85), "85.0000");
  assert_eq!(threshold_share(1.0), "100.0000");
}

#[test]
fn the_fold_share_is_what_the_answer_ceiling_leaves_of_the_window_rounded_down() {
  assert_eq!(fold_share_within(262_144, 32_768, None), "87.5000");
  assert_eq!(fold_share_within(3, 1, None), "66.6666");
  assert_eq!(fold_share_within(65_536, 0, None), "100.0000");
  assert_eq!(fold_share_within(4_096, 8_192, None), "0.0001");
}

#[test]
fn a_run_names_its_card_terms_to_the_door_and_only_what_reads_is_taken() {
  use harness_machine::card_master::{CardPool, CardTerms};

  let terms = CardTerms {
    rank: Some(0),
    pool: Some(CardPool {
      key: "my pool".into(),
      cards: 1,
    }),
  };

  assert_eq!(terms.headers(), ["x-bmo-card-rank: 0", "x-bmo-card-pool: 1 my pool"]);
  assert_eq!(CardTerms::of_headers(Some("0"), Some("1 my pool")), terms);
  assert_eq!(CardTerms::of_headers(Some("best"), Some("none")), CardTerms::default());
  assert_eq!(
    CardTerms::of_headers(None, Some("0 k")),
    CardTerms::default(),
    "a limit of nought is none"
  );
  assert!(CardTerms::default().headers().is_empty());
}

// A new session on a registration of several addresses is placed by a smooth weighted round of their mosts
// (docs/providers.md, 「One model at several addresses」): an address serving two at once is given two sessions of
// every three, and an address added joins the round at once rather than taking every session until it catches up.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_session_is_placed_by_a_round_weighted_by_each_address_s_most() {
  let scratch = crate::support::scratch::Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::ground_on(scratch.db().clone(), home.path());

  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens", "thinking",
           "walked", "added_at", "keeps_research") VALUES ('pair', 'pair', 'served', 32768, 2048, 0, 0, 1, 0)"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "registered_model_addresses" ("registration", "node", "position", "url", "most_runs") VALUES
           ('pair', 'a', 1, 'http://a.test/v1/chat/completions', 2),
           ('pair', 'b', 2, 'http://b.test/v1/chat/completions', 1)"#,
      vec![],
    )
    .await;

  let mut placed = vec![];

  for _ in 0..6 {
    placed.push(
      agency_server::lines::standing::place_registered(&ground, "pair")
        .await
        .unwrap()
        .unwrap(),
    );
  }

  assert_eq!(placed, ["a", "b", "a", "a", "b", "a"]);

  scratch
    .run(
      r#"INSERT INTO "registered_model_addresses" ("registration", "node", "position", "url") VALUES
           ('pair', 'c', 3, 'http://c.test/v1/chat/completions')"#,
      vec![],
    )
    .await;

  let mut next = vec![];

  for _ in 0..4 {
    next.push(
      agency_server::lines::standing::place_registered(&ground, "pair")
        .await
        .unwrap()
        .unwrap(),
    );
  }

  assert_eq!(next.iter().filter(|node| *node == "c").count(), 1, "{next:?}");
  assert_eq!(next.iter().filter(|node| *node == "a").count(), 2, "{next:?}");
}
