//! The store's road to outside skill registries: one adapter per registry, each answering its own name, switch and
//! reads, so the store asks every attached registry the same way.

use std::collections::BTreeMap;
use std::sync::Arc;

use bmo_agency_client::{
  CatalogueApp, CatalogueRegistries, CatalogueRegistry, CatalogueRegistryHits, CatalogueRegistryOrigin,
  CatalogueRegistryPick, CatalogueRegistryPreview, CatalogueRegistryVerdict,
};
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::catalogue::{self, Asks, Fault, Reader};
use crate::catalogue_github::{self, BUNDLE_MOST, FILE_MOST, FILES_MOST};
use crate::places::Ground;

pub mod clawhub;

/// The process variables an adapter reads its settings from.
pub type Vars = BTreeMap<String, String>;

// How long a row's look upstream stands before the store looks again.
const LOOK_AFTER: i64 = 6 * 60 * 60 * 1000;

/// A registry this build carries an adapter for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registry {
  ClawHub,
}

/// One file a version lists, as the registry states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
  pub path: String,
  pub size: u64,
  pub sha256: String,
}

/// One version of a skill as its registry describes it.
#[derive(Clone, Debug)]
pub struct Described {
  pub publisher: String,
  pub slug: String,
  pub version: String,
  pub page: String,
  pub verdict: CatalogueRegistryVerdict,
  pub files: Vec<Listed>,
}

impl Registry {
  pub const ALL: [Self; 1] = [Self::ClawHub];

  pub fn id(self) -> &'static str {
    match self {
      Self::ClawHub => clawhub::ID,
    }
  }

  pub fn of(id: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|one| one.id() == id)
  }

  pub fn title(self) -> &'static str {
    match self {
      Self::ClawHub => clawhub::TITLE,
    }
  }

  pub fn site(self) -> &'static str {
    match self {
      Self::ClawHub => clawhub::SITE,
    }
  }

  pub fn attached_by_default(self) -> bool {
    match self {
      Self::ClawHub => clawhub::ATTACHED_BY_DEFAULT,
    }
  }

  /// The delegation chain's kind saying whether the registry is attached under a link.
  pub fn attached_key(self) -> String {
    format!("catalogue.registry.{}.attached", self.id())
  }

  /// The registry's skills for a query, or its most taken ones for an empty one.
  pub async fn search(
    self,
    vars: &Vars,
    query: &str,
    cursor: Option<&str>,
  ) -> Result<CatalogueRegistryHits, Fault> {
    match self {
      Self::ClawHub => clawhub::search(vars, query, cursor).await,
    }
  }

  /// One version of a publisher's skill, the newest where none is named.
  pub async fn describe(
    self,
    vars: &Vars,
    publisher: &str,
    slug: &str,
    version: Option<&str>,
  ) -> Result<Described, Fault> {
    match self {
      Self::ClawHub => clawhub::describe(vars, publisher, slug, version).await,
    }
  }

  /// The exact bytes of one file of a version, unchecked against its listing.
  pub async fn file(
    self,
    vars: &Vars,
    publisher: &str,
    slug: &str,
    version: &str,
    path: &str,
  ) -> Result<Vec<u8>, Fault> {
    match self {
      Self::ClawHub => clawhub::file(vars, publisher, slug, version, path).await,
    }
  }
}

/// Whether the registry is attached for the reader on the delegation chain.
pub async fn attached(ground: &Ground, reader: &Reader, registry: Registry) -> bool {
  catalogue::flagged(ground, reader.person(), &registry.attached_key(), registry.attached_by_default())
    .await
}

async fn held_to(ground: &Ground, reader: &Reader, registry: Registry) -> Result<(), Fault> {
  if attached(ground, reader, registry).await {
    return Ok(());
  }

  Err(Fault::Forbidden(format!("{} is not attached to the store here", registry.title())))
}

/// The registries attached for the reader.
pub async fn list(ground: &Ground, reader: &Reader) -> CatalogueRegistries {
  let mut items = vec![];

  for registry in Registry::ALL {
    if attached(ground, reader, registry).await {
      items.push(CatalogueRegistry {
        id: registry.id().to_owned(),
        title: registry.title().to_owned(),
        site: registry.site().to_owned(),
      });
    }
  }

  CatalogueRegistries { items }
}

/// The registry's skills for a query, where it is attached for the reader.
pub async fn search(
  ground: &Ground,
  reader: &Reader,
  registry: Registry,
  query: &str,
  cursor: Option<&str>,
) -> Result<CatalogueRegistryHits, Fault> {
  held_to(ground, reader, registry).await?;
  registry.search(ground.vars(), query, cursor).await
}

// One version read whole: what the registry says of it, its files checked against that, what the tool host says the
// item is and the source hash it would be pinned to.
struct Read {
  described: Described,
  files: BTreeMap<String, String>,
  item: Value,
  hash: String,
}

impl Read {
  // The name the catalogue keeps the version under: the registry's own.
  fn version(&self) -> &str {
    &self.described.version
  }

  fn word(&self, field: &str) -> &str {
    self.item[field].as_str().unwrap_or_default()
  }
}

// Whether the catalogue can keep a version of this name: it takes letters, digits, `-`, `_` and `.`, so a semver's
// build part has no name there.
fn nameable(version: &str) -> bool {
  !version.contains('+')
}

// Every listed path and size, judged before any file is fetched.
fn bounded(files: &[Listed]) -> Result<(), Fault> {
  if files.len() > FILES_MOST {
    return Err(Fault::BadRequest(format!("the version holds more than {FILES_MOST} files")));
  }

  let mut bytes: u64 = 0;

  for one in files {
    let outside = one.path.contains('\\')
      || one.path.split('/').any(|part| part.is_empty() || part == "." || part == "..");

    if outside {
      return Err(Fault::BadRequest(format!("{:?} is no path of a bundle", one.path)));
    }

    if one.size > FILE_MOST as u64 {
      return Err(Fault::BadRequest(format!("{} is past the {FILE_MOST} bytes a file may hold", one.path)));
    }

    bytes = bytes.saturating_add(one.size);
  }

  if bytes > BUNDLE_MOST as u64 {
    return Err(Fault::BadRequest(format!("the version holds more than {BUNDLE_MOST} bytes")));
  }

  Ok(())
}

// The version's files, each fetched and held to its listing: a version is taken whole or not at all, since a part
// of it would not be what the registry hashed and scanned.
async fn fetched(
  ground: &Ground,
  registry: Registry,
  described: &Described,
) -> Result<BTreeMap<String, String>, Fault> {
  bounded(&described.files)?;

  let mut files = BTreeMap::new();
  let mut bytes = 0;

  for one in &described.files {
    let body = registry
      .file(ground.vars(), &described.publisher, &described.slug, &described.version, &one.path)
      .await?;

    if !hex::encode(Sha256::digest(&body)).eq_ignore_ascii_case(&one.sha256) {
      return Err(Fault::BadRequest(format!(
        "{} does not match the hash {} lists",
        one.path,
        registry.title()
      )));
    }

    bytes += body.len();

    if bytes > BUNDLE_MOST {
      return Err(Fault::BadRequest(format!("the version holds more than {BUNDLE_MOST} bytes")));
    }

    let text = String::from_utf8(body).map_err(|_| {
      Fault::BadRequest(format!("{} is no text file, and an item's files are text", one.path))
    })?;

    files.insert(one.path.clone(), text);
  }

  Ok(files)
}

async fn read_of(
  ground: &Ground,
  registry: Registry,
  publisher: &str,
  slug: &str,
  version: Option<&str>,
) -> Result<Read, Fault> {
  let described = registry.describe(ground.vars(), publisher, slug, version).await?;

  if !nameable(&described.version) {
    return Err(Fault::BadRequest(format!(
      "the catalogue keeps no version named {:?}: a `+` stands in it",
      described.version
    )));
  }

  let files = fetched(ground, registry, &described).await?;
  let item = catalogue_github::previewed(ground, &files, None, None).await?;

  if item["kind"] != "skill" {
    return Err(Fault::BadRequest(format!(
      "{slug} is no skill, and the store takes skills alone from a registry"
    )));
  }

  let hash = node_link::keeping::source_hash(&files);

  Ok(Read {
    described,
    files,
    item,
    hash,
  })
}

/// What the store shows before it installs anything: the item as its own manifest gives it, the version and source
/// hash it would be pinned to and the registry's verdict.
pub async fn preview(
  ground: &Ground,
  reader: &Reader,
  registry: Registry,
  pick: &CatalogueRegistryPick,
) -> Result<CatalogueRegistryPreview, Fault> {
  held_to(ground, reader, registry).await?;

  let read = read_of(ground, registry, &pick.publisher, &pick.slug, pick.version.as_deref()).await?;
  let one = json!({
    "registry": registry.id(),
    "publisher": read.described.publisher,
    "slug": read.described.slug,
    "version": read.described.version,
    "sourceHash": read.hash,
    "page": read.described.page,
    "verdict": read.described.verdict,
    "fileCount": read.files.len(),
    "readme": read.files.get("README.md"),
    "kind": read.item["kind"],
    "name": read.item["name"],
    "title": read.item["title"],
    "description": read.item["description"],
    "language": read.item["language"],
    "permissions": read.item["permissions"],
    "memories": read.item["memories"],
    "extension": read.item["extension"],
  });

  serde_json::from_value(one).map_err(|why| Fault::BadRequest(format!("the preview does not hold: {why}")))
}

// The two gates past the hashes: the registry's malware flag, then our reviewer's verdict, which refuses where no
// review comes back. Answers the report.
async fn judged(ground: &Ground, reader: &Reader, read: &Read) -> Result<String, Fault> {
  let (slug, version) = (&read.described.slug, read.version());

  if read.described.verdict.state == "malicious" {
    return Err(Fault::Forbidden(format!(
      "{slug} {version} is flagged as malware: {}",
      read.described.page
    )));
  }

  let asks: Asks = serde_json::from_value(read.item["permissions"].clone())
    .map_err(|why| Fault::BadRequest(format!("the preview does not read: {why}")))?;
  let lessons = read.item["memories"].as_array().map_or(0, Vec::len);
  let input = catalogue::review_input(read.word("kind"), &asks, lessons, &json!(read.files));
  let reviewed = match crate::translate::reviewer(ground, Some(reader.person()), None).await {
    Ok(reviewer) => crate::translate::review_app(ground, &reviewer, &input).await,
    Err(why) => Err(why),
  };
  let report = reviewed.map_err(|why| {
    Fault::BadRequest(format!("{slug} {version} was not reviewed, so it is not installed: {why}"))
  })?;

  if !catalogue::review_installs(&report) {
    return Err(Fault::Forbidden(format!("the review refused {slug} {version}:\n{report}")));
  }

  Ok(report)
}

// The id a skill of this name takes as the reader's own item.
fn item_id(reader: &Reader, read: &Read) -> String {
  format!("{}-{}", reader.account(), read.word("name"))
}

// A skill takes the id of the reader's own item of its name, so one that stands for anything else is left alone.
async fn unclaimed(ground: &Ground, reader: &Reader, registry: Registry, read: &Read) -> Result<(), Fault> {
  let id = item_id(reader, read);

  if catalogue::newest_of(ground, reader.company(), &id).await.is_none() {
    return Ok(());
  }

  let same = row(&ground.db, reader.company(), &id).await?.is_some_and(|held| {
    held.registry == registry.id()
      && held.publisher.eq_ignore_ascii_case(&read.described.publisher)
      && held.slug == read.described.slug
  });

  if same {
    return Ok(());
  }

  Err(Fault::BadRequest(format!(
    "you already have an item named {}, which this skill would overwrite",
    read.word("name")
  )))
}

// The judged version kept as the reader's own item aimed at them alone, pinned, offered to their company and
// carrying the report it passed on. A version the catalogue already holds as its newest, byte for byte, is taken as
// it stands, since one name is shared once.
async fn pin(
  ground: &Ground,
  reader: &Reader,
  registry: Registry,
  read: &Read,
  report: &str,
  language: &str,
) -> Result<String, Fault> {
  let company = reader.company();
  let held = catalogue::newest_of(ground, company, &item_id(reader, read)).await;
  let (id, key) = match held {
    Some(held) if !held.withdrawn && held.version == read.version() && held.source_hash == read.hash => {
      (item_id(reader, read), held.key)
    }
    _ => {
      catalogue_github::shared(ground, reader, &read.files, None, read.version(), language, None).await?
    }
  };

  stand(&ground.db, company, &id, registry, read, &reader.account()).await?;
  catalogue::offer_to_company(ground, &key, company, reader.person()).await?;
  catalogue::write_review(ground, &company.to_string(), &id, read.version(), "written", report).await;
  Ok(id)
}

/// A registry's skill installed for the reader: the version and source hash they were shown read again, its files
/// checked against the registry's hashes, its malware flag and our review passed, then shared and installed as a
/// repository's item is (docs/person-nodes.md, 「Installing from a registry」).
pub async fn install(
  ground: &Arc<Ground>,
  reader: &Reader,
  registry: Registry,
  pick: &CatalogueRegistryPick,
) -> Result<CatalogueApp, Fault> {
  held_to(ground, reader, registry).await?;

  if reader.member().is_none() {
    return Err(Fault::Forbidden("the administrator installs no item of a company".to_owned()));
  }

  let (Some(version), Some(source_hash)) = (pick.version.as_deref(), pick.source_hash.as_deref()) else {
    return Err(Fault::BadRequest(
      "an install names the version and source hash it was shown".to_owned(),
    ));
  };
  let language = pick
    .language
    .as_deref()
    .map(str::trim)
    .filter(|one| !one.is_empty())
    .unwrap_or(catalogue::DEFAULT_LANGUAGE);

  if !catalogue::LOCALES.iter().any(|(locale, _)| *locale == language) {
    return Err(Fault::BadRequest(format!("{language} is no language")));
  }

  let read = read_of(ground, registry, &pick.publisher, &pick.slug, Some(version)).await?;

  if read.hash != source_hash {
    return Err(Fault::BadRequest(format!(
      "{} is no longer what was shown: preview it again",
      read.described.slug
    )));
  }

  unclaimed(ground, reader, registry, &read).await?;

  let report = judged(ground, reader, &read).await?;
  let id = pin(ground, reader, registry, &read, &report, language).await?;
  let installed = catalogue::install(ground, reader, &id).await;

  if installed.is_ok() {
    catalogue::spawn_keep(ground, vec![reader.account()]);
  }

  installed
}

/// The newest version of the skill a copy came from, shared as a new version of the same item once it passes the
/// gates an install does. Answers whether a new version came; an item of no registry, or of one detached for the
/// reader, has none.
pub async fn share_newest(ground: &Ground, reader: &Reader, id: &str) -> Result<bool, Fault> {
  let company = reader.company();
  let Some(held) = row(&ground.db, company, id).await? else {
    return Ok(false);
  };
  let Some(registry) = Registry::of(&held.registry) else {
    return Ok(false);
  };

  if !attached(ground, reader, registry).await {
    return Ok(false);
  }

  let newest = registry.describe(ground.vars(), &held.publisher, &held.slug, None).await?.version;

  let waiting = newest != held.version && nameable(&newest);

  settle(&ground.db, company, id, &newest, waiting).await?;

  if !waiting {
    return Ok(false);
  }

  if held.account != reader.account() {
    return Err(Fault::Forbidden(
      "only the account an item was installed for asks for its update".to_owned(),
    ));
  }

  let read = read_of(ground, registry, &held.publisher, &held.slug, Some(&newest)).await?;

  // A version that renames its skill would stand as another item beside this one.
  if item_id(reader, &read) != id {
    return Err(Fault::BadRequest(format!(
      "{newest} names its skill {}: install it anew",
      read.word("name")
    )));
  }

  let report = judged(ground, reader, &read).await?;

  pin(ground, reader, registry, &read, &report, catalogue::DEFAULT_LANGUAGE).await?;
  Ok(true)
}

/// The registry's newest version of an installed item, read and kept on its row. A look that answers nothing leaves
/// the row's word standing and takes its moment, so the next read does not ask again before the span has passed.
pub async fn look(db: &DatabaseConnection, vars: &Vars, company: i64, id: &str) -> Result<(), Fault> {
  let Some(held) = row(db, company, id).await? else {
    return Ok(());
  };
  let Some(registry) = Registry::of(&held.registry) else {
    return Ok(());
  };

  match registry.describe(vars, &held.publisher, &held.slug, None).await {
    Ok(newest) => {
      let waiting = newest.version != held.version && nameable(&newest.version);

      settle(db, company, id, &newest.version, waiting).await
    }
    Err(why) => {
      let upstream = if held.upstream.is_empty() { &held.version } else { &held.upstream };

      settle(db, company, id, upstream, held.waiting).await?;
      Err(why)
    }
  }
}

/// What the store pinned of an item to which registry's skill, or none. The row is answered as it last stood, and a
/// look upstream that has fallen behind is made in the background.
pub async fn origin_of(ground: &Ground, company: i64, id: &str) -> Option<CatalogueRegistryOrigin> {
  let held = row(&ground.db, company, id).await.ok()??;

  if crate::now_ms() - held.checked_at > LOOK_AFTER {
    let (db, vars, item) = (ground.db.clone(), ground.vars().clone(), id.to_owned());

    tokio::spawn(async move {
      if let Err(why) = look(&db, &vars, company, &item).await {
        eprintln!("catalogue: the registry's newest of {item} was not read: {why:?}");
      }
    });
  }

  Some(CatalogueRegistryOrigin {
    registry: held.registry,
    publisher: held.publisher,
    slug: held.slug,
    version: held.version,
    source_hash: held.source_hash,
    verdict: held.verdict,
    upstream: (!held.upstream.is_empty()).then_some(held.upstream),
    waiting: held.waiting,
  })
}

// One row of the store's installs from registries.
struct Row {
  registry: String,
  publisher: String,
  slug: String,
  version: String,
  source_hash: String,
  verdict: String,
  account: String,
  checked_at: i64,
  upstream: String,
  waiting: bool,
}

async fn row(db: &DatabaseConnection, company: i64, item: &str) -> Result<Option<Row>, Fault> {
  let rows = store::all(
    db,
    r#"SELECT "registry", "publisher", "slug", "version", "source_hash", "verdict", "account", "checked_at",
              "upstream", "waiting"
       FROM "catalogue_registry" WHERE "company" = $1 AND "item" = $2"#,
    vec![company.into(), item.into()],
  )
  .await
  .map_err(|why| Fault::BadRequest(why.detail))?;

  Ok(rows.first().map(|one| {
    let text = |column: &str| one.try_get::<String>("", column).unwrap_or_default();
    let number = |column: &str| one.try_get::<i64>("", column).unwrap_or(0);

    Row {
      registry: text("registry"),
      publisher: text("publisher"),
      slug: text("slug"),
      version: text("version"),
      source_hash: text("source_hash"),
      verdict: text("verdict"),
      account: text("account"),
      checked_at: number("checked_at"),
      upstream: text("upstream"),
      waiting: number("waiting") != 0,
    }
  }))
}

// The install pinned: the skill, the version and source hash, the verdict and the account that asked for it.
async fn stand(
  db: &DatabaseConnection,
  company: i64,
  item: &str,
  registry: Registry,
  read: &Read,
  account: &str,
) -> Result<(), Fault> {
  store::run(
    db,
    r#"INSERT INTO "catalogue_registry"
         ("company", "item", "registry", "publisher", "slug", "version", "source_hash", "verdict", "account",
          "checked_at", "upstream", "waiting")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
       ON CONFLICT ("company", "item")
       DO UPDATE SET "registry" = EXCLUDED."registry", "publisher" = EXCLUDED."publisher",
                     "slug" = EXCLUDED."slug", "version" = EXCLUDED."version",
                     "source_hash" = EXCLUDED."source_hash", "verdict" = EXCLUDED."verdict",
                     "account" = EXCLUDED."account", "checked_at" = EXCLUDED."checked_at",
                     "upstream" = EXCLUDED."upstream", "waiting" = EXCLUDED."waiting" "#,
    vec![
      company.into(),
      item.into(),
      registry.id().into(),
      read.described.publisher.as_str().into(),
      read.described.slug.as_str().into(),
      read.version().into(),
      read.hash.as_str().into(),
      read.described.verdict.state.as_str().into(),
      account.into(),
      crate::now_ms().into(),
      read.version().into(),
      0_i64.into(),
    ],
  )
  .await
  .map_err(|why| Fault::BadRequest(why.detail))?;

  Ok(())
}

// What the store last saw upstream of one install, and whether that makes an update wait.
async fn settle(
  db: &DatabaseConnection,
  company: i64,
  item: &str,
  upstream: &str,
  waiting: bool,
) -> Result<(), Fault> {
  store::run(
    db,
    r#"UPDATE "catalogue_registry" SET "checked_at" = $3, "upstream" = $4, "waiting" = $5
       WHERE "company" = $1 AND "item" = $2"#,
    vec![
      company.into(),
      item.into(),
      crate::now_ms().into(),
      upstream.into(),
      i64::from(waiting).into(),
    ],
  )
  .await
  .map_err(|why| Fault::BadRequest(why.detail))?;

  Ok(())
}
