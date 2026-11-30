//! The queue's standing and its recommendations' decisions across the boundary (docs/api.md, 「queue」): the
//! reasons the last minute pass kept, a decision answering the recommendation standing for an item, and the counts
//! of the recommendations' outcomes for measurement.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use serde_json::{Value, json};

use super::{Bearer, Call, Refused, Route, answer};
use crate::now_ms;
use crate::queue::orderer::JobService;
use crate::queue::recommendations;

/// How far back the decisions' counts reach where the call names no start: seven days, in milliseconds.
const DEFAULT_SPAN_MS: i64 = 7 * 24 * 3_600_000;
/// How many rows the decisions answer where the call names no limit, and at most.
const DEFAULT_ROWS: i64 = 50;
const MOST_ROWS: i64 = 500;

/// The queue as the last minute pass read it.
pub struct QueueStanding;

impl Route for QueueStanding {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/queue/standing";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let standing = crate::queue::reasons::standing(call.store()).await?;

    Ok(answer(StatusCode::OK, standing))
  }
}

crate::moved!(QueueStanding);

/// The counts of the recommendations' outcomes over a span, and the latest rows.
pub struct QueueDecisions;

impl Route for QueueDecisions {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/queue/decisions";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let since = whole_query(&call, "since")?.unwrap_or_else(|| now_ms() - DEFAULT_SPAN_MS);
    let limit = whole_query(&call, "limit")?.unwrap_or(DEFAULT_ROWS).clamp(1, MOST_ROWS);
    let summary = recommendations::summary(call.store(), since, limit).await?;

    Ok(answer(StatusCode::OK, summary))
  }
}

crate::moved!(QueueDecisions);

// A whole number the query names, none where it names none; refused 400 where it is no whole number.
fn whole_query(call: &Call, name: &str) -> Result<Option<i64>, Refused> {
  call
    .query(name)
    .map(|said| {
      said.parse::<i64>().map_err(|_| {
        Refused::new(StatusCode::BAD_REQUEST, format!("{name} is a whole number")).with_field(name)
      })
    })
    .transpose()
}

/// The labels a deferral writes on its item: why it waits, and the agent it waits for where it names one, written as
/// its `agent` label so that agent's idle notice lists it once it is free (docs/agent-control.md, 「A notice's
/// recommendation is answered with a decision」).
pub fn deferred_labels(why: &str, agent: Option<&str>) -> Value {
  let mut labels = json!({ crate::watches::queue_idle::WAITING_WHY_LABEL: why });

  if let Some(agent) = agent {
    labels["agent"] = Value::from(agent);
  }

  labels
}

/// A decision answering the recommendation standing for an item: `start`, `defer` with its reason written as the
/// item's `waiting-why` label, or `other` with the agent it goes to instead.
pub struct QueueDecided;

impl Route for QueueDecided {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/queue/decisions";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let bad = |field: &str, error: &str| Refused::new(StatusCode::BAD_REQUEST, error).with_field(field);
    let item = body
      .get("item")
      .and_then(Value::as_i64)
      .filter(|item| *item > 0)
      .ok_or_else(|| bad("item", "item, the item's number, is required"))?;
    let decision = body.get("decision").and_then(Value::as_str).unwrap_or_default();
    let said = |key: &str| {
      body
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|said| !said.is_empty())
        .map(str::to_owned)
    };
    let why = said("why");
    let agent = said("agent");

    match decision {
      "start" => {}
      "defer" if why.is_none() => return Err(bad("why", "a defer names why the item waits")),
      "defer" if agent.is_none() => {}
      "other" if agent.is_none() => return Err(bad("agent", "an other names the agent the item goes to")),
      "defer" | "other" => {
        let named = agent.as_deref().unwrap_or_default();

        if !crate::role_agents::named(call.store(), named).await?.is_some_and(|held| held.enabled) {
          return Err(
            Refused::new(StatusCode::BAD_REQUEST, format!("the agency holds no agent {named}"))
              .with_code("agent-unknown")
              .with_field("agent"),
          );
        }
      }
      _ => return Err(bad("decision", "decision is one of start, defer and other")),
    }

    if recommendations::open_for(call.store(), item).await?.is_none() {
      return Err(
        Refused::new(StatusCode::NOT_FOUND, format!("no recommendation stands open for item #{item}"))
          .with_code("no-recommendation"),
      );
    }

    if decision == "defer" {
      let service = JobService::of(call.ground().vars()).ok_or_else(|| {
        Refused::new(StatusCode::BAD_GATEWAY, "the deployment names no job service")
          .with_code("job-service-unreached")
      })?;
      let labels = deferred_labels(why.as_deref().unwrap_or_default(), agent.as_deref());

      service
        .merge_labels(item, &labels)
        .await
        .map_err(|why| Refused::new(StatusCode::BAD_GATEWAY, why).with_code("job-service-unreached"))?;
    }

    let by = match call.bearer() {
      Bearer::Run { holder, .. } => Some(holder.clone()),
      Bearer::Control => said("agentName"),
    };
    let agent = if decision == "other" { agent } else { None };
    let row = recommendations::decided(
      call.store(),
      item,
      decision,
      agent.as_deref(),
      by.as_deref(),
      why.as_deref(),
      now_ms(),
    )
    .await?;

    Ok(answer(StatusCode::OK, row.unwrap_or(Value::Null)))
  }
}

crate::moved!(QueueDecided);
