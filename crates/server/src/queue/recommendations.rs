//! The step an idle agent's notice recommends and the decision it is answered with (docs/agent-control.md, 「A
//! notice's recommendation is answered with a decision」): one row an item recommended for an agent while it is
//! open, its outcome written by a decision, by a launch, by its due time passing (`ignored`), or by the
//! recommendation lapsing. Nothing here runs a recommendation: an ignored one is counted, never acted on.

use std::collections::BTreeSet;

use sea_orm::{ConnectionTrait, QueryResult};
use serde_json::{Value, json};
use store::{all, one, run};

use crate::Refusal;

/// The outcomes a row may come to.
pub const OUTCOMES: [&str; 5] = ["start", "defer", "other", "ignored", "lapsed"];

/// The recommendation of `item` for `agent`, told to `room` at `now`, kept open with its decision due
/// `decide_ms` later; one already open for the pair stands as it was.
pub async fn told(
  db: &impl ConnectionTrait,
  item: i64,
  agent: &str,
  room: Option<i64>,
  now: i64,
  decide_ms: i64,
) -> Result<(), Refusal> {
  run(
    db,
    r#"INSERT INTO "queue_recommendations" ("item_id", "agent", "room", "told_at", "due_at")
       VALUES ($1, $2, $3, $4, $5)
       ON CONFLICT ("item_id", "agent") WHERE "outcome" IS NULL DO NOTHING"#,
    vec![item.into(), agent.into(), room.into(), now.into(), (now + decide_ms).into()],
  )
  .await?;

  Ok(())
}

/// The open rows brought up to `now`: each past its due time marked `ignored`, and each whose item and agent are not
/// among `standing`, the pairs recommended now, marked `lapsed`. Answers how many were ignored.
pub async fn swept(
  db: &impl ConnectionTrait,
  standing: &BTreeSet<(i64, String)>,
  now: i64,
) -> Result<u64, Refusal> {
  let ignored = run(
    db,
    r#"UPDATE "queue_recommendations" SET "outcome" = 'ignored', "decided_at" = $1
       WHERE "outcome" IS NULL AND "due_at" <= $1"#,
    vec![now.into()],
  )
  .await?;

  for row in all(
    db,
    r#"SELECT "id", "item_id", "agent" FROM "queue_recommendations" WHERE "outcome" IS NULL"#,
    vec![],
  )
  .await?
  {
    let pair = (row.try_get::<i64>("", "item_id")?, row.try_get::<String>("", "agent")?);

    if !standing.contains(&pair) {
      run(
        db,
        r#"UPDATE "queue_recommendations" SET "outcome" = 'lapsed', "decided_at" = $2 WHERE "id" = $1"#,
        vec![row.try_get::<i64>("", "id")?.into(), now.into()],
      )
      .await?;
    }
  }

  Ok(ignored)
}

/// The open row for an item, the latest told where several agents hold one.
pub async fn open_for(db: &impl ConnectionTrait, item: i64) -> Result<Option<Value>, Refusal> {
  let row = one(
    db,
    r#"SELECT * FROM "queue_recommendations" WHERE "item_id" = $1 AND "outcome" IS NULL
       ORDER BY "told_at" DESC, "id" DESC LIMIT 1"#,
    vec![item.into()],
  )
  .await?;

  row.as_ref().map(shown).transpose()
}

/// A decision written on the open row for an item: its outcome, the agent it went to, who decided and why; every
/// other open row of the item lapses with it. Answers the row as it now stands, none where none was open.
pub async fn decided(
  db: &impl ConnectionTrait,
  item: i64,
  outcome: &str,
  agent: Option<&str>,
  by: Option<&str>,
  why: Option<&str>,
  now: i64,
) -> Result<Option<Value>, Refusal> {
  let Some(open) = open_for(db, item).await? else { return Ok(None) };
  let id = open["id"].as_i64().unwrap_or_default();
  let agent = agent.map_or_else(|| open["agent"].as_str().unwrap_or_default().to_owned(), str::to_owned);

  run(
    db,
    r#"UPDATE "queue_recommendations" SET "outcome" = $2, "decided_at" = $3, "decided_agent" = $4,
         "decided_by" = $5, "why" = $6
       WHERE "id" = $1 AND "outcome" IS NULL"#,
    vec![id.into(), outcome.into(), now.into(), agent.into(), by.into(), why.into()],
  )
  .await?;
  run(
    db,
    r#"UPDATE "queue_recommendations" SET "outcome" = 'lapsed', "decided_at" = $2
       WHERE "item_id" = $1 AND "outcome" IS NULL"#,
    vec![item.into(), now.into()],
  )
  .await?;

  let row = one(db, r#"SELECT * FROM "queue_recommendations" WHERE "id" = $1"#, vec![id.into()]).await?;

  row.as_ref().map(shown).transpose()
}

/// A launch of `item` on `agent`, or on whatever agent its job takes where it names none, written as the decision
/// on the item's open recommendation: `start` on the recommended agent, `other` on any other. Nothing where none is
/// open.
pub async fn launched(
  db: &impl ConnectionTrait,
  item: i64,
  agent: Option<&str>,
  by: Option<&str>,
  now: i64,
) -> Result<(), Refusal> {
  let Some(open) = open_for(db, item).await? else { return Ok(()) };
  let recommended = open["agent"].as_str().unwrap_or_default();
  let outcome = match agent {
    Some(named) if named != recommended => "other",
    _ => "start",
  };

  decided(db, item, outcome, agent, by, None, now).await?;

  Ok(())
}

/// The counts of each outcome over the rows told since `since`, the open ones as `open`, and the latest `limit`
/// rows, newest first.
pub async fn summary(db: &impl ConnectionTrait, since: i64, limit: i64) -> Result<Value, Refusal> {
  let mut counts = serde_json::Map::new();

  for outcome in OUTCOMES.iter().copied().chain(["open"]) {
    counts.insert(outcome.to_owned(), json!(0));
  }

  for row in all(
    db,
    r#"SELECT COALESCE("outcome", 'open') AS "outcome", count(*) AS "count" FROM "queue_recommendations"
       WHERE "told_at" >= $1 GROUP BY 1"#,
    vec![since.into()],
  )
  .await?
  {
    counts.insert(row.try_get::<String>("", "outcome")?, json!(row.try_get::<i64>("", "count")?));
  }

  let rows = all(
    db,
    r#"SELECT * FROM "queue_recommendations" WHERE "told_at" >= $1 ORDER BY "told_at" DESC, "id" DESC LIMIT $2"#,
    vec![since.into(), limit.into()],
  )
  .await?
  .iter()
  .map(shown)
  .collect::<Result<Vec<Value>, Refusal>>()?;

  Ok(json!({ "since": since, "counts": counts, "rows": rows }))
}

// One row as the routes answer it.
fn shown(row: &QueryResult) -> Result<Value, Refusal> {
  Ok(json!({
    "id": row.try_get::<i64>("", "id")?,
    "item": row.try_get::<i64>("", "item_id")?,
    "agent": row.try_get::<String>("", "agent")?,
    "room": row.try_get::<Option<i64>>("", "room")?,
    "toldAt": row.try_get::<i64>("", "told_at")?,
    "dueAt": row.try_get::<i64>("", "due_at")?,
    "outcome": row.try_get::<Option<String>>("", "outcome")?,
    "decidedAt": row.try_get::<Option<i64>>("", "decided_at")?,
    "decidedAgent": row.try_get::<Option<String>>("", "decided_agent")?,
    "decidedBy": row.try_get::<Option<String>>("", "decided_by")?,
    "why": row.try_get::<Option<String>>("", "why")?,
  }))
}
