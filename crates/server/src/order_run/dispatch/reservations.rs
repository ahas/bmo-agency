//! Seats reserved, held, released and bound to sessions.

use super::*;

/// One owner's reservation of a role's slots.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reservation {
  pub token: String,
  pub reservation_key: String,
  pub state: String,
  pub owner: String,
  pub source: String,
  pub role: String,
  pub wanted: i64,
  pub created_at: i64,
}

/// A reservation as its row holds it.
pub fn reservation_of(row: &QueryResult) -> Result<Reservation, Fault> {
  let get = |why: sea_orm::DbErr| why.to_string();

  Ok(Reservation {
    token: row.try_get("", "token").map_err(get)?,
    reservation_key: row.try_get("", "reservation_key").map_err(get)?,
    state: row.try_get("", "state").map_err(get)?,
    owner: row.try_get("", "owner").map_err(get)?,
    source: row.try_get("", "source").map_err(get)?,
    role: row.try_get("", "role").map_err(get)?,
    wanted: row.try_get("", "wanted").map_err(get)?,
    created_at: row.try_get("", "created_at").map_err(get)?,
  })
}

/// The line's own pass (docs/role-slots.md, 「Reserving slots」): every role's reserved slots let in where its
/// cap has room.
pub async fn promote_reservations<C: ConnectionTrait>(db: &C, now: i64) -> Result<Vec<Request>, Fault> {
  let roles = all(
    db,
    r#"SELECT DISTINCT "role" FROM "role_slot_requests" WHERE "state" = 'waiting' AND "reservation" IS NOT NULL"#,
    vec![],
  )
  .await
  .map_err(faulted)?;
  let mut promoted = vec![];

  for row in roles {
    let role: String = row.try_get("", "role").map_err(faulted)?;

    promoted.extend(promote_role(db, &role, now).await?);
  }

  Ok(promoted)
}

/// What an owner's slots are held as: under a key the owner names again, by what brought them, for a role, so
/// many of them.
pub struct Seats<'a> {
  pub reservation_key: String,
  pub owner: String,
  pub source: &'a str,
  pub role: &'a str,
  pub count: i64,
}

/// Slots of a role held for an owner. Asked again with the same key, only its live slots move to the new
/// count — more join the line behind whoever stands in it, fewer give up the youngest first.
pub async fn reserve(
  db: &DatabaseConnection,
  events: &Bus,
  seats: &Seats<'_>,
) -> Result<Reservation, Fault> {
  if !KEY.is_match(&seats.reservation_key) || !KEY.is_match(&seats.owner) {
    return Err("Invalid slot reservation identity".to_owned());
  }

  if !(0..=MOST_SEATS).contains(&seats.count) {
    return Err(format!("A reservation holds a whole number of slots from 0 to {MOST_SEATS}"));
  }

  let role = role_of(db, seats.role).await?;
  let count = seats.count;
  let now = crate::now_ms();
  let written = db.begin().await.map_err(faulted)?;

  run(
    &written,
    r#"INSERT INTO "role_slot_reservations" ("token", "reservation_key", "owner", "source", "role", "provider",
         "model", "effort", "wanted", "state", "created_at")
       VALUES ($1, $2, $3, $4, $5, '', '', '', $6, 'held', $7) ON CONFLICT ("reservation_key") DO NOTHING"#,
    vec![
      uuid::Uuid::new_v4().to_string().into(),
      seats.reservation_key.clone().into(),
      seats.owner.clone().into(),
      seats.source.into(),
      role.name.clone().into(),
      count.into(),
      now.into(),
    ],
  )
  .await
  .map_err(faulted)?;

  let held = reservation_by_key(&written, &seats.reservation_key).await?;

  if held.owner != seats.owner || held.source != seats.source || held.role != role.name {
    return Err(format!("The slot reservation's identity changed: {}", seats.reservation_key));
  }

  run(
    &written,
    r#"UPDATE "role_slot_reservations" SET "state" = 'held', "wanted" = $1, "ended_at" = NULL, "outcome" = NULL,
         "created_at" = CASE WHEN "state" = 'held' THEN "created_at" ELSE $3 END
       WHERE "token" = $2"#,
    vec![count.into(), held.token.clone().into(), now.into()],
  )
  .await
  .map_err(faulted)?;

  let live = live_seats(&written, &held.token).await?;
  let made: i64 = one(
    &written,
    r#"SELECT COUNT(*) AS "count" FROM "role_slot_requests" WHERE "reservation" = $1"#,
    vec![held.token.clone().into()],
  )
  .await
  .map_err(faulted)?
  .map(|row| row.try_get::<i64>("", "count"))
  .transpose()
  .map_err(faulted)?
  .unwrap_or(0);
  let live_count = i64::try_from(live.len()).unwrap_or(i64::MAX);
  let mut made_keys = vec![];

  for seat in (made + 1)..=(made + count - live_count) {
    let key = format!("{}:seat-{seat}", held.reservation_key);

    run(
      &written,
      r#"INSERT INTO "role_slot_requests" ("token", "request_key", "owner", "source", "role", "provider", "model",
           "effort", "capacity", "state", "enqueued_at", "reservation")
         VALUES ($1, $2, $3, $4, $5, '', '', '', $6, 'waiting', $7, $8)"#,
      vec![
        uuid::Uuid::new_v4().to_string().into(),
        key.clone().into(),
        held.owner.clone().into(),
        held.source.clone().into(),
        held.role.clone().into(),
        role.max_concurrent.into(),
        now.into(),
        held.token.clone().into(),
      ],
    )
    .await
    .map_err(faulted)?;
    made_keys.push(key);
  }

  let mut ended = vec![];

  for seat in live.iter().skip(usize::try_from(count).unwrap_or(0)) {
    let state = if seat.state == "reserved" { "released" } else { "cancelled" };

    if let Some(request) = end_seat(&written, &seat.token, state, "reservation lowered", now).await? {
      ended.push(request);
    }
  }

  let promoted = promote_role(&written, &held.role, now).await?;
  let reserved = reservation_by_token(&written, &held.token).await?;

  written.commit().await.map_err(faulted)?;

  let promoted_tokens: std::collections::HashSet<&str> =
    promoted.iter().map(|request| request.token.as_str()).collect();

  for key in made_keys {
    if let Some(row) =
      one(db, r#"SELECT * FROM "role_slot_requests" WHERE "request_key" = $1"#, vec![key.into()])
        .await
        .map_err(faulted)?
    {
      let request = request_of(&row)?;

      if !promoted_tokens.contains(request.token.as_str()) {
        announce(events, &request);
      }
    }
  }

  for request in promoted.iter().chain(ended.iter()) {
    announce(events, request);
  }

  Ok(reserved)
}

async fn reservation_by_key<C: ConnectionTrait>(db: &C, key: &str) -> Result<Reservation, Fault> {
  one(
    db,
    r#"SELECT * FROM "role_slot_reservations" WHERE "reservation_key" = $1"#,
    vec![key.into()],
  )
  .await
  .map_err(faulted)?
  .as_ref()
  .map(reservation_of)
  .transpose()?
  .ok_or_else(|| "The slot reservation was not written".to_owned())
}

async fn reservation_by_token<C: ConnectionTrait>(db: &C, token: &str) -> Result<Reservation, Fault> {
  one(db, r#"SELECT * FROM "role_slot_reservations" WHERE "token" = $1"#, vec![token.into()])
    .await
    .map_err(faulted)?
    .as_ref()
    .map(reservation_of)
    .transpose()?
    .ok_or_else(|| "The slot reservation is gone".to_owned())
}

async fn live_seats<C: ConnectionTrait>(db: &C, token: &str) -> Result<Vec<Request>, Fault> {
  all(
    db,
    r#"SELECT * FROM "role_slot_requests" WHERE "reservation" = $1 AND "state" IN ('waiting', 'reserved')
       ORDER BY "sequence""#,
    vec![token.into()],
  )
  .await
  .map_err(faulted)?
  .iter()
  .map(request_of)
  .collect()
}

/// The live slots of one reservation, oldest first.
pub async fn seats(db: &DatabaseConnection, token: &str) -> Result<Vec<Request>, Fault> {
  live_seats(db, token).await
}

/// A reservation given back: its waiting slots leave the line and its reserved ones free; whether it was
/// still held.
pub async fn release_reservation(
  db: &DatabaseConnection,
  events: &Bus,
  token: &str,
  outcome: &str,
) -> Result<bool, Fault> {
  release_reservation_by(db, events, token, outcome, BY_HOLDER).await
}

/// A reservation given back as `release_reservation` gives it back, its slots kept with who gave them back.
pub async fn release_reservation_by(
  db: &DatabaseConnection,
  events: &Bus,
  token: &str,
  outcome: &str,
  by: &str,
) -> Result<bool, Fault> {
  let clean = text(outcome, "slot outcome", 500)?;
  let now = crate::now_ms();
  let written = db.begin().await.map_err(faulted)?;
  let changed = run(
    &written,
    r#"UPDATE "role_slot_reservations" SET "state" = 'released', "ended_at" = $1, "outcome" = $2
       WHERE "token" = $3 AND "state" = 'held'"#,
    vec![now.into(), clean.clone().into(), token.into()],
  )
  .await
  .map_err(faulted)?;

  if changed != 1 {
    written.rollback().await.map_err(faulted)?;

    return Ok(false);
  }

  let held = reservation_by_token(&written, token).await?;
  let mut ended = vec![];

  for seat in live_seats(&written, token).await? {
    let state = if seat.state == "reserved" { "released" } else { "cancelled" };

    if let Some(request) = end_seat(&written, &seat.token, state, &clean, now).await? {
      ended.push(request);
    }

    run(
      &written,
      r#"UPDATE "role_slot_requests" SET "ended_by" = $1 WHERE "token" = $2"#,
      vec![by.into(), seat.token.clone().into()],
    )
    .await
    .map_err(faulted)?;
  }

  let promoted = promote_role(&written, &held.role, now).await?;

  written.commit().await.map_err(faulted)?;

  for request in ended.iter().chain(promoted.iter()) {
    announce(events, request);
  }

  Ok(true)
}

/// The reservations an owner holds, or every one held where none is named, oldest first.
pub async fn held_reservations(
  db: &DatabaseConnection,
  owner: Option<&str>,
) -> Result<Vec<Reservation>, Fault> {
  let rows = match owner {
    Some(owner) => {
      all(
        db,
        r#"SELECT * FROM "role_slot_reservations" WHERE "owner" = $1 AND "state" = 'held' ORDER BY "created_at", "token""#,
        vec![owner.into()],
      )
      .await
    }
    None => {
      all(
        db,
        r#"SELECT * FROM "role_slot_reservations" WHERE "state" = 'held' ORDER BY "created_at", "token""#,
        vec![],
      )
      .await
    }
  };

  rows.map_err(faulted)?.iter().map(reservation_of).collect()
}

/// Every active lease bound to a launched unit, pane or execution, as its token, its child and whether the line
/// has seen that child standing; the leases bound to a role session, which end with their session, left out.
pub async fn bound_leases(db: &DatabaseConnection) -> Result<Vec<(String, String, bool)>, Fault> {
  let rows = all(
    db,
    r#"SELECT "r"."token", "r"."child_id", "r"."child_seen" FROM "role_slot_requests" "r"
       WHERE "r"."state" = 'active' AND "r"."child_id" IS NOT NULL
         AND "r"."child_id" IS DISTINCT FROM "r"."session"
       ORDER BY "r"."sequence""#,
    vec![],
  )
  .await
  .map_err(faulted)?;

  rows
    .iter()
    .map(|row| {
      Ok((
        row.try_get("", "token").map_err(faulted)?,
        row.try_get("", "child_id").map_err(faulted)?,
        row.try_get::<i64>("", "child_seen").map_err(faulted)? != 0,
      ))
    })
    .collect()
}

/// The bound leases read against what stands: a child standing is marked seen, and a child seen standing
/// before and standing no longer has its lease given back; a child never seen standing is left alone,
/// however long it takes to come up. How many were given back.
pub async fn release_ended(
  db: &DatabaseConnection,
  events: &Bus,
  leases: &[(String, String, bool)],
  standing: &std::collections::HashSet<String>,
) -> Result<i64, Fault> {
  let mut released = 0;

  for (token, child, seen) in leases {
    if standing.contains(child) {
      if !seen {
        run(
          db,
          r#"UPDATE "role_slot_requests" SET "child_seen" = 1 WHERE "token" = $1"#,
          vec![token.clone().into()],
        )
        .await
        .map_err(faulted)?;
      }

      continue;
    }

    if *seen
      && finish_by(db, events, token, "its launched child no longer stands", false, BY_RUN_ENDED).await?
    {
      released += 1;
    }
  }

  Ok(released)
}
