//! Tables and the child process: started, taken over, ended, and what passes through them.

use super::*;

/// A keyed request to the gateway on `port`, its outcome left as hyper gives it: a connection closed before
/// an answer is an error here.
async fn try_open(
  port: u16,
  method: &str,
  path: &str,
  headers: &[(&str, &str)],
  body: &str,
) -> Result<hyper::Response<Incoming>, hyper::Error> {
  let keyed = format!("Bearer {GATEWAY_KEY}");
  let mut headers = headers.to_vec();
  if !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("authorization")) {
    headers.push(("authorization", &keyed));
  }
  let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
  let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await.unwrap();
  tokio::spawn(connection);
  let mut request = hyper::Request::builder().method(method).uri(path).header("host", "127.0.0.1:18030");
  for (name, value) in headers {
    request = request.header(name, value);
  }
  sender
    .send_request(request.body(Full::new(Bytes::from(body.to_owned()))).unwrap())
    .await
}

#[tokio::test]
async fn without_its_own_key_the_gateway_does_not_stand() {
  for mode in [None, Some(0o644)] {
    let world = World::new(PAIR).await;
    let key = world.root().join("data/env/llm-gateway.key");
    match mode {
      None => std::fs::remove_file(&key).unwrap(),
      Some(mode) => std::fs::set_permissions(&key, std::fs::Permissions::from_mode(mode)).unwrap(),
    }
    let mut gateway = world.spawn();
    let bound = Instant::now() + Duration::from_secs(20);
    let ended = loop {
      if let Some(ended) = gateway.try_wait().unwrap() {
        break ended;
      }
      assert!(Instant::now() < bound, "the gateway stood without its key");
      tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(ended.code(), Some(1));
    assert!(world.said().contains("llm-gateway.key"), "{}", world.said());
    assert!(world.children().is_empty());
  }
}

// "the open block of a streamed answer whose request names its program's session is read behind the key while it
// is written, and let go of once it ends"
#[tokio::test]
async fn a_streamed_answer_s_open_block_is_read_while_it_is_written() {
  let world = World::new(PAIR).await.start().await;
  world.serving(None).await;
  let headers = [("x-standin-messages", "1"), ("x-claude-code-session-id", "session-a")];
  let answer = world.open("POST", "/v1/messages", &headers, "{}").await;
  let reading = tokio::spawn(read_whole(answer));
  let open = read_until(&world, "/gateway/streams/session-a", |(status, body)| {
    *status == 200 && body.contains(r#""bytes":8"#)
  })
  .await;

  assert_eq!(
    serde_json::from_str::<Value>(&open.1).unwrap(),
    json!({ "index": 0, "kind": "text", "bytes": 8 })
  );

  let unkeyed = world.open_bare("GET", "/gateway/streams/session-a", &[], "").await;
  assert_eq!(unkeyed.status().as_u16(), 401, "the reading stands behind the key");

  std::fs::write(world.root().join("release-messages"), "").unwrap();
  let (status, _, body) = reading.await.unwrap();
  assert_eq!(status, 200);
  assert!(body.contains("message_stop"), "the answer passed whole: {body}");

  read_until(&world, "/gateway/streams/session-a", |(status, _)| *status == 404).await;
}

// A keyed GET of the gateway asked again until its answer holds, within the wait every check here keeps.
async fn read_until(world: &World, path: &str, holds: impl Fn(&(u16, String)) -> bool) -> (u16, String) {
  let bound = Instant::now() + wait_bound();

  loop {
    let (status, _, body) = world.ask("GET", path, &[], "").await;
    let read = (status, body);

    if holds(&read) {
      return read;
    }

    assert!(Instant::now() < bound, "waited in vain on {path}: {read:?}");
    tokio::time::sleep(Duration::from_millis(20)).await;
  }
}

// A request that comes before any table stands, as while a restarted gateway's first child starts, is held until
// the table stands and answered by it, rather than refused.
#[tokio::test]
async fn a_request_before_any_table_is_held_until_one_stands_and_answered_by_it() {
  let world = World::over(Scratch::blank().await, "").await.start().await;
  let asked = world.ask("GET", "/v1/models", &[], "");

  tokio::pin!(asked);
  assert!(
    tokio::time::timeout(Duration::from_millis(500), &mut asked).await.is_err(),
    "a request before any table is held, not answered"
  );

  store::migration::up(world.store.db()).await.unwrap();
  world.write(PAIR).await;

  // The first table to stand answers it, which may be the empty one the migrated store held before the
  // registrations were written.
  let (status, _, body) = asked.await;
  assert_eq!(status, 200, "{body}");
  let answered: Value = serde_json::from_str(&body).unwrap();
  assert!(
    answered["table"].is_string(),
    "a child of a table that came to stand answers it: {body}"
  );
  let table = world.serving_holding("pair-0-1").await;
  assert_eq!(world.answered_by().await, table);
}

// A request no table comes to stand for within the gateway's wait is answered 503, saying so.
#[tokio::test]
async fn a_request_no_table_stands_for_within_the_wait_is_answered_503() {
  let world = World::over(Scratch::blank().await, "").await.waiting_for_a_table(300).start().await;
  let began = Instant::now();

  let (status, _, body) = world.ask("GET", "/v1/models", &[], "").await;
  assert_eq!((status, body.as_str()), (503, "the gateway has no table to serve yet"));
  assert!(began.elapsed() >= Duration::from_millis(300), "it waited for a table first");
}

#[tokio::test]
async fn a_request_and_its_answer_pass_as_they_stand() {
  let world = World::new(PAIR).await.start().await;
  let table = world.serving(None).await;

  let (status, headers, body) = world
    .ask(
      "POST",
      "/v1/messages?beta=true",
      &[
        ("authorization", &format!("Bearer {GATEWAY_KEY}")),
        ("x-litellm-timeout", "600"),
        ("accept-encoding", "gzip"),
        ("keep-alive", "timeout=5"),
        ("x-standin-status", "201"),
      ],
      r#"{"model":"pair-0-1"}"#,
    )
    .await;
  assert_eq!(status, 201);
  assert_eq!(headers["x-standin"], table.as_str());
  assert!(headers.get("content-encoding").is_none());
  let asked: Value = serde_json::from_str(&body).unwrap();
  assert_eq!(
    (&asked["method"], &asked["path"], &asked["search"], &asked["body"]),
    (
      &json!("POST"),
      &json!("/v1/messages"),
      &json!("?beta=true"),
      &json!(r#"{"model":"pair-0-1@alpha"}"#)
    ),
    "a request naming a registration of two addresses alone is sent named for the node its line chose"
  );
  assert_eq!(asked["headers"]["authorization"], format!("Bearer {GATEWAY_KEY}"));
  assert_eq!(asked["headers"]["x-litellm-timeout"], "600");
  assert_eq!(asked["headers"]["accept-encoding"], "identity");
  assert!(asked["headers"].get("keep-alive").is_none());

  // A child's own failure comes back as it came.
  let (status, _, _) = world.ask("GET", "/v1/models", &[("x-standin-status", "500")], "").await;
  assert_eq!(status, 500);
}

// A request on a registration its engine answers busy is not handed back busy: the front sends it again from its
// line until the engine takes it, and its caller reads the answer that came then; a request on a name standing on
// no registration is handed the engine's 429 as it came.
#[tokio::test]
async fn a_request_its_engine_answers_busy_is_sent_again_until_it_is_taken() {
  let world = World::new(PAIR).await.start().await;
  let _table = world.serving(None).await;
  let key = format!("Bearer {GATEWAY_KEY}");

  let (status, _, body) = world
    .ask(
      "POST",
      "/v1/messages",
      &[("authorization", &key), ("x-standin-busy", "line:2")],
      r#"{"model":"pair-0-1"}"#,
    )
    .await;

  assert_eq!(status, 200, "{body}");
  let asked: Vec<Value> = world
    .events("busy-asked")
    .into_iter()
    .filter(|one| one["key"] == "line")
    .map(|one| one["model"].clone())
    .collect();
  assert_eq!(
    asked,
    vec![json!("pair-0-1@alpha"); 3],
    "each time sent again it is named for the node it chose again"
  );

  let (status, _, _) = world
    .ask("GET", "/v1/models", &[("authorization", &key), ("x-standin-busy", "plain:1")], "")
    .await;

  assert_eq!(status, 429, "a request on no registration is handed its 429");
}

#[tokio::test]
async fn the_table_is_written_private_beside_its_hooks_and_the_keys_reach_the_child_alone() {
  let world = World::new(PAIR).await;
  private(&world.folder().join("config-0000000000000000.yaml"), "left over", 0o600);
  let world = world.start().await;
  let table = world.serving(None).await;

  assert!(!world.folder().join("config-0000000000000000.yaml").exists());
  let written = world.folder().join(format!("config-{table}.yaml"));
  assert_eq!(std::fs::metadata(&written).unwrap().permissions().mode() & 0o777, 0o600);
  assert_eq!(world.table_names(&table), ["pair-0-1", "pair-0-1@alpha", "pair-0-1", "pair-0-1@bravo"]);
  let config: Value = serde_json::from_str(&std::fs::read_to_string(&written).unwrap()).unwrap();
  assert_eq!(
    config["model_list"][0]["litellm_params"]["api_key"],
    "os.environ/BMO_KEY_ALPHA_LLM_TOKEN"
  );
  for hook in ["thinking.py", "sampling.py", "reminders.py", "long_tools.py", "roles.py", "costs.py"] {
    assert!(world.folder().join(hook).exists(), "{hook} was not copied beside the table");
  }

  // A start the launcher gave up, its port taken by another process of a suite running beside it, is
  // started again; every start but the serving child's is one the launcher says it gave up.
  let started = world.events("started");
  let given_up = world.starts_given_up();
  assert!(
    started.iter().all(|entry| entry["table"] == table.as_str()) && started.len() == 1 + given_up,
    "{} children started for {given_up} starts given up; the gateway said {}; the children wrote {:?}",
    started.len(),
    world.said(),
    world.children()
  );
  let child = started.last().unwrap();
  let port = world.status().unwrap();
  assert_eq!(port["starting"], Value::Null);
  assert_eq!(port["draining"], 0);
  assert_eq!(
    std::fs::metadata(world.folder().join("status.json")).unwrap().permissions().mode() & 0o777,
    0o600
  );
  let args: Vec<&str> = child["args"].as_array().unwrap().iter().map(|arg| arg.as_str().unwrap()).collect();
  assert_eq!(args[..2], ["--config", written.to_str().unwrap()]);
  assert_eq!(args[2..4], ["--host", "127.0.0.1"]);
  assert_eq!(args[6..], ["--num_workers", "1"]);
  assert_eq!(child["cwd"], world.folder().to_str().unwrap());
  assert_eq!(child["env"]["LLM_GATEWAY_KEY"], GATEWAY_KEY);
  assert_eq!(child["env"]["BMO_KEY_ALPHA_LLM_TOKEN"], "alpha-key");
  assert_eq!(child["env"]["LLM_GATEWAY_FRONT"], format!("http://127.0.0.1:{}", world.port));
  assert_eq!(
    child["env"]["AIOHTTP_CONNECTOR_LIMIT"],
    policy::gateway::GATEWAY.upstream_connections.to_string()
  );
  assert_eq!(
    child["env"]["AIOHTTP_CONNECTOR_LIMIT_PER_HOST"],
    policy::gateway::GATEWAY.upstream_connections_per_host.to_string()
  );
  assert_eq!(
    child["env"]["AIOHTTP_KEEPALIVE_TIMEOUT"],
    policy::gateway::GATEWAY.upstream_keepalive_seconds.to_string()
  );
  for kept in ["BMO_DATA_DIR", "BMO_ARCHIVE_URL", "LLM_GATEWAY_REFRESH_MS"] {
    assert!(child["env"].get(kept).is_none(), "the child was handed {kept}");
  }

  // Readings that change nothing start nothing.
  let read = Instant::now();
  while read.elapsed() < Duration::from_secs(1) {
    tokio::time::sleep(Duration::from_millis(100)).await;
  }
  assert_eq!(world.events("started").len(), started.len());
}

#[tokio::test]
async fn the_gateway_raises_its_soft_open_file_limit_before_it_starts_its_child() {
  let world = World::new(PAIR).await.with_soft_open_file_limit(1024).start().await;
  let table = world.serving(None).await;
  let started = world.events("started");
  let child = started
    .iter()
    .find(|entry| entry["table"] == table.as_str())
    .expect("the child serving the table wrote down how it was started");
  let limits = child["limits"].as_str().expect("the child wrote down its limits");
  let line = limits
    .lines()
    .find(|line| line.starts_with("Max open files"))
    .expect("the child's limits name its open-file limit");
  let fields: Vec<&str> = line.split_whitespace().collect();
  let number =
    |field: &str| -> u64 { if field == "unlimited" { u64::MAX } else { field.parse().unwrap() } };
  let soft = number(fields[3]);
  let hard = number(fields[4]);

  assert_eq!(soft, hard, "the child's soft open-file limit was not raised to its hard limit: {line}");
  if hard > 1024 {
    assert!(soft > 1024, "the child's soft open-file limit stays at or below 1024: {line}");
  }
}

#[tokio::test]
async fn a_launcher_left_running_serves_the_hooks_of_the_tree_its_link_is_moved_to() {
  let world = World::new(PAIR).await;
  world.lay_tree("first", "# the first tree's");
  world.lay_tree("second", "# the second tree's");
  let world = world.started_through_the_link_at("first").start().await;
  let first = world.serving(None).await;
  let laid = |world: &World| std::fs::read_to_string(world.folder().join("roles.py")).unwrap();
  assert!(laid(&world).ends_with("# the first tree's\n"));

  world.point_live_at("second");

  let second = world.serving(Some(&first)).await;
  assert_ne!(second, first, "the moved link's hooks are a new table");
  assert!(laid(&world).ends_with("# the second tree's\n"));
}

#[tokio::test]
async fn a_new_table_takes_over_and_the_old_child_is_stopped_only_once_its_request_ends() {
  let world = World::new(PAIR).await.start().await;
  let first = world.serving(None).await;

  let held = world.open("GET", "/held", &[], "").await;
  let mut held = held.into_body();
  let part = held.frame().await.unwrap().unwrap().into_data().unwrap();
  assert_eq!(part, format!("{first}-first;").as_bytes());

  world.write(SINGLE).await;
  let second = world.serving(Some(&first)).await;
  assert_eq!(world.answered_by().await, second);
  assert!(world.events("stopped").is_empty(), "the old child was stopped while it held a request");
  assert_eq!(world.status().unwrap()["draining"], 1);

  std::fs::write(world.root().join(format!("release-{first}")), "").unwrap();
  let mut rest = Vec::new();
  while let Some(frame) = held.frame().await {
    if let Ok(data) = frame.unwrap().into_data() {
      rest.extend_from_slice(&data);
    }
  }
  assert_eq!(rest, format!("{first}-second").as_bytes());
  until("the old child to be stopped", || {
    world.events("stopped").iter().any(|entry| entry["table"] == first.as_str())
  })
  .await;
  until("nothing to be draining", || {
    world.status().is_some_and(|status| status["draining"] == 0)
  })
  .await;
  assert!(!world.events("stopped").iter().any(|entry| entry["table"] == second.as_str()));
  assert!(!world.folder().join(format!("config-{first}.yaml")).exists());
}

#[tokio::test]
async fn a_key_given_again_is_a_new_child_on_it() {
  let world = World::new(PAIR).await.start().await;
  let first = world.serving(None).await;

  private(&world.root().join("data/env/alpha-llm.token"), "alpha-key-given-again\n", 0o600);
  let second = world.serving(Some(&first)).await;

  let started = world.events("started");
  let child = started.iter().find(|entry| entry["table"] == second.as_str()).unwrap();
  assert_eq!(child["env"]["BMO_KEY_ALPHA_LLM_TOKEN"], "alpha-key-given-again");
  assert_eq!(world.answered_by().await, second);
  // The old child held nothing, so it is stopped at once.
  until("the old child to be stopped", || {
    world.events("stopped").iter().any(|entry| entry["table"] == first.as_str())
  })
  .await;
}

#[tokio::test]
async fn a_request_without_the_gateways_key_is_refused_401_at_the_front() {
  let world = World::over(Scratch::blank().await, "").await.start().await;

  // Before any table stands the key is still asked for first.
  assert_refused(read_whole(world.open_bare("GET", "/v1/models", &[], "").await).await);

  store::migration::up(world.store.db()).await.unwrap();
  world.write(PAIR).await;
  let table = world.serving_holding("pair-0-1").await;

  let wrong = format!("Bearer {GATEWAY_KEY}-wrong");
  let basic = format!("Basic {GATEWAY_KEY}");
  let refusals: [&[(&str, &str)]; 5] = [
    &[],
    &[("authorization", &wrong)],
    &[("authorization", "Bearer ")],
    &[("authorization", &basic)],
    &[("x-api-key", GATEWAY_KEY)],
  ];
  for headers in refusals {
    for path in ["/v1/models", "/v1/chat/completions", "/v1/messages", "/health/liveliness", "/held"] {
      assert_refused(read_whole(world.open_bare("POST", path, headers, "{}").await).await);
    }
  }
  // Nothing refused reached the child.
  assert!(world.events("holding").is_empty());

  let keyed = format!("bearer {GATEWAY_KEY}");
  let (status, headers, body) = read_whole(
    world
      .open_bare("POST", "/v1/chat/completions", &[("authorization", &keyed)], "{}")
      .await,
  )
  .await;
  assert_eq!(status, 200, "{body}");
  assert_eq!(headers["x-standin"], table.as_str());
  let asked: Value = serde_json::from_str(&body).unwrap();
  assert_eq!(asked["path"], "/v1/chat/completions");
  assert_eq!(asked["headers"]["authorization"], keyed);
}

#[tokio::test]
async fn a_table_whose_child_does_not_start_leaves_the_one_serving() {
  let world = World::new(PAIR).await.start().await;
  let first = world.serving(None).await;

  std::fs::write(world.root().join("fail-start"), "").unwrap();
  world.write(SINGLE).await;
  until("the new child to fail", || !world.events("failed").is_empty()).await;
  until("the gateway to say so", || world.said().contains("did not start")).await;

  assert_eq!(world.answered_by().await, first);
  let status = world.status().unwrap();
  assert_eq!(status["serving"], first.as_str());
  assert!(world.events("stopped").is_empty());
}

#[tokio::test]
async fn a_child_that_fails_is_answered_502() {
  let world = World::new(PAIR).await.start().await;
  world.serving(None).await;

  let (status, _, _) = world.ask("GET", "/die", &[], "").await;
  assert_eq!(status, 502);
  let (status, _, body) = world.ask("GET", "/v1/models", &[], "").await;
  assert_eq!(status, 502);
  assert!(body.starts_with("the gateway could not reach its table"), "{body}");
}

#[tokio::test]
async fn a_stopped_gateway_stops_its_children_and_takes_its_status_away() {
  let mut world = World::new(PAIR).await.start().await;
  let table = world.serving(None).await;

  world.terminate();
  let gateway = world.gateway.as_mut().unwrap();
  let bound = Instant::now() + Duration::from_secs(20);
  let ended = loop {
    if let Some(ended) = gateway.try_wait().unwrap() {
      break ended;
    }
    assert!(Instant::now() < bound, "the gateway did not end on SIGTERM");
    tokio::time::sleep(Duration::from_millis(20)).await;
  };
  assert_eq!(ended.code(), Some(0));
  assert!(world.events("stopped").iter().any(|entry| entry["table"] == table.as_str()));
  assert!(!world.folder().join("status.json").exists());
  assert!(!world.folder().join(format!("config-{table}.yaml")).exists());
}

#[tokio::test]
async fn a_child_that_refuses_to_end_is_killed_after_the_stop_span() {
  let mut world = World::new(PAIR).await.killing_a_child_after(300).start().await;
  let table = world.serving(None).await;

  // The stand-in holds out on SIGTERM from now on, as LiteLLM's own shutdown can hang.
  std::fs::write(world.root().join("stubborn"), "").unwrap();

  world.terminate();
  let gateway = world.gateway.as_mut().unwrap();
  let bound = Instant::now() + Duration::from_secs(20);
  let ended = loop {
    if let Some(ended) = gateway.try_wait().unwrap() {
      break ended;
    }
    assert!(Instant::now() < bound, "the gateway did not end once its child was killed");
    tokio::time::sleep(Duration::from_millis(20)).await;
  };
  assert_eq!(ended.code(), Some(0));
  assert!(world.events("refused").iter().any(|entry| entry["table"] == table.as_str()));
  assert!(world.events("stopped").is_empty(), "the child ended itself, so nothing was killed");
  assert!(world.said().contains("so it was killed"), "{}", world.said());
  assert!(!world.folder().join("status.json").exists());
  assert!(!world.folder().join(format!("config-{table}.yaml")).exists());
}

#[tokio::test]
async fn a_stopped_gateway_takes_no_new_request_and_lets_the_one_in_hand_end_before_it_ends() {
  let mut world = World::new(PAIR).await.start().await;
  let table = world.serving(None).await;
  let held = world.open("GET", "/held", &[], "").await;
  let mut held = held.into_body();
  let part = held.frame().await.unwrap().unwrap().into_data().unwrap();

  assert_eq!(part, format!("{table}-first;").as_bytes());

  world.terminate();

  // The front takes no new connection from the stop on, and the gateway stands while its request is in hand.
  let port = world.port;
  let bound = Instant::now() + Duration::from_secs(20);

  while TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
    assert!(Instant::now() < bound, "the gateway took connections after its stop");
    tokio::time::sleep(Duration::from_millis(20)).await;
  }

  assert!(
    world.gateway.as_mut().unwrap().try_wait().unwrap().is_none(),
    "the gateway ended with a request in hand"
  );
  assert!(world.events("stopped").is_empty(), "the child was stopped while it held a request");

  std::fs::write(world.root().join(format!("release-{table}")), "").unwrap();

  let mut rest = Vec::new();

  while let Some(frame) = held.frame().await {
    if let Ok(data) = frame.unwrap().into_data() {
      rest.extend_from_slice(&data);
    }
  }

  assert_eq!(rest, format!("{table}-second").as_bytes(), "the request in hand ended whole");

  let gateway = world.gateway.as_mut().unwrap();
  let bound = Instant::now() + Duration::from_secs(20);
  let ended = loop {
    if let Some(ended) = gateway.try_wait().unwrap() {
      break ended;
    }
    assert!(Instant::now() < bound, "the gateway did not end once its request had");
    tokio::time::sleep(Duration::from_millis(20)).await;
  };

  assert_eq!(ended.code(), Some(0));
  assert!(world.events("stopped").iter().any(|entry| entry["table"] == table.as_str()));
}

// A stop gives a request that is still waiting for its response headers the drain span and then lets it go,
// so no one request can hold a restart open while the next launcher waits to start.
#[tokio::test]
async fn a_stopped_gateway_lets_go_of_a_request_still_waiting_for_headers_at_the_drain_s_end() {
  let mut world = World::new(PAIR).await.draining_after(500).start().await;
  let table = world.serving(None).await;
  let port = world.port;
  let mut waiting = tokio::spawn(async move {
    try_open(
      port,
      "POST",
      "/v1/messages",
      &[("x-standin-before-headers", "1")],
      r#"{"model":"pair-0-1"}"#,
    )
    .await
  });

  until("the child to hold the request before its headers", || {
    world.events("before-headers").iter().any(|entry| entry["table"] == table.as_str())
  })
  .await;
  assert!(
    tokio::time::timeout(Duration::from_millis(100), &mut waiting).await.is_err(),
    "the request waiting for headers was answered before the stop"
  );

  let stopping = Instant::now();
  world.terminate();

  // Before the drain bound the gateway is still serving the request in hand.
  tokio::time::sleep(Duration::from_millis(150)).await;
  assert!(
    world.gateway.as_mut().unwrap().try_wait().unwrap().is_none(),
    "the gateway ended within the drain span"
  );

  let gateway = world.gateway.as_mut().unwrap();
  let bound = Instant::now() + Duration::from_secs(20);
  let ended = loop {
    if let Some(ended) = gateway.try_wait().unwrap() {
      break ended;
    }
    assert!(Instant::now() < bound, "the gateway did not end once the drain bound passed");
    tokio::time::sleep(Duration::from_millis(20)).await;
  };
  assert_eq!(ended.code(), Some(0));
  assert!(
    stopping.elapsed() >= Duration::from_millis(500),
    "the gateway ended before its drain span passed"
  );

  match waiting.await.unwrap() {
    Err(_) => {}
    Ok(answer) => {
      panic!("the request still waiting for headers was answered: {}", answer.status());
    }
  }

  assert!(
    world.said().contains("still in hand at the drain's end are let go of"),
    "{}",
    world.said()
  );
  assert!(world.events("stopped").iter().any(|entry| entry["table"] == table.as_str()));
  assert!(!world.folder().join("status.json").exists());
  assert!(!world.folder().join(format!("config-{table}.yaml")).exists());
}
