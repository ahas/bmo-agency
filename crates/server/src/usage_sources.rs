//! A person's own usage sources (docs/usage-sources.md): an address that answers usage figures in the platform's
//! one form, read on a clock, its last reading kept beside it. Agency knows no service behind an address; it reads
//! the form and nothing else. A reading never reaches a road, a supply or a judgement: it is figures for the
//! person who added the source to read.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use chrono::DateTime;
use sea_orm::DatabaseConnection;
use serde::Deserialize;
use serde_json::{Value, json};
use store::{all, run};

use crate::clock::every;
use crate::now_ms;
use crate::places::Ground;

/// How often every source that is on is read.
pub const READ_PASS: Duration = Duration::from_secs(60);

/// How long one read waits for its answer.
pub const READ_WAIT: Duration = Duration::from_secs(15);

/// The most bytes an answer may carry.
pub const ANSWER_MOST: usize = 64 * 1024;

/// The most meters one answer may carry.
pub const METERS_MOST: usize = 16;

/// The most characters a source's or a meter's name may carry.
pub const NAME_MOST: usize = 80;

/// The most characters a meter's unit may carry.
pub const UNIT_MOST: usize = 24;

/// The most sources one person keeps.
pub const SOURCES_MOST: i64 = 10;

/// One meter of an answer as the form states it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MeterIn {
  name: String,
  used: f64,
  #[serde(default)]
  limit: Option<f64>,
  #[serde(default)]
  remaining: Option<f64>,
  #[serde(default)]
  unit: Option<String>,
  #[serde(default)]
  resets_at: Option<Value>,
}

/// An answer as the form states it.
#[derive(Debug, Deserialize)]
struct AnswerIn {
  meters: Vec<MeterIn>,
}

/// One meter as agency keeps and answers it.
#[derive(Clone, Debug, PartialEq)]
pub struct Meter {
  pub name: String,
  pub used: f64,
  pub limit: Option<f64>,
  pub remaining: Option<f64>,
  pub unit: Option<String>,
  /// Epoch seconds.
  pub resets_at: Option<i64>,
}

impl Meter {
  /// As the routes answer it and the store keeps it.
  pub fn view(&self) -> Value {
    json!({
      "name": self.name,
      "used": self.used,
      "limit": self.limit,
      "remaining": self.remaining,
      "unit": self.unit,
      "resetsAt": self.resets_at,
    })
  }
}

fn figure(value: f64, what: &str) -> Result<f64, String> {
  (value.is_finite() && value >= 0.0)
    .then_some(value)
    .ok_or_else(|| format!("{what} is not a figure from 0"))
}

// A moment the form states: an RFC 3339 text or epoch seconds.
fn moment(value: &Value) -> Result<Option<i64>, String> {
  match value {
    Value::Null => Ok(None),
    Value::String(text) => DateTime::parse_from_rfc3339(text.trim())
      .map(|at| Some(at.timestamp()))
      .map_err(|_| "resetsAt is no RFC 3339 moment".to_owned()),
    Value::Number(number) => number
      .as_f64()
      .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
      .map(|seconds| Some(seconds as i64))
      .ok_or_else(|| "resetsAt is no moment in epoch seconds".to_owned()),
    _ => Err("resetsAt is neither a text nor a number".to_owned()),
  }
}

fn name_of(text: &str, what: &str) -> Result<String, String> {
  let name = text.trim();

  if name.is_empty() || name.chars().count() > NAME_MOST {
    return Err(format!("{what} is not 1 to {NAME_MOST} characters"));
  }

  Ok(name.to_owned())
}

/// The meters an answer's body states, or why it is not the form: a JSON object whose `meters` holds 1 to
/// `METERS_MOST` meters, each a name, `used`, and where stated `limit`, `remaining`, `unit` and `resetsAt`. What
/// is left where the limit is stated and `remaining` is not is the limit less what was used, never below nought.
pub fn meters_of(body: &[u8]) -> Result<Vec<Meter>, String> {
  let answer: AnswerIn =
    serde_json::from_slice(body).map_err(|why| format!("the answer is not the form: {why}"))?;

  if answer.meters.is_empty() || answer.meters.len() > METERS_MOST {
    return Err(format!("the answer holds not 1 to {METERS_MOST} meters"));
  }

  answer
    .meters
    .into_iter()
    .map(|meter| {
      let name = name_of(&meter.name, "a meter's name")?;
      let used = figure(meter.used, "used")?;
      let limit = meter.limit.map(|limit| figure(limit, "limit")).transpose()?;
      let remaining = match meter.remaining {
        Some(remaining) => Some(figure(remaining, "remaining")?),
        None => limit.map(|limit| (limit - used).max(0.0)),
      };
      let unit = meter
        .unit
        .map(|unit| unit.trim().to_owned())
        .filter(|unit| !unit.is_empty())
        .map(|unit| {
          if unit.chars().count() > UNIT_MOST {
            Err(format!("a meter's unit is longer than {UNIT_MOST} characters"))
          } else {
            Ok(unit)
          }
        })
        .transpose()?;
      let resets_at = meter.resets_at.as_ref().map(moment).transpose()?.flatten();

      Ok(Meter {
        name,
        used,
        limit,
        remaining,
        unit,
        resets_at,
      })
    })
    .collect()
}

/// A source's name as the person gave it, trimmed, or none where it is not 1 to `NAME_MOST` characters.
pub fn checked_name(name: &str) -> Option<String> {
  name_of(name, "the name").ok()
}

/// A source's address: http or https with a host, and no credentials and no fragment; its text as the URL parser
/// writes it.
pub fn checked_url(address: &str) -> Option<url::Url> {
  let parsed = url::Url::parse(address.trim()).ok()?;

  (matches!(parsed.scheme(), "http" | "https")
    && parsed.host_str().is_some_and(|host| !host.is_empty())
    && parsed.username().is_empty()
    && parsed.password().is_none()
    && parsed.fragment().is_none())
  .then_some(parsed)
}

/// Whether an address of the internet's: none of this machine's loopback, a private, link-local, shared or
/// unspecified network, nor a multicast or broadcast address.
pub fn public(address: IpAddr) -> bool {
  match address {
    IpAddr::V4(v4) => {
      let [first, second, ..] = v4.octets();

      !(v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_documentation()
        || first == 0
        || (first == 100 && (64..128).contains(&second)))
    }
    IpAddr::V6(v6) => {
      if let Some(v4) = v6.to_ipv4_mapped() {
        return public(IpAddr::V4(v4));
      }

      let head = v6.segments()[0];

      !(v6.is_loopback()
        || v6.is_unspecified()
        || v6.is_multicast()
        || (head & 0xfe00) == 0xfc00
        || (head & 0xffc0) == 0xfe80)
    }
  }
}

/// The addresses a source's host stands at, refused where `public_only` and any of them is not the internet's.
pub async fn reach(address: &url::Url, public_only: bool) -> Result<Vec<std::net::SocketAddr>, String> {
  let host = address.host_str().ok_or("the address names no host")?;
  let port = address.port_or_known_default().ok_or("the address names no port")?;
  let host = host.trim_start_matches('[').trim_end_matches(']');
  let found: Vec<_> = tokio::net::lookup_host((host, port))
    .await
    .map_err(|_| format!("{host} does not resolve"))?
    .collect();

  if found.is_empty() {
    return Err(format!("{host} does not resolve"));
  }

  if public_only && found.iter().any(|at| !public(at.ip())) {
    return Err(format!("{host} stands on a private network"));
  }

  Ok(found)
}

/// One source as its reader takes it.
struct Source {
  id: i64,
  owner: i64,
  url: String,
  secret: Option<String>,
}

// The key a source's secret holds, read from the owner's own space and dropped once the request is sent.
async fn key_of(ground: &Ground, owner: i64, secret: &str) -> Result<String, String> {
  let spaces = crate::secret_spaces::of_person(ground, &owner.to_string()).await;
  let space = crate::secret_spaces::holding(&spaces, &ground.roots.data, secret)
    .ok_or("the owner has no secret space")?;
  let path = crate::control::claude_account_changes::secret_path(&ground.roots.data, &space, secret)
    .ok_or("the key's name is not a plain name")?;

  harness_providers::balance::key_in_file(&path)
}

// One read of a source: its meters, or why there are none.
async fn read(ground: &Ground, source: &Source, public_only: bool) -> Result<Vec<Meter>, String> {
  let address = checked_url(&source.url).ok_or("the address is not one")?;
  let host = address.host_str().unwrap_or_default().to_owned();
  let found = reach(&address, public_only).await?;
  let mut client = reqwest::Client::builder()
    .timeout(READ_WAIT)
    .redirect(reqwest::redirect::Policy::none())
    .no_proxy();

  // The request goes to the addresses just checked, so a name resolving elsewhere a moment later is not followed.
  if address.host().is_some_and(|host| matches!(host, url::Host::Domain(_))) {
    client = client.resolve_to_addrs(&host, &found);
  }

  let client = client.build().map_err(|why| format!("no client: {why}"))?;
  let mut request = client.get(address).header("accept", "application/json");

  if let Some(secret) = source.secret.as_deref() {
    request = request.bearer_auth(key_of(ground, source.owner, secret).await?);
  }

  let mut answer = request.send().await.map_err(|why| {
    if why.is_timeout() {
      "the address did not answer in time".to_owned()
    } else {
      "the address could not be reached".to_owned()
    }
  })?;

  if !answer.status().is_success() {
    return Err(format!("the address answered {}", answer.status().as_u16()));
  }

  let mut body = Vec::new();

  while let Some(chunk) = answer.chunk().await.map_err(|_| "the answer broke off".to_owned())? {
    body.extend_from_slice(&chunk);

    if body.len() > ANSWER_MOST {
      return Err(format!("the answer is longer than {ANSWER_MOST} bytes"));
    }
  }

  meters_of(&body)
}

/// Each source read once now and its outcome kept: a reading replaces the last, and a failure is kept beside the
/// last reading, which stands. A person the relations do not answer `admin` on the platform reaches the internet's
/// addresses alone, and so does one whose standing went unanswered.
async fn read_and_keep(ground: &Ground, source: &Source) -> Result<(), String> {
  let platform = crate::relations::is_admin(ground, source.owner).await.unwrap_or_else(|why| {
    eprintln!("usage source {}: its owner's standing went unanswered: {why}", source.id);
    false
  });
  let outcome = read(ground, source, !platform).await;
  let at = now_ms();

  match outcome {
    Ok(meters) => {
      let kept = Value::Array(meters.iter().map(Meter::view).collect()).to_string();

      run(
        &ground.db,
        r#"UPDATE "usage_sources" SET "meters" = $2, "read_at" = $3, "failure" = NULL, "failed_at" = NULL
           WHERE "id" = $1"#,
        vec![source.id.into(), kept.into(), at.into()],
      )
      .await
      .map_err(|why| why.to_string())?;
    }
    Err(failure) => {
      run(
        &ground.db,
        r#"UPDATE "usage_sources" SET "failure" = $2, "failed_at" = $3 WHERE "id" = $1"#,
        vec![source.id.into(), failure.into(), at.into()],
      )
      .await
      .map_err(|why| why.to_string())?;
    }
  }

  Ok(())
}

async fn sources(db: &DatabaseConnection, only: Option<i64>) -> Result<Vec<Source>, String> {
  let rows = all(
    db,
    r#"SELECT "id", "owner_account", "url", "secret" FROM "usage_sources"
       WHERE "enabled" AND ($1::bigint IS NULL OR "id" = $1) ORDER BY "id""#,
    vec![only.into()],
  )
  .await
  .map_err(|why| why.to_string())?;

  rows
    .iter()
    .map(|row| {
      Ok(Source {
        id: row.try_get("", "id")?,
        owner: row.try_get("", "owner_account")?,
        url: row.try_get("", "url")?,
        secret: row.try_get("", "secret")?,
      })
    })
    .collect::<Result<_, sea_orm::DbErr>>()
    .map_err(|why| why.to_string())
}

/// Every source that is on read once, or the one `only` names where it is on.
pub async fn pass(ground: &Ground, only: Option<i64>) -> Result<(), String> {
  let found = sources(&ground.db, only).await?;

  futures_util::future::join_all(found.iter().map(|source| read_and_keep(ground, source)))
    .await
    .into_iter()
    .collect()
}

/// The sources' clock, from the process's start.
pub async fn keep(ground: Arc<Ground>) {
  every("usage sources", Duration::ZERO, READ_PASS, move || {
    let ground = ground.clone();

    async move { pass(&ground, None).await }
  })
  .await;
}
