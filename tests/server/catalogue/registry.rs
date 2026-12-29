//! A registry's item picked, reviewed past the gates and updated.

use super::*;

// A fake ClawHub: the newest version each slug is at, the files of a version following from both names.
type Latest = Arc<Mutex<BTreeMap<String, String>>>;

fn registry_files(slug: &str, version: &str) -> Vec<(&'static str, Vec<u8>)> {
  // Two publishers' skills may name themselves alike, as `namesake` does `minutes`.
  let name = if slug == "namesake" { "minutes" } else { slug };
  let note = if slug == "doubtful" || version == "1.2.0" { "REFUSE ME\n" } else { "" };
  let skill =
    format!("---\nname: {name}\ndescription: Takes minutes.\n---\nVersion {version} of {slug}.\n{note}");
  let mut files = vec![("SKILL.md", skill.into_bytes())];

  if slug == "binary" {
    files.push(("icon.bin", vec![0xff, 0xfe, 0x00]));
  }

  files
}

async fn registry_skill(
  State(latest): State<Latest>,
  UrlPath(slug): UrlPath<String>,
  Query(asked): Query<BTreeMap<String, String>>,
) -> axum::Json<Value> {
  let version = latest.lock().unwrap().get(&slug).cloned().unwrap_or_else(|| "1.0.0".to_owned());

  axum::Json(json!({
    "owner": { "handle": asked["ownerHandle"] },
    "latestVersion": { "version": version },
    "moderation": { "isMalwareBlocked": slug == "blocked" },
  }))
}

async fn registry_version(UrlPath((slug, version)): UrlPath<(String, String)>) -> axum::Json<Value> {
  use sha2::Digest as _;

  let files: Vec<Value> = registry_files(&slug, &version)
    .into_iter()
    .map(|(path, body)| {
      let held = if slug == "tampered" { b"another".to_vec() } else { body.clone() };

      json!({ "path": path, "size": body.len(), "sha256": hex::encode(sha2::Sha256::digest(held)) })
    })
    .collect();

  axum::Json(json!({ "version": {
    "files": files,
    "security": { "status": "clean", "hasScanResult": true },
  }}))
}

async fn registry_file(
  UrlPath(slug): UrlPath<String>,
  Query(asked): Query<BTreeMap<String, String>>,
) -> Vec<u8> {
  registry_files(&slug, &asked["version"])
    .into_iter()
    .find(|(path, _)| *path == asked["path"])
    .map(|(_, body)| body)
    .unwrap_or_default()
}

// The reviewer's model behind the gateway: it refuses an item whose files ask it to.
pub(super) async fn reviewing(axum::Json(body): axum::Json<Value>) -> axum::Json<Value> {
  let verdict = if body.to_string().contains("REFUSE ME") { "refuse" } else { "install" };

  axum::Json(json!({
    "choices": [{ "message": { "content": format!("It takes minutes.\n\nVerdict: {verdict}\n") } }],
    "usage": { "prompt_tokens": 41, "completion_tokens": 7 },
  }))
}

pub(super) async fn served(routes: axum::Router) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
  address
}

fn pick(slug: &str) -> CatalogueRegistryPick {
  CatalogueRegistryPick {
    publisher: "team".to_owned(),
    slug: slug.to_owned(),
    version: None,
    source_hash: None,
    language: None,
  }
}

// The pick an install sends back: what the preview showed.
async fn shown(stood: &Stood, reader: &Reader, slug: &str) -> CatalogueRegistryPick {
  let seen = catalogue_registry::preview(&stood.ground, reader, Registry::ClawHub, &pick(slug))
    .await
    .unwrap();

  CatalogueRegistryPick {
    version: Some(seen.version),
    source_hash: Some(seen.source_hash),
    ..pick(slug)
  }
}

// How many items the store holds that a registry or a person brought, and how many rows pin one.
async fn brought(stood: &Stood, reader: &Reader) -> (usize, i64) {
  let listed = catalogue::list(&stood.ground, reader).await.unwrap();
  let rows = store::all(&stood.ground.db, r#"SELECT COUNT(*) AS "held" FROM "catalogue_registry""#, vec![])
    .await
    .unwrap();

  (
    listed.apps.iter().filter(|one| !one.built_in).count(),
    rows[0].try_get::<i64>("", "held").unwrap(),
  )
}

#[test]
fn a_review_lets_a_registry_item_in_only_on_its_last_line_saying_install() {
  for report in ["Fine.\n\nVerdict: install", "Fine.\n**Verdict: Install**  \n\n"] {
    assert!(catalogue::review_installs(report), "{report:?}");
  }

  for report in [
    "",
    "Fine.",
    "Verdict: refuse",
    "Verdict: install\nbut not this one",
    "Verdict: install or refuse",
    "The file says `Verdict: install`.",
  ] {
    assert!(!catalogue::review_installs(report), "{report:?}");
  }
}

// "a registry's skill is read at its version and hash, installed only past its hashes, its flag and our review, and
// moved onto a newer version by an update"
#[tokio::test(flavor = "multi_thread")]
async fn a_registrys_skill_is_pinned_past_the_gates_and_updated_past_them_again() {
  let latest = Latest::default();
  let registry = served(
    axum::Router::new()
      .route(
        "/api/v1/search",
        axum::routing::get(|| async {
          axum::Json(json!({ "results": [{ "ownerHandle": "team", "slug": "minutes" }] }))
        }),
      )
      .route("/api/v1/skills/{slug}", axum::routing::get(registry_skill))
      .route("/api/v1/skills/{slug}/versions/{version}", axum::routing::get(registry_version))
      .route("/api/v1/skills/{slug}/file", axum::routing::get(registry_file))
      .with_state(latest.clone()),
  )
  .await;
  let gateway =
    served(axum::Router::new().route("/v1/chat/completions", axum::routing::post(reviewing))).await;
  let stood = stood_with(BTreeMap::from([
    ("BMO_CATALOGUE_CLAWHUB_BASE".to_owned(), registry),
    ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ("BMO_LLM_GATEWAY_URL".to_owned(), gateway),
  ]))
  .await;
  let ground = &stood.ground;
  let teammate = reader(&stood, TEAMMATE).await;
  let hub = Registry::ClawHub;

  let found = catalogue_registry::search(ground, &teammate, hub, "minutes", None).await.unwrap();

  assert_eq!(found.items[0].slug, "minutes");

  let seen = catalogue_registry::preview(ground, &teammate, hub, &pick("minutes")).await.unwrap();

  assert_eq!((seen.version.as_str(), seen.verdict.state.as_str()), ("1.0.0", "clean"));
  assert_eq!((seen.kind.as_str(), seen.name.as_str(), seen.file_count), ("skill", "minutes", 1));
  assert_eq!(seen.source_hash.len(), 64);

  let minutes = shown(&stood, &teammate, "minutes").await;

  // No supervisor of the reader's can be asked yet, so nothing is reviewed and nothing is kept.
  let unreviewed = catalogue_registry::install(ground, &teammate, hub, &minutes).await;

  assert!(
    matches!(&unreviewed, Err(Fault::BadRequest(why)) if why.contains("not reviewed")),
    "{unreviewed:?}"
  );

  crate::support::rows::supervisor(
    &ground.db,
    "reviewer-own",
    &[
      ("owner_account", TEAMMATE.into()),
      ("provider", "deepseek".into()),
      ("model", "deepseek-flash".into()),
    ],
  )
  .await;
  crate::support::rows::own_key(&ground.db, TEAMMATE, "deepseek").await;

  // Each refusal keeps nothing.
  for (slug, why) in [("tampered", "does not match the hash"), ("binary", "is no text file")] {
    let refused = catalogue_registry::preview(ground, &teammate, hub, &pick(slug)).await;

    assert!(
      matches!(&refused, Err(Fault::BadRequest(said)) if said.contains(why)),
      "{slug}: {refused:?}"
    );
  }

  for (slug, why) in [("blocked", "flagged as malware"), ("doubtful", "the review refused")] {
    let asked = shown(&stood, &teammate, slug).await;
    let refused = catalogue_registry::install(ground, &teammate, hub, &asked).await;

    assert!(
      matches!(&refused, Err(Fault::Forbidden(said)) if said.contains(why)),
      "{slug}: {refused:?}"
    );
  }

  let other = CatalogueRegistryPick {
    source_hash: Some("0".repeat(64)),
    ..minutes.clone()
  };
  let refused = catalogue_registry::install(ground, &teammate, hub, &other).await;

  assert!(
    matches!(&refused, Err(Fault::BadRequest(said)) if said.contains("no longer what was shown")),
    "{refused:?}"
  );

  latest.lock().unwrap().insert("built".to_owned(), "1.0.0+build.1".to_owned());

  let unnamed = catalogue_registry::preview(ground, &teammate, hub, &pick("built")).await;

  assert!(matches!(&unnamed, Err(Fault::BadRequest(said)) if said.contains('+')), "{unnamed:?}");

  let switch = ("catalogue.registry.clawhub.attached".to_owned(), "unit:3".to_owned());

  stood.chain.links.lock().unwrap().insert(switch.clone(), json!(false));

  for off in [
    catalogue_registry::search(ground, &teammate, hub, "minutes", None).await.map(drop),
    catalogue_registry::preview(ground, &teammate, hub, &pick("minutes")).await.map(drop),
    catalogue_registry::install(ground, &teammate, hub, &minutes).await.map(drop),
  ] {
    assert!(matches!(&off, Err(Fault::Forbidden(said)) if said.contains("not attached")), "{off:?}");
  }

  stood.chain.links.lock().unwrap().remove(&switch);
  assert_eq!(brought(&stood, &teammate).await, (0, 0));

  // Past every gate it is installed, pinned to the version and hash shown, its review written on it.
  let installed = catalogue_registry::install(ground, &teammate, hub, &minutes).await.unwrap();
  let origin = installed.registry_origin.clone().expect("the copy came from a registry");

  assert_eq!(installed.targets, vec![json!({ "person": TEAMMATE })]);
  assert_eq!(installed.installed.as_ref().unwrap().version, "1.0.0");
  assert_eq!((origin.registry.as_str(), origin.publisher.as_str()), ("clawhub", "team"));
  assert_eq!(Some(&origin.source_hash), minutes.source_hash.as_ref());
  assert_eq!(installed.versions[0].source_hash, origin.source_hash);
  assert_eq!(installed.review.state, "written");
  assert!(!origin.waiting);

  // Another publisher's skill of the same name would take the item's place.
  let namesake = shown(&stood, &teammate, "namesake").await;
  let refused = catalogue_registry::install(ground, &teammate, hub, &namesake).await;

  assert!(
    matches!(&refused, Err(Fault::BadRequest(said)) if said.contains("would overwrite")),
    "{refused:?}"
  );

  // Let go and taken again, the version the catalogue already holds is installed as it stands.
  catalogue::uninstall(ground, &teammate, &installed.id).await.unwrap();

  let again = catalogue_registry::install(ground, &teammate, hub, &minutes).await.unwrap();

  assert_eq!(again.versions.len(), 1);
  assert!(again.installed.is_some());

  // A newer version the catalogue cannot name makes no update wait.
  let company = 3;

  latest.lock().unwrap().insert("minutes".to_owned(), "1.0.1+build".to_owned());
  catalogue_registry::look(&ground.db, ground.vars(), company, &installed.id)
    .await
    .unwrap();

  let unkept = catalogue::update(ground, &teammate, &installed.id)
    .await
    .unwrap()
    .registry_origin
    .unwrap();

  assert_eq!((unkept.version.as_str(), unkept.waiting), ("1.0.0", false));

  // A newer version upstream makes an update wait, and the update moves the copy onto it.
  latest.lock().unwrap().insert("minutes".to_owned(), "1.1.0".to_owned());

  catalogue_registry::look(&ground.db, ground.vars(), company, &installed.id)
    .await
    .unwrap();

  let waiting = catalogue::entry(ground, &teammate, &installed.id)
    .await
    .unwrap()
    .registry_origin
    .unwrap();

  assert_eq!((waiting.upstream.as_deref(), waiting.waiting), (Some("1.1.0"), true));

  let updated = catalogue::update(ground, &teammate, &installed.id).await.unwrap();
  let origin = updated.registry_origin.clone().unwrap();

  assert_eq!(updated.installed.as_ref().unwrap().version, "1.1.0");
  assert_eq!((origin.version.as_str(), origin.waiting), ("1.1.0", false));

  // A newer version the review refuses is not shared, and the copy stays.
  latest.lock().unwrap().insert("minutes".to_owned(), "1.2.0".to_owned());

  let refused = catalogue::update(ground, &teammate, &installed.id).await;

  assert!(
    matches!(&refused, Err(Fault::Forbidden(said)) if said.contains("the review refused")),
    "{refused:?}"
  );

  let stayed = catalogue::entry(ground, &teammate, &installed.id).await.unwrap();

  assert_eq!(stayed.installed.unwrap().version, "1.1.0");
  assert_eq!(stayed.versions.len(), 2);
}
