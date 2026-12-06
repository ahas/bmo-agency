//! A person's own usage sources (docs/usage-sources.md; docs/api.md, 「accounts, rest and usage」), through the
//! agency's own client: added, read in the one form with the key their secret holds, kept through a failed read,
//! changed and removed by that person alone; a person other than the administrator held to the internet's
//! addresses; and the form's rules.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use agency_server::usage_sources::meters_of;
use bmo_agency_client::{UsageSourceAsk, UsageSourceChange};
use serde_json::json;
use tokio::net::TcpListener;

use super::owned_accounts::{client, front, refused};
use crate::support::grounds::ground_on;
use crate::support::scratch::Scratch;

// The account service standing in for people's standing, named in the data root's env file: account 1 a platform
// administrator, every other a member.
async fn standing(home: &std::path::Path) {
  let app = axum::Router::new().route(
    "/users/{user}",
    axum::routing::get(|axum::extract::Path(user): axum::extract::Path<String>| async move {
      axum::Json(json!({ "id": user, "administrator": user == "1" }))
    }),
  );
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let env = home.join("data/env");

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  std::fs::create_dir_all(&env).unwrap();
  std::fs::write(env.join("web.env"), format!("WEB_ADDRESS={address}\nWEB_TOKEN=standing-token\n"))
    .unwrap();
}

// A source answering the form to the bearer `k-1` alone, and a 500 while `failing` stands.
async fn source(failing: Arc<AtomicBool>) -> String {
  let app = axum::Router::new().route(
    "/usage",
    axum::routing::get(move |headers: axum::http::HeaderMap| {
      let failing = failing.clone();

      async move {
        if failing.load(Ordering::SeqCst) {
          return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, axum::Json(json!({})));
        }

        if headers.get("authorization").and_then(|value| value.to_str().ok()) != Some("Bearer k-1") {
          return (axum::http::StatusCode::UNAUTHORIZED, axum::Json(json!({})));
        }

        (
          axum::http::StatusCode::OK,
          axum::Json(json!({ "meters": [
            { "name": "Daily", "used": 10, "limit": 50, "unit": "tokens", "resetsAt": "2026-12-08T07:00:00+09:00" },
            { "name": "Weekly", "used": 70 }
          ] })),
        )
      }
    }),
  );
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}/usage", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  address
}

fn ask(name: &str, url: &str, secret: Option<&str>) -> UsageSourceAsk {
  UsageSourceAsk {
    name: name.to_owned(),
    url: url.to_owned(),
    secret: secret.map(str::to_owned),
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_reads_their_own_source_and_no_one_else_finds_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  standing(home.path()).await;
  std::fs::write(home.path().join("data/env/usage-key"), "k-1\n").unwrap();
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('users_administrator', '1')
         ON CONFLICT ("key") DO UPDATE SET "value" = EXCLUDED."value""#,
      vec![],
    )
    .await;

  let failing = Arc::new(AtomicBool::new(false));
  let address = source(failing.clone()).await;
  let port = front(ground_on(scratch.db().clone(), home.path())).await;
  let reader = ground_on(scratch.db().clone(), home.path());
  let owner = client(port, Some(("1", "administrator")));
  let member = client(port, Some(("7", "member")));
  let platform = client(port, None);

  // A member may not name this machine; the platform keeps none; a name must be one.
  assert_eq!(
    refused(member.create_usage_source(&ask("Mine", &address, None)).await),
    (422, "private-address".to_owned())
  );
  assert_eq!(
    refused(platform.create_usage_source(&ask("Mine", &address, None)).await),
    (403, "forbidden".to_owned())
  );
  assert_eq!(
    refused(owner.create_usage_source(&ask(" ", &address, None)).await),
    (400, "bad-request".to_owned())
  );
  assert_eq!(
    refused(owner.create_usage_source(&ask("Mine", "ftp://example.com/usage", None)).await),
    (400, "bad-request".to_owned())
  );

  let added = owner.create_usage_source(&ask("Mine", &address, Some("usage-key"))).await.unwrap();

  assert_eq!(
    (added.name.as_str(), added.secret.as_deref(), added.enabled),
    ("Mine", Some("usage-key"), true)
  );

  agency_server::usage_sources::pass(&reader, Some(added.id)).await.unwrap();

  let read = owner.list_usage_sources().await.unwrap().items;
  let daily = &read[0].meters[0];

  assert_eq!(read.len(), 1);
  assert_eq!(read[0].failure, None);
  assert_eq!(
    (
      daily.name.as_str(),
      daily.used,
      daily.limit,
      daily.remaining,
      daily.unit.as_deref(),
      daily.resets_at
    ),
    ("Daily", 10.0, Some(50.0), Some(40.0), Some("tokens"), Some(1_796_680_800))
  );
  assert_eq!((read[0].meters[1].limit, read[0].meters[1].remaining), (None, None));

  // A failed read keeps the last reading and says why beside it.
  failing.store(true, Ordering::SeqCst);
  agency_server::usage_sources::pass(&reader, Some(added.id)).await.unwrap();

  let kept = &owner.list_usage_sources().await.unwrap().items[0];

  assert_eq!(kept.meters.len(), 2);
  assert_eq!(kept.failure.as_deref(), Some("the address answered 500"));

  // Another person sees none of it and reaches none of it.
  assert!(member.list_usage_sources().await.unwrap().items.is_empty());
  assert_eq!(
    refused(
      member
        .change_usage_source(
          added.id,
          &UsageSourceChange {
            enabled: Some(false),
            ..Default::default()
          }
        )
        .await
    ),
    (404, "unknown-source".to_owned())
  );
  assert_eq!(refused(member.delete_usage_source(added.id).await), (404, "unknown-source".to_owned()));

  // A key taken away drops the reading; the read then goes without it and is refused.
  failing.store(false, Ordering::SeqCst);

  let changed = owner
    .change_usage_source(
      added.id,
      &UsageSourceChange {
        secret: Some(String::new()),
        ..Default::default()
      },
    )
    .await
    .unwrap();

  assert_eq!((changed.secret, changed.meters.len()), (None, 0));
  agency_server::usage_sources::pass(&reader, Some(added.id)).await.unwrap();
  assert_eq!(
    owner.list_usage_sources().await.unwrap().items[0].failure.as_deref(),
    Some("the address answered 401")
  );

  owner.delete_usage_source(added.id).await.unwrap();
  assert!(owner.list_usage_sources().await.unwrap().items.is_empty());
}

#[test]
fn the_form_is_held_to_its_rules() {
  let meters =
    meters_of(br#"{"meters":[{"name":"A","used":60,"limit":50,"resetsAt":1700000000,"extra":1}]}"#)
      .unwrap();

  assert_eq!((meters[0].remaining, meters[0].resets_at), (Some(0.0), Some(1_700_000_000)));
  assert!(meters_of(br#"{"meters":[]}"#).is_err());
  assert!(meters_of(br#"{"meters":[{"name":"A","used":-1}]}"#).is_err());
  assert!(meters_of(br#"{"meters":[{"name":"","used":1}]}"#).is_err());
  assert!(meters_of(br#"{"meters":[{"name":"A","used":1,"resetsAt":"tomorrow"}]}"#).is_err());
  assert!(meters_of(b"not json").is_err());
}
