//! A slot request: what it asks for and how it is queued.

use super::*;

/// One slot request with its lease (docs/api.md, 「slots, reservations and places」).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
  pub sequence: i64,
  pub token: String,
  pub request_key: String,
  pub owner: String,
  pub source: String,
  pub role: String,
  /// The path its run will work at, where its caller names one.
  pub path: Option<String>,
  /// The provider, model and effort it is let in on; empty until it is, unless its caller fixed its road.
  pub provider: String,
  pub model: String,
  pub effort: Option<String>,
  /// The role's cap when it was let in.
  pub capacity: i64,
  pub state: String,
  pub enqueued_at: i64,
  pub leased_at: Option<i64>,
  pub child_id: Option<String>,
  pub ended_at: Option<i64>,
  pub outcome: Option<String>,
  pub reservation: Option<String>,
  pub yielding: bool,
  pub place_key: Option<String>,
  /// The session its run continues, where its caller named one.
  pub session: Option<String>,
  /// One line naming the work it is asked for, where its asker names one.
  pub title: Option<String>,
  /// The supervisor that asked for it, where its asker names one.
  pub asked_by: Option<String>,
  /// The account it belongs to: its asking supervisor's owner account, none for the deployment's own
  /// (docs/role-slots.md, 「Accounts」).
  pub account: Option<String>,
  /// The run its child is, where its binding names one.
  pub agent_name: Option<String>,
  /// The one agent of its role it asks to be let in on, where its asker named one.
  pub agent_wanted: Option<String>,
  /// The queue whose run it is, none for the global place: where it names no agent, the seats that serve that
  /// queue take it (docs/role-agents.md, 「The place a seat belongs to」).
  pub seat_place: Option<String>,
  /// The agent of its role it was let in on, its seat (docs/role-agents.md); none until it is let in.
  pub seat: Option<String>,
  /// Why it waits where no provider of its road has quota, or none.
  pub held_for: Option<String>,
  /// Who gave it back — the token's holder, its owner, or the line on evidence its run ended — or none while
  /// it stands.
  pub ended_by: Option<String>,
  /// Whether the work it asks for was already under way, which peak hours do not hold back (docs/peak-hours.md).
  pub under_way: bool,
}

impl Request {
  /// The queue this request's run is for: its own place, or the global one
  /// (docs/role-agents.md, 「The place a seat belongs to」).
  pub fn run_place(&self) -> &str {
    self.seat_place.as_deref().unwrap_or(crate::queue::GLOBAL_PLACE)
  }
}

/// Who gave a request back (docs/role-slots.md, 「The line」).
pub const BY_HOLDER: &str = "holder";

pub const BY_OWNER: &str = "owner";

pub const BY_RUN_ENDED: &str = "run-ended";

/// The job a request is the run of, where its source is a job's: a job's slot is asked under the owner
/// `job-<id>` (docs/api.md, 「slots, reservations and places」).
pub fn job_of(request: &Request) -> Option<i64> {
  (request.source == JOB)
    .then(|| request.owner.strip_prefix(JOB_OWNER)?.parse().ok())
    .flatten()
}

/// The owner a job's slot is asked under, before the job's id.
pub const JOB_OWNER: &str = "job-";

impl Request {
  /// Whether its caller fixed the road it goes out on, which it then waits for and never leaves.
  pub fn fixed(&self) -> bool {
    !self.provider.is_empty() && self.state == "waiting"
  }
}

/// The event published as a slot request changes (docs/api.md, 「Events」): the request's token, its source and
/// its state, and its lease's fields as far as they are set.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotRequestChanged {
  pub token: String,
  pub source: String,
  pub state: String,
  pub role: String,
  pub owner: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub asked_by: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub child_id: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
  pub enqueued_at: i64,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub leased_at: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub ended_at: Option<i64>,
}

impl Event for SlotRequestChanged {
  const NAME: &'static str = "slot-request.changed";
}

impl SlotRequestChanged {
  /// The change one request is published as.
  pub fn of(request: &Request) -> Self {
    let some = |value: &Option<String>| value.clone().filter(|value| !value.is_empty());
    let kept = |value: &str| (!value.is_empty()).then(|| value.to_owned());

    Self {
      token: request.token.clone(),
      source: request.source.clone(),
      state: request.state.clone(),
      role: request.role.clone(),
      owner: request.owner.clone(),
      asked_by: some(&request.asked_by),
      title: some(&request.title),
      provider: kept(&request.provider),
      model: kept(&request.model),
      child_id: some(&request.child_id),
      agent_name: some(&request.agent_name),
      outcome: some(&request.outcome),
      enqueued_at: request.enqueued_at,
      leased_at: request.leased_at,
      ended_at: request.ended_at,
    }
  }
}

/// One request's change published on the bus (docs/api.md, 「Events」).
pub fn announce(events: &Bus, request: &Request) {
  events.publish(SlotRequestChanged::of(request));
}

fn optional_text(stored: String) -> Option<String> {
  (!stored.is_empty()).then_some(stored)
}

/// A request as its row holds it.
pub fn request_of(row: &QueryResult) -> Result<Request, Fault> {
  let get = |why: sea_orm::DbErr| why.to_string();

  Ok(Request {
    sequence: row.try_get("", "sequence").map_err(get)?,
    token: row.try_get("", "token").map_err(get)?,
    request_key: row.try_get("", "request_key").map_err(get)?,
    owner: row.try_get("", "owner").map_err(get)?,
    source: row.try_get("", "source").map_err(get)?,
    role: row.try_get("", "role").map_err(get)?,
    path: row.try_get("", "path").map_err(get)?,
    provider: row.try_get("", "provider").map_err(get)?,
    model: row.try_get("", "model").map_err(get)?,
    effort: optional_text(row.try_get("", "effort").map_err(get)?),
    capacity: row.try_get("", "capacity").map_err(get)?,
    state: row.try_get("", "state").map_err(get)?,
    enqueued_at: row.try_get("", "enqueued_at").map_err(get)?,
    leased_at: row.try_get("", "leased_at").map_err(get)?,
    child_id: row.try_get("", "child_id").map_err(get)?,
    ended_at: row.try_get("", "ended_at").map_err(get)?,
    outcome: row.try_get("", "outcome").map_err(get)?,
    reservation: row.try_get("", "reservation").map_err(get)?,
    yielding: row.try_get::<String>("", "class").map_err(get)? == "yielding",
    place_key: row.try_get("", "place_key").map_err(get)?,
    session: row.try_get("", "session").map_err(get)?,
    title: row.try_get("", "title").map_err(get)?,
    asked_by: row.try_get("", "asked_by").map_err(get)?,
    account: row.try_get("", "account").map_err(get)?,
    agent_name: row.try_get("", "agent").map_err(get)?,
    agent_wanted: row
      .try_get::<Option<String>>("", "agent_wanted")
      .map_err(get)?
      .filter(|name| !name.is_empty()),
    seat_place: row.try_get("", "seat_place").map_err(get)?,
    seat: row.try_get("", "seat").map_err(get)?,
    held_for: row.try_get("", "held_for").map_err(get)?,
    ended_by: row.try_get("", "ended_by").map_err(get)?,
    under_way: row.try_get::<i64>("", "under_way").map_err(get)? != 0,
  })
}

/// What a slot is asked for: the role, the path its run works at, and the road its caller fixes where it
/// fixes one — a repository's pin, the asking supervisor's own, a session's named road.
#[derive(Clone, Debug, Default)]
pub struct Wanted<'a> {
  pub role: &'a str,
  pub path: Option<&'a str>,
  pub fixed: Option<Entry>,
  /// The one agent of the role it is to be let in on, where its asker names one.
  pub agent: Option<&'a str>,
}

/// One slot asked of a role's line: under a key the asker names again, by whom, for what, and where only one
/// run at a time may stand.
#[derive(Clone, Debug, Default)]
pub struct Asked<'a> {
  pub request_key: String,
  pub owner: String,
  pub wanted: Wanted<'a>,
  pub yielding: bool,
  pub token: Option<&'a str>,
  pub place_key: Option<&'a str>,
  /// The queue whose seats this run takes where it names no agent: none for the global place, which is where
  /// every run that is no item's launch stands (docs/role-agents.md, 「The place a seat belongs to」).
  pub seat_place: Option<&'a str>,
  pub session: Option<&'a str>,
  pub title: Option<&'a str>,
  pub asked_by: Option<&'a str>,
  /// The account the slot belongs to where the ask names one directly rather than through a supervisor: a
  /// job's ask belongs to the account of the agent its item named. None leaves the ask's supervisor to answer
  /// it (docs/role-slots.md, 「Accounts」).
  pub account: Option<&'a str>,
  /// Whether the work is already under way, which its agent's peak hours do not hold back.
  pub under_way: bool,
}

/// The road a caller names for its slot: the provider and model, at the effort and thinking the role's agent
/// on that road names, else its first agent on that provider.
pub async fn named_road<C: ConnectionTrait>(
  db: &C,
  role: &str,
  provider: &str,
  model: &str,
) -> Result<Entry, Fault> {
  let held = role_of(db, role).await?;
  let own = held.order.entry_of(provider, model);

  Ok(Entry {
    provider: provider.to_owned(),
    account: own.and_then(|entry| entry.account.clone()),
    model: model.to_owned(),
    effort: own.and_then(|entry| entry.effort.clone()),
    thinking: own.and_then(|entry| entry.thinking.clone()),
    thinking_budget: own.and_then(|entry| entry.thinking_budget),
    answer_tokens: own.and_then(|entry| entry.answer_tokens),
    advisor: own.and_then(|entry| entry.advisor.clone()),
    subagent_model: own.and_then(|entry| entry.subagent_model.clone()),
  })
}

/// The provider a slot naming a model alone goes out on (docs/role-slots.md, 「Who takes a slot」): the first
/// entry of the role's order naming that model, else the role's active provider as the ask is made, else the
/// order's first.
pub async fn provider_for_model(
  ground: &crate::places::Ground,
  role: &str,
  model: &str,
) -> Result<String, Fault> {
  let held = role_of(&ground.db, role).await?;

  if let Some(entry) = held.order.entries.iter().find(|entry| entry.model == model) {
    return Ok(entry.provider.clone());
  }

  let ask = crate::road::Ask::of(crate::road::Row::Role(&held.name), &held.line, &held.order);
  let active = crate::road::resolve(ground, &ask)
    .await
    .ok()
    .and_then(|resolution| resolution.road().map(|road| road.provider.clone()));

  active
    .or_else(|| held.order.first().map(|entry| entry.provider.clone()))
    .ok_or_else(|| format!("The {role} role's order names no provider"))
}

/// The road a slot naming none is fixed to: for a role whose order is empty — the coder, as seeded — the one
/// road of the supervisor the ask names as its asker, as it stands now (docs/role-slots.md, 「A role that follows
/// its supervisor」). A slot of such a role no supervisor asks is refused, since it has no road. A role whose
/// order holds an entry is fixed to nothing and walks that order, whoever asks it.
pub async fn fixed_road<C: ConnectionTrait>(
  db: &C,
  role: &str,
  asked_by: Option<&str>,
) -> Result<Option<Entry>, Fault> {
  let held = role_of(db, role).await?;

  if !held.order.follows_supervisor() {
    return Ok(None);
  }

  let supervisor = match asked_by {
    Some(name) => crate::supervisors::named(db, name).await.map_err(faulted)?,
    None => None,
  };
  let Some(supervisor) = supervisor else {
    return Err(format!(
      "The {role} role's order is empty, so it goes out on the road of the supervisor that asks it, and no \
       supervisor asked this slot"
    ));
  };

  supervisor
    .road()
    .map(Some)
    .ok_or_else(|| format!("The supervisor {} names no provider to go out on", supervisor.name))
}

/// The request a token names.
pub async fn request<C: ConnectionTrait>(db: &C, token: &str) -> Result<Option<Request>, Fault> {
  one(db, r#"SELECT * FROM "role_slot_requests" WHERE "token" = $1"#, vec![token.into()])
    .await
    .map_err(faulted)?
    .as_ref()
    .map(request_of)
    .transpose()
}

/// The requests standing in the given states, in the order they came.
pub async fn requests<C: ConnectionTrait>(db: &C, states: &[&str]) -> Result<Vec<Request>, Fault> {
  let marks: Vec<String> = (1..=states.len()).map(|at| format!("${at}")).collect();
  let sql = format!(
    r#"SELECT * FROM "role_slot_requests" WHERE "state" IN ({}) ORDER BY "sequence""#,
    marks.join(",")
  );

  all(db, &sql, states.iter().map(|state| (*state).into()).collect())
    .await
    .map_err(faulted)?
    .iter()
    .map(request_of)
    .collect()
}

/// The role a slot is asked under, which the store must hold: an unknown role is an error, never a run on some
/// default (docs/role-slots.md, 「Who takes a slot」).
pub async fn role_of<C: ConnectionTrait>(db: &C, name: &str) -> Result<AgentRole, Fault> {
  agent_roles::named(db, name)
    .await
    .map_err(faulted)?
    .ok_or_else(|| agent_roles::unknown(name))
}

/// A slot asked of its role's line under the source its caller labels it with, or the one its token already
/// holds; `retain` keeps the token beside it in the same transaction, so no process dying between the two
/// leaves a request nobody owns.
pub async fn enqueue(
  ground: &Ground,
  asked: &Asked<'_>,
  source: &str,
  retain: impl AsyncFnOnce(&sea_orm::DatabaseTransaction, &Request) -> Result<(), Fault>,
) -> Result<Request, Fault> {
  let db = &ground.db;
  let events = &ground.events;
  if !KEY.is_match(&asked.request_key) || !KEY.is_match(&asked.owner) {
    return Err("Invalid slot request identity".to_owned());
  }

  if !SOURCE.is_match(source) {
    return Err("Invalid slot request source".to_owned());
  }

  let role = role_of(db, asked.wanted.role).await?;
  let place_key = asked.place_key.map(|key| text(key, "slot place key", 500)).transpose()?;
  let path = asked.wanted.path.map(|path| text(path, "slot path", 4096)).transpose()?;

  if let Some(token) = asked.token {
    let held = request(db, token).await?.ok_or("The slot request is gone")?;

    if held.request_key != asked.request_key || held.owner != asked.owner || held.role != role.name {
      return Err("The slot request does not match its token".to_owned());
    }

    if held.state == "released" || held.state == "cancelled" {
      return Err("The slot request is already finished".to_owned());
    }

    return Ok(held);
  }

  let fixed = asked.wanted.fixed.as_ref();

  // An agent its caller names is one of the role's, switched on (docs/role-agents.md, 「Which agent a run takes」).
  if let Some(wanted) = asked.wanted.agent
    && !role.agents.iter().any(|agent| agent.enabled && agent.name == wanted)
  {
    return Err(format!("The {} role holds no agent {wanted} that is switched on", role.name));
  }

  // A road its caller names is one an agent of the role holds, or one an agent that names no road takes
  // (docs/role-agents.md, 「Which agent a run takes」).
  if let Some(named) = fixed {
    let roads: Vec<String> = role
      .agents
      .iter()
      .filter_map(|agent| agent.entry())
      .map(|entry| format!("{} {}", entry.provider, entry.model))
      .collect();

    let follows = role.agents.iter().any(|agent| agent.enabled && agent.entry().is_none());

    if !roads.is_empty()
      && !follows
      && !role.agents.iter().any(|agent| agent.holds(&named.provider, &named.model))
    {
      return Err(format!(
        "No agent of the {} role is on {} {}; its agents are on: {}",
        role.name,
        named.provider,
        named.model,
        roads.join(", ")
      ));
    }
  }

  let account = asked_account(db, asked).await?;
  let written = db.begin().await.map_err(faulted)?;

  let opened = run(
    &written,
    r#"INSERT INTO "role_slot_requests" ("token", "request_key", "owner", "source", "role", "path", "provider",
         "model", "effort", "capacity", "state", "enqueued_at", "class", "place_key", "session", "title",
         "asked_by", "agent_wanted", "account", "seat_place", "under_way")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'waiting', $11, $12, $13, $14, $15, $16, $17, $18, $19,
         $20)
       ON CONFLICT ("request_key") DO NOTHING"#,
    vec![
      uuid::Uuid::new_v4().to_string().into(),
      asked.request_key.clone().into(),
      asked.owner.clone().into(),
      source.into(),
      role.name.clone().into(),
      path.into(),
      fixed.map(|entry| entry.provider.clone()).unwrap_or_default().into(),
      fixed.map(|entry| entry.model.clone()).unwrap_or_default().into(),
      fixed.and_then(|entry| entry.effort.clone()).unwrap_or_default().into(),
      role.cap_for(account.as_deref()).into(),
      crate::now_ms().into(),
      (if asked.yielding { "yielding" } else { "foreground" }).into(),
      place_key.clone().into(),
      asked.session.map(str::to_owned).into(),
      asked.title.map(str::to_owned).into(),
      asked.asked_by.map(str::to_owned).into(),
      asked.wanted.agent.map(str::to_owned).into(),
      account.clone().into(),
      asked.seat_place.map(str::to_owned).into(),
      i64::from(asked.under_way).into(),
    ],
  )
  .await
  .map_err(faulted)?;

  let held = one(
    &written,
    r#"SELECT * FROM "role_slot_requests" WHERE "request_key" = $1"#,
    vec![asked.request_key.clone().into()],
  )
  .await
  .map_err(faulted)?
  .as_ref()
  .map(request_of)
  .transpose()?
  .ok_or("The slot request was not written")?;

  if held.owner != asked.owner
    || held.source != source
    || held.role != role.name
    || held.place_key != place_key
  {
    return Err(format!("The slot request's identity changed: {}", asked.request_key));
  }

  // A key names one request for good: asked again while it stands it is answered with it, and once it was
  // given back the key is spent (docs/role-slots.md, 「The line」).
  if opened == 0 && (held.state == "released" || held.state == "cancelled") {
    return Err(format!(
      "The slot request {} was given back; a new slot is asked under a new request key",
      asked.request_key
    ));
  }

  retain(&written, &held).await?;
  written.commit().await.map_err(faulted)?;

  // A request asked again under its key stands as it did, and is not a change.
  if opened == 1 {
    announce(events, &held);
  }

  Ok(held)
}
