//! What a request cost, as the costs hook hands it to the front (docs/own-llm.md, 「What a request costs」),
//! written as one row of `gateway_requests` on a connection of its own, which the launcher also counts a
//! permit's calls on (`permits`). A permit's call has its cost written on it in the same transaction as the row.
//! A write that fails is logged and dropped.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};
use serde::Deserialize;
use store::Fault;

use crate::permits::{self, Priced};

/// One request's cost as the hook names it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cost {
  /// The payer the front named the request to the child in `x-bmo-payer`: an account, or `platform`.
  #[serde(default)]
  pub payer: Option<String>,
  /// The run its `x-bmo-run` header names.
  #[serde(default)]
  pub run: Option<String>,
  /// The program's session its Claude Code session header names.
  #[serde(default)]
  pub session: Option<String>,
  #[serde(default)]
  pub model: Option<String>,
  /// LiteLLM's cost of it, in US dollars.
  #[serde(default)]
  pub cost_usd: Option<f64>,
  #[serde(default)]
  pub input_tokens: Option<i64>,
  #[serde(default)]
  pub output_tokens: Option<i64>,
  /// The permit's call the front named it in `x-bmo-paid-call`.
  #[serde(default)]
  pub paid_call: Option<String>,
}

impl Cost {
  /// The account that pays, none for the platform.
  pub fn account(&self) -> Option<i64> {
    self.payer.as_deref().and_then(|payer| payer.trim().parse().ok())
  }

  // The permit's call it is, where it is one, with what is said of it.
  fn paid(&self) -> Option<(i64, Priced)> {
    let call = self.paid_call.as_deref()?.trim().parse().ok()?;
    let priced = Priced {
      micros: self.micros(),
      // Judged on the cost as named, since a real one may round to no millionth.
      unpriced: !self.cost_usd.is_some_and(|usd| usd > 0.0),
      input_tokens: self.input_tokens,
      output_tokens: self.output_tokens,
    };

    Some((call, priced))
  }

  /// The cost in millionths of a US dollar; nothing where none is named or it is no number.
  pub fn micros(&self) -> i64 {
    self.cost_usd.filter(|usd| usd.is_finite()).map_or(0, |usd| (usd * 1e6).round() as i64)
  }
}

fn blank_is_none(value: Option<&str>) -> Option<String> {
  value.map(str::trim).filter(|value| !value.is_empty()).map(str::to_owned)
}

/// The connection the request records are written on.
pub struct Records {
  db: DatabaseConnection,
  /// How long a call on a permit holding an amount waits for the cost of the one before it.
  cost_wait: Duration,
}

impl Records {
  /// Records on the store at the address, connecting only once the first is written.
  pub fn new(address: &str, cost_wait: Duration) -> Result<Records, String> {
    store::connect_lazy(address, store::pool(1))
      .map(|db| Records { db, cost_wait })
      .map_err(|fault| format!("the store at its address cannot be connected to: {fault}"))
  }

  pub(crate) fn db(&self) -> &DatabaseConnection {
    &self.db
  }

  pub(crate) fn cost_wait(&self) -> Duration {
    self.cost_wait
  }

  /// One request's cost written down, a failure logged and dropped.
  pub async fn write(&self, cost: &Cost) {
    let written = match cost.paid() {
      Some((call, priced)) => self.write_paid(cost, call, &priced).await,
      None => insert(&self.db, cost, None).await,
    };

    if let Err(fault) = written {
      eprintln!(
        "llm-gateway: the cost of a request on {} was not recorded: {fault}",
        cost.model.as_deref().unwrap_or("(none named)")
      );
    }
  }

  async fn write_paid(&self, cost: &Cost, call: i64, priced: &Priced) -> Result<(), Fault> {
    let taken = self.db.begin().await?;
    let permit = permits::priced(&taken, call, priced).await?;

    insert(&taken, cost, permit).await?;
    taken.commit().await?;

    Ok(())
  }
}

// The request's row, its permit named only where it has one, so an ordinary request is written as ever.
async fn insert(db: &impl ConnectionTrait, cost: &Cost, permit: Option<i64>) -> Result<(), Fault> {
  let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64);
  let (column, place) = if permit.is_some() { (", permit", ", $9") } else { ("", "") };
  let mut values = vec![
    at.into(),
    cost.account().into(),
    blank_is_none(cost.model.as_deref()).unwrap_or_default().into(),
    blank_is_none(cost.run.as_deref()).into(),
    blank_is_none(cost.session.as_deref()).into(),
    cost.input_tokens.into(),
    cost.output_tokens.into(),
    cost.micros().into(),
  ];

  values.extend(permit.map(Into::into));
  store::run(
    db,
    &format!(
      "INSERT INTO gateway_requests (at, account, model, run, session, input_tokens, output_tokens, \
       cost_micros{column}) VALUES ($1, $2, $3, $4, $5, $6, $7, $8{place})"
    ),
    values,
  )
  .await?;

  Ok(())
}
