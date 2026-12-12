//! GitHub's delivery of a pull request event (docs/pull-request-reviews.md, 「The delivery」): signed by the webhook
//! secret, then judged by the relation of `service:github` on the route, which agency's declaration gives; refused 403
//! without it and 503 where the account service does not answer.

use std::collections::BTreeMap;
use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::designed::declare;
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::net::TcpListener;

use crate::support::grounds::ground_with;
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

const TOKEN: &str = "secret";
const WEBHOOK: &str = "webhook-secret";
const BODY: &str = r#"{"zen":"one line"}"#;

struct Stood {
  port: u16,
  account: Stub,
}

impl Stood {
  // A delivery as the console hands it on, signed with `secret`.
  async fn deliver(&self, secret: &str) -> (u16, Value) {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();

    mac.update(BODY.as_bytes());

    let answer = reqwest::Client::new()
      .post(format!("http://127.0.0.1:{}/github/deliveries", self.port))
      .bearer_auth(TOKEN)
      .header("content-type", "application/json")
      .header("x-github-event", "ping")
      .header("x-hub-signature-256", format!("sha256={}", hex::encode(mac.finalize().into_bytes())))
      .body(BODY)
      .send()
      .await
      .unwrap();

    (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
  }
}

// A front whose deployment names the webhook secret and the account service stand-in, agency's relations declared to it
// where `declared`.
async fn standing(scratch: &Scratch, home: &std::path::Path, declared: bool) -> Stood {
  let vars = BTreeMap::from([("BMO_GITHUB_WEBHOOK_SECRET".to_owned(), WEBHOOK.to_owned())]);
  let data = home.join("data");
  let account = Stub::on(scratch.db(), &data).await;
  let ground = Arc::new(ground_with(scratch.db().clone(), home, &vars));

  if declared {
    declare(&agency_server::apps::service(&ground), &data).await;
  }

  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  Stood { port, account }
}

#[tokio::test]
async fn a_signed_delivery_is_refused_403_where_service_github_holds_no_relation() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let stood = standing(&scratch, home.path(), false).await;
  let (status, body) = stood.deliver(WEBHOOK).await;

  assert_eq!((status, body["code"].as_str()), (403, Some("forbidden")), "{body}");
}

#[tokio::test]
async fn a_signed_delivery_is_taken_where_the_declaration_gives_service_github_the_route() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let stood = standing(&scratch, home.path(), true).await;

  assert_eq!(stood.deliver(WEBHOOK).await, (202, json!({ "taken": true })));
  assert_eq!(stood.deliver("another secret").await.0, 401);
}

#[tokio::test]
async fn a_signed_delivery_is_refused_503_where_the_account_service_does_not_answer() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let stood = standing(&scratch, home.path(), true).await;

  stood.account.answering(false);

  let (status, body) = stood.deliver(WEBHOOK).await;

  assert_eq!((status, body["code"].as_str()), (503, Some("access-unchecked")), "{body}");
}
