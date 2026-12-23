//! A silent stream cut at the stall span.

use super::*;

// The span a stall test's gateway is given.
const STALL_MS: u64 = 600;

// A streamed chat request to the stand-in: `count` events `gap` milliseconds apart, the stream ended or held.
async fn stream_of(world: &World, stream: &str, count: u32, gap: u64) -> hyper::Response<Incoming> {
  let (count, gap) = (count.to_string(), gap.to_string());
  world
    .open(
      "POST",
      "/v1/chat/completions",
      &[
        ("content-type", "application/json"),
        ("x-standin-stream", stream),
        ("x-standin-count", &count),
        ("x-standin-gap", &gap),
      ],
      r#"{"model":"pair-0-1","stream":true}"#,
    )
    .await
}

#[tokio::test]
async fn the_stall_span_is_read_from_the_policy() {
  let world = World::new(PAIR).await.start().await;
  let span = policy::gateway::GATEWAY.stall_seconds * 1000;
  assert!(
    world
      .said()
      .contains(&format!("llm-gateway: a streamed answer silent for {span}ms is cut")),
    "{}",
    world.said()
  );
}

#[tokio::test]
async fn a_stream_that_keeps_sending_is_relayed_whole_however_long_it_takes() {
  let world = World::new(PAIR).await.stalling_after(STALL_MS).start().await;
  world.serving(None).await;

  // Six events half a span apart: the stream outlasts the span many times and is never silent for it.
  let started = Instant::now();
  let (status, headers, body) = read_whole(stream_of(&world, "whole", 6, STALL_MS / 2).await).await;
  assert_eq!(status, 200);
  assert!(started.elapsed() > Duration::from_millis(STALL_MS * 2));
  assert!(headers["content-type"].to_str().unwrap().starts_with("text/event-stream"));
  assert_eq!(body, (0..6).map(|at| format!("data: {at}\n\n")).collect::<String>());
  assert!(cut_lines(&world).is_empty(), "{}", world.said());
}

#[tokio::test]
async fn a_stream_silent_for_the_span_is_cut_and_its_child_let_go() {
  let world = World::new(PAIR).await.stalling_after(STALL_MS).start().await;
  let table = world.serving(None).await;

  let answer = stream_of(&world, "stall", 1, 0).await;
  assert_eq!(answer.status(), 200);
  let mut body = answer.into_body();
  let first = body.frame().await.unwrap().unwrap().into_data().unwrap();
  assert_eq!(first, "data: 0\n\n".as_bytes());

  // The caller's stream ends with an error, as a broken connection does.
  let cut = tokio::time::timeout(Duration::from_secs(10), async {
    loop {
      match body.frame().await {
        Some(Ok(_)) => continue,
        Some(Err(_)) => return true,
        None => return false,
      }
    }
  })
  .await
  .expect("the stalled stream was never cut");
  assert!(cut, "the stalled stream ended as if whole");

  until("the child to see its caller go", || {
    world.events("cancelled").iter().any(|entry| entry["stream"] == "stall")
  })
  .await;
  let lines = cut_lines(&world);
  assert_eq!(lines.len(), 1, "{}", world.said());
  assert!(lines[0].contains("model pair-0-1"), "{}", lines[0]);
  assert!(lines[0].contains(&format!("table {table}")), "{}", lines[0]);
  assert!(lines[0].contains("sent no byte for 0.6s"), "{}", lines[0]);

  // The request is no longer in hand: a new table stops the old child at once.
  world.write(SINGLE).await;
  world.serving(Some(&table)).await;
  until("the old child to be stopped", || {
    world.events("stopped").iter().any(|entry| entry["table"] == table.as_str())
  })
  .await;
}

#[tokio::test]
async fn an_answer_of_headers_alone_is_cut_by_the_same_span() {
  let world = World::new(PAIR).await.with_silent_child().stalling_after(STALL_MS).start().await;
  world.serving(None).await;

  let answer = stream_of(&world, "silent", 0, 0).await;
  assert_eq!(answer.status(), 200);
  assert_eq!(answer.headers()["content-type"], "text/event-stream");
  let read = tokio::time::timeout(Duration::from_secs(10), answer.into_body().collect())
    .await
    .expect("the silent stream was never cut");
  assert!(read.is_err(), "the silent stream ended as if whole");
  until("the child to see its caller go", || !world.events("cancelled").is_empty()).await;
  assert_eq!(cut_lines(&world).len(), 1, "{}", world.said());
}

#[tokio::test]
async fn an_answer_not_streamed_keeps_no_clock() {
  let world = World::new(PAIR).await.stalling_after(STALL_MS).start().await;
  let table = world.serving(None).await;

  let held = world.open("GET", "/held", &[], "").await;
  let mut held = held.into_body();
  let part = held.frame().await.unwrap().unwrap().into_data().unwrap();
  assert_eq!(part, format!("{table}-first;").as_bytes());
  tokio::time::sleep(Duration::from_millis(STALL_MS * 3)).await;

  std::fs::write(world.root().join(format!("release-{table}")), "").unwrap();
  let rest = held.collect().await.expect("the held answer is carried whole").to_bytes();
  assert_eq!(rest, format!("{table}-second").as_bytes());
  assert!(cut_lines(&world).is_empty(), "{}", world.said());
}
