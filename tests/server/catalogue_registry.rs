//! The registry adapters, each asked against a fake of its registry.

use std::collections::BTreeMap;

use agency_server::catalogue::Fault;
use agency_server::catalogue_registry::Registry;
use axum::Router;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::ground_with;
use crate::support::scratch::Scratch;

type Asked = Query<BTreeMap<String, String>>;

fn hit(slug: &str, version: Value) -> Value {
  json!({ "ownerHandle": "team", "slug": slug, "displayName": "Minutes", "summary": null, "latestVersion": version })
}

// The slug says which moderation and scan the fake answers.
async fn skill(Path(slug): Path<String>, Query(asked): Asked) -> axum::response::Response {
  if slug == "busy" {
    return (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "17")]).into_response();
  }

  let moderation = match slug.as_str() {
    "blocked" => json!({ "isMalwareBlocked": true, "summary": "Blocked: malware" }),
    "doubted" => json!({ "isSuspicious": true }),
    _ => Value::Null,
  };
  let owner = if slug == "another" { "someone" } else { asked["ownerHandle"].as_str() };

  axum::Json(json!({
    "owner": { "handle": owner },
    "latestVersion": { "version": "1.2.0+build.1" },
    "moderation": moderation,
  }))
  .into_response()
}

async fn version(Path((slug, version)): Path<(String, String)>) -> axum::Json<Value> {
  let security = match slug.as_str() {
    "bad" => json!({ "status": "malicious", "hasScanResult": true }),
    "unscanned" => json!({ "status": "clean", "hasScanResult": false }),
    _ => json!({ "status": "clean", "hasScanResult": true }),
  };

  axum::Json(json!({ "version": {
    "version": version,
    "files": [{ "path": "SKILL.md", "size": 5, "sha256": "abc" }],
    "security": security,
  }}))
}

async fn file(Query(asked): Asked) -> String {
  format!("{} of {} at {}", asked["path"], asked["ownerHandle"], asked["version"])
}

#[tokio::test]
async fn clawhub_is_searched_described_and_read_under_its_publisher() {
  let routes = Router::new()
    .route(
      "/api/v1/search",
      get(|| async { axum::Json(json!({ "results": [hit("minutes", Value::Null)] })) }),
    )
    .route(
      "/api/v1/skills",
      get(|| async {
        axum::Json(json!({
          "items": [hit("minutes", json!({ "version": "1.0.0" })), hit("../up", Value::Null)],
          "nextCursor": "more",
        }))
      }),
    )
    .route("/api/v1/skills/{slug}", get(skill))
    .route("/api/v1/skills/{slug}/versions/{version}", get(version))
    .route("/api/v1/skills/{slug}/file", get(file));
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let fake = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground_with(
    scratch.db().clone(),
    home.path(),
    &BTreeMap::from([("BMO_CATALOGUE_CLAWHUB_BASE".to_owned(), fake)]),
  );
  let hub = Registry::of("clawhub").unwrap();

  let found = hub.search(ground.vars(), "minutes", None).await.unwrap();

  assert_eq!(found.items[0].page, "https://clawhub.ai/team/skills/minutes");
  assert_eq!((found.items[0].version.as_deref(), found.next_cursor), (None, None));

  let listed = hub.search(ground.vars(), " ", None).await.unwrap();

  assert_eq!(listed.items.len(), 1, "a name no address could carry is left out");
  assert_eq!(listed.items[0].version.as_deref(), Some("1.0.0"));
  assert_eq!(listed.next_cursor.as_deref(), Some("more"));

  for (slug, state) in [
    ("minutes", "clean"),
    ("blocked", "malicious"),
    ("bad", "malicious"),
    ("doubted", "suspicious"),
    ("unscanned", "unscanned"),
  ] {
    let described = hub.describe(ground.vars(), "team", slug, None).await.unwrap();

    assert_eq!(described.verdict.state, state, "{slug}");
    assert_eq!(described.version, "1.2.0+build.1");
    assert_eq!(described.files[0].sha256, "abc");
  }

  let bytes = hub.file(ground.vars(), "team", "minutes", "1.0.0", "a b&c.md").await.unwrap();

  assert_eq!(bytes, b"a b&c.md of team at 1.0.0");

  assert!(matches!(
    hub.describe(ground.vars(), "team", "another", None).await,
    Err(Fault::NotFound(_))
  ));
  assert!(matches!(
    hub.describe(ground.vars(), "team", "busy", None).await,
    Err(Fault::RateLimited(why)) if why.ends_with("Retry-After: 17")
  ));

  for (publisher, slug, version) in
    [("team", "..", None), ("a/b", "minutes", None), ("team", "m", Some("1?x"))]
  {
    assert!(matches!(
      hub.describe(ground.vars(), publisher, slug, version).await,
      Err(Fault::BadRequest(_))
    ));
  }
}
