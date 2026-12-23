//! Peak hours (docs/peak-hours.md): the rest windows the store holds, the platform's and each account's own, when
//! each and all of them are on, and which of them a road falls under. Moments are epoch seconds.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::StatusCode;
use chrono::{
  DateTime, Datelike, Days, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone,
};
use chrono_tz::Tz;
use policy::fill_marks;
use policy::peak_hours::PEAK_HOURS;
use policy::roads::ROADS;
use sea_orm::{ConnectionTrait, DatabaseConnection, QueryResult, TransactionTrait};
use serde_json::{Map, Value, json};
use store::{all, one, run};

use crate::control::claude_accounts::moment_words;
use crate::control::custom_providers::{self, Custom};
use crate::control::fault::{Fault, refused};
use crate::control::{Refused, harness, registry};
use crate::order::Entry;
use crate::road::Closed;
use crate::role_agents::RoleAgent;

// How many days past today occurrences are looked for: past a whole week, so every window has a next one even
// where a clock change swallows one.
const AHEAD: usize = 15;

/// One window: the weekdays it starts on and its start and end on a zone's clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
  days: BTreeSet<u8>,
  starts: NaiveTime,
  ends: NaiveTime,
  zone: Tz,
}

/// One occurrence of a window, from its first second to the first second past it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Span {
  pub starts_at: i64,
  pub ends_at: i64,
}

impl Window {
  /// A window read from its written form, the field at fault named where it is none.
  pub fn read(days: &[u8], starts: &str, ends: &str, timezone: &str) -> Result<Self, Fault> {
    let held: BTreeSet<u8> = days.iter().copied().collect();

    if held.is_empty() || held.len() != days.len() || held.iter().any(|day| !(1..=7).contains(day)) {
      return refused(
        "days",
        "days: ISO weekdays from 1 (Monday) to 7 (Sunday), at least one and each once.",
      );
    }

    let Ok(zone) = timezone.parse() else {
      return refused("timezone", "timezone: an IANA time zone name, such as `America/Los_Angeles`.");
    };

    Ok(Self {
      days: held,
      starts: clock_time("starts", starts)?,
      ends: clock_time("ends", ends)?,
      zone,
    })
  }

  /// The occurrence running at `now`, else the next to come.
  pub fn next(&self, now: i64) -> Option<Span> {
    self.spans(now).into_iter().find(|span| span.ends_at > now)
  }

  // The occurrences from two days before today on, in the order of their days. The day is the one it starts on;
  // an end no later than the start is on the day after.
  fn spans(&self, now: i64) -> Vec<Span> {
    let Some(today) = DateTime::from_timestamp(now, 0).map(|at| at.with_timezone(&self.zone).date_naive())
    else {
      return vec![];
    };
    let first = today.checked_sub_days(Days::new(2)).unwrap_or(today);

    first
      .iter_days()
      .take(AHEAD + 3)
      .filter(|day| self.days.contains(&(day.weekday().number_from_monday() as u8)))
      .filter_map(|day| self.span_on(day))
      .collect()
  }

  // A time the clock skips is the first instant after it; a time it shows twice starts at the earlier and ends at
  // the later.
  fn span_on(&self, day: NaiveDate) -> Option<Span> {
    let end_day = if self.ends <= self.starts { day.succ_opt()? } else { day };
    let starts_at = instant(self.zone, day.and_time(self.starts), LocalResult::earliest)?;
    let ends_at = instant(self.zone, end_day.and_time(self.ends), LocalResult::latest)?;

    (ends_at > starts_at).then_some(Span { starts_at, ends_at })
  }
}

fn instant(
  zone: Tz,
  local: NaiveDateTime,
  pick: fn(LocalResult<DateTime<Tz>>) -> Option<DateTime<Tz>>,
) -> Option<i64> {
  // No zone has skipped more than a day, and every gap ends on a whole minute.
  (0..=24 * 60)
    .find_map(|minutes| pick(zone.from_local_datetime(&(local + TimeDelta::minutes(minutes)))))
    .map(|at| at.timestamp())
}

fn clock_time(field: &str, written: &str) -> Result<NaiveTime, Fault> {
  match NaiveTime::parse_from_str(written, "%H:%M") {
    Ok(time) if written.len() == 5 => Ok(time),
    _ => refused(field, format!("{field}: a time as `HH:MM`, from 00:00 to 23:59.")),
  }
}

/// When the peak running at `now` ends, none outside one: windows that overlap or adjoin are one, and windows
/// that never leave a gap end at the furthest occurrence looked for.
pub fn until<'a>(windows: impl IntoIterator<Item = &'a Window>, now: i64) -> Option<i64> {
  let mut spans: Vec<Span> = windows.into_iter().flat_map(|window| window.spans(now)).collect();
  let mut reach = now;

  spans.sort_unstable();

  for span in spans {
    if span.starts_at > reach {
      break;
    }

    reach = reach.max(span.ends_at);
  }

  (reach > now).then_some(reach)
}

/// The provider whose peak hours a road falls under: the road's own, but for a registry road whose model a custom
/// provider lists, which is that one (an enabled one first). A road on an endpoint login goes to another supplier,
/// so it falls under none.
pub fn supplier<'a>(
  provider: &'a str,
  model: Option<&str>,
  account: Option<&str>,
  customs: &'a [Custom],
  endpoint_accounts: &BTreeSet<String>,
) -> Option<&'a str> {
  if account.is_some_and(|account| endpoint_accounts.contains(account)) {
    return None;
  }

  if provider != registry::PROVIDER {
    return Some(provider);
  }

  let Some(model) = model.map(|model| model.split_once('@').map_or(model, |(model, _)| model)) else {
    return Some(provider);
  };
  let lists = |custom: &&Custom| custom_providers::listed(custom).iter().any(|listed| listed == model);
  let custom = customs
    .iter()
    .filter(lists)
    .find(|custom| custom.enabled)
    .or_else(|| customs.iter().find(lists));

  Some(custom.map_or(provider, |custom| custom.name.as_str()))
}

/// What the peak judgement of agents' roads reads once (docs/peak-hours.md, 「An agent that rests at peak」).
#[derive(Clone, Debug, Default)]
pub struct Peaks {
  platform: Vec<Held>,
  own: BTreeMap<i64, Vec<Held>>,
  // By account, the providers it takes none of the platform's windows for.
  without_defaults: BTreeMap<i64, BTreeSet<String>>,
  customs: Vec<Custom>,
  endpoint_accounts: BTreeSet<String>,
  // Of the agents' roads, the providers switched off and the `provider::model` selections a block stands on.
  off: BTreeSet<String>,
  blocked: BTreeSet<String>,
}

impl Peaks {
  /// The reading the roads of these agents are judged by; empty, judging nothing closed, where none of them rests
  /// at peak or neither the platform nor an account of theirs holds a window.
  pub async fn read<'a>(
    db: &DatabaseConnection,
    agents: impl IntoIterator<Item = &'a RoleAgent>,
  ) -> Result<Self, Refused> {
    let resting: Vec<&RoleAgent> = agents.into_iter().filter(|agent| agent.peak_rest).collect();
    let mut peaks = Self::default();

    if resting.is_empty() {
      return Ok(peaks);
    }

    peaks.platform = list(db, None).await?;

    for account in resting.iter().filter_map(|agent| agent.owner_account).collect::<BTreeSet<_>>() {
      peaks.own.insert(account, list(db, Some(account)).await?);
      peaks.without_defaults.insert(account, without_defaults(db, account).await?);
    }

    if peaks.platform.is_empty() && peaks.own.values().all(Vec::is_empty) {
      return Ok(peaks);
    }

    peaks.customs = custom_providers::every(db).await?;

    for row in
      all(db, r#"SELECT "id" FROM "claude_accounts" WHERE "credential_kind" = 'endpoint'"#, vec![]).await?
    {
      peaks.endpoint_accounts.insert(row.try_get("", "id")?);
    }

    let now_ms = crate::now_ms();

    for road in resting.iter().flat_map(|agent| agent.roads()) {
      if !harness::provider_enabled(db, &road.provider).await? {
        peaks.off.insert(road.provider.clone());
      }

      let selection = format!("{}::{}", road.provider, road.model);
      let block = crate::queue::routes::standing_block(db, &selection, now_ms)
        .await
        .map_err(|why| Refused::failed(why.0))?;

      if block.is_some() {
        peaks.blocked.insert(selection);
      }
    }

    Ok(peaks)
  }

  // When the peak a road falls under ends for the agent, none outside one.
  fn end(&self, agent: &RoleAgent, road: &Entry, now: i64) -> Option<i64> {
    let supplier = supplier(
      &road.provider,
      Some(&road.model),
      road.account.as_deref(),
      &self.customs,
      &self.endpoint_accounts,
    );
    let account = agent.owner_account;
    let without = account.and_then(|account| self.without_defaults.get(&account));
    let defaulted = !supplier.is_some_and(|supplier| without.is_some_and(|names| names.contains(supplier)));
    let own = account.and_then(|account| self.own.get(&account)).into_iter().flatten();
    let held = self.platform.iter().filter(|_| defaulted).chain(own);

    until(held.filter(|held| held.covers(supplier)).map(|held| &held.window), now)
  }

  /// The closure peak hours lay on a road for an agent: none where the agent does not rest at peak, was told to
  /// work through this one, or the road is outside one.
  pub fn closed(&self, agent: &RoleAgent, road: &Entry, now: i64) -> Option<Closed> {
    if !agent.peak_rest || agent.peak_work_until.is_some_and(|until| until > now) {
      return None;
    }

    let end = self.end(agent, road, now)?;

    Some(Closed {
      account: road.account.clone(),
      model: Some(road.model.clone()),
      reopens_at: Some(end),
      ..Closed::plain(&road.provider, fill_marks(&ROADS.reasons.peak, &[("until", &moment_words(end))]))
    })
  }

  /// When an agent resting for peak hours is free of them, the first of its roads to leave its peak; none where it
  /// does not rest: a road of its own is outside a peak and neither switched off nor blocked, or it holds none.
  pub fn rests(&self, agent: &RoleAgent, now: i64) -> Option<i64> {
    let mut free_at: Option<i64> = None;

    for road in agent.roads() {
      match self.closed(agent, &road, now) {
        Some(closed) => free_at = free_at.into_iter().chain(closed.reopens_at).min(),
        None
          if !self.off.contains(&road.provider)
            && !self.blocked.contains(&format!("{}::{}", road.provider, road.model)) =>
        {
          return None;
        }
        None => {}
      }
    }

    free_at
  }

  /// The latest end of the peaks an agent's roads stand in now, which working through this one lasts to.
  pub fn latest_end(&self, agent: &RoleAgent, now: i64) -> Option<i64> {
    agent.roads().iter().filter_map(|road| self.end(agent, road, now)).max()
  }

  /// The roads a walk over several seats passes for their peak hours: each closed for every seat that holds it.
  pub fn closed_to_all(&self, agents: &[RoleAgent], now: i64) -> Vec<Closed> {
    let mut closed: Vec<Closed> = vec![];

    for road in agents.iter().flat_map(RoleAgent::roads) {
      if closed.iter().any(|held| held.closes(&road)) {
        continue;
      }

      let same = |own: &Entry| {
        (&own.provider, &own.model, &own.account) == (&road.provider, &road.model, &road.account)
      };
      let mut holders = agents.iter().filter(|agent| agent.roads().iter().any(same));

      if let Some(all_closed) =
        holders.try_fold(None, |_, agent| self.closed(agent, &road, now).map(Some)).flatten()
      {
        closed.push(all_closed);
      }
    }

    closed
  }
}

/// A window as the store holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
  pub id: i64,
  /// The providers it is for, none where it is for every provider.
  pub providers: Option<Vec<String>>,
  pub days: Vec<u8>,
  pub starts: String,
  pub ends: String,
  pub timezone: String,
  pub window: Window,
}

impl Held {
  /// Whether it is for a road's supplier; a road with none falls only under a window for every provider.
  pub fn covers(&self, supplier: Option<&str>) -> bool {
    match &self.providers {
      None => true,
      Some(names) => supplier.is_some_and(|supplier| names.iter().any(|name| name == supplier)),
    }
  }

  /// The window as a route answers it, with the occurrence running or to come.
  pub fn view(&self, now: i64) -> Value {
    let next = self.window.next(now);

    json!({
      "id": self.id,
      "providers": self.providers,
      "days": self.days,
      "starts": self.starts,
      "ends": self.ends,
      "timezone": self.timezone,
      "startsAt": next.map(|span| span.starts_at),
      "endsAt": next.map(|span| span.ends_at),
    })
  }
}

fn held(row: &QueryResult) -> Result<Held, Refused> {
  let id: i64 = row.try_get("", "id")?;
  let days: Vec<u8> = serde_json::from_str(&row.try_get::<String>("", "days")?).map_err(Refused::failed)?;
  let starts: String = row.try_get("", "starts")?;
  let ends: String = row.try_get("", "ends")?;
  let timezone: String = row.try_get("", "timezone")?;
  let window = Window::read(&days, &starts, &ends, &timezone)
    .map_err(|_| Refused::failed(format!("the stored rest window {id} does not read")))?;

  Ok(Held {
    id,
    providers: (row.try_get::<i64>("", "every_provider")? == 0).then(Vec::new),
    days,
    starts,
    ends,
    timezone,
    window,
  })
}

/// The platform's windows, or an account's own, in the order they were added.
pub async fn list<C: ConnectionTrait>(db: &C, account: Option<i64>) -> Result<Vec<Held>, Refused> {
  let rows = all(
    db,
    r#"SELECT "rest_windows".*, "provider" FROM "rest_windows"
       LEFT JOIN "rest_window_providers" ON "window_id" = "id"
       WHERE "account" IS NOT DISTINCT FROM $1 ORDER BY "id", "provider""#,
    vec![account.into()],
  )
  .await?;
  let mut read: Vec<Held> = Vec::new();

  for row in rows {
    let id: i64 = row.try_get("", "id")?;

    if read.last().is_none_or(|last| last.id != id) {
      read.push(held(&row)?);
    }

    let name: Option<String> = row.try_get("", "provider")?;

    if let (Some(window), Some(name)) = (read.last_mut(), name)
      && let Some(names) = &mut window.providers
    {
      names.push(name);
    }
  }

  Ok(read)
}

fn no_window(id: &str) -> Fault {
  Fault::Failed(Refused::new(StatusCode::NOT_FOUND, format!("no rest window {id} stands here")))
}

// One window of the list, 404 where it holds none of the id.
async fn one_of<C: ConnectionTrait>(db: &C, account: Option<i64>, id: &str) -> Result<Held, Fault> {
  list(db, account)
    .await?
    .into_iter()
    .find(|held| id.parse() == Ok(held.id))
    .ok_or_else(|| no_window(id))
}

// A field's list of provider names, each once and each one of those allowed.
fn names(
  field: &str,
  value: Option<&Value>,
  allowed: &BTreeSet<String>,
) -> Result<BTreeSet<String>, Fault> {
  let Some(Value::Array(written)) = value else {
    return refused(field, format!("{field}: a list of provider names is needed."));
  };
  let mut read = BTreeSet::new();

  for name in written {
    match name.as_str() {
      Some(name) if allowed.contains(name) && read.insert(name.to_owned()) => {}
      _ => return refused(field, format!("{field}: each a provider that may be chosen, named once.")),
    }
  }

  Ok(read)
}

// The fields of a body that may hold these alone.
fn fields<'a>(body: &'a Value, held: &[&str]) -> Result<&'a Map<String, Value>, Fault> {
  let Some(fields) = body.as_object() else {
    return refused(held[0], format!("The body is an object of {}.", held.join(", ")));
  };

  match fields.keys().find(|field| !held.contains(&field.as_str())) {
    Some(field) => refused(field, format!("{field} is no field of this body.")),
    None => Ok(fields),
  }
}

// The whole of a window as a write gives it.
struct Written {
  providers: Option<BTreeSet<String>>,
  days: Vec<u8>,
  starts: String,
  ends: String,
  timezone: String,
}

impl Written {
  fn read(body: &Value, allowed: &BTreeSet<String>) -> Result<Self, Fault> {
    let fields = fields(body, &["providers", "days", "starts", "ends", "timezone"])?;
    let providers = match fields.get("providers") {
      Some(Value::Null) => None,
      value => {
        let read = names("providers", value, allowed)?;

        if read.is_empty() {
          return refused("providers", "providers: at least one, or null for every provider.");
        }

        Some(read)
      }
    };
    let Some(Ok(days)) = fields.get("days").map(|days| serde_json::from_value::<Vec<u8>>(days.clone()))
    else {
      return refused("days", "days: a list of ISO weekdays from 1 to 7.");
    };
    let text = |field: &str| match fields.get(field) {
      Some(Value::String(written)) => Ok(written.clone()),
      _ => refused(field, format!("{field}: a text is needed.")),
    };
    let mut written = Self {
      providers,
      days,
      starts: text("starts")?,
      ends: text("ends")?,
      timezone: text("timezone")?,
    };

    Window::read(&written.days, &written.starts, &written.ends, &written.timezone)?;
    written.days.sort_unstable();

    Ok(written)
  }

  // The columns a write gives, in the order the statements name them.
  fn values(&self) -> Result<Vec<sea_orm::Value>, Fault> {
    let days = serde_json::to_string(&self.days).map_err(Refused::failed)?;

    Ok(vec![
      i64::from(self.providers.is_none()).into(),
      days.into(),
      self.starts.clone().into(),
      self.ends.clone().into(),
      self.timezone.clone().into(),
      (now() * 1000).into(),
    ])
  }

  async fn link<C: ConnectionTrait>(&self, db: &C, id: i64) -> Result<(), Refused> {
    for name in self.providers.iter().flatten() {
      run(
        db,
        r#"INSERT INTO "rest_window_providers" ("window_id", "provider") VALUES ($1, $2)"#,
        vec![id.into(), name.as_str().into()],
      )
      .await?;
    }

    Ok(())
  }
}

/// A window added to the platform's list or an account's, from its whole form, naming none but the providers allowed.
pub async fn added(
  db: &DatabaseConnection,
  account: Option<i64>,
  body: &Value,
  allowed: &BTreeSet<String>,
) -> Result<Held, Fault> {
  let written = Written::read(body, allowed)?;

  if list(db, account).await?.len() >= PEAK_HOURS.most_per_list {
    return refused("days", format!("A list holds at most {} rest windows.", PEAK_HOURS.most_per_list));
  }

  let mut values = written.values()?;

  values.push(account.into());

  let transaction = db.begin().await.map_err(Refused::failed)?;
  let row = one(
    &transaction,
    r#"INSERT INTO "rest_windows"
         ("every_provider", "days", "starts", "ends", "timezone", "updated_at", "account")
       VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING "id""#,
    values,
  )
  .await?
  .ok_or_else(|| Refused::failed("the added rest window was not answered"))?;
  let id: i64 = row.try_get("", "id").map_err(Refused::failed)?;

  written.link(&transaction, id).await?;
  transaction.commit().await.map_err(Refused::failed)?;

  one_of(db, account, &id.to_string()).await
}

/// One window of the list written anew from its whole form.
pub async fn changed(
  db: &DatabaseConnection,
  account: Option<i64>,
  id: &str,
  body: &Value,
  allowed: &BTreeSet<String>,
) -> Result<Held, Fault> {
  let standing = one_of(db, account, id).await?;
  let written = Written::read(body, allowed)?;
  let mut values = written.values()?;

  values.push(standing.id.into());

  let transaction = db.begin().await.map_err(Refused::failed)?;

  run(
    &transaction,
    r#"UPDATE "rest_windows" SET "every_provider" = $1, "days" = $2, "starts" = $3, "ends" = $4,
         "timezone" = $5, "updated_at" = $6 WHERE "id" = $7"#,
    values,
  )
  .await?;
  run(
    &transaction,
    r#"DELETE FROM "rest_window_providers" WHERE "window_id" = $1"#,
    vec![standing.id.into()],
  )
  .await?;
  written.link(&transaction, standing.id).await?;
  transaction.commit().await.map_err(Refused::failed)?;

  one_of(db, account, id).await
}

/// One window of the list taken away.
pub async fn removed<C: ConnectionTrait>(db: &C, account: Option<i64>, id: &str) -> Result<(), Fault> {
  let standing = one_of(db, account, id).await?;

  run(db, r#"DELETE FROM "rest_windows" WHERE "id" = $1"#, vec![standing.id.into()]).await?;

  Ok(())
}

/// The providers an account takes none of the platform's windows for.
pub async fn without_defaults<C: ConnectionTrait>(
  db: &C,
  account: i64,
) -> Result<BTreeSet<String>, Refused> {
  let rows = all(
    db,
    r#"SELECT "provider" FROM "account_rest_without_defaults" WHERE "account" = $1"#,
    vec![account.into()],
  )
  .await?;

  Ok(rows.iter().map(|row| row.try_get("", "provider")).collect::<Result<_, _>>()?)
}

/// Those providers written whole from the body's `withoutDefaults`, naming none but those allowed.
pub async fn set_without_defaults(
  db: &DatabaseConnection,
  account: i64,
  body: &Value,
  allowed: &BTreeSet<String>,
) -> Result<(), Fault> {
  let fields = fields(body, &["withoutDefaults"])?;
  let written = names("withoutDefaults", fields.get("withoutDefaults"), allowed)?;
  let transaction = db.begin().await.map_err(Refused::failed)?;

  run(
    &transaction,
    r#"DELETE FROM "account_rest_without_defaults" WHERE "account" = $1"#,
    vec![account.into()],
  )
  .await?;

  for name in written {
    run(
      &transaction,
      r#"INSERT INTO "account_rest_without_defaults" ("account", "provider") VALUES ($1, $2)"#,
      vec![account.into(), name.into()],
    )
    .await?;
  }

  transaction.commit().await.map_err(Refused::failed)?;

  Ok(())
}

/// A removed provider's name taken off every window and account, with the windows that were for it alone.
pub async fn provider_removed<C: ConnectionTrait>(db: &C, name: &str) -> Result<(), Refused> {
  for statement in [
    r#"DELETE FROM "rest_window_providers" WHERE "provider" = $1"#,
    r#"DELETE FROM "account_rest_without_defaults" WHERE "provider" = $1"#,
  ] {
    run(db, statement, vec![name.into()]).await?;
  }

  run(
    db,
    r#"DELETE FROM "rest_windows" WHERE "every_provider" = 0
         AND NOT EXISTS (SELECT 1 FROM "rest_window_providers" WHERE "window_id" = "id")"#,
    vec![],
  )
  .await?;

  Ok(())
}

/// What a removed account kept of its own rest hours taken away.
pub async fn account_removed<C: ConnectionTrait>(db: &C, account: i64) -> Result<(), Refused> {
  for statement in [
    r#"DELETE FROM "rest_windows" WHERE "account" = $1"#,
    r#"DELETE FROM "account_rest_without_defaults" WHERE "account" = $1"#,
  ] {
    run(db, statement, vec![account.into()]).await?;
  }

  Ok(())
}

/// This moment, in epoch seconds.
pub fn now() -> i64 {
  chrono::Utc::now().timestamp()
}
