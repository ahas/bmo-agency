//! What a permit's key opens: its one model, as many calls and as much money as were granted, and nothing that
//! would reach past them (docs/paid-calls.md).

use futures_util::future::join_all;

use super::*;

const MINE: &str = "permit-key";
const MODEL: &str = "pair-0-1";
const BODY: &str = r#"{"model":"pair-0-1"}"#;

// A store holding the pair and another registration as account 7's, and permit 1 on the pair with the limits given.
fn granted(calls: i64, usd_micros: Option<i64>) -> String {
  let digest = hex::encode(Sha256::digest(MINE.as_bytes()));
  let usd = usd_micros.map_or("NULL".to_owned(), |most| most.to_string());

  format!(
    "{PAIR}{SINGLE}
     UPDATE registered_models SET owner_account = 7;
     INSERT INTO paid_call_permits
       (id, run, job, item, account, key_file, model, purpose, calls, usd_micros, key_hash, asked_at, granted_at,
        expires_at)
       VALUES (1, 'run-a', 1, 2, 7, 'paid.key', '{MODEL}', 'a test', {calls}, {usd}, '{digest}', 1, 1, {});",
    i64::MAX
  )
}

async fn standing(registry: &str) -> World {
  let world = World::new(registry).await.start().await;
  world.serving_holding(MODEL).await;
  world
}

async fn on(
  world: &World,
  path: &str,
  extra: &[(&str, &str)],
  body: &str,
) -> (u16, hyper::HeaderMap, String) {
  let authorization = format!("Bearer {MINE}");
  let mut headers = vec![("authorization", authorization.as_str())];
  headers.extend_from_slice(extra);

  world.ask("POST", path, &headers, body).await
}

async fn chat(world: &World) -> (u16, hyper::HeaderMap, String) {
  on(world, "/v1/chat/completions", &[], BODY).await
}

// The number the front named the call to the child in.
fn call_of((status, _, body): (u16, hyper::HeaderMap, String)) -> String {
  assert_eq!(status, 200, "{body}");
  let asked: Value = serde_json::from_str(&body).unwrap();

  asked["headers"]["x-bmo-paid-call"].as_str().unwrap().to_owned()
}

fn assert_refusal((status, _, body): (u16, hyper::HeaderMap, String), expected: u16, code: &str) {
  assert_eq!(status, expected, "{body}");
  let error: Value = serde_json::from_str(&body).unwrap();
  assert_eq!(error["error"]["code"], code, "{body}");
}

// What the costs hook tells of the call.
async fn costs(world: &World, call: &str, usd: f64, tokens: i64) {
  let cost = json!({
    "payer": "7", "model": MODEL, "paidCall": call, "costUsd": usd, "inputTokens": tokens,
    "outputTokens": tokens,
  });
  let (status, _, body) = world.ask("POST", "/gateway/costs", &[], &cost.to_string()).await;
  assert_eq!(status, 204, "{body}");
}

// Each call kept on a permit: its answer's status and its cost, none where the price is unknown.
async fn kept(world: &World) -> Vec<(Option<i64>, Option<i64>)> {
  let mut store = PgConnection::connect(&world.store.address()).await.unwrap();
  let rows = sqlx::query("SELECT status, cost_micros FROM paid_calls ORDER BY id")
    .fetch_all(&mut store)
    .await
    .unwrap();
  store.close().await.unwrap();

  rows.iter().map(|row| (row.get("status"), row.get("cost_micros"))).collect()
}

#[tokio::test]
async fn a_permit_takes_its_calls_and_no_more_even_asked_at_once_and_its_cost_is_recorded() {
  let world = standing(&granted(2, None)).await;

  let answers = join_all((0..6).map(|_| chat(&world))).await;
  let (sent, refused): (Vec<_>, Vec<_>) = answers.into_iter().partition(|answer| answer.0 == 200);
  assert_eq!(sent.len(), 2, "{refused:?}");
  for answer in refused {
    assert_refusal(answer, 402, "permit-spent");
  }

  let call = call_of(sent.into_iter().next().unwrap());
  costs(&world, &call, 0.25, 5).await;

  let mut store = PgConnection::connect(&world.store.address()).await.unwrap();
  let row = sqlx::query("SELECT account, permit, cost_micros FROM gateway_requests")
    .fetch_one(&mut store)
    .await
    .unwrap();
  store.close().await.unwrap();
  assert_eq!(
    (
      row.get::<i64, _>("account"),
      row.get::<i64, _>("permit"),
      row.get::<i64, _>("cost_micros")
    ),
    (7, 1, 250_000)
  );
  let kept = kept(&world).await;
  assert!(kept.contains(&(Some(200), Some(250_000))), "{kept:?}");
}

#[tokio::test]
async fn a_permit_opens_its_model_alone_and_nothing_that_reaches_past_it() {
  let call_key = format!(
    "INSERT INTO gateway_call_keys (account, key_hash, issued_at) VALUES (7, '{}', 1);",
    hex::encode(Sha256::digest(b"call-key-seven"))
  );
  let world = standing(&format!("{}{call_key}", granted(5, None))).await;
  let chat_route = "/v1/chat/completions";

  assert_refusal(on(&world, chat_route, &[], r#"{"model":"single"}"#).await, 403, "permit-model");
  assert_refusal(on(&world, "/v1/messages/count_tokens", &[], BODY).await, 403, "permit-route");
  let mine = format!("Bearer {MINE}");
  let listed = world.ask("GET", "/v1/models", &[("authorization", &mine)], "").await;
  assert_refusal(listed, 403, "permit-route");
  for reaching in [
    r#""fallbacks":["single"]"#,
    r#""num_retries":3"#,
    r#""no-log":true"#,
    r#""tools":[{"type":"advisor_20260301","model":"single"}]"#,
  ] {
    let body = format!(r#"{{"model":"{MODEL}",{reaching}}}"#);
    assert_refusal(on(&world, chat_route, &[], &body).await, 400, "permit-field");
  }
  assert!(kept(&world).await.is_empty(), "a refused request uses no call");

  let headers = [
    ("x-bmo-run", "run-a"),
    ("x-claude-code-session-id", "session-a"),
    ("x-litellm-num-retries", "3"),
    ("x-bmo-paid-call", "999"),
    ("content-type", "application/x-www-form-urlencoded"),
  ];
  let (status, _, body) = on(&world, "/v1/messages?model=single", &headers, BODY).await;
  assert_eq!(status, 200, "{body}");
  let asked: Value = serde_json::from_str(&body).unwrap();
  assert_eq!(asked["search"], "", "a query's model would be read ahead of the body's");
  assert_eq!(asked["headers"]["content-type"], "application/json");
  assert_eq!(asked["headers"]["x-bmo-payer"], "7");
  assert_eq!(asked["headers"]["authorization"], format!("Bearer {GATEWAY_KEY}"));
  assert_ne!(asked["headers"]["x-bmo-paid-call"], "999");
  for gone in ["x-bmo-run", "x-claude-code-session-id", "x-litellm-num-retries"] {
    assert!(asked["headers"].get(gone).is_none(), "{gone}: {body}");
  }

  // No other key names a permit's call.
  let forged = [("authorization", "Bearer call-key-seven"), ("x-bmo-paid-call", "1")];
  let (status, _, body) = world.ask("POST", chat_route, &forged, BODY).await;
  assert_eq!(status, 200, "{body}");
  let asked: Value = serde_json::from_str(&body).unwrap();
  assert!(asked["headers"].get("x-bmo-paid-call").is_none(), "{body}");
  assert_eq!(kept(&world).await.len(), 1);
}

#[tokio::test]
async fn an_amount_stops_the_permit_and_waits_for_each_cost_before_the_next_call() {
  let mut world = World::new(&granted(10, Some(100_000))).await;
  world.cost_wait_ms = Some(300);
  let world = world.start().await;
  world.serving_holding(MODEL).await;

  // A failed answer costs nothing but is one of the calls, whatever tokens the hook names for it.
  let failed = on(&world, "/v1/chat/completions", &[("x-standin-status", "500")], BODY).await;
  assert_eq!(failed.0, 500, "{}", failed.2);
  let asked: Value = serde_json::from_str(&failed.2).unwrap();
  costs(&world, asked["headers"]["x-bmo-paid-call"].as_str().unwrap(), 0.0, 0).await;

  let first = call_of(chat(&world).await);
  assert_refusal(chat(&world).await, 429, "permit-cost-unknown");
  costs(&world, &first, 0.06, 5).await;
  let second = call_of(chat(&world).await);
  costs(&world, &second, 0.06, 5).await;
  assert_refusal(chat(&world).await, 402, "permit-spent");

  assert_eq!(
    kept(&world).await,
    [(Some(500), Some(0)), (Some(200), Some(60_000)), (Some(200), Some(60_000))]
  );
}

#[tokio::test]
async fn a_price_nobody_knows_stops_a_permit_that_holds_an_amount() {
  // With tokens, and as a stream broken partway is told: with none.
  for tokens in [5, 0] {
    let world = standing(&granted(10, Some(100_000))).await;

    let call = call_of(chat(&world).await);
    costs(&world, &call, 0.0, tokens).await;

    assert_refusal(chat(&world).await, 402, "permit-price-unknown");
    assert_eq!(kept(&world).await, [(Some(200), None)]);
  }
}

#[tokio::test]
async fn an_expired_or_closed_permit_sends_nothing() {
  for ended in ["expires_at = 2", "closed_at = 2"] {
    let world = standing(&format!("{}UPDATE paid_call_permits SET {ended};", granted(2, None))).await;

    assert_refusal(chat(&world).await, 401, "permit-ended");
    assert!(kept(&world).await.is_empty());
  }
}

#[tokio::test]
async fn a_permitted_call_the_child_never_received_is_kept_as_answered_502() {
  let world = standing(&granted(3, None)).await;

  assert_eq!(world.ask("GET", "/die", &[], "").await.0, 502);

  let (status, _, body) = chat(&world).await;
  assert_eq!(status, 502, "{body}");

  let kept = kept(&world).await;
  assert_eq!(kept.iter().map(|call| call.0).collect::<Vec<_>>(), [Some(502)]);
}
