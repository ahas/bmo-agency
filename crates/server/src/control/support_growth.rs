//! A support checkout held for every launch (docs/worker-slots.md, 「A checkout for every launch」): a repository
//! whose base stands on this machine holds its lowest-numbered support checkout nothing holds for the item,
//! recording it where it was not, bounded by the machine's room and by nothing else. Which agent carries the job
//! is its launch's to judge.

use axum::http::StatusCode;
use policy::workers::WORKERS;
use sea_orm::TransactionTrait;
use serde_json::Value;
use store::{all, one, run};

use super::Refused;
use super::work::{held, write_hold};
use crate::now_ms;
use crate::places::Ground;
use crate::queue::holds::is_free;
use crate::queue::workers::{Worker, support_name, support_worker};
use crate::repositories::Repository;

/// The hold a support checkout is taken under.
pub(crate) struct Holding<'a> {
  pub item_id: i64,
  pub holder: &'a str,
  pub role: &'a str,
}

/// A checkout held: the checkout, and its assignment as the routes answer it.
pub(crate) struct Grown {
  pub checkout: Worker,
  pub assignment: Value,
}

/// What a launch comes to: a checkout held, or none made here, since the repository's base stands on a node.
pub(crate) enum Growth {
  Grown(Box<Grown>),
  Not,
}

// The lowest slot from the first that nothing holds, recorded or not, and whether it is recorded.
async fn next_slot<C: sea_orm::ConnectionTrait>(db: &C, repository: &str) -> Result<(i64, bool), Refused> {
  let recorded: Vec<i64> = all(
    db,
    r#"SELECT "slot" FROM "support_checkouts" WHERE "repository" = $1"#,
    vec![repository.into()],
  )
  .await?
  .iter()
  .filter_map(|row| row.try_get::<i64>("", "slot").ok())
  .collect();
  let mut slot = WORKERS.first_support_slot;

  while !is_free(db, &support_name(repository, slot)).await? {
    slot += 1;
  }

  Ok((slot, recorded.contains(&slot)))
}

/// The lowest-numbered support checkout of a repository on this machine that nothing holds, recorded where it was
/// not and held for the item; none where the repository's base stands on a node. Refused 422 `machine-room-held`
/// where the machine has no room, naming each reason, said on the error stream too.
pub(crate) async fn grow(
  ground: &Ground,
  repository: &Repository,
  holding: Holding<'_>,
) -> Result<Growth, Refused> {
  if !repository.grows() {
    return Ok(Growth::Not);
  }

  let db = &ground.db;
  let room = crate::watches::machine::room(db, ground.peers.node.as_ref()).await?;

  if !room.held.is_empty() {
    let error = format!(
      "No checkout of {} is held while the machine is short: {}",
      repository.name,
      room.held.join("; ")
    );

    eprintln!(
      "{}: no support checkout held for item #{}: machine-room-held: {error}",
      repository.name, holding.item_id
    );

    return Err(Refused::new(StatusCode::UNPROCESSABLE_ENTITY, error).with_code("machine-room-held"));
  }

  // The repository's row held for the transaction, so two launches at once never take one slot twice.
  let written = db.begin().await.map_err(|why| Refused::failed(why.to_string()))?;

  one(
    &written,
    r#"SELECT 1 FROM "repositories" WHERE "name" = $1 FOR UPDATE"#,
    vec![repository.name.clone().into()],
  )
  .await?;

  let (slot, recorded) = next_slot(&written, &repository.name).await?;

  if !recorded {
    run(
      &written,
      r#"INSERT INTO "support_checkouts" ("repository", "slot", "made_at") VALUES ($1, $2, $3)"#,
      vec![repository.name.clone().into(), slot.into(), now_ms().into()],
    )
    .await?;
  }

  let checkout = support_worker(&Worker::base(repository), slot);
  let id = write_hold(&written, holding.item_id, holding.holder, &checkout.name, holding.role).await?;

  written.commit().await.map_err(|why| Refused::failed(why.to_string()))?;

  if !recorded {
    println!(
      "{}: support checkout {} made for item #{}",
      repository.name, checkout.name, holding.item_id
    );
  }

  Ok(Growth::Grown(Box::new(Grown {
    checkout,
    assignment: held(ground, id).await?,
  })))
}
