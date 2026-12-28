//! An engine's health: its answer read field by field, and the addresses asked in order.

use std::time::{Duration, Instant};

use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use harness_machine::engine_health::*;
use serde_json::json;

#[test]
fn an_answer_is_read_field_by_field_and_a_wrong_shape_is_none() {
  assert_eq!(
    read_health(
      &json!({ "context": 4096, "model": "rvn.gguf", "in_hand": 0, "aside": { "reason": "training", "until": 99 } })
    ),
    Some(EngineHealth {
      context: Some(4096),
      model: Some("rvn.gguf".into()),
      in_hand: Some(0),
      aside: Some(Aside {
        reason: "training".into(),
        until: json!(99)
      }),
      listed_only: false,
    })
  );
  assert_eq!(
    read_health(&json!({ "context": 0, "model": "", "in_hand": -1, "aside": { "reason": 3 } })),
    Some(EngineHealth {
      context: None,
      model: None,
      in_hand: None,
      aside: None,
      listed_only: false,
    })
  );
  assert_eq!(read_health(&json!("ok")), None);
}

// A stand-in engine on the loopback that answers its health only to the key it was given.
async fn engine(key: &'static str) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let at = listener.local_addr().unwrap();
  let app = Router::new().route(
    "/health",
    get(move |headers: HeaderMap| async move {
      let given = headers.get("authorization").and_then(|value| value.to_str().ok()).unwrap_or_default();

      if given == format!("Bearer {key}") {
        axum::Json(json!({ "model": "rvn.gguf", "context": 8192 })).into_response()
      } else {
        StatusCode::UNAUTHORIZED.into_response()
      }
    }),
  );

  tokio::spawn(async move { axum::serve(listener, app).await });

  format!("http://{at}/v1/chat/completions")
}

#[tokio::test]
async fn the_first_address_with_a_key_that_answers_gives_the_health() {
  let root = tempfile::tempdir().unwrap();
  let url = engine("k-right").await;

  std::fs::create_dir_all(root.path().join("env")).unwrap();
  std::fs::write(root.path().join("env/wrong.key"), "k-wrong\n").unwrap();
  std::fs::write(root.path().join("env/right.key"), "k-right\n").unwrap();

  let addresses = |files: &[Option<&str>]| -> Vec<Address> {
    files
      .iter()
      .map(|file| Address {
        url: url.clone(),
        key_file: file.map(str::to_owned),
        reach_port: None,
      })
      .collect()
  };

  assert_eq!(
    health(
      root.path(),
      &addresses(&[None, Some("missing.key"), Some("wrong.key"), Some("right.key")])
    )
    .await
    .and_then(|health| health.model),
    Some("rvn.gguf".into())
  );
  assert_eq!(health(root.path(), &addresses(&[None, Some("wrong.key")])).await, None);

  // An address that does not answer at all leaves the next to be asked.
  let unanswered = Address {
    url: "http://[::1]:9/v1/chat/completions".into(),
    key_file: Some("right.key".into()),
    reach_port: None,
  };

  assert!(
    health(root.path(), &[unanswered, addresses(&[Some("right.key")]).remove(0)])
      .await
      .is_some()
  );
}

// A stand-in server with no key: `/health` answers the status and body given, and its model list, where it has
// one, answers only at `/v1/models`.
async fn server(status: u16, body: &'static str, lists: bool) -> Address {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let at = listener.local_addr().unwrap();
  let status = StatusCode::from_u16(status).unwrap();
  let mut app = Router::new().route("/health", get(move || async move { (status, body) }));

  if lists {
    app = app.route("/v1/models", get(|| async { axum::Json(json!({ "data": [] })) }));
  }

  tokio::spawn(async move { axum::serve(listener, app).await });

  keyless(format!("http://{at}/v1/chat/completions"))
}

fn keyless(url: String) -> Address {
  Address {
    url,
    key_file: None,
    reach_port: None,
  }
}

async fn said_by(address: Address) -> Option<EngineHealth> {
  let root = tempfile::tempdir().unwrap();

  health(root.path(), &[address]).await
}

#[tokio::test]
async fn what_health_answers_decides_whether_the_model_list_is_asked() {
  let listed = Some(EngineHealth {
    listed_only: true,
    ..EngineHealth::default()
  });
  let detailed = Some(EngineHealth {
    model: Some("rvn.gguf".into()),
    ..EngineHealth::default()
  });

  assert_eq!(said_by(server(200, r#"{"model":"rvn.gguf"}"#, false).await).await, detailed);
  assert_eq!(said_by(server(200, "", false).await).await, Some(EngineHealth::default()));

  for (status, body) in [(404, ""), (405, ""), (200, "OK"), (200, "[]")] {
    assert_eq!(said_by(server(status, body, true).await).await, listed, "{status} {body:?}");
    assert_eq!(said_by(server(status, body, false).await).await, None, "{status} {body:?}, no list");
  }

  assert_eq!(said_by(server(503, "", true).await).await, None);
}

#[tokio::test]
async fn an_address_reached_through_a_pc_is_asked_at_its_port_and_not_its_own_address() {
  let through = server(200, "", false).await;
  let port = reqwest::Url::parse(&through.url).unwrap().port().unwrap();
  let own = server(503, "", false).await;
  let address = Address {
    reach_port: Some(i64::from(port)),
    ..own
  };

  assert_eq!(said_by(address).await, Some(EngineHealth::default()));
}

#[tokio::test]
async fn an_address_that_never_answers_leaves_the_next_one_asked() {
  let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let never = keyless(format!("http://{}/v1/chat/completions", silent.local_addr().unwrap()));
  let root = tempfile::tempdir().unwrap();
  let addresses = [never.clone(), never, server(200, "", false).await];
  let limit = Duration::from_millis(500);
  let asked = Instant::now();

  assert_eq!(health_within(root.path(), &addresses, limit).await, Some(EngineHealth::default()));
  // Two silent addresses asked one after the other would take two time limits.
  assert!(asked.elapsed() < limit * 2, "{:?}", asked.elapsed());
}
