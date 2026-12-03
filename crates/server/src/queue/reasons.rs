//! The queue's reasons kept as records (docs/agent-control.md, 「The queue's standing, and which notices carry
//! it」):
//! why each waiting item and each free agent does not start, written whole by every minute pass, each row keeping
//! since when its same reason has held.

use std::collections::BTreeMap;

use sea_orm::ConnectionTrait;
use serde_json::{Value, json};
use store::{all, run};

use crate::Refusal;

/// One reason as the pass reads it: its subject (`item:<number>` or `agent:<name>`), its kind (`item`, `agent` for
/// a free agent that is not idle, `idle` for an idle one), the code the screen maps to its own wording, the reason
/// as the standing says it, and whose it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
  pub subject: String,
  pub kind: String,
  /// Why it is, as one word: `supervisor-answer`, `seat-wait`, `server-concurrency`, `no-seat-of-place` and the
  /// rest, each a thing a screen has fixed words for.
  pub code: String,
  pub reason: String,
  pub source: String,
}

/// The reasons written whole at `now`: a row whose subject and reason stand as before keeps its moment, one whose
/// reason moved on starts afresh, and one whose subject is gone goes. Answers since when each subject's reason
/// holds, by its subject.
pub async fn keep(
  db: &impl ConnectionTrait,
  reasons: &[Reason],
  now: i64,
) -> Result<BTreeMap<String, i64>, Refusal> {
  for one in reasons {
    run(
      db,
      r#"INSERT INTO "queue_reasons" ("subject", "kind", "code", "reason", "source", "since", "read_at")
         VALUES ($1, $2, $3, $4, $5, $6, $6)
         ON CONFLICT ("subject") DO UPDATE SET "kind" = excluded."kind", "code" = excluded."code",
           "reason" = excluded."reason", "source" = excluded."source", "read_at" = excluded."read_at",
           "since" = CASE WHEN "queue_reasons"."reason" = excluded."reason" THEN "queue_reasons"."since"
             ELSE excluded."since" END"#,
      vec![
        one.subject.clone().into(),
        one.kind.clone().into(),
        one.code.clone().into(),
        one.reason.clone().into(),
        one.source.clone().into(),
        now.into(),
      ],
    )
    .await?;
  }

  // A subject this pass did not read is gone.
  run(db, r#"DELETE FROM "queue_reasons" WHERE "read_at" < $1"#, vec![now.into()]).await?;

  let mut since = BTreeMap::new();

  for row in all(db, r#"SELECT "subject", "since" FROM "queue_reasons""#, vec![]).await? {
    since.insert(row.try_get::<String>("", "subject")?, row.try_get::<i64>("", "since")?);
  }

  Ok(since)
}

/// The standing as `GET /queue/standing` answers it: when the last pass read it, and every row in the order the
/// queue reads them, the idle agents among them by their kind.
pub async fn standing(db: &impl ConnectionTrait) -> Result<Value, Refusal> {
  let rows = all(
    db,
    r#"SELECT "subject", "kind", "code", "reason", "source", "since", "read_at" FROM "queue_reasons"
       ORDER BY "kind", "subject""#,
    vec![],
  )
  .await?;
  let mut read_at: Option<i64> = None;
  let mut reasons = vec![];

  for row in rows {
    let at: i64 = row.try_get("", "read_at")?;

    read_at = Some(read_at.map_or(at, |held| held.max(at)));
    reasons.push(json!({
      "subject": row.try_get::<String>("", "subject")?,
      "kind": row.try_get::<String>("", "kind")?,
      "code": row.try_get::<String>("", "code")?,
      "reason": row.try_get::<String>("", "reason")?,
      "source": row.try_get::<String>("", "source")?,
      "since": row.try_get::<i64>("", "since")?,
    }));
  }

  Ok(json!({ "readAt": read_at, "reasons": reasons }))
}
