//! The waiting line: who goes first and who is let in.

use super::*;

// The agent a waiting request of a job is going back to: the one its owner last held in this role and gave back,
// ahead of this request. The same query, over the alias `waiting`, is `HOME` below.
pub(super) async fn returning_seat<C: ConnectionTrait>(
  db: &C,
  held: &Request,
) -> Result<Option<String>, Fault> {
  if !held.owner.starts_with(JOB_OWNER) {
    return Ok(None);
  }

  Ok(
    one(
      db,
      r#"SELECT CASE WHEN "prior"."state" IN ('released', 'cancelled') THEN "prior"."seat" END AS "home"
         FROM "role_slot_requests" AS "prior"
         WHERE "prior"."owner" = $1 AND "prior"."role" = $2 AND "prior"."seat" IS NOT NULL
           AND "prior"."sequence" < $3
         ORDER BY "prior"."sequence" DESC LIMIT 1"#,
      vec![held.owner.clone().into(), held.role.clone().into(), held.sequence.into()],
    )
    .await
    .map_err(faulted)?
    .map(|row| row.try_get::<Option<String>>("", "home"))
    .transpose()
    .map_err(faulted)?
    .flatten(),
  )
}

// The agent each waiting request of a job in the line is going back to, read for a row aliased `waiting`.
const HOME: &str = r#"(SELECT CASE WHEN "prior"."state" IN ('released', 'cancelled') THEN "prior"."seat" END
  FROM "role_slot_requests" AS "prior"
  WHERE "prior"."owner" = "waiting"."owner" AND "prior"."role" = "waiting"."role"
    AND "prior"."seat" IS NOT NULL AND "prior"."sequence" < "waiting"."sequence"
  ORDER BY "prior"."sequence" DESC LIMIT 1)"#;

// The agents kept for a job's request going back to them: each one of which another owner's waiting request of a job
// in this role, standing in the line as an ask judged now finds it (the same account, its owner asking since `since`,
// its place key not taken, no word of why it waits), could take it again. Such a request keeps its agent from every
// other request while it waits, behind it or ahead (docs/role-slots.md, 「The line」).
pub(super) async fn kept_for_returning<C: ConnectionTrait>(
  db: &C,
  held: &Request,
  role: &AgentRole,
  since: Option<i64>,
) -> Result<Vec<String>, Fault> {
  let rows = all(
    db,
    &format!(
      r#"SELECT {HOME} AS "home", "provider", "model", "asked_by", "agent_wanted"
         FROM "role_slot_requests" AS "waiting"
         WHERE "role" = $1 AND "state" = 'waiting' AND "class" = 'foreground' AND "held_for" IS NULL
           AND "reservation" IS NULL AND "owner" <> $2 AND "token" <> $3
           AND starts_with("owner", '{JOB_OWNER}')
           AND ("place_key" IS NULL OR NOT EXISTS (SELECT 1 FROM "role_slot_requests" AS "taken"
             WHERE "taken"."place_key" = "waiting"."place_key" AND "taken"."state" = 'active'))
           AND ($4::bigint IS NULL OR "asked" > $4::bigint)
           AND "account" IS NOT DISTINCT FROM $5"#
    ),
    vec![
      held.role.clone().into(),
      held.owner.clone().into(),
      held.token.clone().into(),
      since.into(),
      held.account.clone().into(),
    ],
  )
  .await
  .map_err(faulted)?;
  let mut kept = vec![];

  for row in rows {
    let Some(home) = row.try_get::<Option<String>>("", "home").map_err(faulted)? else {
      continue;
    };
    let provider: Option<String> = row.try_get("", "provider").map_err(faulted)?;
    let model: Option<String> = row.try_get("", "model").map_err(faulted)?;
    let asked_by: Option<String> = row.try_get("", "asked_by").map_err(faulted)?;
    let wanted: Option<String> = row
      .try_get::<Option<String>>("", "agent_wanted")
      .map_err(faulted)?
      .filter(|name| !name.is_empty());

    if could_take(
      role,
      &home,
      provider.as_deref().unwrap_or_default(),
      model.as_deref().unwrap_or_default(),
      asked_by.as_deref(),
      wanted.as_deref(),
    ) {
      kept.push(home);
    }
  }

  Ok(kept)
}

/// Whether a request asked so would wait at its first ask, as the line judges it now (docs/role-slots.md, 「The
/// line」): by the rule an ask is admitted by, for a request standing behind every one in the line that has not
/// asked before, with nothing written.
pub async fn first_ask_waits(ground: &Ground, asked: &Asked<'_>, source: &str) -> Result<bool, Fault> {
  let role = role_of(&ground.db, asked.wanted.role).await?;
  let account = asked_account(&ground.db, asked).await?;
  let unasked = unasked(asked, source, &role, account);
  let seats = seats_for(ground, &unasked, &role).await?;

  Ok(!matches!(judge(&ground.db, &unasked, &role, &seats, None).await?, Judged::LetIn { .. }))
}

// A request asked so as the line would hold it the moment it is written: waiting, behind every request in the
// line, with no token yet.
fn unasked(asked: &Asked<'_>, source: &str, role: &AgentRole, account: Option<String>) -> Request {
  let fixed = asked.wanted.fixed.as_ref();

  Request {
    sequence: i64::MAX,
    token: String::new(),
    request_key: asked.request_key.clone(),
    owner: asked.owner.clone(),
    source: source.to_owned(),
    role: role.name.clone(),
    path: asked.wanted.path.map(str::to_owned),
    provider: fixed.map(|entry| entry.provider.clone()).unwrap_or_default(),
    model: fixed.map(|entry| entry.model.clone()).unwrap_or_default(),
    effort: fixed.and_then(|entry| entry.effort.clone()),
    capacity: role.cap_for(account.as_deref()),
    state: "waiting".to_owned(),
    enqueued_at: crate::now_ms(),
    leased_at: None,
    child_id: None,
    ended_at: None,
    outcome: None,
    reservation: None,
    yielding: asked.yielding,
    place_key: asked.place_key.map(str::to_owned),
    session: asked.session.map(str::to_owned),
    title: asked.title.map(str::to_owned),
    asked_by: asked.asked_by.map(str::to_owned),
    account,
    agent_name: None,
    agent_wanted: asked.wanted.agent.map(str::to_owned),
    seat_place: asked.seat_place.map(str::to_owned),
    seat: None,
    held_for: None,
    ended_by: None,
    under_way: asked.under_way,
  }
}

// The account a request belongs to: the one its ask names, else its asking supervisor's, none where neither
// names one, the deployment's own request, which takes the platform's seats (docs/role-slots.md, 「Accounts」).
pub(super) async fn asked_account<C: ConnectionTrait>(
  db: &C,
  asked: &Asked<'_>,
) -> Result<Option<String>, Fault> {
  if let Some(account) = asked.account {
    return Ok(Some(account.to_owned()));
  }

  account_of(db, asked.asked_by).await
}

// The account a request belongs to: its asking supervisor's (docs/role-slots.md, 「Accounts」), none where no
// supervisor asked it or the one that did holds no account.
async fn account_of<C: ConnectionTrait>(db: &C, asked_by: Option<&str>) -> Result<Option<String>, Fault> {
  let Some(name) = asked_by else { return Ok(None) };

  Ok(
    crate::supervisors::named(db, name)
      .await
      .map_err(faulted)?
      .and_then(|supervisor| supervisor.owner_account)
      .map(|account| account.to_string()),
  )
}

// Whether an active request already stands in this place.
pub(super) async fn place_taken<C: ConnectionTrait>(
  db: &C,
  place_key: Option<&str>,
) -> Result<bool, Fault> {
  let Some(place_key) = place_key else { return Ok(false) };

  Ok(
    one(
      db,
      r#"SELECT 1 AS "taken" FROM "role_slot_requests" WHERE "place_key" = $1 AND "state" = 'active' LIMIT 1"#,
      vec![place_key.into()],
    )
    .await
    .map_err(faulted)?
    .is_some(),
  )
}

// Whether a prior request of the role waits whose owner is asking, which a yielding request gives way to.
pub(super) async fn foreground_waits<C: ConnectionTrait>(
  db: &C,
  role: &str,
  since: Option<i64>,
) -> Result<bool, Fault> {
  Ok(
    one(
      db,
      r#"SELECT 1 AS "waits" FROM "role_slot_requests"
         WHERE "role" = $1 AND "state" = 'waiting' AND "class" = 'foreground' AND "held_for" IS NULL
           AND ("reservation" IS NOT NULL OR $2::bigint IS NULL OR "asked" > $2::bigint) LIMIT 1"#,
      vec![role.into(), since.into()],
    )
    .await
    .map_err(faulted)?
    .is_some(),
  )
}

// Whether a waiting request could take the agent an asking request is let in on, judged by the provider and
// the model it names, each empty where it names none, and the supervisor that asked it.
type Takes<'a> = &'a (dyn Fn(&str, &str, Option<&str>, Option<&str>) -> bool + Sync);

// The first request of a role's line standing in the way of one asked for at `sequence`: one ahead of it that
// is a reservation's slot, or whose owner has asked since that request's own last ask `since` — every one
// ahead where it has not asked before. A request whose owner has not asked since, whose place key is taken
// or whose road has no quota is passed over and keeps its place; so is one that could not take the agent the
// asking request is let in on, as `takes` judges it by the road it names and the supervisor that asked it —
// a reservation's slot holds a seat by count, so it stands in the way whatever the agent. Where the asking request
// is a job's going back to its agent `returning`, only a reservation's slot and another job's request going back to
// that agent stand in its way.
pub(crate) async fn in_the_way<C: ConnectionTrait>(
  db: &C,
  role: &str,
  account: Option<&str>,
  sequence: i64,
  since: Option<i64>,
  takes: Option<Takes<'_>>,
  returning: Option<&str>,
) -> Result<Option<(String, Option<String>, String)>, Fault> {
  let rows = all(
    db,
    &format!(
      r#"SELECT "token", "reservation", "owner", "provider", "model", "asked_by", "agent_wanted",
           CASE WHEN starts_with("owner", '{JOB_OWNER}') THEN {HOME} END AS "home"
         FROM "role_slot_requests" AS "waiting"
         WHERE "role" = $1 AND "state" = 'waiting' AND "class" = 'foreground' AND "held_for" IS NULL
           AND "sequence" < $2
           AND ("place_key" IS NULL OR NOT EXISTS (SELECT 1 FROM "role_slot_requests" AS "held"
             WHERE "held"."place_key" = "waiting"."place_key" AND "held"."state" = 'active'))
           AND ("reservation" IS NOT NULL OR $3::bigint IS NULL OR "asked" > $3::bigint)
           AND "account" IS NOT DISTINCT FROM $4
         ORDER BY "sequence""#
    ),
    vec![role.into(), sequence.into(), since.into(), account.map(str::to_owned).into()],
  )
  .await
  .map_err(faulted)?;

  for row in rows {
    let reservation: Option<String> = row.try_get("", "reservation").map_err(faulted)?;
    let provider: Option<String> = row.try_get("", "provider").map_err(faulted)?;
    let model: Option<String> = row.try_get("", "model").map_err(faulted)?;
    let asked_by: Option<String> = row.try_get("", "asked_by").map_err(faulted)?;
    let wanted: Option<String> = row
      .try_get::<Option<String>>("", "agent_wanted")
      .map_err(faulted)?
      .filter(|name| !name.is_empty());
    let home: Option<String> = row.try_get("", "home").map_err(faulted)?;
    let could = returning.is_none_or(|agent| home.as_deref() == Some(agent))
      && takes.is_none_or(|takes| {
        takes(
          provider.as_deref().unwrap_or_default(),
          model.as_deref().unwrap_or_default(),
          asked_by.as_deref(),
          wanted.as_deref(),
        )
      });

    if reservation.is_some() || could {
      return Ok(Some((
        row.try_get("", "token").map_err(faulted)?,
        reservation,
        row.try_get("", "owner").map_err(faulted)?,
      )));
    }
  }

  Ok(None)
}

/// How many slots of a role are taken: its runs let in at work and its reserved slots together, a job standing
/// resting counted against no cap (docs/role-slots.md, 「The cap」).
pub async fn used<C: ConnectionTrait>(db: &C, role: &str, account: Option<&str>) -> Result<i64, Fault> {
  let row = one(
    db,
    &format!(
      r#"SELECT COUNT(*) AS "count" FROM "role_slot_requests"
         WHERE "role" = $1 AND "state" IN ('active', 'reserved') AND "account" IS NOT DISTINCT FROM $2
           AND {}"#,
      crate::job_facts::AT_WORK
    ),
    vec![role.into(), account.map(str::to_owned).into()],
  )
  .await
  .map_err(faulted)?;

  Ok(
    row
      .map(|row| row.try_get::<i64>("", "count"))
      .transpose()
      .map_err(faulted)?
      .unwrap_or(0),
  )
}

pub(super) async fn admit<C: ConnectionTrait>(
  db: &C,
  token: &str,
  entry: &Entry,
  agent: &str,
  capacity: i64,
  now: i64,
) -> Result<Option<Request>, Fault> {
  let changed = run(
    db,
    r#"UPDATE "role_slot_requests" SET "state" = 'active', "leased_at" = $1, "provider" = $3, "model" = $4,
         "effort" = $5, "capacity" = $6, "held_for" = NULL, "seat" = $7
       WHERE "token" = $2 AND "state" = 'waiting'"#,
    vec![
      now.into(),
      token.into(),
      entry.provider.clone().into(),
      entry.model.clone().into(),
      entry.effort.clone().unwrap_or_default().into(),
      capacity.into(),
      agent.into(),
    ],
  )
  .await
  .map_err(faulted)?;

  if changed != 1 {
    return Ok(None);
  }

  request(db, token).await
}
