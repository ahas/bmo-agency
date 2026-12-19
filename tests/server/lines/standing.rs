use harness_providers::Provider;
use harness_providers::claude_code::ClaudeCode;

use agency_server::lines::place::Holds;
use agency_server::lines::standing::{
  GatewayModel, OnGateway, fold_share_within, gateway_command, gateway_headers, threshold_share,
};
use agency_server::supply::{Chosen, Source};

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

// A role's run on the gateway goes out on the call key of the account its seat chose its supply for, read under the
// seat's name it is composed as: two people's seats of one role each read their own, and a run composed as no seat
// reads the choice kept under the agent's name (docs/supply.md, 「Choosing a source as a run starts」).
#[tokio::test(flavor = "multi_thread")]
async fn a_role_s_run_on_the_gateway_goes_out_on_the_call_key_of_the_seat_it_is_composed_as() {
  let scratch = crate::support::scratch::Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::ground_on(scratch.db().clone(), home.path());
  let data = ground.roots.data.clone();
  let held = GatewayModel {
    name: "served".into(),
    label: "Served".into(),
    home: home.path().join("model-home"),
    context_tokens: 32_768,
    answer_tokens: 2_048,
    thinking: false,
    registration: None,
    road: None,
  };

  for (name, account) in [("helper-ann", 70), ("helper-bob", 71), ("role-helper", 72)] {
    agency_server::supply::remember(
      &data,
      name,
      &Chosen {
        account: Some(account),
        source: Source::Personal,
        ..Chosen::deployment(format!("run-{account}"), "registered", "served")
      },
    );
  }

  let key_of = |settings: String| {
    let read: serde_json::Value =
      serde_json::from_str(&std::fs::read_to_string(settings).unwrap()).unwrap();

    read["apiKeyHelper"].as_str().unwrap().to_owned()
  };
  let run_as = |seat: Option<&'static str>| {
    let (ground, held, cwd) = (&ground, &held, home.path().to_string_lossy().into_owned());

    async move {
      let command = async {
        gateway_command(
          ground,
          &ground.machine(),
          held,
          OnGateway {
            agent: "role-helper",
            place: "role-helper",
            model: "served",
            effort: "",
            cwd: &cwd,
            settings: serde_json::Map::new(),
            holds: Holds::default(),
            sampling: None,
            role: None,
            card_terms: Default::default(),
            thinking: None,
            thinking_budget: None,
            claude_effort: None,
            backend_effort: None,
            compact_at: None,
          },
          None,
          None,
          |_, _, _, settings| Ok(vec!["--settings".to_owned(), settings.to_string_lossy().into_owned()]),
        )
        .await
        .unwrap()
        .0
      };
      let command = match seat {
        Some(seat) => agency_server::role_agents::composed_as(seat.to_owned(), command).await,
        None => command.await,
      };

      command.args[1].clone()
    }
  };
  let key = |account: i64| format!("cat '{}'", agency_server::call_keys::path(&data, account).display());

  assert_eq!(key_of(run_as(Some("helper-ann")).await), key(70));
  assert_eq!(key_of(run_as(Some("helper-bob")).await), key(71));
  assert_eq!(key_of(run_as(None).await), key(72));
}

// A road's model answers its window and its answer ceiling from one place; Claude Code's own model is not on the
// gateway and answers none.
#[tokio::test(flavor = "multi_thread")]
async fn a_registration_answers_its_window_and_its_answer_ceiling_and_claude_code_answers_none() {
  let scratch = crate::support::scratch::Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::ground_on(scratch.db().clone(), home.path());
  let machine = harness_providers::Machine::with_env(
    [
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );

  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens", "thinking",
           "walked", "added_at", "keeps_research") VALUES ('sized', 'sized', 'served', 200000, 8000, 0, 0, 1, 0)"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "registered_model_addresses" ("registration", "node", "position", "url", "key_owned")
         VALUES ('sized', 'n1', 1, 'http://[::1]:9/v1/chat/completions', 0)"#,
      vec![],
    )
    .await;

  let held = agency_server::lines::standing::gateway_model(&ground, &machine, "registered", "sized", None)
    .await
    .unwrap()
    .expect("a registration is on the gateway");

  assert_eq!((held.context_tokens, held.answer_tokens), (200_000, 8_000));
  assert!(
    agency_server::lines::standing::gateway_model(
      &ground,
      &machine,
      "claude-code",
      "claude-opus-5-5",
      None
    )
    .await
    .unwrap()
    .is_none()
  );
}
