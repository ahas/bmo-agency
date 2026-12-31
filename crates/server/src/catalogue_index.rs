//! The public plugin lists an installation reads (docs/api.md, 「The public plugin lists」): which the settings name,
//! each list's file kept as last read, and the search over the kept files. Every text of a file is a stranger's.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bmo_agency_client::{
  CatalogueIndexList, CatalogueIndexes, CataloguePublicIcon, CataloguePublicPage, CataloguePublicPlugin,
  CataloguePublicSource,
};
use chrono::DateTime;
use flate2::read::GzDecoder;
use policy::catalogue::CATALOGUE;
use reqwest::redirect::Policy;
use reqwest::{Client, StatusCode, Url, header};
use sea_orm::{ConnectionTrait, DatabaseConnection};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use store::{one, run};
use tokio::task::JoinHandle;

use crate::catalogue_github::word;
use crate::catalogue_pictures;
use crate::places::Ground;
use crate::queue::settings;

const ROW: &str = "catalogue_indexes";
const LISTS_MOST: usize = 10;

/// The setting naming another address the lists' files are read at.
const BASE: &str = "BMO_CATALOGUE_INDEX_BASE";

/// The setting naming another address the listed icons are read at.
const PICTURE_BASE: &str = "BMO_CATALOGUE_PICTURE_BASE";
const PICTURE_HOST: &str = "raw.githubusercontent.com";
// An icon's most bytes (the tool host's `docs/catalogue.md`, 「The listing」).
const SVG_ICON_MOST: usize = 64 * 1024;
const RASTER_ICON_MOST: usize = 512 * 1024;
const FAILED_FOR: Duration = Duration::from_secs(10 * 60);
const REMEMBERED_MOST: usize = 2000;
// How many entries naming one hash are tried for its bytes.
const SPOTS_MOST: usize = 3;

const WAIT: Duration = Duration::from_secs(30);
const BODY_MOST: usize = 16 * 1024 * 1024;
// How long a kept file stands before it is looked at again, and a list never read before it is asked again.
const HELD_FOR: i64 = 6 * 60 * 60 * 1000;
const UNREAD_FOR: i64 = 5 * 60 * 1000;

const PAGE: usize = 24;
const OTHER: &str = "other";
const KINDS: [&str; 7] = ["app", "skill", "mcp", "persona", "system-prompt", "voice", "memory-pack"];
const SEVERAL: &str = "plugin";

// What the file format bounds, in characters (the tool host's `docs/catalogue.md`, 「The public index」).
const NAME_MOST: usize = 100;
const TITLE_MOST: usize = 200;
const DESCRIPTION_MOST: usize = 1024;
const DEVELOPER_MOST: usize = 100;

fn default_setting() -> CatalogueIndexes {
  let lists = CATALOGUE.lists.iter().map(|one| CatalogueIndexList {
    address: one.address.clone(),
    on: one.on,
  });

  CatalogueIndexes {
    lists: lists.collect(),
    blocked: Vec::new(),
  }
}

/// The lists in force: the owner's, else the policy's. A row that does not read is an error, since what it blocks
/// is not known.
pub async fn setting(db: &impl ConnectionTrait) -> Result<CatalogueIndexes, String> {
  Ok(kept_setting(db).await?.unwrap_or_else(default_setting))
}

/// The owner's lists, none where the policy's are in force.
pub async fn kept_setting(db: &impl ConnectionTrait) -> Result<Option<CatalogueIndexes>, String> {
  let unread = |why: String| format!("the setting catalogueIndexes cannot be read: {why}");
  let held = settings::get(db, ROW).await.map_err(|why| unread(why.to_string()))?;

  held
    .map(|text| serde_json::from_str(&text).map_err(|why| unread(why.to_string())))
    .transpose()
}

/// The setting as a caller asks it, or none where it does not hold.
pub fn asked_setting(asked: &Value) -> Option<CatalogueIndexes> {
  let asked = CatalogueIndexes::deserialize(asked).ok()?;
  let mut named = BTreeSet::new();
  let lists = asked.lists.len() <= LISTS_MOST
    && asked
      .lists
      .iter()
      .all(|list| file_address(&list.address).is_some_and(|url| named.insert(one_name(&url))));
  let blocked = asked.blocked.iter().all(|one| match one.split_once('/') {
    Some((owner, name)) => word(owner) && word(name),
    None => word(one),
  });

  (lists && blocked).then_some(asked)
}

/// The setting written, or forgotten for the policy's.
pub async fn write_setting(
  db: &impl ConnectionTrait,
  asked: Option<&CatalogueIndexes>,
) -> Result<(), String> {
  let written = match asked {
    None => settings::forget(db, ROW).await,
    Some(asked) => {
      let text = serde_json::to_string(asked).map_err(|why| why.to_string())?;

      settings::set(db, ROW, &text).await
    }
  };

  written.map_err(|why| why.to_string())?;
  forget_spots();
  Ok(())
}

/// The address a list's file is read at: a GitHub repository's `index.json` on its Pages, else the `https` address
/// ending in `.json` itself; none for anything else.
pub fn file_address(address: &str) -> Option<Url> {
  let url = Url::parse(address).ok()?;

  if url.scheme() != "https"
    || !url.username().is_empty()
    || url.password().is_some()
    || url.port().is_some()
    || url.fragment().is_some()
  {
    return None;
  }

  if url.host_str()? != "github.com" {
    return url.path().ends_with(".json").then_some(url);
  }

  let path = url.path().strip_prefix('/')?;
  let (owner, name) = path.strip_suffix('/').unwrap_or(path).split_once('/')?;
  let name = name.strip_suffix(".git").unwrap_or(name);

  if url.query().is_some() || !word(owner) || !word(name) {
    return None;
  }

  Url::parse(&format!("https://{owner}.github.io/{name}/index.json")).ok()
}

// What tells two lists apart: GitHub takes a repository's name in either case.
fn one_name(url: &Url) -> String {
  let pages = url.host_str().is_some_and(|host| host.ends_with(".github.io"));

  if pages { url.as_str().to_ascii_lowercase() } else { url.as_str().to_owned() }
}

/// The lists due a look read again: those never asked before are waited for, the rest go on behind the caller, their
/// tasks answered.
pub async fn refresh(ground: &Ground, addresses: &[&str]) -> Result<Vec<JoinHandle<()>>, String> {
  let base = ground.vars().get(BASE).cloned();
  let (mut first, mut behind) = (Vec::new(), Vec::new());

  for address in addresses {
    let Some(new) = claim(&ground.db, address).await? else {
      continue;
    };
    let task = tokio::spawn(look(ground.db.clone(), base.clone(), (*address).to_owned()));

    if new { first.push(task) } else { behind.push(task) }
  }

  futures_util::future::join_all(first).await;
  Ok(behind)
}

// The look at a list taken for this caller where one is due, so readers at once ask it once; whether it is the first.
async fn claim(db: &DatabaseConnection, address: &str) -> Result<Option<bool>, String> {
  let now = crate::now_ms();
  let added = run(
    db,
    r#"INSERT INTO "catalogue_index" ("address", "asked_at") VALUES ($1, $2) ON CONFLICT ("address") DO NOTHING"#,
    vec![address.into(), now.into()],
  )
  .await
  .map_err(|why| why.to_string())?;

  if added == 1 {
    return Ok(Some(true));
  }

  let taken = run(
    db,
    r#"UPDATE "catalogue_index" SET "asked_at" = $2
       WHERE "address" = $1 AND "asked_at" <= CASE WHEN "body" = '' THEN $3 ELSE $4 END"#,
    vec![address.into(), now.into(), (now - UNREAD_FOR).into(), (now - HELD_FOR).into()],
  )
  .await
  .map_err(|why| why.to_string())?;

  Ok((taken == 1).then_some(false))
}

// One list's row.
#[derive(Default)]
struct Held {
  etag: String,
  body: String,
  read_at: i64,
  failure: String,
}

async fn held(db: &DatabaseConnection, address: &str) -> Result<Held, String> {
  let row = one(
    db,
    r#"SELECT "etag", "body", "read_at", "failure" FROM "catalogue_index" WHERE "address" = $1"#,
    vec![address.into()],
  )
  .await
  .map_err(|why| why.to_string())?;
  let Some(row) = row else {
    return Ok(Held::default());
  };
  let text = |column: &str| row.try_get::<String>("", column).map_err(|why| why.to_string());

  Ok(Held {
    etag: text("etag")?,
    body: text("body")?,
    read_at: row.try_get::<i64>("", "read_at").map_err(|why| why.to_string())?,
    failure: text("failure")?,
  })
}

enum Answered {
  Unchanged,
  File { etag: String, body: String },
}

// One look at a list, what came of it written on its row. A look that fails leaves what was read standing.
async fn look(db: DatabaseConnection, base: Option<String>, address: String) {
  if let Err(why) = looked(&db, base.as_deref(), &address).await {
    eprintln!("catalogue: the look at the list {address} was not kept: {why}");
  }
}

async fn looked(db: &DatabaseConnection, base: Option<&str>, address: &str) -> Result<(), String> {
  let kept = held(db, address).await?;
  // A kept file that no longer reads is asked whole, or an unchanged answer would pin it.
  let etag = (!kept.etag.is_empty() && File::read(&kept.body).is_ok()).then_some(kept.etag.as_str());
  let answered = match read_at_address(base, address) {
    Some(url) => fetch(url, etag).await,
    None => Err("it is no list's address".to_owned()),
  };
  let now = crate::now_ms();
  let written = match answered {
    Ok(Answered::Unchanged) => {
      run(
        db,
        r#"UPDATE "catalogue_index" SET "read_at" = $2, "failure" = '' WHERE "address" = $1"#,
        vec![address.into(), now.into()],
      )
      .await
    }
    Ok(Answered::File { etag, body }) => {
      forget_spots();
      run(
        db,
        r#"UPDATE "catalogue_index" SET "etag" = $2, "body" = $3, "read_at" = $4, "failure" = ''
           WHERE "address" = $1"#,
        vec![address.into(), etag.into(), body.into(), now.into()],
      )
      .await
    }
    Err(why) => {
      run(
        db,
        r#"UPDATE "catalogue_index" SET "failure" = $2 WHERE "address" = $1"#,
        vec![address.into(), why.into()],
      )
      .await
    }
  };

  written.map(|_| ()).map_err(|why| why.to_string())
}

fn read_at_address(base: Option<&str>, address: &str) -> Option<Url> {
  let url = file_address(address)?;
  let Some(base) = base else {
    return Some(url);
  };
  let mut mirrored = Url::parse(base).ok()?;

  mirrored
    .path_segments_mut()
    .ok()?
    .pop_if_empty()
    .push(url.host_str()?)
    .extend(url.path_segments()?);
  mirrored.set_query(url.query());
  Some(mirrored)
}

// A redirect is not followed: no answer of a list or a repository sends the server to another address.
static CLIENT: LazyLock<Client> = LazyLock::new(|| {
  Client::builder()
    .redirect(Policy::none())
    .build()
    .expect("a client of no redirects builds")
});

async fn fetch(url: Url, etag: Option<&str>) -> Result<Answered, String> {
  let unread = |why: reqwest::Error| format!("the list was not read: {why}");
  let large = || format!("the list holds more than {BODY_MOST} bytes");
  let mut asked = CLIENT.get(url).timeout(WAIT).header(header::ACCEPT_ENCODING, "gzip");

  if let Some(etag) = etag {
    asked = asked.header(header::IF_NONE_MATCH, etag);
  }

  let mut answer = asked.send().await.map_err(unread)?;

  match answer.status() {
    StatusCode::NOT_MODIFIED if etag.is_some() => return Ok(Answered::Unchanged),
    StatusCode::OK => {}
    status => return Err(format!("the list answered {status}")),
  }

  let said = |name| answer.headers().get(name).and_then(|one| one.to_str().ok()).map(str::to_owned);
  let etag = said(header::ETAG).unwrap_or_default();
  let encoding = said(header::CONTENT_ENCODING);
  let mut body = Vec::new();

  while let Some(chunk) = answer.chunk().await.map_err(unread)? {
    if body.len() + chunk.len() > BODY_MOST {
      return Err(large());
    }

    body.extend_from_slice(&chunk);
  }

  let body = match encoding.as_deref() {
    None | Some("identity") => body,
    Some("gzip") => {
      let mut unpacked = Vec::new();

      GzDecoder::new(body.as_slice())
        .take(BODY_MOST as u64 + 1)
        .read_to_end(&mut unpacked)
        .map_err(|why| format!("the list does not unpack: {why}"))?;

      if unpacked.len() > BODY_MOST {
        return Err(large());
      }

      unpacked
    }
    Some(other) => return Err(format!("the list is encoded as {other}")),
  };
  let body = String::from_utf8(body).map_err(|_| "the list is no text".to_owned())?;

  File::read(&body)?;
  Ok(Answered::File { etag, body })
}

/// A list's file, `index.json`.
#[derive(Deserialize)]
struct File {
  format: u32,
  title: String,
  site: String,
  report: String,
  topic: String,
  plugins: Vec<CataloguePublicPlugin>,
  blocked: Vec<Block>,
}

#[derive(Deserialize)]
struct Block {
  repository: Option<String>,
  owner: Option<String>,
  #[serde(rename = "reason")]
  _reason: Reason,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Reason {
  Malicious,
  Rules,
}

fn repository_name(one: &str) -> bool {
  one.split_once('/').is_some_and(|(owner, name)| word(owner) && word(name))
}

// Whether a plugin's entry is one the format allows.
fn holds(one: &CataloguePublicPlugin) -> bool {
  let within = |most: usize, text: &str| text.chars().count() <= most;
  let kind = |kind: &str| KINDS.contains(&kind);

  repository_name(&one.repository)
    && one.commit.len() == 40
    && one.commit.bytes().all(|byte| byte.is_ascii_hexdigit())
    && within(NAME_MOST, &one.name)
    && (one.kind == SEVERAL || kind(&one.kind))
    && !one.titles.is_empty()
    && one.titles.values().all(|title| within(TITLE_MOST, title))
    && one.descriptions.values().all(|text| within(DESCRIPTION_MOST, text))
    && one.developer.as_deref().is_none_or(|developer| within(DEVELOPER_MOST, developer))
    && one.kinds.keys().all(|key| kind(key))
    && one.icon.as_ref().is_none_or(icon_holds)
    && DateTime::parse_from_rfc3339(&one.updated_at).is_ok()
}

// Whether an icon names a file inside its repository, by a hash and a picture's type.
fn icon_holds(icon: &CataloguePublicIcon) -> bool {
  !icon.path.contains('\\')
    && icon.path.split('/').all(|part| !matches!(part, "" | "." | ".."))
    && catalogue_pictures::is_hash(&icon.sha256)
    && catalogue_pictures::TYPES.contains(&icon.kind.as_str())
}

impl File {
  // The file read whole: one entry the format does not allow refuses all of it.
  fn read(body: &str) -> Result<Self, String> {
    let file: Self = serde_json::from_str(body).map_err(|why| format!("the list does not read: {why}"))?;
    let https = |address: &str| Url::parse(address).is_ok_and(|url| url.scheme() == "https");
    let block = |one: &Block| match (&one.repository, &one.owner) {
      (Some(repository), None) => repository_name(repository),
      (None, Some(owner)) => word(owner),
      _ => false,
    };

    if file.format != 1 {
      return Err(format!("the list's format is {}, not 1", file.format));
    }

    if !https(&file.site) || !https(&file.report) || !file.blocked.iter().all(block) {
      return Err("the list's addresses or blocks do not hold".to_owned());
    }

    if let Some(one) = file.plugins.iter().find(|one| !holds(one)) {
      let named: String = one.repository.chars().take(NAME_MOST).collect();

      return Err(format!("the list's entry {named:?} does not hold"));
    }

    Ok(file)
  }
}

#[derive(Clone, Copy)]
enum Sort {
  Popular,
  Newest,
  Name,
}

/// What a search of the public lists asks for.
pub struct Search {
  words: Vec<String>,
  category: Option<String>,
  contents: Option<&'static str>,
  sort: Sort,
  adult: bool,
  from: usize,
}

impl Search {
  /// The search the query's parameters ask, or the parameter that does not read and why.
  pub fn read(query: impl Fn(&str) -> Option<String>) -> Result<Self, (&'static str, &'static str)> {
    let given = |name| query(name).map(|one| one.trim().to_owned()).filter(|one| !one.is_empty());
    let contents = match given("contents") {
      None => None,
      Some(asked) => Some(
        KINDS
          .into_iter()
          .find(|kind| *kind == asked)
          .ok_or(("contents", "contents is one kind of item"))?,
      ),
    };
    let sort = match given("sort").as_deref() {
      None | Some("popular") => Sort::Popular,
      Some("newest") => Sort::Newest,
      Some("name") => Sort::Name,
      Some(_) => return Err(("sort", "sort is popular, newest or name")),
    };
    let adult = match given("adult").as_deref() {
      None | Some("false") => false,
      Some("true") => true,
      Some(_) => return Err(("adult", "adult is true or false")),
    };
    let from = match given("cursor") {
      None => 0,
      Some(cursor) => cursor.parse().map_err(|_| ("cursor", "cursor is the one a page answered"))?,
    };
    let words = given("q").unwrap_or_default().to_lowercase();

    Ok(Self {
      words: words.split_whitespace().map(str::to_owned).collect(),
      category: given("category"),
      contents,
      sort,
      adult,
      from,
    })
  }

  fn takes(&self, one: &CataloguePublicPlugin) -> bool {
    let texts = || {
      [&one.name, &one.repository]
        .into_iter()
        .chain(one.titles.values())
        .chain(one.descriptions.values())
        .chain(&one.developer)
        .map(|text| text.to_lowercase())
    };

    (self.adult || !one.adult)
      && self
        .category
        .as_deref()
        .is_none_or(|asked| one.category.as_deref().unwrap_or(OTHER) == asked)
      && self.contents.is_none_or(|kind| one.kinds.get(kind).is_some_and(|count| *count > 0))
      && self.words.iter().all(|word| texts().any(|text| text.contains(word.as_str())))
  }

  // Every order ends in the repository's name, so a page's bounds hold from one call to the next.
  fn order(&self, found: &mut [CataloguePublicPlugin]) {
    let named = |one: &CataloguePublicPlugin| one.repository.to_ascii_lowercase();

    match self.sort {
      Sort::Popular => found.sort_by_cached_key(|one| (Reverse(one.stars), named(one))),
      Sort::Newest => found.sort_by_cached_key(|one| {
        (Reverse(DateTime::parse_from_rfc3339(&one.updated_at).ok()), named(one))
      }),
      Sort::Name => found.sort_by_cached_key(|one| (one.name.to_lowercase(), named(one))),
    }
  }
}

// The repositories and owners left out, in lower case.
#[derive(Default)]
struct Left {
  repositories: BTreeSet<String>,
  owners: BTreeSet<String>,
}

impl Left {
  fn leave(&mut self, named: &str) {
    let set = if named.contains('/') { &mut self.repositories } else { &mut self.owners };

    set.insert(named.to_ascii_lowercase());
  }

  fn holds(&self, repository: &str) -> bool {
    let owner = repository.split('/').next().unwrap_or_default();

    self.repositories.contains(repository) || self.owners.contains(owner)
  }
}

// One list switched on, as last read.
struct Listing {
  address: String,
  kept: Held,
  file: Option<Result<File, String>>,
}

// The lists switched on, those due a look read again, and what they and the installation leave out.
async fn lists(ground: &Ground) -> Result<(Left, Vec<Listing>), String> {
  let setting = setting(&ground.db).await?;
  let addresses: Vec<&str> =
    setting.lists.iter().filter(|list| list.on).map(|list| list.address.as_str()).collect();

  refresh(ground, &addresses).await?;

  let mut left = Left::default();
  let mut listings = Vec::new();

  for named in &setting.blocked {
    left.leave(named);
  }

  for address in addresses {
    let kept = held(&ground.db, address).await?;
    let file = (!kept.body.is_empty()).then(|| File::read(&kept.body));

    if let Some(Ok(file)) = &file {
      for block in &file.blocked {
        for named in block.repository.iter().chain(&block.owner) {
          left.leave(named);
        }
      }
    }

    listings.push(Listing {
      address: address.to_owned(),
      kept,
      file,
    });
  }

  Ok((left, listings))
}

/// What the lists and the installation say of one repository.
pub struct Standing {
  /// The installation or a list read leaves it out.
  pub blocked: bool,
  /// A list switched on names it.
  pub listed: bool,
}

/// How `<owner>/<name>` stands with the lists switched on, those due a look read again first.
pub async fn standing(ground: &Ground, repository: &str) -> Result<Standing, String> {
  let (left, listings) = lists(ground).await?;
  let listed = listings
    .iter()
    .filter_map(|list| list.file.as_ref()?.as_ref().ok())
    .any(|file| file.plugins.iter().any(|one| one.repository.eq_ignore_ascii_case(repository)));

  Ok(Standing {
    blocked: left.holds(&repository.to_ascii_lowercase()),
    listed,
  })
}

/// The page a search asks of the lists switched on, the lists due a look read again behind it.
pub async fn search(ground: &Ground, asked: &Search) -> Result<CataloguePublicPage, String> {
  let (left, listings) = lists(ground).await?;
  let mut found: BTreeMap<String, CataloguePublicPlugin> = BTreeMap::new();
  let mut adult = BTreeSet::new();
  let mut sources = Vec::new();

  for Listing {
    address,
    kept,
    file,
  } in listings
  {
    let mut source = CataloguePublicSource {
      address: address.clone(),
      title: None,
      site: None,
      report: None,
      topic: None,
      read_at: (kept.read_at > 0).then_some(kept.read_at),
      failure: (!kept.failure.is_empty()).then_some(kept.failure),
    };

    match file {
      Some(Ok(file)) => {
        source.title = Some(file.title);
        source.site = Some(file.site);
        source.report = Some(file.report);
        source.topic = Some(file.topic);

        for mut one in file.plugins {
          let key = one.repository.to_ascii_lowercase();

          if one.adult {
            adult.insert(key.clone());
          }

          found.entry(key).or_insert_with(|| {
            address.clone_into(&mut one.source);
            one
          });
        }
      }
      Some(Err(why)) => source.failure = Some(why),
      None => {}
    }

    sources.push(source);
  }

  let mut found: Vec<CataloguePublicPlugin> = found
    .into_iter()
    .filter(|(key, _)| !left.holds(key))
    .map(|(key, mut one)| {
      one.adult |= adult.contains(&key);
      one
    })
    .filter(|one| asked.takes(one))
    .collect();

  asked.order(&mut found);

  let total = found.len();
  let next = asked.from.saturating_add(PAGE);
  let items: Vec<CataloguePublicPlugin> = found.into_iter().skip(asked.from).take(PAGE).collect();

  remember(ground, &items);

  Ok(CataloguePublicPage {
    items,
    total: total as u64,
    next_cursor: (next < total).then(|| next.to_string()),
    sources,
  })
}

// Where a listed icon's bytes stand in its repository.
#[derive(Clone)]
struct Spot {
  repository: String,
  commit: String,
  path: String,
  kind: String,
}

impl Spot {
  fn of(one: &CataloguePublicPlugin) -> Option<(String, Self)> {
    let icon = one.icon.as_ref()?;
    let spot = Self {
      repository: one.repository.clone(),
      commit: one.commit.clone(),
      path: icon.path.clone(),
      kind: icon.kind.clone(),
    };

    Some((icon.sha256.clone(), spot))
  }

  fn address(&self, base: Option<&str>) -> Option<Url> {
    let mut url = Url::parse(base.unwrap_or("https://raw.githubusercontent.com")).ok()?;

    {
      let mut segments = url.path_segments_mut().ok()?;

      segments.pop_if_empty();

      if base.is_some() {
        segments.push(PICTURE_HOST);
      }

      segments
        .extend(self.repository.split('/'))
        .push(&self.commit)
        .extend(self.path.split('/'));
    }

    Some(url)
  }
}

// The icons of the pages searched, by the data root and the hash, so a page does not read the lists once for each.
type Spots = BTreeMap<(PathBuf, String), Vec<Spot>>;

static SPOTS: LazyLock<Mutex<Spots>> = LazyLock::new(Mutex::default);
static FAILED: LazyLock<Mutex<BTreeMap<String, Instant>>> = LazyLock::new(Mutex::default);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
  mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// What a setting or a list read anew leaves out is not to be fetched from memory.
fn forget_spots() {
  locked(&SPOTS).clear();
}

fn remember(ground: &Ground, items: &[CataloguePublicPlugin]) {
  let mut page: BTreeMap<String, Vec<Spot>> = BTreeMap::new();

  for (sha256, spot) in items.iter().filter_map(Spot::of) {
    page.entry(sha256).or_default().push(spot);
  }

  let mut spots = locked(&SPOTS);

  if spots.len() > REMEMBERED_MOST {
    spots.clear();
  }

  for (sha256, named) in page {
    spots.insert((ground.roots.data.clone(), sha256), named);
  }
}

// The entries of the lists switched on that name the hash, blocked repositories left out.
async fn named(ground: &Ground, sha256: &str) -> Result<Vec<Spot>, String> {
  let held = locked(&SPOTS).get(&(ground.roots.data.clone(), sha256.to_owned())).cloned();

  if let Some(spots) = held {
    return Ok(spots);
  }

  let (left, listings) = lists(ground).await?;

  Ok(
    listings
      .into_iter()
      .filter_map(|list| list.file?.ok())
      .flat_map(|file| file.plugins)
      .filter(|one| !left.holds(&one.repository.to_ascii_lowercase()))
      .filter_map(|one| Spot::of(&one))
      .filter(|(hash, _)| hash == sha256)
      .map(|(_, spot)| spot)
      .take(SPOTS_MOST)
      .collect(),
  )
}

// The bytes of one spot, kept only where they are the ones listed.
async fn fetched(url: Url, most: usize, sha256: &str) -> Result<Vec<u8>, String> {
  let unread = |why: reqwest::Error| format!("the icon was not read: {why}");
  let mut answer = CLIENT.get(url).timeout(WAIT).send().await.map_err(unread)?;

  if answer.status() != StatusCode::OK {
    return Err(format!("the icon answered {}", answer.status()));
  }

  let mut body = Vec::new();

  while let Some(chunk) = answer.chunk().await.map_err(unread)? {
    if body.len() + chunk.len() > most {
      return Err(format!("the icon holds more than {most} bytes"));
    }

    body.extend_from_slice(&chunk);
  }

  if hex::encode(Sha256::digest(&body)) != sha256 {
    return Err("the icon is not the bytes its list names".to_owned());
  }

  Ok(body)
}

/// A kept picture's type and bytes, a listed icon not yet kept fetched from its repository first; a fetch that
/// failed is not tried again for ten minutes.
pub async fn picture(ground: &Ground, sha256: &str) -> Result<Option<(String, Vec<u8>)>, String> {
  if let Some(kept) = catalogue_pictures::read(ground, sha256).await {
    return Ok(Some(kept));
  }

  let base = ground.vars().get(PICTURE_BASE).map(String::as_str);

  for spot in named(ground, sha256).await? {
    let Some(url) = spot.address(base) else {
      continue;
    };
    let address = url.to_string();

    if locked(&FAILED).get(&address).is_some_and(|at| at.elapsed() < FAILED_FOR) {
      continue;
    }

    let most = if spot.kind == catalogue_pictures::SVG { SVG_ICON_MOST } else { RASTER_ICON_MOST };

    match fetched(url, most, sha256).await {
      Ok(bytes) => {
        if let Err(why) = catalogue_pictures::keep(ground, &spot.kind, &bytes).await {
          eprintln!("catalogue: the icon of {} was not kept: {why}", spot.repository);
        }

        return Ok(Some((spot.kind, bytes)));
      }
      Err(why) => {
        eprintln!("catalogue: {address}: {why}");

        let mut failed = locked(&FAILED);

        failed.retain(|_, at| at.elapsed() < FAILED_FOR);
        failed.insert(address, Instant::now());
      }
    }
  }

  Ok(None)
}
