//! The road a request is judged on and whether it could be let in now.

use super::*;

/// The road a request goes out on if it is let in now: the road its caller fixed, or the first provider of its
/// role's order with quota above the role's share; why it waits otherwise.
pub async fn road_of(
  ground: &Ground,
  held: &Request,
  role: &AgentRole,
) -> Result<Result<Entry, String>, Fault> {
  Ok(judged_road(ground, held, role).await?.map_err(|refused| refused.why))
}

/// Why a road cannot take a request now, and whether that is a clear reason, one read before anything goes out,
/// which an agent's fallback road stands in for (docs/role-agents.md, 「An agent's fallback roads」).
#[derive(Clone, Debug)]
pub struct Refused {
  pub why: String,
  pub clear: bool,
  /// Whether the road itself is spent, as a refused access, a limit or its provider's own refusal is, where a clear
  /// reason that is only a cap on runs at once is not: an agent's road in use moves on for the first alone.
  pub spent: bool,
}

/// The road judgement of a request's road, with whether a refusal is a clear one.
pub async fn judged_road(
  ground: &Ground,
  held: &Request,
  role: &AgentRole,
) -> Result<Result<Entry, Refused>, Fault> {
  let fixed = (!held.provider.is_empty()).then(|| Entry {
    provider: held.provider.clone(),
    account: None,
    model: held.model.clone(),
    effort: held.effort.clone(),
    thinking: role
      .order
      .entry_of(&held.provider, &held.model)
      .and_then(|entry| entry.thinking.clone()),
    thinking_budget: role
      .order
      .entry_of(&held.provider, &held.model)
      .and_then(|entry| entry.thinking_budget),
    answer_tokens: role.order.entry_of(&held.provider, &held.model).and_then(|entry| entry.answer_tokens),
    advisor: role.order.entry_of(&held.provider, &held.model).and_then(|entry| entry.advisor.clone()),
    subagent_model: role
      .order
      .entry_of(&held.provider, &held.model)
      .and_then(|entry| entry.subagent_model.clone()),
  });

  // A person's request walks the logins their supply reaches, their organisation's where their own carry none.
  let carrying = match Carrying::of_account(held.account.as_deref()) {
    Carrying::Own(account) => {
      crate::supply::judged_logins(ground, account, &held.role, crate::supply::Kind::Send, held.sequence)
        .await
        .unwrap_or(Carrying::Own(account))
    }
    other => other,
  };

  // A request naming no road walks the roads of the seats that may take it alone: its account's, of its queue's place,
  // so no other owner's login is walked (docs/role-agents.md, 「Which agent a run takes」).
  let taker = crate::role_agents::Taker {
    place: held.seat_place.clone().unwrap_or_else(|| crate::queue::GLOBAL_PLACE.to_owned()),
    ..crate::role_agents::Taker::of_account(held.account.clone())
  };

  judged_entry(ground, fixed.as_ref(), role, &role.order_for(&taker), carrying).await
}

/// The road judgement of one road as it stands, the login it names with it, so a road is let in on the login its
/// run goes out on (docs/role-agents.md, 「An agent's roads」); none where `order`, the role's roads the run may
/// take, is walked.
pub(super) async fn judged_entry(
  ground: &Ground,
  fixed: Option<&Entry>,
  role: &AgentRole,
  order: &Order,
  user: Carrying,
) -> Result<Result<Entry, Refused>, Fault> {
  let ask = Ask {
    fixed,
    ..Ask::of(Row::Role(&role.name), &role.line, order).carrying(user)
  };
  let resolution = road::resolve(ground, &ask).await?;

  Ok(match resolution.taken() {
    Some(step) => Ok(step.entry.clone()),
    None => Err(Refused {
      why: resolution.sentence(),
      clear: resolution.clear(),
      spent: resolution.clear(),
    }),
  })
}

/// The request let in where its send has come, or none where it waits on: its owner asking for it, let in once
/// no request whose owner is asking stands ahead of it in its role's line, the role's cap has room and its road
/// has quota. A request whose road has none keeps its place and says why; one let in carries the provider,
/// model and effort it goes out on (docs/role-slots.md, 「The line」).
pub async fn acquire(ground: &Ground, held: &Request) -> Result<Option<Request>, Fault> {
  if held.state == "released" || held.state == "cancelled" {
    return Ok(None);
  }

  if held.state == "active" {
    return Ok(Some(held.clone()));
  }

  let role = role_of(&ground.db, &held.role).await?;
  let seats = seats_for(ground, held, &role).await?;
  let passed_over: Vec<(String, String)> = seats
    .iter()
    .filter_map(|seat| seat.passed_over.clone().map(|why| (seat.agent.clone(), why)))
    .collect();
  let fell_back: Vec<(String, String)> = seats
    .iter()
    .filter_map(|seat| seat.fell_back.clone().map(|why| (seat.agent.clone(), why)))
    .collect();
  let moved: Vec<(String, Option<crate::road::Road>, Entry)> = seats
    .iter()
    .filter_map(|seat| seat.moved.clone().map(|(from, to)| (seat.agent.clone(), from, to)))
    .collect();
  let written = ground.db.begin().await.map_err(faulted)?;
  let (admitted, changed) = admission(&written, &held.token, &role, seats, crate::now_ms()).await?;

  written.commit().await.map_err(faulted)?;

  for request in &changed {
    announce(&ground.events, request);
  }

  if let Some(request) = &admitted {
    announce(&ground.events, request);

    // A request let in on an agent's own road in place of the road of the supervisor it follows says both: the
    // road it went out on, and why the supervisor's was passed over.
    if let Some((agent, why)) = passed_over.iter().find(|(agent, _)| request.seat.as_deref() == Some(agent))
    {
      eprintln!("{}", fallback_line(request, agent, why));
    }

    // A request let in on one of its agent's fallback roads says so, with the reason the road before it gave.
    if let Some((agent, why)) = fell_back.iter().find(|(agent, _)| request.seat.as_deref() == Some(agent)) {
      eprintln!("{} slot {}: let in on {agent} {why}", request.role, request.token);
    }

    // The road in use of the agent a request is let in on moves to the road it went out on only where the one it
    // was read from is spent, and only from that road, so requests let in together never move it back.
    if let Some((agent, from, to)) = moved.iter().find(|(agent, ..)| request.seat.as_deref() == Some(agent))
      && crate::role_agents::road_moved(&ground.db, agent, from.as_ref(), to)
        .await
        .map_err(faulted)?
    {
      eprintln!(
        "{} slot {}: {agent}'s road in use moved to {}/{}",
        request.role, request.token, to.provider, to.model
      );
    }
  }

  Ok(admitted)
}

/// The line a request let in on an agent's own road in place of the road of the supervisor it follows is logged
/// with: the role, the request, the agent and its own road, and why the supervisor's road was passed over.
pub fn fallback_line(request: &Request, agent: &str, why: &str) -> String {
  format!(
    "{} slot {}: let in on {agent}'s own road {}/{} in place of its asker's; {why}",
    request.role, request.token, request.provider, request.model
  )
}

// Numbers a waiting request's ask in the line's one increasing order of asks, and answers the ask its owner
// made before this one, none where this is its first.
async fn ask<C: ConnectionTrait>(db: &C, token: &str) -> Result<Option<i64>, Fault> {
  let before =
    one(db, r#"SELECT "asked" FROM "role_slot_requests" WHERE "token" = $1"#, vec![token.into()])
      .await
      .map_err(faulted)?
      .map(|row| row.try_get::<Option<i64>>("", "asked"))
      .transpose()
      .map_err(faulted)?
      .flatten();

  run(
    db,
    r#"UPDATE "role_slot_requests" SET "asked" = nextval('role_slot_asks') WHERE "token" = $1"#,
    vec![token.into()],
  )
  .await
  .map_err(faulted)?;

  Ok(before)
}

async fn admission<C: ConnectionTrait>(
  db: &C,
  token: &str,
  role: &AgentRole,
  seats: Vec<Seat>,
  now: i64,
) -> Result<(Option<Request>, Vec<Request>), Fault> {
  // One role's asks are judged one at a time: the role's row is held until this transaction ends, so two asks
  // woken at once never both read the same agent as free (docs/role-slots.md, 「The line」).
  run(
    db,
    r#"SELECT 1 FROM "roles" WHERE "name" = $1 FOR UPDATE"#,
    vec![role.name.clone().into()],
  )
  .await
  .map_err(faulted)?;

  let Some(held) = request(db, token).await? else { return Ok((None, vec![])) };

  if held.state == "active" {
    return Ok((Some(held), vec![]));
  }

  // A reserved slot is let in by its reservation, never taken as a lease by whoever holds its token.
  if held.state != "waiting" || held.reservation.is_some() {
    return Ok((None, vec![]));
  }

  let since = ask(db, token).await?;
  let judged = judge(db, &held, role, &seats, since).await?;
  // Where the free agents' roads cannot answer it says why; where every agent it may take is busy, or a free
  // agent's road answers, it says nothing.
  let held_for = match &judged {
    Judged::NoSeat(Some(why)) => Some(why.clone()),
    Judged::NoSeat(None) | Judged::HeldBack | Judged::LetIn { .. } => None,
  };

  run(
    db,
    r#"UPDATE "role_slot_requests" SET "held_for" = $2 WHERE "token" = $1"#,
    vec![token.into(), held_for.into()],
  )
  .await
  .map_err(faulted)?;

  let Judged::LetIn {
    agent,
    entry,
    reserved,
    inherits,
  } = judged
  else {
    return Ok((None, vec![]));
  };
  let entry = *entry;
  let mut changed = vec![];

  if let Some(seat) = reserved
    && let Some(ended) = end_seat(db, &seat, "released", &format!("taken by {token}"), now).await?
  {
    changed.push(ended);
  }

  if let Some(first) = inherits
    && let Some(ended) = end_seat(db, &first, "cancelled", &format!("send given to {token}"), now).await?
  {
    changed.push(ended);
  }

  let admitted = admit(db, token, &entry, &agent, role.cap_for(held.account.as_deref()), now).await?;

  Ok((admitted, changed))
}

// What the line makes of a waiting request's ask now (docs/role-slots.md, 「The line」), reading and writing
// nothing. `since` is the ask its owner made before this one, none where this is its first.
pub(super) enum Judged {
  // No free agent it may take has a road that answers now: it keeps its place and stands in no one's way, with
  // why where a free agent's road cannot answer.
  NoSeat(Option<String>),
  // A free agent's road answers, but its place is taken, a request ahead stands in its way or the role's cap
  // is full.
  HeldBack,
  // Let in on the agent, on the road entry: in place of the slot its owner holds reserved in the role where one
  // stands, else of the first request ahead that is its own owner's reservation where that one stood in its way.
  LetIn {
    agent: String,
    entry: Box<Entry>,
    reserved: Option<String>,
    inherits: Option<String>,
  },
}

pub(super) async fn judge<C: ConnectionTrait>(
  db: &C,
  held: &Request,
  role: &AgentRole,
  seats: &[Seat],
  since: Option<i64>,
) -> Result<Judged, Fault> {
  // The agent a job's request goes back to is its seat where it is free and its road answers now; else the first
  // agent it may take that is free and whose road answers now, one kept for a job's request that is going back to
  // it passed over (docs/role-slots.md, 「The line」).
  let busy = crate::role_agents::busy(db, &held.role).await.map_err(faulted)?;
  let free: Vec<&Seat> = seats.iter().filter(|seat| !busy.contains(&seat.agent)).collect();
  let home = returning_seat(db, held).await?;
  let kept = kept_for_returning(db, held, role, since).await?;
  let answers = |seat: &&Seat| seat.road.as_ref().ok().map(|entry| (seat.agent.clone(), entry.clone()));
  let picked = free
    .iter()
    .filter(|seat| home.as_deref() == Some(seat.agent.as_str()))
    .find_map(answers)
    .or_else(|| free.iter().filter(|seat| !kept.contains(&seat.agent)).find_map(answers));
  let Some((agent, entry)) = picked else {
    if free.iter().any(|seat| kept.contains(&seat.agent) && seat.road.is_ok()) {
      return Ok(Judged::HeldBack);
    }

    return Ok(Judged::NoSeat(
      free
        .iter()
        .find(|seat| !kept.contains(&seat.agent))
        .and_then(|seat| seat.road.as_ref().err())
        .cloned(),
    ));
  };

  if place_taken(db, held.place_key.as_deref()).await? {
    return Ok(Judged::HeldBack);
  }

  // A slot its own owner holds reserved in this role is the request's place: the reservation's slot is given
  // up and the request let in in its stead, which moves nothing in the count.
  let reserved = one(
    db,
    r#"SELECT "token" FROM "role_slot_requests"
       WHERE "role" = $1 AND "owner" = $2 AND "state" = 'reserved' AND "reservation" IS NOT NULL
       ORDER BY "sequence" LIMIT 1"#,
    vec![held.role.clone().into(), held.owner.clone().into()],
  )
  .await
  .map_err(faulted)?;

  if let Some(reserved) = reserved {
    return Ok(Judged::LetIn {
      agent,
      entry: Box::new(entry),
      reserved: Some(reserved.try_get("", "token").map_err(faulted)?),
      inherits: None,
    });
  }

  if held.yielding && foreground_waits(db, &held.role, since).await? {
    return Ok(Judged::HeldBack);
  }

  // A request ahead stands in this one's way only where it could take the agent this one is let in on.
  let takes = |provider: &str, model: &str, asked_by: Option<&str>, wanted: Option<&str>| {
    could_take(role, &agent, provider, model, asked_by, wanted)
  };
  // One going back to its seat is held up there by a reservation and by another going back to the same seat alone.
  let returning = home.as_deref().filter(|home| *home == agent);
  let inherits = match in_the_way(
    db,
    &held.role,
    held.account.as_deref(),
    held.sequence,
    since,
    Some(&takes),
    returning,
  )
  .await?
  {
    None => None,
    Some((first, Some(_), owner)) if owner == held.owner => Some(first),
    Some(_) => return Ok(Judged::HeldBack),
  };

  if used(db, &held.role, held.account.as_deref()).await? >= role.cap_for(held.account.as_deref()) {
    return Ok(Judged::HeldBack);
  }

  Ok(Judged::LetIn {
    agent,
    entry: Box::new(entry),
    reserved: None,
    inherits,
  })
}

// Whether a request naming this provider and model (each empty where it names none), the supervisor that asked it
// and the agent it names could take `agent` of the role.
pub(super) fn could_take(
  role: &AgentRole,
  agent: &str,
  provider: &str,
  model: &str,
  asked_by: Option<&str>,
  wanted: Option<&str>,
) -> bool {
  let Some(seat) = role.agent(agent) else { return true };

  // One that names an agent could take this agent only where it is the one it names.
  if let Some(wanted) = wanted {
    return wanted == seat.name;
  }

  match provider.is_empty() {
    true => seat.entry().is_some() || asked_by.is_some(),
    false => {
      seat.on(provider, model)
        || ((seat.entry().is_none() || seat.holds(provider, model))
          && !role.agents.iter().any(|other| other.enabled && other.on(provider, model)))
    }
  }
}
