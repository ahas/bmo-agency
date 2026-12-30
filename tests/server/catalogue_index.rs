//! The public plugin lists, read off a fake host of list files and searched.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::{Arc, Mutex};

use agency_server::catalogue_index::{self, Search};
use agency_server::places::Ground;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use bmo_agency_client::{CataloguePublicPage, CataloguePublicPlugin};
use flate2::Compression;
use flate2::write::GzEncoder;
use sea_orm::ConnectionTrait;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;

use crate::support::grounds::ground_with;
use crate::support::scratch::Scratch;

// Each list's file by its host; a host with none answers a fault.
type Files = Arc<Mutex<BTreeMap<String, String>>>;

const FIRST: &str = "https://first.test/index.json";
const SECOND: &str = "https://second.test/index.json";

async fn file(State(files): State<Files>, Path(host): Path<String>, asked: HeaderMap) -> Response {
  let Some(body) = files.lock().unwrap().get(&host).cloned() else {
    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
  };
  let etag = format!("\"{}\"", body.len());

  if asked
    .get(header::IF_NONE_MATCH)
    .is_some_and(|held| held.to_str().is_ok_and(|held| held == etag))
  {
    return StatusCode::NOT_MODIFIED.into_response();
  }

  // As GitHub Pages answers a reader that takes gzip.
  assert_eq!(asked.get(header::ACCEPT_ENCODING).and_then(|one| one.to_str().ok()), Some("gzip"));

  let mut packed = GzEncoder::new(Vec::new(), Compression::fast());

  packed.write_all(body.as_bytes()).unwrap();

  (
    [(header::ETAG, etag), (header::CONTENT_ENCODING, "gzip".to_owned())],
    packed.finish().unwrap(),
  )
    .into_response()
}

pub(crate) fn plugin(repository: &str, kind: &str, stars: u64, adult: bool) -> Value {
  let name = repository.split('/').next_back().unwrap();

  json!({
    "repository": repository,
    "commit": "0".repeat(40),
    "name": name,
    "kind": kind,
    "titles": { "ko": format!("{name} title") },
    "descriptions": {},
    "language": "ko",
    "kinds": { kind: 1 },
    "stars": stars,
    "updatedAt": "2026-01-01T00:00:00Z",
    "adult": adult,
  })
}

pub(crate) fn list(plugins: Vec<Value>, blocked: Value) -> String {
  json!({
    "format": 1,
    "title": "A list",
    "site": "https://lists.test/site",
    "report": "https://lists.test/report",
    "topic": "bmo-plugin",
    "builtAt": "2026-01-01T00:00:00Z",
    "plugins": plugins,
    "blocked": blocked,
  })
  .to_string()
}

struct Stood {
  scratch: Scratch,
  ground: Arc<Ground>,
  files: Files,
  pictures: Raw,
  _home: tempfile::TempDir,
}

// A repository's file as `raw.githubusercontent.com` answers it, each read counted.
type Raw = Arc<Mutex<(BTreeMap<String, Vec<u8>>, Vec<String>)>>;

async fn raw(State(raw): State<Raw>, Path(path): Path<String>) -> Response {
  let mut raw = raw.lock().unwrap();

  raw.1.push(path.clone());

  match raw.0.get(&path) {
    Some(bytes) => bytes.clone().into_response(),
    None => StatusCode::NOT_FOUND.into_response(),
  }
}

async fn stood(setting: Value) -> Stood {
  let files = Files::default();
  let pictures = Raw::default();
  let routes = Router::new().route("/{host}/index.json", get(file)).with_state(files.clone()).merge(
    Router::new()
      .route("/raw.githubusercontent.com/{*path}", get(raw))
      .with_state(pictures.clone()),
  );
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let fake = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = Arc::new(ground_with(
    scratch.db().clone(),
    home.path(),
    &BTreeMap::from([
      ("BMO_CATALOGUE_INDEX_BASE".to_owned(), fake.clone()),
      ("BMO_CATALOGUE_PICTURE_BASE".to_owned(), fake),
    ]),
  ));
  let asked = catalogue_index::asked_setting(&setting).expect("the setting holds");

  catalogue_index::write_setting(&ground.db, Some(&asked)).await.unwrap();

  Stood {
    scratch,
    ground,
    files,
    pictures,
    _home: home,
  }
}

async fn search(stood: &Stood, query: &[(&str, &str)]) -> CataloguePublicPage {
  let asked =
    Search::read(|name| query.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned()))
      .unwrap();

  catalogue_index::search(&stood.ground, &asked).await.unwrap()
}

fn repositories(items: &[CataloguePublicPlugin]) -> Vec<&str> {
  items.iter().map(|one| one.repository.as_str()).collect()
}

// Every list made due, looked at again and its looks waited out.
async fn look_again(stood: &Stood, addresses: &[&str]) {
  stood
    .scratch
    .db()
    .execute_unprepared(r#"UPDATE "catalogue_index" SET "asked_at" = 0"#)
    .await
    .unwrap();

  for task in catalogue_index::refresh(&stood.ground, addresses).await.unwrap() {
    task.await.unwrap();
  }
}

#[tokio::test]
async fn a_search_keeps_out_what_is_blocked_or_for_adults_and_sorts_by_stars() {
  let stood = stood(json!({
    "lists": [
      { "address": FIRST, "on": true },
      { "address": SECOND, "on": true },
      { "address": "https://off.test/index.json", "on": false },
    ],
    "blocked": ["banned"],
  }))
  .await;

  stood.files.lock().unwrap().extend([
    (
      "first.test".to_owned(),
      list(
        vec![
          plugin("team/small", "persona", 1, false),
          plugin("team/big", "persona", 9, false),
          plugin("team/skill", "skill", 50, false),
          plugin("team/shared", "persona", 5, false),
          plugin("banned/persona", "persona", 99, false),
          plugin("evil/persona", "persona", 99, false),
          plugin("team/grown", "persona", 7, true),
        ],
        json!([]),
      ),
    ),
    (
      "second.test".to_owned(),
      list(
        vec![plugin("Team/Shared", "persona", 500, true)],
        json!([{ "owner": "Evil", "reason": "malicious" }]),
      ),
    ),
    ("off.test".to_owned(), list(vec![plugin("team/off", "persona", 1000, false)], json!([]))),
  ]);

  let found = search(&stood, &[("contents", "persona")]).await;

  assert_eq!(repositories(&found.items), ["team/big", "team/small"]);
  assert_eq!((found.total, found.sources.len()), (2, 2));

  let grown = search(&stood, &[("contents", "persona"), ("adult", "true")]).await;

  assert_eq!(repositories(&grown.items), ["team/big", "team/grown", "team/shared", "team/small"]);
  assert_eq!(
    (grown.items[2].source.as_str(), grown.items[2].stars, grown.items[2].adult),
    (FIRST, 5, true)
  );

  let worded = search(&stood, &[("q", "BIG Title"), ("category", "other")]).await;

  assert_eq!(repositories(&worded.items), ["team/big"]);
}

#[tokio::test]
async fn a_list_that_fails_or_does_not_read_leaves_the_last_one_searched() {
  let stood = stood(json!({ "lists": [{ "address": FIRST, "on": true }], "blocked": [] })).await;
  let held = list(vec![plugin("team/big", "persona", 9, false)], json!([]));

  stood.files.lock().unwrap().insert("first.test".to_owned(), held);

  let first = search(&stood, &[]).await;

  assert_eq!(repositories(&first.items), ["team/big"]);
  assert_eq!(first.sources[0].failure, None);

  look_again(&stood, &[FIRST]).await;
  assert_eq!(search(&stood, &[]).await.sources[0].failure, None, "an unchanged file is no failure");

  let long = "x".repeat(101);

  for broken in [
    None,
    Some(list(vec![plugin(&format!("team/{long}"), "persona", 1, false)], json!([]))),
    Some("<html></html>".to_owned()),
  ] {
    {
      let mut files = stood.files.lock().unwrap();

      match &broken {
        Some(body) => files.insert("first.test".to_owned(), body.clone()),
        None => files.remove("first.test"),
      };
    }

    look_again(&stood, &[FIRST]).await;

    let found = search(&stood, &[]).await;

    assert_eq!(repositories(&found.items), ["team/big"], "{broken:?}");
    assert!(found.sources[0].failure.is_some() && found.sources[0].read_at.is_some(), "{broken:?}");
  }
}

// A plugin naming an icon file of `bytes` by their hash.
fn iconed(repository: &str, path: &str, bytes: &[u8]) -> Value {
  let mut one = plugin(repository, "skill", 1, false);

  one["icon"] = json!({ "path": path, "sha256": hex::encode(Sha256::digest(bytes)), "type": "image/png" });
  one
}

#[tokio::test]
async fn a_listed_icon_is_fetched_once_and_only_as_the_bytes_listed_of_a_repository_not_blocked() {
  let stood = stood(json!({ "lists": [{ "address": FIRST, "on": true }], "blocked": ["banned"] })).await;
  let commit = "0".repeat(40);
  let at = |repository: &str| format!("{repository}/{commit}/art/icon.png");
  let entries = vec![
    iconed("team/good", "art/icon.png", b"good"),
    iconed("team/changed", "art/icon.png", b"listed"),
    iconed("banned/one", "art/icon.png", b"banned"),
    plugin("team/plain", "skill", 1, false),
  ];

  stood.files.lock().unwrap().insert("first.test".to_owned(), list(entries, json!([])));
  stood.pictures.lock().unwrap().0.extend([
    (at("team/good"), b"good".to_vec()),
    (at("team/changed"), b"other".to_vec()),
    (at("banned/one"), b"banned".to_vec()),
  ]);

  let found = search(&stood, &[]).await;

  assert_eq!(repositories(&found.items), ["team/changed", "team/good", "team/plain"]);
  assert_eq!(found.items[1].icon.as_ref().unwrap().path, "art/icon.png");
  assert_eq!(found.items[2].icon, None);

  let picture = |bytes: &[u8]| {
    let (ground, sha256) = (stood.ground.clone(), hex::encode(Sha256::digest(bytes)));

    async move { catalogue_index::picture(&ground, &sha256).await.unwrap() }
  };
  let good = Some(("image/png".to_owned(), b"good".to_vec()));

  assert_eq!(picture(b"good").await, good);
  assert_eq!(picture(b"good").await, good);
  assert_eq!(picture(b"listed").await, None);
  assert_eq!(picture(b"listed").await, None);
  assert_eq!(picture(b"banned").await, None);
  assert_eq!(picture(b"unlisted").await, None);
  assert_eq!(stood.pictures.lock().unwrap().1, [at("team/good"), at("team/changed")]);
}

#[tokio::test]
async fn an_icon_reaching_outside_its_repository_refuses_the_list() {
  let stood = stood(json!({ "lists": [{ "address": FIRST, "on": true }], "blocked": [] })).await;
  let entries = vec![iconed("team/out", "../icon.png", b"out")];

  stood.files.lock().unwrap().insert("first.test".to_owned(), list(entries, json!([])));

  let found = search(&stood, &[]).await;

  assert!(found.items.is_empty() && found.sources[0].failure.is_some(), "{found:?}");
}
