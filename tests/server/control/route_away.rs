//! A front sending some routes away (docs/api.md, 「The control port」): a request none of its routes matches
//! reaches the other front as it came, before its bearer is judged, and that front's answer comes back; a front
//! narrowed to a module's routes answers those alone; the program sends them where `AGENCY_JOB_ROUTES` says.

use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::places::Ground;
use axum::Router;
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json};
use reqwest::Url;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::seeded;
use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";
const HEALTH: &str = "agency_server::control::health";

// A front on the other side, answering each request with what reached it, under a status of its own.
async fn stub() -> String {
  let echo = |request: Request| async move {
    let (parts, body) = request.into_parts();
    let header =
      |name: &str| parts.headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_owned);
    let body = axum::body::to_bytes(body, 1_048_576).await.unwrap();
    let said = json!({
      "method": parts.method.as_str(),
      "uri": parts.uri.to_string(),
      "authorization": header("authorization"),
      "ownerKey": header("owner-key"),
      "host": header("host"),
      "body": String::from_utf8_lossy(&body),
    });

    (StatusCode::IM_A_TEAPOT, [("x-stub", "answered")], Json(said)).into_response()
  };

  served(Router::new().fallback(echo)).await
}

async fn served(app: Router) -> String {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  address
}

async fn get(base: &str, path: &str) -> reqwest::Response {
  reqwest::Client::new()
    .get(format!("{base}{path}"))
    .bearer_auth(TOKEN)
    .send()
    .await
    .unwrap()
}

#[tokio::test]
async fn a_request_no_route_matches_is_sent_on_as_it_came_and_its_answer_comes_back() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground: Arc<Ground> = Arc::new(seeded(scratch.db(), home.path()).await);
  let other = stub().await;
  let front = Front::new(TOKEN.to_owned(), ground.clone())
    .unwrap()
    .sending_away(None, Url::parse(&other).unwrap())
    .unwrap();
  let base = served(router(Arc::new(front))).await;
  let answer = reqwest::Client::new()
    .post(format!("{base}/elsewhere/a%2Fb?a=1&b=%20x"))
    .header(header::AUTHORIZATION, "Bearer a-token-agency-does-not-know")
    .header("owner-key", "7")
    .body("the body as sent")
    .send()
    .await
    .unwrap();

  assert_eq!(answer.status(), 418);
  assert_eq!(answer.headers()["x-stub"], "answered");
  assert_eq!(
    answer.json::<Value>().await.unwrap(),
    json!({
      "method": "POST",
      "uri": "/elsewhere/a%2Fb?a=1&b=%20x",
      "authorization": "Bearer a-token-agency-does-not-know",
      "ownerKey": "7",
      "host": other.trim_start_matches("http://"),
      "body": "the body as sent",
    })
  );

  assert_eq!(get(&base, "/health").await.status(), 200);

  ground.drain.begin();

  let refused = get(&base, "/elsewhere").await;

  assert_eq!(refused.status(), 503);
  assert_eq!(refused.json::<Value>().await.unwrap()["code"], "stopping");
}

#[tokio::test]
async fn the_routes_sent_away_are_the_other_fronts_and_a_narrowed_front_answers_them_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground: Arc<Ground> = Arc::new(seeded(scratch.db(), home.path()).await);
  let whole = Front::new(TOKEN.to_owned(), ground.clone()).unwrap();
  let narrowed = served(router(Arc::new(whole.narrowed(HEALTH).unwrap()))).await;

  assert_eq!(get(&narrowed, "/health").await.status(), 200);
  assert_eq!(get(&narrowed, "/supervisors").await.status(), 404);

  let front = whole.sending_away(Some(HEALTH), Url::parse(&stub().await).unwrap()).unwrap();
  let base = served(router(Arc::new(front))).await;

  assert_eq!(get(&base, "/health").await.status(), 418);
  assert_eq!(get(&base, "/supervisors").await.status(), 200);
}

#[tokio::test]
async fn a_route_sent_to_a_front_that_does_not_answer_is_refused_503() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground: Arc<Ground> = Arc::new(seeded(scratch.db(), home.path()).await);
  let gone = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let to = Url::parse(&format!("http://{}", gone.local_addr().unwrap())).unwrap();

  drop(gone);

  let front = Front::new(TOKEN.to_owned(), ground).unwrap().sending_away(None, to).unwrap();
  let base = served(router(Arc::new(front))).await;
  let refused = get(&base, "/elsewhere").await;

  assert_eq!(refused.status(), 503);
  assert_eq!(refused.json::<Value>().await.unwrap()["code"], "job-pipeline-unanswered");
}

#[tokio::test]
async fn the_program_sends_the_routes_to_the_address_it_is_told() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let other = stub().await;
  let server = standing::stand_server_with(
    home.path(),
    &data,
    &scratch.address(),
    TOKEN,
    &[("AGENCY_JOB_ROUTES", &other)],
  );
  let forwarded = format!("agency: the jobs' routes are forwarded to {other}");

  assert!(server.said.contains(&forwarded), "{:?}", server.said);
  assert_eq!(get(&format!("http://127.0.0.1:{}", server.port), "/elsewhere").await.status(), 418);
}
