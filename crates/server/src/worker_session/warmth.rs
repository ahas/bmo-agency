//! Whether a worker's session is still warm (docs/sessions.md, 「A worker's session per model」): the time
//! since its last answer against the cache lifetime its provider declares for its model, judged by the
//! `usage-windows` crate. Agency keeps no cache measurement of its own. Whether a cold session is cheaper
//! opened anew than resumed is judged here too, on what its record says it carries.

use std::path::Path;

use harness_providers::provider;
use policy::pool_warm::POOL_WARM;
use policy::resident_run::RESIDENT_RUN;
use serde_json::Value;

use crate::Refusal;
use crate::control::claude_accounts::login_homes;
use crate::door::record::{Carried, carried, model_answered, stamp_ms};
use crate::lines::fault;
use crate::places::Ground;

pub use usage_windows::lifetime::{record_ttl_ms, warm};

// The minutes a provider declares a model's cache lives for; none where it declares none.
fn declared_minutes(mode: &str, model: &str) -> Option<i64> {
  provider(mode).and_then(|provider| provider.cache_minutes(model))
}

/// The cache lifetime of a session on a provider and model, in milliseconds: the one the provider declares
/// for the model; none where it declares none.
pub fn lifetime_ms(mode: &str, model: &str) -> Option<i64> {
  usage_windows::lifetime::lifetime_ms(declared_minutes(mode, model))
}

/// The lifetime a session set aside is judged warm by: its cache lifetime, or an hour where none is
/// declared.
pub fn set_aside_lifetime_ms(mode: &str, model: &str) -> i64 {
  usage_windows::lifetime::set_aside_lifetime_ms(declared_minutes(mode, model))
}

/// When the last answer `records` hold was given, where at `now_ms` its cache is inside the last minutes before
/// it cools: a line put in then is read from the cache and keeps it. None where the cache is not that old or has
/// cooled, or the answer's model declares no lifetime.
pub fn cooling(mode: &str, records: &[Value], now_ms: i64) -> Option<i64> {
  let answer = records.iter().rev().find(|record| model_answered(record))?;
  let at = stamp_ms(answer)?;
  let lifetime = lifetime_ms(mode, answer.pointer("/message/model")?.as_str()?)?;
  let due = now_ms - at >= lifetime - POOL_WARM.margin_minutes * 60_000;

  (due && warm(at, now_ms, lifetime)).then_some(at)
}

/// Whether a new session costs less at `now_ms` than resuming the one `record` keeps: its last answer is past
/// the cache lifetime and its last request carries more than `reopen_tokens` beyond its first. A model with no
/// lifetime and a record with no answer are resumed.
pub fn reopens(mode: &str, model: &str, record: &Path, now_ms: i64) -> bool {
  carried(record).is_some_and(|held| cold_and_grown(mode, model, held, now_ms))
}

/// `reopens` of a session by its id, run in `cwd`: its record is looked for where its provider keeps it, under
/// every login's home, and of several the one answered last is judged.
pub async fn session_reopens(
  ground: &Ground,
  mode: &str,
  model: &str,
  cwd: &Path,
  session: &str,
  now_ms: i64,
) -> Result<bool, Refusal> {
  let Some(provider) = provider(mode) else { return Ok(false) };
  let machine = ground.machine();
  let logins = login_homes(&ground.db, &machine).await.map_err(|refused| fault(refused.error))?;
  let held = provider
    .session_records(&machine, &logins, cwd, session, model)
    .iter()
    .filter(|path| path.is_file())
    .filter_map(|path| carried(path))
    .max_by_key(|held| held.last_answered_ms);

  Ok(held.is_some_and(|held| cold_and_grown(mode, model, held, now_ms)))
}

fn cold_and_grown(mode: &str, model: &str, held: Carried, now_ms: i64) -> bool {
  lifetime_ms(mode, model).is_some_and(|lifetime| !warm(held.last_answered_ms, now_ms, lifetime))
    && held.last_tokens - held.first_tokens > RESIDENT_RUN.reopen_tokens
}
