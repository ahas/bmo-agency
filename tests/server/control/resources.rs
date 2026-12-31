//! The boundary's resource answers a running server gives: a road block listed by its id and opened
//! again, the launch room's counts and the launcher's notice, usage grouped by what the query names and
//! folded by repository, the standing branch places, and the edits to a provider and to a registered model.

use serde_json::{Value, json};

use crate::support::requests::{call, get};
use crate::support::scratch::Scratch;
use crate::support::standing;

// A role's session opened in a directory, answered at a moment with the context it carries.
async fn session(scratch: &Scratch, role: &str, path: &str, account: &str, answered: i64, context: i64) {
  scratch
    .run(
      &format!(
        r#"INSERT INTO "role_sessions" ("role", "path", "provider", "model", "account", "command_key", "session",
             "opened_at", "answered_at", "context_tokens")
           VALUES ('{role}', '{path}', 'claude-code', 'opus', '{account}', 'key', 's', {answered}, {answered},
             {context})"#
      ),
      vec![],
    )
    .await;
}

async fn send(port: u16, token: &str, method: reqwest::Method, path: &str, body: Value) -> (u16, Value) {
  call(method, port, token, path, Some(body)).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_block_is_listed_by_its_id_and_opened_again() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;
  let until = chrono::Utc::now().timestamp_millis() + 60_000;

  let (status, block) = send(
    port,
    token,
    reqwest::Method::POST,
    "/road-blocks",
    json!({ "selection": "claude-code::opus", "until": until, "reason": "the road is down" }),
  )
  .await;

  assert_eq!(status, 201, "{block}");
  assert_eq!(
    (&block["selection"], &block["reason"], block["id"].as_i64().is_some()),
    (&json!("claude-code::opus"), &json!("the road is down"), true)
  );

  let (_, listed) = get(port, token, "/road-blocks").await;

  assert_eq!(listed["items"].as_array().unwrap().len(), 1, "{listed}");
  assert_eq!(listed["items"][0]["id"], block["id"]);

  let id = block["id"].as_i64().unwrap();

  assert_eq!(
    send(port, token, reqwest::Method::DELETE, &format!("/road-blocks/{id}"), Value::Null)
      .await
      .0,
    204
  );
  assert_eq!(get(port, token, "/road-blocks").await.1["items"], json!([]));
  assert_eq!(
    send(port, token, reqwest::Method::DELETE, &format!("/road-blocks/{id}"), Value::Null)
      .await
      .0,
    404
  );

  // A block names a provider's model and a moment it opens again.
  assert_eq!(
    send(
      port,
      token,
      reqwest::Method::POST,
      "/road-blocks",
      json!({ "selection": "claude-code::opus" })
    )
    .await
    .0,
    400
  );
  assert_eq!(
    send(
      port,
      token,
      reqwest::Method::POST,
      "/road-blocks",
      json!({ "selection": "nobody", "until": until })
    )
    .await
    .0,
    400
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_launch_room_answers_its_counts_and_keeps_the_launchers_notice() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  crate::support::rows::repository(scratch.db(), "worker-a", "/checkouts/worker-a", &[]).await;
  scratch
    .run(
      r#"INSERT INTO "agent_executions" ("id", "body") VALUES ('e-1', '{"agent":"worker-a"}')"#,
      vec![],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  let (status, room) = get(port, token, "/launch-room").await;

  assert_eq!(status, 200, "{room}");
  assert_eq!((&room["held"], &room["jobCount"]), (&json!(false), &json!(1)), "{room}");

  let (_, held) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/launch-room",
    json!({ "held": true, "reasons": ["a launch is already going"] }),
  )
  .await;

  assert_eq!(
    (&held["held"], &held["reasons"]),
    (&json!(true), &json!(["a launch is already going"])),
    "{held}"
  );
  assert_eq!(get(port, token, "/launch-room").await.1["held"], json!(true));

  let (_, withdrawn) =
    send(port, token, reqwest::Method::PATCH, "/launch-room", json!({ "held": false })).await;

  assert_eq!((&withdrawn["held"], &withdrawn["reasons"]), (&json!(false), &json!([])));
  assert_eq!(
    send(
      port,
      token,
      reqwest::Method::PATCH,
      "/launch-room",
      json!({ "held": true, "reasons": [] })
    )
    .await
    .0,
    400
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn usage_is_grouped_by_what_the_query_names_and_carries_the_sessions_context() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  let now = chrono::Utc::now().timestamp_millis();

  for (worker, holder, room, model, tokens) in [
    ("worker-a", "holder-1", 7, "opus", 100),
    ("worker-a", "holder-2", 7, "opus", 50),
    ("worker-b", "holder-1", 8, "sonnet", 30),
  ] {
    scratch
      .run(
        &format!(
          r#"INSERT INTO "jobs" ("item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
                "room_id", "state", "token_count", "started_at", "prompt", "model")
             VALUES (1, 1, '{holder}', 1, '{worker}', {room}, 'ended', {tokens}, {now}, 'p', '{model}')"#
        ),
        vec![],
      )
      .await;
  }

  crate::support::rows::repository(scratch.db(), "worker-a", "/checkouts/worker-a", &[]).await;
  // The session's role and account are named after the checkout and the holder, which match no group.
  session(&scratch, "worker-b", "/checkouts/worker-a", "holder-1", now, 4_000).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;
  let span = format!("/usage?after={}&before={}", now - 60_000, now + 60_000);

  let (status, by_model) = get(port, token, &format!("{span}&groupBy=model")).await;

  assert_eq!(status, 200, "{by_model}");
  assert_eq!(
    (&by_model["groups"][0]["key"], &by_model["groups"][0]["tokens"]),
    (&json!("opus"), &json!(150)),
    "{by_model}"
  );
  assert_eq!(
    (&by_model["groups"][1]["key"], &by_model["groups"][1]["tokens"]),
    (&json!("sonnet"), &json!(30))
  );
  assert_eq!(by_model["groups"][0]["contextTokens"], json!(4_000));

  let (_, by_agent) = get(port, token, &format!("{span}&groupBy=agent")).await;

  assert_eq!(
    (
      &by_agent["groups"][0]["key"],
      &by_agent["groups"][0]["tokens"],
      &by_agent["groups"][0]["contextTokens"]
    ),
    (&json!("worker-a"), &json!(150), &json!(4_000)),
    "{by_agent}"
  );
  assert_eq!(
    (&by_agent["groups"][1]["key"], &by_agent["groups"][1]["contextTokens"]),
    (&json!("worker-b"), &Value::Null)
  );

  let (_, by_user) = get(port, token, &format!("{span}&groupBy=user")).await;

  assert_eq!(
    (
      &by_user["groups"][0]["key"],
      &by_user["groups"][0]["tokens"],
      &by_user["groups"][0]["contextTokens"]
    ),
    (&json!("holder-1"), &json!(130), &Value::Null),
    "{by_user}"
  );

  let (_, by_room) = get(port, token, &format!("{span}&groupBy=room")).await;

  assert_eq!(
    (&by_room["groups"][0]["key"], &by_room["groups"][0]["tokens"]),
    (&json!("7"), &json!(150))
  );
  assert_eq!(
    (
      &by_room["groups"][0]["unsplitJobs"],
      &by_room["groups"][0]["unsplitTokens"],
      &by_room["groups"][0]["inputTokens"]
    ),
    (&json!(2), &json!(150), &Value::Null),
    "{by_room}"
  );
  assert_eq!(get(port, token, &format!("{span}&groupBy=nothing")).await.0, 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn usage_by_repository_folds_its_checkouts_and_sums_the_four_kinds_apart() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  let now = chrono::Utc::now().timestamp_millis();

  scratch
    .run(
      r#"INSERT INTO "repositories" ("name", "path", "created_at", "updated_at")
         VALUES ('site', '/checkouts/site', 0, 0)"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "support_checkouts" ("repository", "slot", "made_at") VALUES ('site', 2, 0)"#,
      vec![],
    )
    .await;

  // A node checkout stands at the same directory as the base, on its node.
  scratch
    .run(
      r#"INSERT INTO "repository_node_checkouts" ("repository", "node", "path", "created_at")
         VALUES ('site', 'node-1', '/checkouts/site', 0)"#,
      vec![],
    )
    .await;

  // The base, its one support worktree and its node checkout stand; the ninth worktree and gone-w3 stand
  // nowhere now, and a session answered before the span is not counted. The repository counts the directory
  // its base and its node checkout share once.
  for (role, path, answered, context) in [
    ("coder", "/checkouts/site", now, 300),
    ("worker", "/checkouts/site/", now, 1),
    ("worker", "/checkouts/site-w2", now, 20),
    ("worker", "/checkouts/site-w9", now, 9_000),
    ("worker", "/checkouts/gone-w3", now, 50),
    ("coder", "/checkouts/site", now - 120_000, 70_000),
  ] {
    session(&scratch, role, path, "default", answered, context).await;
  }

  for (checkout, state, started, tokens, kinds) in [
    ("site", "ended", now - 3_000, 100, "10, 20, 30, 40"),
    ("site-w2", "ended", now - 2_000, 10, "1, 2, 3, 4"),
    ("site-w9", "running", now - 2_500, 0, "NULL, NULL, NULL, NULL"),
    ("site@node-1", "ended", now - 1_000, 7, "NULL, NULL, NULL, NULL"),
    // A road that reports no cache leaves those kinds none, and its job still counts apart.
    ("gone-w3", "ended", now - 1_000, 5, "3, 2, NULL, NULL"),
  ] {
    scratch
      .run(
        &format!(
          r#"INSERT INTO "jobs" ("item_id", "lease_id", "holder_name", "assignment_id", "worker_name", "state",
                "token_count", "started_at", "prompt", "input_tokens", "output_tokens", "cache_read_tokens",
                "cache_write_tokens")
             VALUES (1, 1, 'holder', 1, '{checkout}', '{state}', {tokens}, {started}, 'p', {kinds})"#
        ),
        vec![],
      )
      .await;
  }

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let span = format!("/usage?after={}&before={}", now - 60_000, now + 60_000);
  let (status, by_repository) = get(server.port, token, &format!("{span}&groupBy=repository")).await;

  assert_eq!(status, 200, "{by_repository}");
  assert_eq!(
    by_repository["groups"],
    json!([
      {
        "key": "site", "tokens": 117, "jobs": 4, "firstAt": now - 3_000, "lastAt": now - 1_000,
        "inputTokens": 11, "outputTokens": 22, "cacheReadTokens": 33, "cacheWriteTokens": 44,
        "unsplitJobs": 1, "unsplitTokens": 7, "contextTokens": 321, "costUsd": null,
      },
      {
        "key": "gone-w3", "tokens": 5, "jobs": 1, "firstAt": now - 1_000, "lastAt": now - 1_000,
        "inputTokens": 3, "outputTokens": 2, "cacheReadTokens": null, "cacheWriteTokens": null,
        "unsplitJobs": 0, "unsplitTokens": 0, "contextTokens": null, "costUsd": null,
      },
    ])
  );

  let (_, by_agent) = get(server.port, token, &format!("{span}&groupBy=agent")).await;

  assert_eq!(
    (
      &by_agent["groups"][0]["key"],
      &by_agent["groups"][0]["inputTokens"],
      &by_agent["groups"][0]["unsplitJobs"]
    ),
    (&json!("site"), &json!(10), &json!(0)),
    "{by_agent}"
  );

  let contexts: Vec<(&Value, &Value)> = by_agent["groups"]
    .as_array()
    .unwrap()
    .iter()
    .map(|group| (&group["key"], &group["contextTokens"]))
    .collect();

  assert_eq!(
    contexts,
    [
      (&json!("site"), &json!(301)),
      (&json!("site-w2"), &json!(20)),
      (&json!("site@node-1"), &json!(301)),
      (&json!("gone-w3"), &Value::Null),
      (&json!("site-w9"), &Value::Null),
    ],
    "{by_agent}"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_place_list_reads_the_standing_checkouts_and_their_last_write() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";
  let slot = data.join("branch-agents").join("repo-abcd123456").join("1");

  std::fs::create_dir_all(&slot).unwrap();
  scratch
    .run(
      r#"INSERT INTO "branch_agents" ("pool", "slot", "mode", "model", "role", "upstream", "prefix_digest", "last_reply_at")
         VALUES ('repo-abcd123456', 1, 'claude-code', 'opus', 'tracer', 'up-1', 'd', 1_700_000_000)"#,
      vec![],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;
  let path = slot.to_string_lossy().into_owned();
  let named = path.replace('/', "%2F");

  let (status, listed) = get(port, token, "/places").await;
  let item = &listed["items"][0];

  assert_eq!(status, 200, "{listed}");
  assert_eq!(listed["items"].as_array().unwrap().len(), 1, "{listed}");
  assert_eq!(
    (&item["id"], &item["slot"], &item["role"], &item["state"]),
    (&json!(path), &json!(1), &json!("tracer"), &json!("remembered")),
    "{listed}"
  );
  assert_eq!(item["lastWrite"]["provider"], json!("claude-code"));
  assert_eq!(get(port, token, &format!("/places/{named}")).await.1["role"], json!("tracer"));

  // A pool request holding the place marks it taken, and a write it took is its last write.
  scratch
    .run(
      &format!(
        r#"INSERT INTO "role_slot_requests"
             ("token", "request_key", "owner", "source", "role", "provider", "model", "effort",
              "capacity", "state", "enqueued_at", "place_key")
           VALUES ('t-1', 'k-1', 'order:1', 'cowork', 'tracer', 'claude-code', 'opus', 'low',
              4, 'active', 100, '{path}')"#
      ),
      vec![],
    )
    .await;
  assert_eq!(get(port, token, "/places").await.1["items"][0]["state"], json!("taken"));
  assert_eq!(
    send(
      port,
      token,
      reqwest::Method::PATCH,
      &format!("/places/{named}"),
      json!({ "provider": "codex", "model": "m", "effort": "low" })
    )
    .await
    .0,
    200
  );
  assert_eq!(get(port, token, "/places").await.1["items"][0]["lastWrite"]["provider"], json!("codex"));

  // A checkout on a node is held here as the shadow of it.
  let (_, shadow) = get(port, token, "/places?nodeName=node-1&checkout=/srv/a").await;

  assert_eq!(shadow["items"][0]["nodeName"], json!("node-1"));
  assert!(
    shadow["items"][0]["path"]
      .as_str()
      .is_some_and(|path| path.ends_with("nodes/node-1/shadow/-srv-a")),
    "{shadow}"
  );
  assert_eq!(get(port, token, "/places?nodeName=node-1").await.0, 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_provider_s_switch_and_a_registered_model_s_name_are_changed_as_their_resources_say() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value")
         VALUES ('provider_order', '[{"name":"codex","enabled":true},{"name":"claude-code","enabled":false},
           {"name":"openrouter","enabled":false},{"name":"registered","enabled":false}]')"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
            "thinking", "walked", "added_at", "keeps_research")
         VALUES ('mine', 'Mine', 'old-model', 100000, 4000, 0, 1, 1, 0)"#,
      vec![],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  let (status, on) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/providers/claude-code",
    json!({ "name": "claude-code", "enabled": true }),
  )
  .await;

  assert_eq!((status, &on["enabled"]), (200, &json!(true)), "{on}");

  let (status, off) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/providers/codex",
    json!({ "name": "codex", "enabled": false }),
  )
  .await;

  assert_eq!((status, &off["enabled"]), (200, &json!(false)), "{off}");
  assert_eq!(
    send(port, token, reqwest::Method::PATCH, "/providers/nobody", json!({ "enabled": true }))
      .await
      .0,
    404
  );

  // The last provider on is not turned off, since nothing would answer.
  for other in ["deepseek", "openrouter", "registered", "anthropic"] {
    assert_eq!(
      send(
        port,
        token,
        reqwest::Method::PATCH,
        &format!("/providers/{other}"),
        json!({ "enabled": false })
      )
      .await
      .0,
      200,
      "{other}"
    );
  }
  assert_eq!(
    send(
      port,
      token,
      reqwest::Method::PATCH,
      "/providers/claude-code",
      json!({ "enabled": false })
    )
    .await
    .0,
    409
  );

  let (status, changed) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/models/registered::mine",
    json!({ "model": "new-model" }),
  )
  .await;

  assert_eq!(status, 200, "{changed}");
  assert_eq!(
    (&changed["provider"], &changed["model"], &changed["key"]),
    (&json!("registered"), &json!("new-model"), &json!("registered::mine"))
  );
  assert_eq!(get(port, token, "/models/registered::mine").await.1["model"], json!("new-model"));
  assert_eq!(
    send(
      port,
      token,
      reqwest::Method::PATCH,
      "/models/claude-code::opus",
      json!({ "model": "x" })
    )
    .await
    .0,
    404
  );
  assert_eq!(
    send(port, token, reqwest::Method::DELETE, "/models/registered::mine", Value::Null)
      .await
      .0,
    204
  );
  assert_eq!(get(port, token, "/models/registered::mine").await.0, 404);
}

// The model resource is one record: what the list shows is what a create makes and what an edit and a
// delete act on. The catalogue of model files is a resource of its own and never appears in that list.
#[tokio::test(flavor = "multi_thread")]
async fn the_model_resource_is_one_record() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
            "thinking", "walked", "added_at", "keeps_research")
         VALUES ('mine', 'Mine', 'old-model', 100000, 4000, 0, 1, 1, 0)"#,
      vec![],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  the_list_holds_the_registrations(port, token).await;

  a_model_is_made_edited_and_listed(port, token).await;

  a_change_may_name_the_card_service_and_label_alone(port, token).await;

  a_change_may_name_the_languages(port, token).await;

  // The server stopped in the middle of the work and started again on the same store holds them as saved: they
  // are the registry's rows, read afresh, never the process's.
  drop(server);

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  saved_languages_are_read_afresh_and_widened(port, token).await;

  a_change_may_name_the_account_and_the_model_is_deleted(port, token).await;

  the_catalogue_is_a_resource_of_its_own(port, token).await;
}

async fn the_list_holds_the_registrations(port: u16, token: &str) {
  // The list is the registrations the store holds.
  let (status, page) = get(port, token, "/models").await;

  assert_eq!(status, 200, "{page}");
  assert_eq!(page["more"], json!(false));
  assert_eq!(
    page["items"],
    json!([{
      "key": "registered::mine",
      "name": "mine",
      "label": "Mine",
      "provider": "registered",
      "model": "old-model",
      "cardService": Value::Null,
      "roleFiles": false,
      "usedBy": [],
      "healthy": false,
      "lastAnsweredAt": Value::Null,
      "contextTokens": 100000,
      "answerTokens": 4000,
      "thinking": false,
      "languages": [],
      "mostRuns": Value::Null,
      "reranker": false,
      "account": Value::Null,
      "unit": Value::Null,
      "addresses": [],
    }])
  );

  // A provider that is not the registry's has no models here.
  assert_eq!(get(port, token, "/models?provider=registered").await.0, 200);
  assert_eq!(get(port, token, "/models?provider=claude-code").await.0, 404);
}

async fn a_model_is_made_edited_and_listed(port: u16, token: &str) {
  // A create makes a registration, and the list then shows the same record.
  let (status, made) = send(
    port,
    token,
    reqwest::Method::POST,
    "/models",
    json!({ "key": "registered::made", "provider": "registered", "model": "a-model" }),
  )
  .await;

  assert_eq!(status, 201, "{made}");
  assert_eq!(made["key"], json!("registered::made"));
  assert_eq!(made["model"], json!("a-model"));

  let (_, page) = get(port, token, "/models").await;
  let keys: Vec<&str> =
    page["items"].as_array().unwrap().iter().filter_map(|one| one["key"].as_str()).collect();

  assert_eq!(keys, ["registered::mine", "registered::made"], "{page}");

  // The edit and the delete act on that record.
  let (status, changed) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/models/registered::made",
    json!({ "model": "changed-model" }),
  )
  .await;

  assert_eq!(status, 200, "{changed}");
  assert_eq!(changed["model"], json!("changed-model"));
  assert_eq!(get(port, token, "/models").await.1["items"][1]["model"], json!("changed-model"));
}

async fn a_change_may_name_the_card_service_and_label_alone(port: u16, token: &str) {
  // A change may name the card service its engine is alone, and none takes it away again.
  let (status, carded) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/models/registered::made",
    json!({ "cardService": "arena", "roleFiles": true }),
  )
  .await;

  assert_eq!(status, 200, "{carded}");
  assert_eq!((&carded["cardService"], &carded["roleFiles"]), (&json!("arena"), &json!(true)));
  assert_eq!(carded["model"], json!("changed-model"));

  let (status, _) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/models/registered::made",
    json!({ "cardService": "none" }),
  )
  .await;

  assert_eq!(status, 200);
  assert_eq!(get(port, token, "/models/registered::made").await.1["cardService"], Value::Null);

  // A change may name the label it is shown by alone, and the one record answers it.
  let (status, relabelled) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/models/registered::made",
    json!({ "label": "Made/Q8" }),
  )
  .await;

  assert_eq!(status, 200, "{relabelled}");
  assert_eq!(relabelled["label"], json!("Made/Q8"));
  assert_eq!(get(port, token, "/models/registered::made").await.1["label"], json!("Made/Q8"));
}

async fn a_change_may_name_the_languages(port: u16, token: &str) {
  // A change may name the languages a run on it writes results in alone: trimmed, a name named twice kept once;
  // one out of the policy's shape is refused, and null names none again, which means every language.
  let (status, narrowed) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/models/registered::made",
    json!({ "languages": [" English ", "english", "Japanese"] }),
  )
  .await;

  assert_eq!(status, 200, "{narrowed}");
  assert_eq!(narrowed["languages"], json!(["English", "Japanese"]));
  assert_eq!(
    send(
      port,
      token,
      reqwest::Method::PATCH,
      "/models/registered::made",
      json!({ "languages": ["Eng1ish"] })
    )
    .await
    .0,
    400
  );
}

async fn saved_languages_are_read_afresh_and_widened(port: u16, token: &str) {
  assert_eq!(
    get(port, token, "/models/registered::made").await.1["languages"],
    json!(["English", "Japanese"])
  );

  let (status, widened) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/models/registered::made",
    json!({ "languages": Value::Null }),
  )
  .await;

  assert_eq!((status, &widened["languages"]), (200, &json!([])), "{widened}");
}

async fn a_change_may_name_the_account_and_the_model_is_deleted(port: u16, token: &str) {
  // A change may name the account the registration belongs to, a whole number, and null gives it back to
  // the platform.
  let owned = |account: Value| {
    send(
      port,
      token,
      reqwest::Method::PATCH,
      "/models/registered::made",
      json!({ "account": account }),
    )
  };
  let (status, mine) = owned(json!(7)).await;

  assert_eq!((status, &mine["account"]), (200, &json!(7)), "{mine}");
  assert_eq!(get(port, token, "/models/registered::made").await.1["account"], json!(7));
  let (status, refused) = owned(json!("seven")).await;

  assert_eq!((status, &refused["field"]), (400, &json!("account")), "{refused}");

  let (status, given_back) = owned(Value::Null).await;

  assert_eq!((status, &given_back["account"]), (200, &Value::Null), "{given_back}");
  assert_eq!(
    send(port, token, reqwest::Method::PATCH, "/models/registered::made", json!({})).await.0,
    400
  );

  assert_eq!(
    send(port, token, reqwest::Method::DELETE, "/models/registered::made", Value::Null)
      .await
      .0,
    204
  );
  assert_eq!(get(port, token, "/models/registered::made").await.0, 404);
  assert_eq!(get(port, token, "/models").await.1["items"].as_array().unwrap().len(), 1);
}

async fn the_catalogue_is_a_resource_of_its_own(port: u16, token: &str) {
  // The catalogue is a resource of its own: an entry is made and read there, and the model route neither
  // lists it nor edits or deletes it.
  let (status, catalogue) = send(
    port,
    token,
    reqwest::Method::POST,
    "/model-catalogue",
    json!({
      "action": "save",
      "name": "rvn",
      "label": "RVN",
      "file": "RVN-Q4_K_M.gguf",
      "bytes": 1234,
      "sha256": "ab".repeat(32),
    }),
  )
  .await;

  assert_eq!(status, 200, "{catalogue}");
  assert_eq!(catalogue["entries"][0]["name"], json!("rvn"));
  assert_eq!(get(port, token, "/model-catalogue").await.1["entries"][0]["name"], json!("rvn"));

  let (_, page) = get(port, token, "/models").await;
  let keys: Vec<&str> =
    page["items"].as_array().unwrap().iter().filter_map(|one| one["key"].as_str()).collect();

  assert_eq!(keys, ["registered::mine"], "{page}");
  assert_eq!(
    send(port, token, reqwest::Method::PATCH, "/models/registered::rvn", json!({ "model": "x" }))
      .await
      .0,
    404
  );
  assert_eq!(
    send(port, token, reqwest::Method::DELETE, "/models/registered::rvn", Value::Null)
      .await
      .0,
    404
  );
}

// The model read answers where the registration is served: every address with its node, the address itself,
// its most requests at once and the custom provider that laid it, null for the model's own, in the registry's
// order (docs/api.md, 「providers, models and model files」).
#[tokio::test(flavor = "multi_thread")]
async fn a_model_read_answers_its_addresses_with_the_provider_that_laid_each() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
            "thinking", "walked", "added_at", "keeps_research")
         VALUES ('multi', 'Multi', 'served', 100000, 4000, 0, 1, 1, 0)"#,
      vec![],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  // The address route's own answer carries what it set: its most where named, none where it is not, and no
  // provider over either, since the model laid them itself.
  let (status, set) = send(
    port,
    token,
    reqwest::Method::PUT,
    "/models/registered::multi/addresses/lab",
    json!({ "url": "http://[::1]:9/v1/chat/completions", "mostRuns": 2 }),
  )
  .await;

  assert_eq!(status, 200, "{set}");
  assert_eq!(
    set["addresses"],
    json!([{
      "node": "lab",
      "url": "http://[::1]:9/v1/chat/completions",
      "mostRuns": 2,
      "provider": Value::Null,
    }])
  );

  let (_, set) = send(
    port,
    token,
    reqwest::Method::PUT,
    "/models/registered::multi/addresses/second",
    json!({ "url": "http://[::1]:10/v1/chat/completions" }),
  )
  .await;

  assert_eq!(
    set["addresses"],
    json!([
      { "node": "lab", "url": "http://[::1]:9/v1/chat/completions", "mostRuns": 2, "provider": Value::Null },
      {
        "node": "second",
        "url": "http://[::1]:10/v1/chat/completions",
        "mostRuns": Value::Null,
        "provider": Value::Null,
      }
    ]),
    "{set}"
  );

  // An address a custom provider laid stands among them named by that provider, and the list answers the
  // same record the single read does.
  scratch
    .run(
      r#"INSERT INTO "registered_model_addresses" ("registration", "node", "position", "url", "provider", "most_runs")
         VALUES ('multi', 'lab-one-main', 3, 'http://[::1]:11/v1/chat/completions', 'lab-one', 1)"#,
      vec![],
    )
    .await;
  let (_, read) = get(port, token, "/models/registered::multi").await;

  assert_eq!(
    read["addresses"][2],
    json!({
      "node": "lab-one-main",
      "url": "http://[::1]:11/v1/chat/completions",
      "mostRuns": 1,
      "provider": "lab-one",
    }),
    "{read}"
  );
  let (_, page) = get(port, token, "/models").await;

  assert_eq!(page["items"][0]["addresses"], read["addresses"], "{page}");

  // Naming a card service takes the registration's addresses away, and the read answers none.
  let (status, carded) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/models/registered::multi",
    json!({ "cardService": "arena" }),
  )
  .await;

  assert_eq!(status, 200, "{carded}");
  assert_eq!(carded["addresses"], json!([]));
}

// A provider whose key may belong to no one workspace takes the workspace its requests are spent in: the id written as
// its header on every gateway member of its road, null taking it away, and a provider that takes none refused
// (docs/provider-presence.md, 「A provider's workspace」).
#[tokio::test(flavor = "multi_thread")]
async fn a_provider_s_workspace_is_written_on_its_road_s_members_and_taken_away() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";
  let members = data.join("llm-gateway").join("members.json");

  std::fs::create_dir_all(members.parent().unwrap()).unwrap();
  std::fs::write(
    &members,
    r#"[{"name":"claude-sonnet-5","road":"anthropic","provider":"anthropic","model":"claude-sonnet-5","key_file":"anthropic-api-key","context_tokens":200000,"answer_tokens":32000,"thinking":false},
        {"name":"claude-opus-5-5","road":"anthropic","provider":"anthropic","model":"claude-opus-5-5","key_file":"anthropic-api-key","context_tokens":200000,"answer_tokens":32000,"thinking":false},
        {"name":"deepseek-flash","road":"deepseek","provider":"deepseek","model":"deepseek-flash","key_file":"deepseek.key","context_tokens":1048576,"answer_tokens":32768,"thinking":true}]"#,
  )
  .unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;
  let headers = || -> Vec<Value> {
    serde_json::from_str::<Vec<Value>>(&std::fs::read_to_string(&members).unwrap())
      .unwrap()
      .into_iter()
      .map(|member| member["headers"].clone())
      .collect()
  };

  let (status, set) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/providers/anthropic",
    json!({ "workspace": "wrkspc_01Example" }),
  )
  .await;
  assert_eq!(status, 200, "{set}");
  assert_eq!(
    (set["takesWorkspace"].clone(), set["workspace"].clone()),
    (json!(true), json!("wrkspc_01Example"))
  );
  assert_eq!(
    headers(),
    [
      json!({ "anthropic-workspace-id": "wrkspc_01Example" }),
      json!({ "anthropic-workspace-id": "wrkspc_01Example" }),
      Value::Null
    ],
    "every member of the road carries it, and no other road's"
  );

  let (status, cleared) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/providers/anthropic",
    json!({ "workspace": null }),
  )
  .await;
  assert_eq!(status, 200, "{cleared}");
  assert_eq!(cleared["workspace"], Value::Null);
  assert_eq!(headers(), [Value::Null, Value::Null, Value::Null], "the key's default sends no header");

  let (status, refused) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/providers/anthropic",
    json!({ "workspace": "not an id!" }),
  )
  .await;
  assert_eq!(status, 422, "{refused}");

  let (status, none) = send(
    port,
    token,
    reqwest::Method::PATCH,
    "/providers/deepseek",
    json!({ "workspace": "wrkspc_x" }),
  )
  .await;
  assert_eq!(status, 422, "a provider that takes no workspace refuses one: {none}");
}
