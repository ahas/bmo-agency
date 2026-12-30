//! What a run's call key and a unit's key open.

use super::*;

// The digest the store keeps of a call key, as agency's server writes it: SHA-256 of the key, in lowercase hex.
fn call_key_digest(key: &str) -> String {
  hex::encode(Sha256::digest(key.trim().as_bytes()))
}

// A call key of the account's as the server issues one, revoked where `revoked` says.
fn call_key(account: i64, key: &str, revoked: bool) -> String {
  format!(
    "INSERT INTO gateway_call_keys (account, key_hash, issued_at, revoked_at) VALUES ({account}, '{}', 1, {});",
    call_key_digest(key),
    if revoked { "2" } else { "NULL" }
  )
}

// A registration of the supply hook, as the server keeps one.
const SUPPLY_HOOK: &str =
  r#"INSERT INTO settings (key, value) VALUES ('hook_kept:supply', '{"url":"http://127.0.0.1:9/hooks"}');"#;

// A reservation of the account's naming no unit, in the state given, expiring at the moment named, or never.
fn reservation(account: i64, state: &str, expires_at: Option<i64>) -> String {
  format!(
    "INSERT INTO supply_reservations (run, opened_step, last_step, account, source, reservation, amount_micros, \
     unit_micros, expires_at, state) VALUES ('run-{account}', 1, 1, {account}, 'plan', 'r-{account}-{state}', \
     1000000, 1000000, {}, '{state}');",
    expires_at.map_or("NULL".to_owned(), |at| at.to_string())
  )
}

fn bearer(key: &str) -> String {
  format!("Bearer {key}")
}

// A refusal in the OpenAI error shape, with its status and its code.
fn assert_openai_error((status, _, body): (u16, hyper::HeaderMap, String), expected: u16, code: &str) {
  assert_eq!(status, expected, "{body}");
  let error: Value = serde_json::from_str(&body).unwrap();
  assert_eq!(error["error"]["code"], code, "{body}");
  assert!(error["error"]["type"].as_str().is_some_and(|kind| !kind.is_empty()), "{body}");
  assert!(error["error"]["message"].as_str().is_some_and(|message| !message.is_empty()), "{body}");
}

#[tokio::test]
async fn a_call_key_reaches_the_child_under_the_gateways_key_and_the_front_names_the_payer() {
  let world = World::new(&format!(
    "{PAIR}{}{}",
    call_key(7, "call-key-seven", false),
    "UPDATE registered_models SET owner_account = 7 WHERE name = 'pair-0-1';"
  ))
  .await
  .start()
  .await;
  world.serving(None).await;

  let seven = bearer("call-key-seven");
  let (status, _, body) = world
    .ask(
      "POST",
      "/v1/chat/completions",
      &[("authorization", &seven), ("x-bmo-payer", "platform")],
      r#"{"model":"pair-0-1"}"#,
    )
    .await;
  assert_eq!(status, 200, "{body}");
  let asked: Value = serde_json::from_str(&body).unwrap();
  assert_eq!(asked["headers"]["authorization"], bearer(GATEWAY_KEY), "the call key goes no further");
  assert_eq!(asked["headers"]["x-bmo-payer"], "7", "the payer a caller writes is the front's to name");

  let (status, _, body) = world.ask("GET", "/v1/models", &[("x-bmo-payer", "7")], "").await;
  assert_eq!(status, 200, "{body}");
  let asked: Value = serde_json::from_str(&body).unwrap();
  assert_eq!(asked["headers"]["x-bmo-payer"], "platform");
}

#[tokio::test]
async fn a_call_key_may_post_to_the_rerank_routes() {
  let world = World::new(&format!(
    "{PAIR}{}{}",
    call_key(7, "call-key-seven", false),
    "UPDATE registered_models SET owner_account = 7 WHERE name = 'pair-0-1';"
  ))
  .await
  .start()
  .await;
  world.serving(None).await;

  let seven = bearer("call-key-seven");

  for path in ["/v1/rerank", "/rerank"] {
    let (status, _, body) =
      world.ask("POST", path, &[("authorization", &seven)], r#"{"model":"pair-0-1"}"#).await;
    assert_eq!(status, 200, "{path}: {body}");
  }
}

#[tokio::test]
async fn a_revoked_or_unknown_call_key_is_refused_401() {
  let world = World::new(&format!("{PAIR}{}", call_key(7, "call-key-revoked", true)))
    .await
    .start()
    .await;
  world.serving(None).await;

  for key in ["call-key-revoked", "call-key-unknown"] {
    assert_refused(world.ask("GET", "/v1/models", &[("authorization", &bearer(key))], "").await);
  }
}

#[tokio::test]
async fn a_call_key_minted_now_and_one_minted_before_the_prefix_are_both_taken() {
  let minted = agency_server::minted_token::fresh();
  let before = format!("{}-{}{}", "bmo-call", "0".repeat(32), "f".repeat(32));
  let world = World::new(&format!("{PAIR}{}{}", call_key(7, &minted, false), call_key(8, &before, false)))
    .await
    .start()
    .await;
  world.serving(None).await;

  for key in [minted, before] {
    let (status, _, body) = world.ask("GET", "/v1/models", &[("authorization", &bearer(&key))], "").await;
    assert_eq!(status, 200, "{body}");
  }
}

#[tokio::test]
async fn a_call_key_issued_after_the_last_reading_is_looked_up_and_taken() {
  let world = World::new(PAIR).await.reading_the_store_once().start().await;
  world.serving(None).await;
  world.write(&call_key(7, "call-key-fresh", false)).await;

  let (status, _, body) = world
    .ask("GET", "/v1/models", &[("authorization", &bearer("call-key-fresh"))], "")
    .await;
  assert_eq!(status, 200, "{body}");
}

#[tokio::test]
async fn a_personal_member_answers_its_own_persons_call_key_alone() {
  let person = "INSERT INTO personal_supply (owner_account, road, secret, place, enabled, added_at, refused_at) \
                VALUES (7, 'openrouter', 'router-own', 1, true, 1, NULL);";
  let world = World::new(&format!(
    "{PAIR}{}{}{person}{SUPPLY_HOOK}",
    call_key(7, "call-key-seven", false),
    call_key(8, "call-key-eight", false)
  ))
  .await
  .with_members(json!([{
    "name": "router-flash", "road": "openrouter", "label": "Router Flash", "provider": "openrouter",
    "model": "vendor/flash-1", "api_base": "https://openrouter.ai/api/v1", "key_file": "openrouter.key",
    "context_tokens": 131072, "answer_tokens": 8192, "thinking": false,
  }]));
  private(&world.root().join("data/env/openrouter.key"), "platform-key\n", 0o600);
  private(&world.root().join("data/env/users/7/router-own"), "person-key\n", 0o600);
  let world = world.start().await;
  let table = world.serving_holding("router-flash@u7").await;

  let started = world.events("started");
  let child = started.iter().find(|entry| entry["table"] == table.as_str()).unwrap();
  assert_eq!(
    child["env"]["BMO_KEY_USERS_7_ROUTER_OWN"], "person-key",
    "the person's key reaches the child"
  );

  let body = r#"{"model":"router-flash@u7"}"#;
  for key in ["call-key-eight", GATEWAY_KEY] {
    let refused = world
      .ask("POST", "/v1/chat/completions", &[("authorization", &bearer(key))], body)
      .await;
    assert_openai_error(refused, 403, "not-your-member");
  }

  // The person's own member is their own supply, so no reservation is asked of it while the hook stands.
  let (status, _, answer) = world
    .ask("POST", "/v1/chat/completions", &[("authorization", &bearer("call-key-seven"))], body)
    .await;
  assert_eq!(status, 200, "{answer}");
  let asked: Value = serde_json::from_str(&answer).unwrap();
  assert_eq!(asked["headers"]["x-bmo-payer"], "7");
}

// The members of OpenRouter's road the owned-supply tests serve: `router-flash` owned by account 7,
// `router-own` by account 1, and `router-free` by nobody.
fn owned_members() -> Value {
  let member = |name: &str, account: Option<i64>| {
    let mut member = json!({
      "name": name, "road": "openrouter", "provider": "openrouter", "model": format!("vendor/{name}"),
      "key_file": "openrouter.key", "context_tokens": 131072, "answer_tokens": 8192, "thinking": false,
    });
    if let Some(account) = account {
      member["account"] = account.into();
    }
    member
  };
  json!([
    member("router-flash", Some(7)),
    member("router-own", Some(1)),
    member("router-free", None)
  ])
}

// A chat request naming the model under the key given.
async fn chat_on(world: &World, key: &str, model: &str) -> (u16, hyper::HeaderMap, String) {
  let body = json!({ "model": model }).to_string();
  world
    .ask("POST", "/v1/chat/completions", &[("authorization", &bearer(key))], &body)
    .await
}

#[tokio::test]
async fn an_owned_member_or_registration_answers_its_owner_alone_and_the_gateways_key_none() {
  let owned = "UPDATE registered_models SET owner_account = 7 WHERE name = 'pair-0-1';";
  let world = World::new(&format!(
    "{PAIR}{owned}{}{}{}",
    call_key(1, "call-key-one", false),
    call_key(7, "call-key-seven", false),
    call_key(8, "call-key-eight", false)
  ))
  .await
  .with_members(owned_members());
  private(&world.root().join("data/env/openrouter.key"), "platform-key\n", 0o600);
  let world = world.start().await;
  world.serving_holding("router-flash").await;

  for model in ["pair-0-1", "pair-0-1@alpha", "router-flash"] {
    for key in ["call-key-eight", GATEWAY_KEY, "call-key-one"] {
      assert_openai_error(chat_on(&world, key, model).await, 403, "not-your-member");
    }
    let (status, _, answer) = chat_on(&world, "call-key-seven", model).await;
    assert_eq!(status, 200, "{model} under its owner's key: {answer}");
  }
  // Account 1's member answers its own call key alone, the gateway's own key none: no account stands apart.
  let (status, _, answer) = chat_on(&world, "call-key-one", "router-own").await;
  assert_eq!(status, 200, "router-own under its owner's key: {answer}");
  for key in [GATEWAY_KEY, "call-key-seven", "call-key-eight"] {
    assert_openai_error(chat_on(&world, key, "router-own").await, 403, "not-your-member");
  }
  // The platform's member is no person's own, so no call key reaches it, account 1's as every other: the
  // deployment's own runs alone do, on the gateway's own key.
  for key in ["call-key-one", "call-key-eight"] {
    assert_openai_error(chat_on(&world, key, "router-free").await, 402, "no-supply");
  }

  // Every listing and description of models leaves out what a call key does not reach; the gateway's own key
  // lists the whole table, which the deployment's reads of what stands go by, a person's own registration
  // among it.
  for path in ["/v1/models", "/model/info", "/model_group/info"] {
    assert!(listed_models(&world, path, "call-key-eight").await.is_empty(), "{path}");
    assert_eq!(
      listed_models(&world, path, "call-key-seven").await,
      ["pair-0-1", "pair-0-1@alpha", "pair-0-1@bravo", "router-flash"],
      "{path}"
    );
    assert_eq!(listed_models(&world, path, "call-key-one").await, ["router-own"], "{path}");
    assert_eq!(
      listed_models(&world, path, GATEWAY_KEY).await,
      [
        "pair-0-1",
        "pair-0-1@alpha",
        "pair-0-1@bravo",
        "router-flash",
        "router-free",
        "router-own"
      ],
      "{path}"
    );
  }
  for (key, status) in [("call-key-eight", 403), ("call-key-seven", 200), (GATEWAY_KEY, 200)] {
    for path in ["/v1/models/router-flash", "/v1/models/pair-0-1%40alpha"] {
      let (answered, _, body) = world.ask("GET", path, &[("authorization", &bearer(key))], "").await;
      assert_eq!(answered, status, "{path} under {key}: {body}");
    }
  }

  // A request whose model cannot be read is refused to a call key, LiteLLM never asked which one it reads.
  let doubled = r#"{"model":"router-free","model":"router-flash"}"#;
  let refused = world
    .ask("POST", "/v1/chat/completions", &[("authorization", &bearer("call-key-eight"))], doubled)
    .await;
  assert_openai_error(refused, 400, "model-unread");
}

// A reservation naming an organisation unit opens that unit's names and none other: the unit's own member and
// the unit's own registration answer the key that holds it, the platform's own names stay shut to it, and a
// reservation naming no unit opens none of the unit's (docs/own-llm.md, 「A reservation opens what it names and
// nothing else」).
#[tokio::test]
async fn each_reservation_opens_what_it_names_and_nothing_else() {
  let unit_of_four = "INSERT INTO supply_reservations (run, opened_step, last_step, account, source, \
     reservation, amount_micros, unit_micros, expires_at, state, unit_id) \
     VALUES ('run-org-7', 1, 1, 7, 'organisation', 'r-org-7', 1000000, 1000000, NULL, 'open', 4);";
  let team = "
  INSERT INTO registered_models (name, label, model, context_tokens, answer_tokens, thinking, walked, \
     added_at, owner_unit) VALUES ('team-router', 'Team Router', 'served', 32768, 4096, 0, 1, 1, 4);
  INSERT INTO registered_model_addresses (registration, node, position, url, key_file, key_owned) \
     VALUES ('team-router', 'n1', 1, 'http://127.0.0.1:18021/v1/chat/completions', NULL, 0);";
  let world = World::new(&format!(
    "{PAIR}{team}{}{}{}{}",
    call_key(7, "call-key-seven", false),
    call_key(8, "call-key-eight", false),
    unit_of_four,
    reservation(8, "open", None),
  ))
  .await
  .with_members(json!([
    { "name": "router-team", "road": "openrouter", "provider": "openrouter", "model": "vendor/team",
      "key_file": "openrouter.key", "context_tokens": 131072, "answer_tokens": 8192, "thinking": false,
      "unit": 4 },
    { "name": "router-above", "road": "openrouter", "provider": "openrouter", "model": "vendor/above",
      "key_file": "openrouter.key", "context_tokens": 131072, "answer_tokens": 8192, "thinking": false,
      "unit": 5 },
    { "name": "router-free", "road": "openrouter", "provider": "openrouter", "model": "vendor/free",
      "key_file": "openrouter.key", "context_tokens": 131072, "answer_tokens": 8192, "thinking": false },
  ]));
  private(&world.root().join("data/env/openrouter.key"), "platform-key\n", 0o600);
  let world = world.start().await;
  world.serving_holding("router-team").await;

  // The unit's people reach the unit's names: its own member under its own name, and its registration.
  assert_eq!(chat_on(&world, "call-key-seven", "router-team").await.0, 200);
  assert_eq!(chat_on(&world, "call-key-seven", "team-router").await.0, 200);
  // The platform's own stays shut to it: no call key reaches a name no one owns.
  assert_openai_error(chat_on(&world, "call-key-seven", "router-free").await, 402, "no-supply");
  // Another unit's member stands behind that unit's reservation, which this key does not hold.
  assert_openai_error(chat_on(&world, "call-key-seven", "router-above").await, 403, "not-your-member");

  // And a reservation naming no unit opens none of the unit's names, nor the platform's own.
  assert_openai_error(chat_on(&world, "call-key-eight", "team-router").await, 403, "not-your-member");
  assert_openai_error(chat_on(&world, "call-key-eight", "router-team").await, 403, "not-your-member");
  assert_openai_error(chat_on(&world, "call-key-eight", "router-free").await, 402, "no-supply");

  // The listings name each key what it reaches: the unit's people see their unit's names, and an account holding a
  // reservation of no unit's is handed none.
  assert_eq!(
    listed_models(&world, "/v1/models", "call-key-seven").await,
    ["router-team", "team-router"]
  );
  assert!(listed_models(&world, "/v1/models", "call-key-eight").await.is_empty());

  // The description asks the same reach as the request.
  let (answered, _, body) = world
    .ask("GET", "/v1/models/team-router", &[("authorization", &bearer("call-key-seven"))], "")
    .await;
  assert_eq!(answered, 200, "{body}");
  assert_openai_error(
    world
      .ask("GET", "/v1/models/team-router", &[("authorization", &bearer("call-key-eight"))], "")
      .await,
    403,
    "not-your-member",
  );
}

#[tokio::test]
async fn a_call_key_reaches_the_request_routes_and_the_model_lists_alone() {
  let world = World::new(&format!(
    "{PAIR}{}{}",
    call_key(7, "call-key-seven", false),
    call_key(8, "call-key-eight", false)
  ))
  .await
  .with_members(owned_members());
  private(&world.root().join("data/env/openrouter.key"), "platform-key\n", 0o600);
  let world = world.start().await;
  world.serving_holding("router-flash").await;

  // LiteLLM's writes and its spend and health reads are the gateway's own key's.
  let asks = [
    ("POST", "/model/new"),
    ("POST", "/key/generate"),
    ("POST", "/team/new"),
    ("GET", "/spend/logs"),
    ("GET", "/health"),
    ("DELETE", "/v1/models/router-flash"),
  ];
  for (method, path) in asks {
    let refused = world.ask(method, path, &[("authorization", &bearer("call-key-seven"))], "{}").await;
    assert_openai_error(refused, 403, "gateway-key-only");
    let (status, _, body) = world.ask(method, path, &[("authorization", &bearer(GATEWAY_KEY))], "{}").await;
    assert_eq!(status, 200, "{method} {path} under the gateway's key: {body}");
  }

  // The request routes and the model lists answer a call key, a token count held to the model's owner as a
  // request is.
  let count = r#"{"model":"router-flash"}"#;
  let counted = |key: &str| {
    let key = bearer(key);
    let world = &world;
    async move { world.ask("POST", "/v1/messages/count_tokens", &[("authorization", &key)], count).await }
  };
  let (status, _, body) = counted("call-key-seven").await;
  assert_eq!(status, 200, "{body}");
  assert_openai_error(counted("call-key-eight").await, 403, "not-your-member");
  let (status, _, body) = chat_on(&world, "call-key-seven", "router-flash").await;
  assert_eq!(status, 200, "{body}");
  assert!(
    listed_models(&world, "/v1/models", "call-key-seven")
      .await
      .contains(&"router-flash".to_owned())
  );
}

#[tokio::test]
async fn an_owner_set_while_the_gateway_runs_holds_from_the_next_beat() {
  let mut eight_s = owned_members();
  eight_s[2]["account"] = json!(8);
  let world = World::new(&format!("{PAIR}{}", call_key(8, "call-key-eight", false)))
    .await
    .with_members(eight_s);
  private(&world.root().join("data/env/openrouter.key"), "platform-key\n", 0o600);
  let world = world.start().await;
  world.serving_holding("router-free").await;
  let (status, _, answer) = chat_on(&world, "call-key-eight", "router-free").await;
  assert_eq!(status, 200, "{answer}");

  // The owner is set in a file whose members the table refuses, one of them named as the registration is; the
  // last good table stands, and the owner holds all the same.
  let mut members = owned_members();
  members[2]["account"] = json!(7);
  members.as_array_mut().unwrap().push(json!({
    "name": "pair-0-1", "provider": "openai", "model": "taken", "key_file": "openrouter.key",
  }));
  let world = world.with_members(members);

  // The beat, every 100 milliseconds, reads the file again; the owner holds once one has read it.
  let bound = Instant::now() + wait_bound();
  while chat_on(&world, "call-key-eight", "router-free").await.0 != 403 {
    assert!(Instant::now() < bound, "the owner set never held");
    tokio::time::sleep(Duration::from_millis(20)).await;
  }
  assert_openai_error(chat_on(&world, "call-key-eight", "router-free").await, 403, "not-your-member");
}

// The names a listing or description of models answers under a key, in order.
async fn listed_models(world: &World, path: &str, key: &str) -> Vec<String> {
  let (status, _, body) = world.ask("GET", path, &[("authorization", &bearer(key))], "").await;
  assert_eq!(status, 200, "{body}");
  let listed: Value = serde_json::from_str(&body).unwrap();
  let mut ids: Vec<String> = listed["data"]
    .as_array()
    .unwrap()
    .iter()
    .map(|model| {
      let named = ["id", "model_name", "model_group"].iter().find_map(|field| model[*field].as_str());
      named.unwrap().to_owned()
    })
    .collect();
  ids.sort();
  ids
}

// A chat request on the pair under the authorization given.
async fn chat_on_the_pair(world: &World, authorization: String) -> (u16, hyper::HeaderMap, String) {
  world
    .ask(
      "POST",
      "/v1/chat/completions",
      &[("authorization", &authorization)],
      r#"{"model":"pair-0-1"}"#,
    )
    .await
}

// What no person and no unit owns is the platform's own, which no call key reaches, whatever reservation its account
// holds: the deployment's own runs alone reach it, on the gateway's own key (docs/own-llm.md, 「No call key reaches
// what no one owns」).
#[tokio::test]
async fn no_call_key_reaches_a_name_no_one_owns_whatever_it_holds() {
  let world = World::new(&format!(
    "{PAIR}{}{}{SUPPLY_HOOK}{}",
    call_key(7, "call-key-seven", false),
    call_key(8, "call-key-eight", false),
    reservation(7, "open", Some(i64::MAX)),
  ))
  .await
  .reading_the_store_once()
  .start()
  .await;
  world.serving(None).await;
  let (seven, eight) = (bearer("call-key-seven"), bearer("call-key-eight"));
  let chat = |key: &String| chat_on_the_pair(&world, key.clone());

  // An open reservation opens nothing of the platform's, and no reservation either.
  assert_openai_error(chat(&seven).await, 402, "no-supply");
  assert_openai_error(chat(&eight).await, 402, "no-supply");
  // A request naming no model is not the person's supply to refuse, and the gateway's own key reaches the platform's
  // own.
  let (status, _, body) = world.ask("GET", "/v1/models", &[("authorization", &seven)], "").await;
  assert_eq!(status, 200, "{body}");
  let (status, _, body) = chat(&bearer(GATEWAY_KEY)).await;
  assert_eq!(status, 200, "{body}");
}

#[tokio::test]
async fn the_costs_route_writes_one_request_record_each_and_takes_the_gateways_key_alone() {
  let world = World::new(&call_key(7, "call-key-seven", false)).await.start().await;
  let named = json!({
    "payer": "7", "run": "run-a", "session": "session-a", "model": "pair-0-1",
    "costUsd": 0.0123456, "inputTokens": 10, "outputTokens": 20,
  })
  .to_string();
  let platform = json!({ "payer": "platform", "model": "pair-0-1", "costUsd": 0 }).to_string();

  assert_refused(
    world
      .ask("POST", "/gateway/costs", &[("authorization", &bearer("call-key-seven"))], &named)
      .await,
  );
  for cost in [&named, &platform] {
    let (status, _, body) =
      world.ask("POST", "/gateway/costs", &[("content-type", "application/json")], cost).await;
    assert_eq!(status, 204, "{body}");
  }

  assert_eq!(
    world.recorded().await,
    [
      json!({
        "account": 7, "model": "pair-0-1", "run": "run-a", "session": "session-a",
        "inputTokens": 10, "outputTokens": 20, "costMicros": 12346,
      }),
      json!({
        "account": null, "model": "pair-0-1", "run": null, "session": null,
        "inputTokens": null, "outputTokens": null, "costMicros": 0,
      }),
    ]
  );
}

// The account service standing in: `key-unit` is a unit's that holds the gateway, `key-other` a unit's that does not.
async fn unit_keys(axum::Json(asked): axum::Json<Value>) -> axum::Json<Value> {
  let holds =
    asked["key"] == "key-unit" && asked["relation"] == "editor" && asked["object"] == "agency/gateway:*";

  axum::Json(json!({ "caller": "unit-a", "holds": holds }))
}

#[tokio::test]
async fn a_unit_s_key_reaches_the_names_no_one_owns_and_the_request_routes_alone() {
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let app = axum::Router::new().route("/callers/check", axum::routing::post(unit_keys));
  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let world = World::new(&format!(
    "{PAIR}{SINGLE}UPDATE registered_models SET owner_account = 7 WHERE name = 'pair-0-1';"
  ))
  .await;
  private(
    &world.root().join("data/env/web.env"),
    &format!("WEB_ADDRESS={address}\nWEB_TOKEN=token\n"),
    0o600,
  );
  let world = world.start().await;
  world.serving(None).await;

  let unit = bearer("key-unit");
  let ask = async |key: &str, path: &str, model: &str| {
    let body = format!(r#"{{"model":"{model}"}}"#);

    world.ask("POST", path, &[("authorization", key)], &body).await
  };

  let (status, _, body) = ask(&unit, "/v1/chat/completions", "single").await;
  assert_eq!(status, 200, "{body}");
  let asked: Value = serde_json::from_str(&body).unwrap();
  assert_eq!(asked["headers"]["authorization"], bearer(GATEWAY_KEY), "the unit's key goes no further");
  assert_eq!(asked["headers"]["x-bmo-payer"], "platform");

  let (status, _, body) = ask(&unit, "/v1/chat/completions", "pair-0-1").await;
  assert_eq!(status, 403, "a name a person owns: {body}");

  let (status, _, body) = ask(&unit, "/model/new", "single").await;
  assert_eq!(status, 403, "a route of the gateway's own key: {body}");
  assert!(body.contains("gateway-key-only"), "{body}");

  assert_refused(ask(&bearer("key-other"), "/v1/chat/completions", "single").await);
}

/// Every question agency's stand-in was sent, with its bearer and its background header.
type Sent = std::sync::Arc<std::sync::Mutex<Vec<(Value, String, Option<String>)>>>;

// Told when the stand-in's unanswered request is let go of.
struct LetGo(std::sync::Arc<tokio::sync::Notify>);

impl Drop for LetGo {
  fn drop(&mut self) {
    self.0.notify_one();
  }
}

async fn standing_answerer(
  axum::extract::Path(name): axum::extract::Path<String>,
  headers: axum::http::HeaderMap,
) -> (axum::http::StatusCode, axum::Json<Value>) {
  if name == "reader" && headers.contains_key("x-bmo-own-engine") {
    return (
      axum::http::StatusCode::OK,
      axum::Json(json!({ "id": "agent:reader", "model": "own-0-1" })),
    );
  }
  if name == "reader" {
    return (
      axum::http::StatusCode::OK,
      axum::Json(json!({ "id": "agent:reader", "model": "pair-0-1" })),
    );
  }

  (
    axum::http::StatusCode::CONFLICT,
    axum::Json(json!({ "error": { "message": "off", "type": "api_error", "code": "function-off" } })),
  )
}

// Agency's server standing in: it answers `agent:reader`, holds `agent:slow` unanswered and knows no other.
async fn agency(
  axum::extract::State((sent, gone)): axum::extract::State<(Sent, std::sync::Arc<tokio::sync::Notify>)>,
  headers: axum::http::HeaderMap,
  axum::Json(body): axum::Json<Value>,
) -> (axum::http::StatusCode, axum::Json<Value>) {
  let header = |name: &str| headers.get(name).map(|value| value.to_str().unwrap().to_owned());
  let model = body["model"].clone();

  sent.lock().unwrap().push((
    body,
    header("authorization").unwrap_or_default(),
    header("x-bmo-background"),
  ));
  if model == "agent:slow" {
    let _held = LetGo(gone);

    std::future::pending::<()>().await;
  }
  if model == "agent:reader" {
    return (axum::http::StatusCode::OK, axum::Json(json!({ "choices": [] })));
  }

  (
    axum::http::StatusCode::NOT_FOUND,
    axum::Json(json!({ "error": { "message": "no agent", "type": "api_error", "code": "unknown-agent" } })),
  )
}

#[tokio::test]
async fn a_question_for_an_agent_goes_to_agency_for_a_unit_s_key_and_not_for_a_person_s() {
  let sent: Sent = Default::default();
  let gone = std::sync::Arc::new(tokio::sync::Notify::new());
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = axum::Router::new()
    .route("/callers/check", axum::routing::post(unit_keys))
    .route("/agent-answers", axum::routing::post(agency))
    .route("/agent-answers/{name}", axum::routing::get(standing_answerer))
    .with_state((sent.clone(), gone.clone()));
  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let world = World::new(&format!("{PAIR}{}", call_key(7, "call-key-seven", false))).await;
  private(
    &world.root().join("data/env/web.env"),
    &format!("WEB_ADDRESS=http://127.0.0.1:{port}\nWEB_TOKEN=token\n"),
    0o600,
  );
  private(
    &world.root().join("data/env/agency.env"),
    &format!("AGENCY_CONTROL_PORT={port}\nAGENCY_CONTROL_TOKEN=agency-token\n"),
    0o600,
  );
  let world = world.start().await;
  world.serving(None).await;

  let unit = bearer("key-unit");
  let question = r#"{"model":"agent:reader","messages":[]}"#;
  let headers = [("authorization", unit.as_str()), ("x-bmo-background", "1")];
  let (status, _, body) = world.ask("POST", "/v1/chat/completions", &headers, question).await;
  assert_eq!((status, body.as_str()), (200, r#"{"choices":[]}"#));
  assert_eq!(
    *sent.lock().unwrap(),
    [(serde_json::from_str(question).unwrap(), bearer("agency-token"), Some("1".to_owned()))]
  );

  let unknown = world
    .ask(
      "POST",
      "/v1/chat/completions",
      &[("authorization", &unit)],
      r#"{"model":"agent:nobody"}"#,
    )
    .await;
  assert_openai_error(unknown, 404, "unknown-agent");

  // Whether an agent would answer is agency's to say too.
  let described = world.ask("GET", "/v1/models/agent:reader", &[("authorization", &unit)], "").await;
  assert_eq!(described.0, 200, "{}", described.2);
  assert!(described.2.contains("pair-0-1"), "{}", described.2);
  let marked = [("authorization", unit.as_str()), ("x-bmo-own-engine", "1")];
  let own = world.ask("GET", "/v1/models/agent:reader", &marked, "").await;
  assert!(own.2.contains("own-0-1"), "{}", own.2);
  let resting = world.ask("GET", "/v1/models/agent:resting", &[("authorization", &unit)], "").await;
  assert_openai_error(resting, 409, "function-off");

  let seven = bearer("call-key-seven");
  let (status, _, body) =
    world.ask("POST", "/v1/chat/completions", &[("authorization", &seven)], question).await;
  assert_eq!(status, 402, "{body}");
  assert_eq!(sent.lock().unwrap().len(), 2, "a person's question goes no further");

  let slow = world.open("POST", "/v1/chat/completions", &[], r#"{"model":"agent:slow"}"#);
  let left = tokio::time::timeout(Duration::from_millis(500), slow).await;
  assert!(left.is_err(), "the caller goes with no answer");
  tokio::time::timeout(Duration::from_secs(5), gone.notified())
    .await
    .expect("the request to agency ends with its caller");
}
