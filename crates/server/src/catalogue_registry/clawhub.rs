//! The ClawHub adapter. Every read of a skill names its publisher, since a slug alone is not unique there.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use bmo_agency_client::{CatalogueRegistryHit, CatalogueRegistryHits, CatalogueRegistryVerdict};
use reqwest::redirect::Policy;
use reqwest::{Client, StatusCode, Url, header};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::catalogue::Fault;
use crate::catalogue_github::{FILE_MOST, word};
use crate::catalogue_registry::{Described, Listed};
use crate::places::Ground;

pub const ID: &str = "clawhub";
pub const TITLE: &str = "ClawHub";
/// Where the canonical pages stand, whatever address the reads go to.
pub const SITE: &str = "https://clawhub.ai";
pub const ATTACHED_BY_DEFAULT: bool = true;

/// The setting naming another address the API is read at.
const BASE: &str = "BMO_CATALOGUE_CLAWHUB_BASE";

const WAIT: Duration = Duration::from_secs(30);
const PAGE: &str = "24";
const ANSWER_MOST: usize = 4 * 1024 * 1024;
const KEPT_FOR: Duration = Duration::from_secs(5 * 60);
const KEPT_MOST: usize = 256;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Found {
  results: Vec<Hit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listing {
  items: Vec<Hit>,
  next_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
  owner_handle: Option<String>,
  slug: String,
  display_name: Option<String>,
  summary: Option<String>,
  latest_version: Option<Named>,
}

#[derive(Deserialize)]
struct Named {
  version: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Skill {
  owner: Owner,
  latest_version: Option<Named>,
  moderation: Option<Moderation>,
}

#[derive(Deserialize)]
struct Owner {
  handle: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Moderation {
  #[serde(default)]
  is_suspicious: bool,
  #[serde(default)]
  is_malware_blocked: bool,
  summary: Option<String>,
}

#[derive(Deserialize)]
struct Versioned {
  version: Version,
}

#[derive(Deserialize)]
struct Version {
  files: Vec<File>,
  security: Option<Security>,
}

#[derive(Deserialize)]
struct File {
  path: String,
  size: u64,
  sha256: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Security {
  status: Option<String>,
  #[serde(default)]
  has_scan_result: bool,
  scanners: Option<Scanners>,
}

#[derive(Deserialize)]
struct Scanners {
  llm: Option<Scanner>,
}

#[derive(Deserialize)]
struct Scanner {
  summary: Option<String>,
}

// The API's address for these path segments and query pairs, each escaped by the URL library.
fn address(ground: &Ground, segments: &[&str], query: &[(&str, &str)]) -> Result<Url, Fault> {
  let base = ground.vars().get(BASE).map_or(SITE, String::as_str);
  let no_address = || Fault::BadRequest(format!("{base} is no address of {TITLE}"));
  let mut url = Url::parse(base).map_err(|_| no_address())?;

  url
    .path_segments_mut()
    .map_err(|()| no_address())?
    .pop_if_empty()
    .extend(["api", "v1"])
    .extend(segments);

  if !query.is_empty() {
    url.query_pairs_mut().extend_pairs(query);
  }

  Ok(url)
}

async fn get(url: Url, most: usize) -> Result<Vec<u8>, Fault> {
  // A redirect is not followed: no answer of the registry sends the server to another address.
  static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
      .redirect(Policy::none())
      .build()
      .expect("a client of no redirects builds")
  });

  let unread = |why: reqwest::Error| Fault::BadRequest(format!("{TITLE} was not read: {why}"));
  let mut answer = CLIENT.get(url).timeout(WAIT).send().await.map_err(unread)?;

  match answer.status() {
    StatusCode::NOT_FOUND => return Err(Fault::NotFound(format!("{TITLE} holds no such skill"))),
    StatusCode::TOO_MANY_REQUESTS => {
      let after = answer.headers().get(header::RETRY_AFTER).and_then(|one| one.to_str().ok());

      return Err(Fault::RateLimited(match after {
        Some(after) => format!("{TITLE} refuses more calls for now; Retry-After: {after}"),
        None => format!("{TITLE} refuses more calls for now"),
      }));
    }
    status if !status.is_success() => {
      return Err(Fault::BadRequest(format!("{TITLE} answered {status}")));
    }
    _ => {}
  }

  let mut body = Vec::new();
  while let Some(chunk) = answer.chunk().await.map_err(unread)? {
    if body.len() + chunk.len() > most {
      return Err(Fault::BadRequest(format!("{TITLE} answered more than {most} bytes")));
    }

    body.extend_from_slice(&chunk);
  }

  Ok(body)
}

fn read<T: DeserializeOwned>(body: &[u8]) -> Result<T, Fault> {
  serde_json::from_slice(body)
    .map_err(|why| Fault::BadRequest(format!("the answer of {TITLE} does not read: {why}")))
}

// A read answered from what the same address said a few minutes ago, where it did.
async fn kept<T: DeserializeOwned>(url: Url) -> Result<T, Fault> {
  // Each answer's body beside the moment it was read.
  type Kept = HashMap<Url, (Instant, Vec<u8>)>;
  static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);

  let held = {
    let kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    kept.get(&url).filter(|(at, _)| at.elapsed() < KEPT_FOR).map(|(_, body)| body.clone())
  };

  if let Some(body) = held {
    return read(&body);
  }

  let body = get(url.clone(), ANSWER_MOST).await?;
  let answer = read(&body)?;
  let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

  kept.retain(|_, (at, _)| at.elapsed() < KEPT_FOR);

  if kept.len() >= KEPT_MOST {
    kept.clear();
  }

  kept.insert(url, (Instant::now(), body));
  Ok(answer)
}

// A version: a word, with at most the one `+` a semver's build part opens.
fn version_word(one: &str) -> bool {
  let mut parts = one.splitn(2, '+');

  parts.all(word)
}

// The names checked before any address is built of them.
fn named(publisher: &str, slug: &str, version: Option<&str>) -> Result<(), Fault> {
  if !word(publisher) || !word(slug) {
    return Err(Fault::BadRequest(format!("{publisher:?}/{slug:?} names no skill of {TITLE}")));
  }

  match version {
    Some(version) if !version_word(version) => {
      Err(Fault::BadRequest(format!("{version:?} is no version of {TITLE}")))
    }
    _ => Ok(()),
  }
}

fn page(publisher: &str, slug: &str) -> String {
  format!("{SITE}/{publisher}/skills/{slug}")
}

// A listed skill, left out where its names could not be asked for again.
fn hit(one: Hit) -> Option<CatalogueRegistryHit> {
  let publisher = one.owner_handle?;

  named(&publisher, &one.slug, None).ok()?;

  Some(CatalogueRegistryHit {
    title: one.display_name.unwrap_or_else(|| one.slug.clone()),
    summary: one.summary.unwrap_or_default(),
    version: one.latest_version.map(|latest| latest.version),
    page: page(&publisher, &one.slug),
    publisher,
    slug: one.slug,
  })
}

/// The skills of a query, or the most downloaded ones a page at a time for an empty one: ClawHub's search has no
/// cursor.
pub async fn search(
  ground: &Ground,
  query: &str,
  cursor: Option<&str>,
) -> Result<CatalogueRegistryHits, Fault> {
  let query = query.trim();
  let (hits, next_cursor) = if query.is_empty() {
    let mut pairs = vec![("sort", "downloads"), ("limit", PAGE)];

    pairs.extend(cursor.map(|cursor| ("cursor", cursor)));

    let listing: Listing = kept(address(ground, &["skills"], &pairs)?).await?;

    (listing.items, listing.next_cursor)
  } else {
    let found: Found = kept(address(ground, &["search"], &[("q", query), ("limit", PAGE)])?).await?;

    (found.results, None)
  };

  Ok(CatalogueRegistryHits {
    items: hits.into_iter().filter_map(hit).collect(),
    next_cursor,
  })
}

// The registry's own judgement: its malware block or a malicious scan first, then any doubt, and clean only where
// a scan ran.
fn verdict(
  moderation: Option<Moderation>,
  security: Option<Security>,
  page: String,
) -> CatalogueRegistryVerdict {
  let status = security.as_ref().and_then(|one| one.status.as_deref()).unwrap_or_default();
  let blocked = moderation.as_ref().is_some_and(|one| one.is_malware_blocked);
  let doubted = moderation.as_ref().is_some_and(|one| one.is_suspicious);
  let state = if blocked || status == "malicious" {
    "malicious"
  } else if doubted || status == "suspicious" {
    "suspicious"
  } else if status == "clean" && security.as_ref().is_some_and(|one| one.has_scan_result) {
    "clean"
  } else {
    "unscanned"
  };
  let scanned = security.and_then(|one| one.scanners?.llm?.summary);
  let summary = moderation.and_then(|one| one.summary).or(scanned).unwrap_or_default();

  CatalogueRegistryVerdict {
    state: state.to_owned(),
    summary,
    page,
  }
}

/// One version of a publisher's skill, the newest where none is named. The skill itself is asked every time, so the
/// newest version and a malware block are never a kept answer.
pub async fn describe(
  ground: &Ground,
  publisher: &str,
  slug: &str,
  version: Option<&str>,
) -> Result<Described, Fault> {
  named(publisher, slug, version)?;

  let owned = [("ownerHandle", publisher)];
  let skill: Skill = read(&get(address(ground, &["skills", slug], &owned)?, ANSWER_MOST).await?)?;

  if !skill.owner.handle.eq_ignore_ascii_case(publisher) {
    return Err(Fault::NotFound(format!("{TITLE} holds no {slug} of {publisher}")));
  }

  let version = match version {
    Some(version) => version.to_owned(),
    None => skill
      .latest_version
      .map(|latest| latest.version)
      .filter(|version| version_word(version))
      .ok_or_else(|| Fault::BadRequest(format!("{TITLE} names no version of {slug}")))?,
  };
  let held: Versioned = kept(address(ground, &["skills", slug, "versions", &version], &owned)?).await?;
  let page = page(publisher, slug);

  Ok(Described {
    publisher: publisher.to_owned(),
    slug: slug.to_owned(),
    version,
    verdict: verdict(skill.moderation, held.version.security, page.clone()),
    files: held
      .version
      .files
      .into_iter()
      .map(|one| Listed {
        path: one.path,
        size: one.size,
        sha256: one.sha256,
      })
      .collect(),
    page,
  })
}

/// The exact bytes of one file of a version.
pub async fn file(
  ground: &Ground,
  publisher: &str,
  slug: &str,
  version: &str,
  path: &str,
) -> Result<Vec<u8>, Fault> {
  named(publisher, slug, Some(version))?;

  let pairs = [("path", path), ("version", version), ("ownerHandle", publisher)];

  get(address(ground, &["skills", slug, "file"], &pairs)?, FILE_MOST).await
}
