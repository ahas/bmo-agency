//! LiteLLM itself, as installed for the account, in front of a backend of the test's own.

use super::*;

// A backend of the test's own: it keeps every chat request it is sent and answers each with one word.
async fn echo_backend() -> (u16, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
  let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
  let kept = seen.clone();
  let app = axum::Router::new().route(
    "/v1/chat/completions",
    axum::routing::post(move |axum::Json(body): axum::Json<Value>| {
      let kept = kept.clone();
      async move {
        kept.lock().unwrap().push(body);
        axum::Json(json!({
          "id": "chatcmpl-echo",
          "object": "chat.completion",
          "created": 1,
          "model": "echo-model",
          "choices": [{ "index": 0, "message": { "role": "assistant", "content": "done" }, "finish_reason": "stop" }],
          "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2, "cost": 0.0123 },
        }))
      }
    }),
  );
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let port = listener.local_addr().unwrap().port();
  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  (port, seen)
}

#[tokio::test(flavor = "multi_thread")]
async fn through_litellm_a_runs_long_tools_reach_the_backend_and_each_requests_cost_reaches_the_store() {
  let (port, seen) = echo_backend().await;
  let echo = format!(
    "INSERT INTO registered_models VALUES ('echo', 'Echo', 'echo-model', 32768, 4096, 0, 0, 3, 0);
     INSERT INTO registered_model_addresses VALUES ('echo', 'local', 1, 'http://127.0.0.1:{port}/v1/chat/completions', NULL, 0, NULL);
     INSERT INTO registered_models VALUES ('owned', 'Owned', 'echo-model', 32768, 4096, 0, 0, 4, 0);
     INSERT INTO registered_model_addresses VALUES ('owned', 'local', 1, 'http://127.0.0.1:{port}/v1/chat/completions', NULL, 0, NULL);
     UPDATE registered_models SET owner_account = 7 WHERE name = 'owned';
     INSERT INTO paid_call_permits
       (run, job, item, account, key_file, model, purpose, calls, key_hash, asked_at, granted_at, expires_at)
       VALUES ('run-b', 1, 2, 7, 'paid.key', 'owned', 'a test', 1, '{}', 1, 1, {});",
    hex::encode(Sha256::digest(b"permit-key")),
    i64::MAX
  );
  let world = World::new(&echo).await.on_litellm().start().await;
  world.serving_within(None, wait_bound()).await;

  // A send that called the shell and carries its result back, as Claude Code sends one.
  let send = json!({
    "model": "echo",
    "max_tokens": 64,
    "tools": [{ "name": "Bash", "description": "Runs a command.", "input_schema": { "type": "object", "properties": { "command": { "type": "string" } } } }],
    "messages": [
      { "role": "user", "content": "List the folder." },
      { "role": "assistant", "content": [{ "type": "tool_use", "id": "toolu_01", "name": "Bash", "input": { "command": "ls" } }] },
      { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "toolu_01", "content": "a.txt" }] },
    ],
  })
  .to_string();
  let key = format!("Bearer {GATEWAY_KEY}");
  let asked = |long_tools: Option<&'static str>| {
    let mut headers = vec![("authorization", key.as_str()), ("content-type", "application/json")];
    headers.extend(long_tools.map(|names| ("x-bmo-long-tools", names)));
    headers
  };

  let mut named = asked(Some("Bash,Agent,Task,WebFetch,WebSearch"));
  named.extend([("x-bmo-run", "run-a"), ("x-claude-code-session-id", "session-a")]);
  let (status, _, body) = world.ask("POST", "/v1/messages", &named, &send).await;
  assert_eq!(status, 200, "{body}\n{}", world.said());
  let (status, _, body) = world.ask("POST", "/v1/messages", &asked(None), &send).await;
  assert_eq!(status, 200, "{body}");

  let seen = seen.lock().unwrap().clone();
  assert_eq!(seen.len(), 2, "{seen:?}");
  assert_eq!(seen[0]["bmo_long_tools"], "Bash,Agent,Task,WebFetch,WebSearch", "{}", seen[0]);
  let last = seen[0]["messages"].as_array().unwrap().last().unwrap();
  assert_eq!((&last["role"], &last["tool_call_id"]), (&json!("tool"), &json!("toolu_01")), "{last}");
  assert!(seen[1].get("bmo_long_tools").is_none(), "{}", seen[1]);

  // The costs hook hands each request's cost to the front, which writes it down: the platform's, on the
  // gateway's own key, under the run and the session the first request named, at the cost the provider's own
  // answer named.
  let recorded = world.recorded_once(2).await;
  let named = recorded
    .iter()
    .find(|row| row["run"] == "run-a")
    .unwrap_or_else(|| panic!("{recorded:?}"));
  assert_eq!(
    named,
    &json!({
      "account": null, "model": "echo", "run": "run-a", "session": "session-a",
      "inputTokens": 1, "outputTokens": 1, "costMicros": 12_300,
    })
  );
  assert!(
    recorded.iter().any(|row| row["run"].is_null() && row["model"] == "echo"),
    "{recorded:?}"
  );

  // A permit's call is named to the hook, which hands its cost back under that number.
  let owned = send.replacen(r#""model":"echo""#, r#""model":"owned""#, 1);
  let permit = [("authorization", "Bearer permit-key"), ("content-type", "application/json")];
  let (status, _, body) = world.ask("POST", "/v1/messages", &permit, &owned).await;
  assert_eq!(status, 200, "{body}\n{}", world.said());
  world.recorded_once(3).await;
  let mut store = PgConnection::connect(&world.store.address()).await.unwrap();
  let cost: i64 = sqlx::query("SELECT cost_micros FROM paid_calls")
    .fetch_one(&mut store)
    .await
    .unwrap()
    .get("cost_micros");
  store.close().await.unwrap();
  assert_eq!(cost, 12_300);
}

// A run's thinking budget is carried from its header into the request the backend reads, and a run naming
// none sends no such field (docs/provider-order.md, 「Effort and thinking」).
#[tokio::test(flavor = "multi_thread")]
async fn through_litellm_a_runs_thinking_budget_reaches_the_backend() {
  let (port, seen) = echo_backend().await;
  let echo = format!(
    "INSERT INTO registered_models VALUES ('echo', 'Echo', 'echo-model', 32768, 4096, 0, 0, 3, 0);
     INSERT INTO registered_model_addresses VALUES ('echo', 'local', 1, 'http://127.0.0.1:{port}/v1/chat/completions', NULL, 0, NULL);"
  );
  let world = World::new(&echo).await.on_litellm().start().await;
  world.serving_within(None, wait_bound()).await;

  let send = json!({
    "model": "echo",
    "max_tokens": 64,
    "thinking": { "type": "adaptive" },
    "messages": [{ "role": "user", "content": "hi" }],
  })
  .to_string();
  let key = format!("Bearer {GATEWAY_KEY}");
  let asked = |budget: Option<&'static str>| {
    let mut headers = vec![("authorization", key.as_str()), ("content-type", "application/json")];
    headers.extend(budget.map(|value| ("x-bmo-thinking-budget", value)));
    headers
  };

  let (status, _, body) = world.ask("POST", "/v1/messages", &asked(Some("32000")), &send).await;
  assert_eq!(status, 200, "{body}\n{}", world.said());
  let (status, _, body) = world.ask("POST", "/v1/messages", &asked(None), &send).await;
  assert_eq!(status, 200, "{body}");

  let seen = seen.lock().unwrap().clone();
  assert_eq!(seen.len(), 2, "{seen:?}");
  assert_eq!(seen[0]["reasoning_budget_tokens"], 32_000, "{}", seen[0]);
  assert_eq!(seen[0]["chat_template_kwargs"]["enable_thinking"], true, "{}", seen[0]);
  assert!(seen[1].get("reasoning_budget_tokens").is_none(), "{}", seen[1]);
}

// Anthropic's Messages API, standing in: it keeps each request's headers and body and answers with an advisor's
// call and result, streamed where the request asks for a stream.
async fn anthropic_backend() -> (u16, std::sync::Arc<std::sync::Mutex<Vec<(hyper::HeaderMap, Value)>>>) {
  let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
  let kept = seen.clone();
  let app =
    axum::Router::new().fallback(move |headers: hyper::HeaderMap, axum::Json(body): axum::Json<Value>| {
      let kept = kept.clone();
      async move {
        let streamed = body["stream"] == true;
        let advisor = body["tools"][0]["model"].as_str().unwrap().to_owned();
        kept.lock().unwrap().push((headers, body));
        if streamed {
          ([("content-type", "text/event-stream")], advised_events(&advisor)).into_response()
        } else {
          let mut answer = advised_message();
          answer["content"] = advised_blocks();
          answer["usage"] = advised_usage(&advisor);
          axum::Json(answer).into_response()
        }
      }
    });
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let port = listener.local_addr().unwrap().port();
  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  (port, seen)
}

fn advised_message() -> Value {
  json!({
    "id": "msg_advised", "type": "message", "role": "assistant", "model": "claude-sonnet-4-6",
    "content": [], "stop_reason": "end_turn", "stop_sequence": null,
    "usage": { "input_tokens": 400, "output_tokens": 1 },
  })
}

fn advised_blocks() -> Value {
  json!([
    { "type": "server_tool_use", "id": "srvtoolu_02", "name": "advisor", "input": {} },
    { "type": "advisor_tool_result", "tool_use_id": "srvtoolu_02",
      "content": { "type": "advisor_result", "text": "Read the test first." } },
    { "type": "text", "text": "done" },
  ])
}

// Two iterations of the executor around one of the advisor, the top-level counts the executor's alone, as
// Anthropic reports them.
fn advised_usage(advisor: &str) -> Value {
  json!({
    "input_tokens": 1000, "output_tokens": 200, "cache_read_input_tokens": 100, "cache_creation_input_tokens": 0,
    "iterations": [
      { "type": "message", "input_tokens": 400, "output_tokens": 50, "cache_read_input_tokens": 100,
        "cache_creation_input_tokens": 0 },
      { "type": "advisor_message", "model": advisor, "input_tokens": 1500, "output_tokens": 900,
        "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0 },
      { "type": "message", "input_tokens": 600, "output_tokens": 150, "cache_read_input_tokens": 0,
        "cache_creation_input_tokens": 0 },
    ],
  })
}

fn advised_events(advisor: &str) -> String {
  let mut events = vec![json!({ "type": "message_start", "message": advised_message() })];
  for (index, block) in advised_blocks().as_array().unwrap().iter().enumerate() {
    let text = block["type"] == "text";
    let opened = if text { json!({ "type": "text", "text": "" }) } else { block.clone() };
    events.push(json!({ "type": "content_block_start", "index": index, "content_block": opened }));
    if text {
      let delta = json!({ "type": "text_delta", "text": block["text"] });
      events.push(json!({ "type": "content_block_delta", "index": index, "delta": delta }));
    }
    events.push(json!({ "type": "content_block_stop", "index": index }));
  }
  events.push(json!({
    "type": "message_delta", "delta": { "stop_reason": "end_turn", "stop_sequence": null },
    "usage": advised_usage(advisor),
  }));
  events.push(json!({ "type": "message_stop" }));

  events
    .iter()
    .map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap()))
    .collect()
}

// An advisor's request reaches Anthropic's API as it was sent and its answer comes back whole, each iteration
// priced by the model that ran it (docs/provider-order.md, 「The advisor」; docs/own-llm.md, 「What a request
// costs」).
#[tokio::test(flavor = "multi_thread")]
async fn through_litellm_an_advisor_passes_to_the_anthropic_api_and_is_priced_at_its_own_model() {
  let (port, seen) = anthropic_backend().await;
  let world = World::new("").await.on_litellm().with_members(json!([{
    "name": "advised", "road": "anthropic", "provider": "anthropic", "model": "claude-sonnet-4-6",
    "api_base": format!("http://127.0.0.1:{port}"), "key_file": "anthropic.key",
    "context_tokens": 200_000, "answer_tokens": 32_000, "thinking": true,
  }]));
  private(&world.root().join("data/env/anthropic.key"), "platform-key\n", 0o600);
  let world = world.start().await;
  world.serving_holding("advised").await;

  let tool = json!({ "type": "advisor_20260301", "name": "advisor", "model": "claude-opus-4-6", "max_tokens": 2048 });
  let consulted = json!([
    { "type": "server_tool_use", "id": "srvtoolu_01", "name": "advisor", "input": {} },
    { "type": "advisor_tool_result", "tool_use_id": "srvtoolu_01",
      "content": { "type": "advisor_result", "text": "Plan it." } },
    { "type": "text", "text": "Planned." },
  ]);
  let key = format!("Bearer {GATEWAY_KEY}");
  let headers = [
    ("authorization", key.as_str()),
    ("content-type", "application/json"),
    ("anthropic-version", "2023-06-01"),
    ("anthropic-beta", "advisor-tool-2026-03-01"),
  ];

  for stream in [false, true] {
    let send = json!({
      "model": "advised",
      "max_tokens": 64,
      "stream": stream,
      "tools": [tool],
      "messages": [
        { "role": "user", "content": "Plan." },
        { "role": "assistant", "content": consulted },
        { "role": "user", "content": "Go on." },
      ],
    })
    .to_string();
    let (status, _, answer) = world.ask("POST", "/v1/messages", &headers, &send).await;
    assert_eq!(status, 200, "{answer}\n{}", world.said());

    let (blocks, usage) = if stream {
      let events: Vec<Value> = answer
        .lines()
        .filter_map(|line| serde_json::from_str(line.strip_prefix("data:")?.trim()).ok())
        .collect();
      let blocks: Vec<Value> = events
        .iter()
        .filter(|event| event["type"] == "content_block_start")
        .map(|event| event["content_block"].clone())
        .collect();
      let delta = events.iter().find(|event| event["type"] == "message_delta").expect(&answer);
      (blocks, delta["usage"].clone())
    } else {
      let answer: Value = serde_json::from_str(&answer).unwrap();
      (answer["content"].as_array().unwrap().clone(), answer["usage"].clone())
    };
    assert_eq!(blocks[..2], advised_blocks().as_array().unwrap()[..2], "{answer}");
    assert_eq!(usage["iterations"], advised_usage("claude-opus-4-6")["iterations"], "{answer}");

    let (headers, body) = seen.lock().unwrap().last().cloned().unwrap();
    let beta = headers["anthropic-beta"].to_str().unwrap();
    assert!(beta.contains("advisor-tool-2026-03-01"), "{beta}");
    assert_eq!(body["tools"], json!([tool]), "{body}");
    assert_eq!(body["messages"][1]["content"], consulted, "{body}");
  }

  // An advisor with no price leaves LiteLLM's figure, the sum at Sonnet's prices, rather than counting it free.
  let unpriced = json!({
    "model": "advised", "max_tokens": 64, "messages": [{ "role": "user", "content": "Plan." }],
    "tools": [{ "type": "advisor_20260301", "name": "advisor", "model": "claude-unpriced-1" }],
  });
  let (status, _, answer) = world.ask("POST", "/v1/messages", &headers, &unpriced.to_string()).await;
  assert_eq!(status, 200, "{answer}\n{}", world.said());

  // Sonnet's iterations at $3, $15 and $0.30 a million input, output and cached tokens, Opus's at $5 and $25.
  let recorded = world.recorded_once(3).await;
  let mut costs: Vec<i64> = recorded.iter().map(|row| row["costMicros"].as_i64().unwrap()).collect();
  costs.sort_unstable();
  assert_eq!(costs, [24_030, 36_030, 36_030], "{recorded:?}\n{}", world.said());
}

// A reranker of the test's own, as vLLM serves one: it keeps every request on its rerank route and answers the
// second document above the first.
async fn rerank_backend() -> (u16, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
  let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
  let kept = seen.clone();
  let app = axum::Router::new().route(
    "/v1/rerank",
    axum::routing::post(move |axum::Json(body): axum::Json<Value>| {
      let kept = kept.clone();
      async move {
        kept.lock().unwrap().push(body);
        axum::Json(json!({
          "id": "rerank-echo",
          "model": "rerank-model",
          "usage": { "total_tokens": 12 },
          "results": [
            { "index": 1, "document": { "text": "the second" }, "relevance_score": 0.92 },
            { "index": 0, "document": { "text": "the first" }, "relevance_score": 0.08 },
          ],
        }))
      }
    }),
  );
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let port = listener.local_addr().unwrap().port();
  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  (port, seen)
}

// A registration marked as a reranker answers the rerank route with its engine's ranking (docs/own-llm.md, 「A
// reranker」).
#[tokio::test(flavor = "multi_thread")]
async fn through_litellm_a_registration_marked_as_a_reranker_answers_the_rerank_route_with_ranked_results()
{
  let (port, seen) = rerank_backend().await;
  let reranker = format!(
    "INSERT INTO registered_models VALUES ('reranker', 'Reranker', 'rerank-model', 32768, 4096, 0, 0, 3, 0);
     UPDATE registered_models SET reranker = 1 WHERE name = 'reranker';
     INSERT INTO registered_model_addresses VALUES ('reranker', 'local', 1, 'http://127.0.0.1:{port}/v1/chat/completions', NULL, 0, NULL);"
  );
  let world = World::new(&reranker).await.on_litellm().start().await;
  world.serving_within(None, wait_bound()).await;

  let asked = json!({
    "model": "reranker",
    "query": "which one",
    "documents": ["the first", "the second"],
  })
  .to_string();
  let key = format!("Bearer {GATEWAY_KEY}");
  let headers = [("authorization", key.as_str()), ("content-type", "application/json")];

  for path in ["/v1/rerank", "/rerank"] {
    let (status, _, body) = world.ask("POST", path, &headers, &asked).await;
    assert_eq!(status, 200, "{path}: {body}\n{}", world.said());
    let answered: Value = serde_json::from_str(&body).unwrap();
    let ranked: Vec<(i64, f64)> = answered["results"]
      .as_array()
      .unwrap_or_else(|| panic!("{body}"))
      .iter()
      .map(|result| (result["index"].as_i64().unwrap(), result["relevance_score"].as_f64().unwrap()))
      .collect();
    assert_eq!(ranked, [(1, 0.92), (0, 0.08)], "{path}: {body}");
  }

  let seen = seen.lock().unwrap().clone();
  assert_eq!(seen.len(), 2, "{seen:?}");
  assert_eq!(
    (&seen[0]["model"], &seen[0]["query"], &seen[0]["documents"]),
    (&json!("rerank-model"), &json!("which one"), &json!(["the first", "the second"])),
    "{}",
    seen[0]
  );
}

// A reranker that holds each request briefly and counts how many reach it at once, to see how many upstream
// connections the child opens to one engine.
async fn counting_rerank_backend(delay: Duration) -> (u16, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
  let in_flight = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
  let peak = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
  let live = in_flight.clone();
  let most = peak.clone();
  let app = axum::Router::new().route(
    "/v1/rerank",
    axum::routing::post(move || {
      let live = live.clone();
      let most = most.clone();
      async move {
        let now = live.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        most.fetch_max(now, std::sync::atomic::Ordering::SeqCst);
        tokio::time::sleep(delay).await;
        live.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        axum::Json(json!({
          "id": "rerank-echo",
          "model": "rerank-model",
          "usage": { "total_tokens": 12 },
          "results": [
            { "index": 1, "document": { "text": "the second" }, "relevance_score": 0.92 },
            { "index": 0, "document": { "text": "the first" }, "relevance_score": 0.08 },
          ],
        }))
      }
    }),
  );
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let port = listener.local_addr().unwrap().port();
  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  (port, peak)
}

// A burst of requests on one engine opens no more upstream connections to it than the policy allows
// (docs/own-llm.md, 「The gateway」).
#[tokio::test(flavor = "multi_thread")]
async fn through_litellm_upstream_connections_to_an_engine_stay_within_the_policy_bound() {
  use std::sync::atomic::Ordering;

  let per_host = policy::gateway::GATEWAY.upstream_connections_per_host as usize;
  let (port, peak) = counting_rerank_backend(Duration::from_millis(150)).await;
  let reranker = format!(
    "INSERT INTO registered_models VALUES ('reranker', 'Reranker', 'rerank-model', 32768, 4096, 0, 0, 3, 0);
     UPDATE registered_models SET reranker = 1 WHERE name = 'reranker';
     INSERT INTO registered_model_addresses VALUES ('reranker', 'local', 1, 'http://127.0.0.1:{port}/v1/chat/completions', NULL, 0, NULL);"
  );
  let world = World::new(&reranker).await.on_litellm().start().await;
  world.serving_within(None, wait_bound()).await;

  let asked = json!({
    "model": "reranker",
    "query": "which one",
    "documents": ["the first", "the second"],
  })
  .to_string();
  let key = format!("Bearer {GATEWAY_KEY}");
  let headers = [("authorization", key.as_str()), ("content-type", "application/json")];

  let answers = futures_util::future::join_all(
    (0..per_host + 1).map(|_| world.ask("POST", "/v1/rerank", &headers, &asked)),
  )
  .await;

  for (status, _, body) in &answers {
    assert_eq!(*status, 200, "{body}\n{}", world.said());
  }
  let reached = peak.load(Ordering::SeqCst);
  assert!(
    reached <= per_host,
    "{reached} requests reached the engine at once, above the policy's {per_host}"
  );
  assert!(
    reached >= 2,
    "the requests did not overlap at the engine; peak was {reached}, so the bound was not tried"
  );
}

// A backend of the test's own that streams one chunk of an answer and then nothing, its connection held
// open, and says when its caller has let the stream go.
async fn stalling_backend() -> (u16, std::sync::Arc<std::sync::atomic::AtomicBool>) {
  struct Gone(std::sync::Arc<std::sync::atomic::AtomicBool>);
  impl Drop for Gone {
    fn drop(&mut self) {
      self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
  }
  let gone = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
  let told = gone.clone();
  let app = axum::Router::new().route(
    "/v1/chat/completions",
    axum::routing::post(move || {
      let guard = Gone(told.clone());
      async move {
        let chunk = json!({
          "id": "chatcmpl-stall",
          "object": "chat.completion.chunk",
          "created": 1,
          "model": "stall-model",
          "choices": [{ "index": 0, "delta": { "role": "assistant", "content": "thinking" }, "finish_reason": null }],
        });
        let first = futures_util::stream::once(async move {
          Ok::<_, std::convert::Infallible>(Bytes::from(format!("data: {chunk}\n\n")))
        });
        let held = futures_util::StreamExt::map(
          futures_util::StreamExt::chain(first, futures_util::stream::pending()),
          move |chunk| {
            let _ = &guard;
            chunk
          },
        );
        axum::response::Response::builder()
          .header("content-type", "text/event-stream")
          .body(axum::body::Body::from_stream(held))
          .unwrap()
      }
    }),
  );
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let port = listener.local_addr().unwrap().port();
  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  (port, gone)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stalled_stream_cut_at_the_front_lets_go_of_the_backend_through_litellm() {
  let (port, gone) = stalling_backend().await;
  let stall = format!(
    "INSERT INTO registered_models VALUES ('stall', 'Stall', 'stall-model', 32768, 4096, 0, 0, 3, 0);
     INSERT INTO registered_model_addresses VALUES ('stall', 'local', 1, 'http://127.0.0.1:{port}/v1/chat/completions', NULL, 0, NULL);"
  );
  let world = World::new(&stall).await.on_litellm().stalling_after(3_000).start().await;
  world.serving_within(None, wait_bound()).await;

  let answer = world
    .open(
      "POST",
      "/v1/chat/completions",
      &[("content-type", "application/json")],
      r#"{"model":"stall","stream":true,"messages":[{"role":"user","content":"Say something."}]}"#,
    )
    .await;
  assert_eq!(answer.status(), 200, "{}", world.said());
  let read = tokio::time::timeout(Duration::from_secs(60), answer.into_body().collect())
    .await
    .expect("the stalled stream was never cut");
  assert!(read.is_err(), "the stalled stream ended as if whole");
  assert_eq!(cut_lines(&world).len(), 1, "{}", world.said());
  until("the backend's stream to be let go", || gone.load(std::sync::atomic::Ordering::SeqCst)).await;
}
