//! The calls on a permit's key (docs/paid-calls.md): the key opens one model's request routes alone, each call is
//! counted against the permit before it is sent, and nothing of the request may take it past the model or the
//! price the permit was granted for.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::http::header::{CONTENT_TYPE, HeaderName};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, Uri};
use axum::response::Response;
use policy::paid_calls::PAID_CALLS;
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};
use serde_json::Value;
use sqlx::{Connection, Row};
use store::{Fault, one, open_read, run};

use crate::costs::Records;
use crate::front::openai_error;
use crate::streams::SESSION_HEADER;
use crate::supply::digest;

/// The header the front names a permit's call in to the costs hook, in place of any a caller sends.
pub const PAID_CALL_HEADER: &str = "x-bmo-paid-call";

// The headers by which LiteLLM takes a request's own retries, fallbacks and limits.
const LITELLM_HEADERS: &str = "x-litellm-";

fn now_ms() -> i64 {
  SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

/// The permit a key is, as the store held it when the key was looked up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permit {
  pub id: i64,
  pub account: i64,
  model: String,
}

/// Why a permit's call is not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
  Ended,
  Spent,
  Unpriced,
  CostUnknown,
  Route,
  Model,
  Field,
  Unread,
}

impl Refused {
  pub fn response(self) -> Response {
    let words = &PAID_CALLS.gateway;
    let (status, said, code) = match self {
      Refused::Ended => (StatusCode::UNAUTHORIZED, &words.ended, "permit-ended"),
      Refused::Spent => (StatusCode::PAYMENT_REQUIRED, &words.spent, "permit-spent"),
      Refused::Unpriced => (StatusCode::PAYMENT_REQUIRED, &words.unpriced, "permit-price-unknown"),
      Refused::CostUnknown => (StatusCode::TOO_MANY_REQUESTS, &words.pending, "permit-cost-unknown"),
      Refused::Route => (StatusCode::FORBIDDEN, &words.route, "permit-route"),
      Refused::Model => (StatusCode::FORBIDDEN, &words.model, "permit-model"),
      Refused::Field => (StatusCode::BAD_REQUEST, &words.field, "permit-field"),
      Refused::Unread => (StatusCode::SERVICE_UNAVAILABLE, &words.unread, "permit-unread"),
    };
    let kind = match status {
      StatusCode::UNAUTHORIZED => "authentication_error",
      StatusCode::PAYMENT_REQUIRED | StatusCode::TOO_MANY_REQUESTS => "insufficient_quota",
      StatusCode::SERVICE_UNAVAILABLE => "api_error",
      _ => "invalid_request_error",
    };

    openai_error(status, said, kind, code)
  }
}

/// The permit whose granted key this is, ended or not, as the store says now.
pub async fn of_key(address: &str, key: &str) -> Result<Option<(Permit, bool)>, sqlx::Error> {
  let mut store = open_read(address).await?;
  let read = sqlx::query(
    "SELECT id, account, model, expires_at, closed_at FROM paid_call_permits WHERE key_hash = $1",
  )
  .bind(digest(key))
  .fetch_optional(&mut store)
  .await
  .and_then(|row| {
    row
      .map(|row| {
        let ended = row.try_get::<Option<i64>, _>("closed_at")?.is_some()
          || row.try_get::<Option<i64>, _>("expires_at")?.is_none_or(|at| at <= now_ms());
        let permit = Permit {
          id: row.try_get("id")?,
          account: row.try_get("account")?,
          model: row.try_get("model")?,
        };

        Ok((permit, ended))
      })
      .transpose()
  });
  let _ = store.close().await;
  read
}

impl Permit {
  /// Why a request naming `model` with this body is not one the permit covers, where it is not.
  pub fn refuses(&self, model: Option<&str>, body: &[u8]) -> Option<Refused> {
    if model != Some(self.model.as_str()) {
      return Some(Refused::Model);
    }
    let Ok(Value::Object(fields)) = serde_json::from_slice::<Value>(body) else {
      return Some(Refused::Field);
    };
    let overrides = PAID_CALLS.refused_fields.iter().any(|field| fields.contains_key(field));
    // A tool that runs another model inside the request, at that model's price.
    let advised = fields.get("tools").and_then(Value::as_array).is_some_and(|tools| {
      tools
        .iter()
        .any(|tool| tool["type"].as_str().is_some_and(|kind| kind.starts_with("advisor_")))
    });

    (overrides || advised).then_some(Refused::Field)
  }
}

/// A permit's request with what would tie it to a run or session, or change what is asked, taken off: its
/// query, which LiteLLM reads a model from ahead of the body's, LiteLLM's own headers, and its content type,
/// since a body read here as JSON must not be read there as a form.
pub fn strip(parts: &mut Parts) {
  let ours = [HeaderName::from_static("x-bmo-run"), HeaderName::from_static(SESSION_HEADER)];
  let litellm: Vec<HeaderName> = parts
    .headers
    .keys()
    .filter(|name| name.as_str().starts_with(LITELLM_HEADERS))
    .cloned()
    .collect();

  for name in ours.into_iter().chain(litellm) {
    parts.headers.remove(name);
  }
  parts.headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
  parts.uri = parts.uri.path().parse::<Uri>().expect("a path read off a request");
}

// What one permit holds and has spent, its row locked until the transaction ends.
struct Standing {
  calls: i64,
  usd_micros: Option<i64>,
  used: i64,
  spent_micros: i64,
  unpriced: i64,
  pending: i64,
}

async fn standing(db: &impl ConnectionTrait, permit: i64) -> Result<Option<Standing>, Fault> {
  let Some(row) = one(
    db,
    r#"SELECT "calls", "usd_micros" FROM "paid_call_permits"
       WHERE "id" = $1 AND "closed_at" IS NULL AND "expires_at" > $2 FOR UPDATE"#,
    vec![permit.into(), now_ms().into()],
  )
  .await?
  else {
    return Ok(None);
  };
  let sums = one(
    db,
    r#"SELECT COUNT(*) AS "used",
         COALESCE(SUM("cost_micros"), 0)::bigint AS "spent_micros",
         COUNT(*) FILTER (WHERE "cost_at" IS NOT NULL AND "cost_micros" IS NULL AND "status" IS NOT NULL)
           AS "unpriced",
         COUNT(*) FILTER (WHERE "cost_at" IS NULL OR ("cost_micros" IS NULL AND "status" IS NULL)) AS "pending"
       FROM "paid_calls" WHERE "permit" = $1"#,
    vec![permit.into()],
  )
  .await?
  .ok_or_else(|| Fault::new("the permit's calls were not counted"))?;

  Ok(Some(Standing {
    calls: row.try_get("", "calls")?,
    usd_micros: row.try_get("", "usd_micros")?,
    used: sums.try_get("", "used")?,
    spent_micros: sums.try_get("", "spent_micros")?,
    unpriced: sums.try_get("", "unpriced")?,
    pending: sums.try_get("", "pending")?,
  }))
}

// One look at the permit under its lock: the call written, or none while the cost of one before it is awaited.
async fn taken(db: &DatabaseConnection, permit: i64) -> Result<Result<Option<i64>, Refused>, Fault> {
  let held = db.begin().await?;
  let Some(now) = standing(&held, permit).await? else {
    return Ok(Err(Refused::Ended));
  };

  if now.used >= now.calls || now.usd_micros.is_some_and(|most| now.spent_micros >= most) {
    return Ok(Err(Refused::Spent));
  }
  // An amount holds only where each call's cost is known before the next one goes.
  if now.usd_micros.is_some() {
    if now.unpriced > 0 {
      return Ok(Err(Refused::Unpriced));
    }
    if now.pending > 0 {
      return Ok(Ok(None));
    }
  }
  let written = one(
    &held,
    r#"INSERT INTO "paid_calls" ("permit", "sent_at") VALUES ($1, $2) RETURNING "id""#,
    vec![permit.into(), now_ms().into()],
  )
  .await?
  .ok_or_else(|| Fault::new("the call's number was not answered"))?;
  let call = written.try_get("", "id")?;

  held.commit().await?;

  Ok(Ok(Some(call)))
}

/// A call counted against the permit, waiting at most the records' span for the cost an amount is judged by.
pub async fn admit(records: &Records, permit: i64) -> Result<i64, Refused> {
  let db = records.db();
  let until = Instant::now() + records.cost_wait();

  loop {
    match taken(db, permit).await {
      Ok(Ok(Some(call))) => return Ok(call),
      Ok(Ok(None)) if Instant::now() < until => {
        // Outside the transaction: the one connection is the one the cost is written on.
        tokio::time::sleep(Duration::from_millis(PAID_CALLS.cost_poll_millis)).await;
      }
      Ok(Ok(None)) => return Err(Refused::CostUnknown),
      Ok(Err(refused)) => return Err(refused),
      Err(fault) => {
        eprintln!("llm-gateway: a call on permit {permit} could not be counted: {fault}; it is refused");
        return Err(Refused::Unread);
      }
    }
  }
}

/// The call's answer kept. A failed one costs nothing unless the costs hook names a cost for it; the two writes
/// come in either order.
pub async fn answered(db: &DatabaseConnection, call: i64, status: StatusCode) {
  let failed = status.is_client_error() || status.is_server_error();
  let written = run(
    db,
    r#"UPDATE "paid_calls" SET "status" = $2,
         "cost_micros" = CASE WHEN $3 THEN COALESCE("cost_micros", 0) ELSE "cost_micros" END,
         "cost_at" = CASE WHEN $3 THEN COALESCE("cost_at", $4) ELSE "cost_at" END
       WHERE "id" = $1"#,
    vec![call.into(), i64::from(status.as_u16()).into(), failed.into(), now_ms().into()],
  )
  .await;

  if let Err(fault) = written {
    eprintln!("llm-gateway: the answer of paid call {call} was not recorded: {fault}");
  }
}

/// What the costs hook says of one call.
pub(crate) struct Priced {
  /// The cost in millionths of a US dollar.
  pub micros: i64,
  /// Whether it was named no cost.
  pub unpriced: bool,
  pub input_tokens: Option<i64>,
  pub output_tokens: Option<i64>,
}

/// The cost written on its call, answered with the call's permit where there is such a call.
pub(crate) async fn priced(
  db: &impl ConnectionTrait,
  call: i64,
  cost: &Priced,
) -> Result<Option<i64>, Fault> {
  let written = one(
    db,
    r#"UPDATE "paid_calls" SET "cost_at" = $2,
         "input_tokens" = COALESCE($3, "input_tokens"),
         "output_tokens" = COALESCE($4, "output_tokens"),
         "cost_micros" = CASE
           WHEN $5 > 0 THEN GREATEST(COALESCE("cost_micros", 0), $5)
           WHEN $6 AND "cost_at" IS NULL AND COALESCE("status", 0) < 400 THEN NULL
           ELSE COALESCE("cost_micros", CASE WHEN "cost_at" IS NULL THEN 0 END)
         END
       WHERE "id" = $1 RETURNING "permit""#,
    vec![
      call.into(),
      now_ms().into(),
      cost.input_tokens.into(),
      cost.output_tokens.into(),
      cost.micros.into(),
      cost.unpriced.into(),
    ],
  )
  .await?;

  Ok(written.map(|row| row.try_get("", "permit")).transpose()?)
}
