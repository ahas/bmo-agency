//! A seat bound, finished, cancelled, reclaimed or given back.

use super::*;

pub(super) async fn end_seat<C: ConnectionTrait>(
  db: &C,
  token: &str,
  state: &str,
  outcome: &str,
  now: i64,
) -> Result<Option<Request>, Fault> {
  let changed = run(
    db,
    r#"UPDATE "role_slot_requests" SET "state" = $1, "ended_at" = $2, "outcome" = $3, "ended_by" = $5
       WHERE "token" = $4 AND "state" IN ('waiting', 'reserved')"#,
    vec![
      state.into(),
      now.into(),
      text(outcome, "slot outcome", 500)?.into(),
      token.into(),
      // A seat the line ends is ended by its holder's own move: its reservation lowered, released or taken.
      BY_HOLDER.into(),
    ],
  )
  .await
  .map_err(faulted)?;

  if changed != 1 {
    return Ok(None);
  }

  request(db, token).await
}

/// The run a launch carries a slot's lease into, written once: a lease no longer active, or bound to another
/// run, refuses it. The run's name is kept where the caller names one.
pub async fn bind(
  db: &DatabaseConnection,
  events: &Bus,
  held: &Request,
  child_id: &str,
  agent_name: Option<&str>,
) -> Result<Request, Fault> {
  let clean = text(child_id, "slot child identity", 500)?;
  let written = db.begin().await.map_err(faulted)?;
  let now = request(&written, &held.token).await?.ok_or("Unknown slot lease")?;

  if now.state != "active" {
    return Err("Only an active slot lease may be bound".to_owned());
  }

  if now.child_id.as_ref().is_some_and(|bound| *bound != clean) {
    // A lease bound to the role session a start laid on it stays bound to it; the child a later binding names
    // is kept as the run it is.
    if now.session.is_some() && now.session == now.child_id {
      let naming = match agent_name {
        Some(_) => r#"UPDATE "role_slot_requests" SET "agent" = $1 WHERE "token" = $2"#,
        None => r#"UPDATE "role_slot_requests" SET "agent" = COALESCE("agent", $1) WHERE "token" = $2"#,
      };

      run(
        &written,
        naming,
        vec![
          agent_name.map(str::to_owned).unwrap_or_else(|| clean.clone()).into(),
          held.token.clone().into(),
        ],
      )
      .await
      .map_err(faulted)?;

      let bound = request(&written, &held.token).await?.ok_or("Unknown slot lease")?;

      written.commit().await.map_err(faulted)?;
      announce(events, &bound);

      return Ok(bound);
    }

    return Err("A slot lease's child cannot change".to_owned());
  }

  run(
    &written,
    r#"UPDATE "role_slot_requests" SET "child_id" = COALESCE("child_id", $1), "agent" = COALESCE($3, "agent")
       WHERE "token" = $2 AND "state" = 'active'"#,
    vec![
      clean.into(),
      held.token.clone().into(),
      agent_name.map(str::to_owned).into(),
    ],
  )
  .await
  .map_err(faulted)?;

  let bound = request(&written, &held.token).await?.ok_or("Unknown slot lease")?;

  written.commit().await.map_err(faulted)?;
  announce(events, &bound);

  Ok(bound)
}

/// A launch held to the lease it was let in on: the same owner and role, bound to the run it starts.
pub async fn require(
  db: &DatabaseConnection,
  events: &Bus,
  token: Option<&str>,
  owner: &str,
  role: &str,
  child_id: &str,
) -> Result<Request, Fault> {
  let token = token.ok_or("The launch holds no slot")?;
  let held = request(db, token).await?.filter(|held| held.state == "active");
  let held = held.ok_or("The launch holds no active slot")?;

  if held.owner != owner || held.role != role {
    return Err("The launch does not match its slot".to_owned());
  }

  bind(db, events, &held, child_id, None).await
}

/// One lease ended with what it came to — released, or cancelled where it never ran — and the reserved slots
/// of its role let in where room has come; whether it was still held.
pub async fn finish(
  db: &DatabaseConnection,
  events: &Bus,
  token: &str,
  outcome: &str,
  cancel: bool,
) -> Result<bool, Fault> {
  finish_by(db, events, token, outcome, cancel, BY_HOLDER).await
}

/// One lease ended as `finish` ends it, kept with who gave it back.
pub async fn finish_by(
  db: &DatabaseConnection,
  events: &Bus,
  token: &str,
  outcome: &str,
  cancel: bool,
  by: &str,
) -> Result<bool, Fault> {
  let clean = text(outcome, "slot outcome", 500)?;
  let now = crate::now_ms();
  let written = db.begin().await.map_err(faulted)?;
  let changed = run(
    &written,
    r#"UPDATE "role_slot_requests" SET "state" = $1, "ended_at" = $2, "outcome" = $3, "ended_by" = $5
       WHERE "token" = $4 AND "state" IN ('waiting', 'active', 'reserved')"#,
    vec![
      (if cancel { "cancelled" } else { "released" }).into(),
      now.into(),
      clean.into(),
      token.into(),
      by.into(),
    ],
  )
  .await
  .map_err(faulted)?;

  if changed != 1 {
    written.rollback().await.map_err(faulted)?;

    return Ok(false);
  }

  let ended = request(&written, token).await?;
  let promoted = match &ended {
    Some(held) => promote_role(&written, &held.role, now).await?,
    None => vec![],
  };

  written.commit().await.map_err(faulted)?;

  if let Some(ended) = &ended {
    announce(events, ended);
  }

  for request in &promoted {
    announce(events, request);
  }

  Ok(true)
}

/// Waiting slots a stopped order waited on given back, each cancelled with why.
pub async fn cancel_waiting(
  db: &DatabaseConnection,
  events: &Bus,
  requests: &[String],
  why: &str,
) -> Result<(), Fault> {
  for request in requests {
    finish(db, events, request, why, true).await?;
  }

  Ok(())
}

/// One role's reserved slots let in, in the line's order, while none stands in the way of the next and the
/// role's cap has room. The pass is an ask of every such slot waiting in the role, its standing reservation
/// being its owner asking.
pub async fn promote_role<C: ConnectionTrait>(db: &C, role: &str, now: i64) -> Result<Vec<Request>, Fault> {
  let Some(held_role) = agent_roles::named(db, role).await.map_err(faulted)? else {
    return Ok(vec![]);
  };
  let seats = all(
    db,
    r#"SELECT "token", "sequence", "asked", "account" FROM "role_slot_requests" AS "waiting"
       WHERE "role" = $1 AND "state" = 'waiting' AND "class" = 'foreground' AND "reservation" IS NOT NULL
         AND ("place_key" IS NULL OR NOT EXISTS (SELECT 1 FROM "role_slot_requests" AS "held"
           WHERE "held"."place_key" = "waiting"."place_key" AND "held"."state" = 'active'))
       ORDER BY "sequence""#,
    vec![role.into()],
  )
  .await
  .map_err(faulted)?;

  run(
    db,
    r#"UPDATE "role_slot_requests" SET "asked" = nextval('role_slot_asks')
       WHERE "role" = $1 AND "state" = 'waiting' AND "class" = 'foreground' AND "reservation" IS NOT NULL"#,
    vec![role.into()],
  )
  .await
  .map_err(faulted)?;

  let mut promoted = vec![];

  for seat in seats {
    let token: String = seat.try_get("", "token").map_err(faulted)?;
    let since: Option<i64> = seat.try_get("", "asked").map_err(faulted)?;
    let sequence: i64 = seat.try_get("", "sequence").map_err(faulted)?;
    let account: Option<String> = seat.try_get("", "account").map_err(faulted)?;
    let cap = held_role.cap_for(account.as_deref());

    // Each account's line and cap stand apart: one account's full cap holds back none of another's.
    if in_the_way(db, role, account.as_deref(), sequence, since, None, None).await?.is_some()
      || used(db, role, account.as_deref()).await? >= cap
    {
      continue;
    }

    let changed = run(
      db,
      r#"UPDATE "role_slot_requests" SET "state" = 'reserved', "leased_at" = $1, "capacity" = $3
         WHERE "token" = $2 AND "state" = 'waiting'"#,
      vec![now.into(), token.clone().into(), cap.into()],
    )
    .await
    .map_err(faulted)?;

    if changed == 1
      && let Some(request) = request(db, &token).await?
    {
      promoted.push(request);
    }
  }

  Ok(promoted)
}

/// Every bound lease whose child was seen standing and has ended released, asked of what runs on this
/// machine; nothing where that could not be asked, since "nothing stands" and "nobody could say" are kept
/// apart.
pub async fn reclaim_bound(
  db: &DatabaseConnection,
  events: &Bus,
  running: &crate::queue::running::Running,
) -> Result<i64, Fault> {
  let leases = bound_leases(db).await?;

  if leases.is_empty() {
    return Ok(0);
  }

  let children: Vec<String> = leases.iter().map(|(_, child, _)| child.clone()).collect();
  let Some(mut standing) = running.answered(&children).await.map_err(|why| why.detail)? else {
    return Ok(0);
  };

  standing.extend(kept_among(db, &children).await);

  release_ended(db, events, &leases, &standing).await
}

// The children that are a send kept in flight under their name: a send this process carries, or one the
// process before left open that this one adopted, stands while it is kept.
async fn kept_among(db: &DatabaseConnection, children: &[String]) -> Vec<String> {
  let mut kept = vec![];

  for child in children {
    if crate::run_pickup::kept(db, child).await {
      kept.push(child.clone());
    }
  }

  kept
}

/// The leases bound to a run, by its name, marked seen standing: a send the process before left open and this
/// one adopts stands as seen the moment it is adopted, so its end, or its program found gone, gives its lease
/// back (docs/role-slots.md, 「The line」). How many were marked.
pub async fn seen_standing(db: &DatabaseConnection, child: &str) -> Result<u64, Fault> {
  run(
    db,
    r#"UPDATE "role_slot_requests" SET "child_seen" = 1
       WHERE "state" = 'active' AND "child_id" = $1 AND "child_id" IS DISTINCT FROM "session""#,
    vec![child.into()],
  )
  .await
  .map_err(faulted)
}

/// An active lease bound to the role session a start laid on it opened, whether or not it was bound before, the
/// session kept beside it, so the lease ends with that session and no longer with the one it was bound to
/// (docs/role-slots.md, 「The line」). The run name a binding named stays only while the lease stays on the same
/// session; a lease moved onto another forgets it, and its child is read afresh.
pub async fn bind_session(
  db: &DatabaseConnection,
  events: &Bus,
  token: &str,
  session: &str,
) -> Result<(), Fault> {
  let changed = run(
    db,
    r#"UPDATE "role_slot_requests"
       SET "agent" = CASE WHEN "child_id" = $1 AND "session" = $1 THEN "agent" END,
           "child_seen" = CASE WHEN "child_id" = $1 AND "session" = $1 THEN "child_seen" ELSE 0 END,
           "child_id" = $1, "session" = $1
       WHERE "token" = $2 AND "state" = 'active'"#,
    vec![session.into(), token.into()],
  )
  .await
  .map_err(faulted)?;

  if changed == 1
    && let Some(request) = request(db, token).await?
  {
    announce(events, &request);
  }

  Ok(())
}

/// A bound lease marked as bound to the role session its child names, so it ends with that session.
pub async fn bound_to_session(db: &DatabaseConnection, token: &str) -> Result<(), Fault> {
  run(
    db,
    r#"UPDATE "role_slot_requests" SET "session" = "child_id" WHERE "token" = $1 AND "child_id" IS NOT NULL"#,
    vec![token.into()],
  )
  .await
  .map_err(faulted)?;

  Ok(())
}

/// Every active lease bound to one of these role sessions given back, as ended with its session; how many.
pub async fn release_sessions(
  db: &DatabaseConnection,
  events: &Bus,
  sessions: &[String],
  why: &str,
) -> Result<i64, Fault> {
  let mut released = 0;

  for session in sessions {
    let rows = all(
      db,
      r#"SELECT "token" FROM "role_slot_requests"
         WHERE "state" = 'active' AND "session" = $1 AND "child_id" = $1"#,
      vec![session.clone().into()],
    )
    .await
    .map_err(faulted)?;

    for row in rows {
      let token: String = row.try_get("", "token").map_err(faulted)?;

      if finish_by(db, events, &token, why, false, BY_RUN_ENDED).await? {
        released += 1;
      }
    }
  }

  Ok(released)
}

/// Every active lease bound to a role session given back: what a start of the process finds, since a role
/// session is held in memory from its start to its end and no session of the process before stands.
pub async fn release_every_session(db: &DatabaseConnection, events: &Bus) -> Result<i64, Fault> {
  let rows = all(
    db,
    r#"SELECT DISTINCT "session" FROM "role_slot_requests"
       WHERE "state" = 'active' AND "session" IS NOT NULL AND "child_id" = "session""#,
    vec![],
  )
  .await
  .map_err(faulted)?;
  let sessions: Vec<String> = rows
    .iter()
    .map(|row| row.try_get("", "session"))
    .collect::<Result<_, _>>()
    .map_err(faulted)?;

  release_sessions(db, events, &sessions, "its role session ended with the agency process that held it")
    .await
}

/// What an owner's release gave back (docs/role-slots.md, 「An owner's release」).
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerReleased {
  pub cancelled: i64,
  pub released: i64,
  pub reservations: i64,
  /// The role sessions its leases were bound to, which the caller ends.
  pub sessions: Vec<String>,
}

/// Everything an owner holds given back as its owner's: each waiting or reserved request cancelled, each
/// active one released, each reservation released; the role sessions its active leases were bound to named
/// for the caller to end.
pub async fn release_owner(
  db: &DatabaseConnection,
  events: &Bus,
  owner: &str,
) -> Result<OwnerReleased, Fault> {
  release_owner_for(db, events, owner, "its owner gave back everything it held").await
}

/// Everything an owner holds given back as `release_owner` gives it back, each request and reservation kept
/// with the reason its owner gave, such as the end of the job whose run the owner is.
pub async fn release_owner_for(
  db: &DatabaseConnection,
  events: &Bus,
  owner: &str,
  why: &str,
) -> Result<OwnerReleased, Fault> {
  let mut done = OwnerReleased::default();

  for held in held_reservations(db, Some(owner)).await? {
    if release_reservation_by(db, events, &held.token, why, BY_OWNER).await? {
      done.reservations += 1;
    }
  }

  let rows = all(
    db,
    r#"SELECT * FROM "role_slot_requests"
       WHERE "owner" = $1 AND "state" IN ('waiting', 'reserved', 'active') ORDER BY "sequence""#,
    vec![owner.into()],
  )
  .await
  .map_err(faulted)?;

  for row in &rows {
    let held = request_of(row)?;
    let active = held.state == "active";

    if active
      && let Some(session) = held.session.clone().filter(|session| held.child_id.as_ref() == Some(session))
    {
      done.sessions.push(session);
    }

    if finish_by(db, events, &held.token, why, !active, BY_OWNER).await? {
      if active {
        done.released += 1;
      } else {
        done.cancelled += 1;
      }
    }
  }

  Ok(done)
}

// The most characters of an end's reason a given-back request keeps, within what the line keeps of one.
const REASON_CHARS: usize = 400;

/// The words a job's slot is given back with as the job ends with `why`, within what the line keeps.
pub fn job_end_reason(why: &str) -> String {
  format!("its job ended: {}", why.trim()).chars().take(REASON_CHARS).collect()
}

/// The slot a job's run holds given back as the job's end is written (docs/role-slots.md, 「The line」): every
/// request asked under the job's owner given back as that owner's release gives it back, kept with the reason
/// the end carries, whatever its lease is bound to. Every write of a job's end calls it, so no ended job keeps
/// a slot of its role; a request its holder already gave back is left as it stands, and a store that would
/// not take it is said and never fails the end. The job's own session is started for each send and ended with
/// it, so no role session is left for this release to end.
pub async fn slot_given_back(db: &DatabaseConnection, events: &Bus, id: i64, why: &str) {
  let owner = format!("{}{id}", JOB_OWNER);
  let why = job_end_reason(why);

  match release_owner_for(db, events, &owner, &why).await {
    Ok(done) if done.released + done.cancelled + done.reservations > 0 => {
      println!(
        "job {id}: its slot given back with its end: {} let in, {} waiting, {} reservations",
        done.released, done.cancelled, done.reservations
      );
    }
    Ok(_) => {}
    Err(fault) => eprintln!("job {id}: its slot was not given back with its end: {fault}"),
  }
}
