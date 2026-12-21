//! The providers' peak hours (docs/peak-hours.md): the windows the store holds, when each and all of them are on,
//! which provider's windows a road falls under and the windows an account keeps of its own over them. Moments are
//! epoch seconds.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::StatusCode;
use chrono::{
  DateTime, Datelike, Days, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone,
};
use chrono_tz::Tz;
use harness_providers::ARCHIVE_PROVIDERS;
use policy::fill_marks;
use policy::peak_hours::PEAK_HOURS;
use policy::roads::ROADS;
use sea_orm::{ConnectionTrait, DatabaseConnection, QueryResult};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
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
pub fn until(windows: &[Window], now: i64) -> Option<i64> {
  let mut spans: Vec<Span> = windows.iter().flat_map(|window| window.spans(now)).collect();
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
  windows: BTreeMap<String, Vec<Window>>,
  // By account and provider; an empty list is an account resting at none of the provider's hours.
  own: BTreeMap<(i64, String), Vec<Window>>,
  customs: Vec<Custom>,
  endpoint_accounts: BTreeSet<String>,
  // Of the agents' roads, the providers switched off and the `provider::model` selections a block stands on.
  off: BTreeSet<String>,
  blocked: BTreeSet<String>,
}

impl Peaks {
  /// The reading the roads of these agents are judged by; empty, judging nothing closed, where none of them rests
  /// at peak or neither a provider nor an account of theirs holds a window.
  pub async fn read<'a>(
    db: &DatabaseConnection,
    agents: impl IntoIterator<Item = &'a RoleAgent>,
  ) -> Result<Self, Refused> {
    let resting: Vec<&RoleAgent> = agents.into_iter().filter(|agent| agent.peak_rest).collect();
    let mut peaks = Self::default();

    if resting.is_empty() {
      return Ok(peaks);
    }

    for (provider, held) in every(db).await? {
      peaks.windows.insert(provider, held.into_iter().map(|held| held.window).collect());
    }

    for account in resting.iter().filter_map(|agent| agent.owner_account).collect::<BTreeSet<_>>() {
      for (provider, held) in own_of(db, account).await? {
        peaks.own.insert((account, provider), held.into_iter().map(|own| own.window).collect());
      }
    }

    if peaks.windows.is_empty() && peaks.own.is_empty() {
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
    )?;

    let own = agent.owner_account.and_then(|account| self.own.get(&(account, supplier.to_owned())));

    until(own.or_else(|| self.windows.get(supplier))?, now)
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
    agent.roads().iter().filter_map(|road| self.end(agent, &road, now)).max()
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
  pub provider: String,
  pub days: Vec<u8>,
  pub starts: String,
  pub ends: String,
  pub timezone: String,
  pub window: Window,
}

impl Held {
  /// The window as a route answers it, with the occurrence running or to come.
  pub fn view(&self, now: i64) -> Value {
    viewed(Some(self.id), &self.days, &self.starts, &self.ends, &self.timezone, &self.window, now)
  }
}

fn viewed(
  id: Option<i64>,
  days: &[u8],
  starts: &str,
  ends: &str,
  timezone: &str,
  window: &Window,
  now: i64,
) -> Value {
  let next = window.next(now);

  json!({
    "id": id,
    "days": days,
    "starts": starts,
    "ends": ends,
    "timezone": timezone,
    "startsAt": next.map(|span| span.starts_at),
    "endsAt": next.map(|span| span.ends_at),
  })
}

fn held(row: &QueryResult) -> Result<Held, Refused> {
  let id: i64 = row.try_get("", "id")?;
  let days: Vec<u8> = serde_json::from_str(&row.try_get::<String>("", "days")?).map_err(Refused::failed)?;
  let starts: String = row.try_get("", "starts")?;
  let ends: String = row.try_get("", "ends")?;
  let timezone: String = row.try_get("", "timezone")?;
  let window = Window::read(&days, &starts, &ends, &timezone)
    .map_err(|_| Refused::failed(format!("the stored peak hours {id} do not read")))?;

  Ok(Held {
    id,
    provider: row.try_get("", "provider")?,
    days,
    starts,
    ends,
    timezone,
    window,
  })
}

/// Every provider's windows, each list in the order they were added.
pub async fn every<C: ConnectionTrait>(db: &C) -> Result<BTreeMap<String, Vec<Held>>, Refused> {
  let mut read: BTreeMap<String, Vec<Held>> = BTreeMap::new();

  for row in all(db, r#"SELECT * FROM "provider_peak_hours" ORDER BY "id""#, vec![]).await? {
    let window = held(&row)?;

    read.entry(window.provider.clone()).or_default().push(window);
  }

  Ok(read)
}

/// One provider's windows in the order they were added.
pub async fn of<C: ConnectionTrait>(db: &C, provider: &str) -> Result<Vec<Held>, Refused> {
  all(
    db,
    r#"SELECT * FROM "provider_peak_hours" WHERE "provider" = $1 ORDER BY "id""#,
    vec![provider.into()],
  )
  .await?
  .iter()
  .map(held)
  .collect()
}

// One window of a provider, 404 where it holds none of the id.
async fn one_of<C: ConnectionTrait>(db: &C, provider: &str, id: &str) -> Result<Held, Fault> {
  let row = match id.parse::<i64>() {
    Ok(id) => {
      one(
        db,
        r#"SELECT * FROM "provider_peak_hours" WHERE "provider" = $1 AND "id" = $2"#,
        vec![provider.into(), id.into()],
      )
      .await?
    }
    Err(_) => None,
  };

  match row {
    Some(row) => Ok(held(&row)?),
    None => Err(Fault::Failed(Refused::new(
      StatusCode::NOT_FOUND,
      format!("{provider} holds no peak hours {id}"),
    ))),
  }
}

// The body's fields laid over what stands, then the whole read as a window.
#[derive(Deserialize, Serialize)]
struct Written {
  days: Vec<u8>,
  starts: String,
  ends: String,
  timezone: String,
}

impl Written {
  fn from(body: &Value, standing: Option<&Held>) -> Result<Self, Fault> {
    let Some(fields) = body.as_object() else {
      return refused("days", "The body is an object of days, starts, ends and timezone.");
    };

    if let Some(field) = fields
      .keys()
      .find(|field| !matches!(field.as_str(), "days" | "starts" | "ends" | "timezone"))
    {
      return refused(field, format!("{field} is no field of a provider's peak hours."));
    }

    let days = match fields.get("days") {
      Some(days) => match serde_json::from_value(days.clone()) {
        Ok(days) => days,
        Err(_) => return refused("days", "days: a list of ISO weekdays from 1 to 7."),
      },
      None => standing.map(|held| held.days.clone()).unwrap_or_default(),
    };
    let text = |field: &str, standing: Option<&String>| match (fields.get(field), standing) {
      (Some(Value::String(written)), _) => Ok(written.clone()),
      (None, Some(standing)) => Ok(standing.clone()),
      _ => refused(field, format!("{field}: a text is needed.")),
    };
    let mut written = Self {
      days,
      starts: text("starts", standing.map(|held| &held.starts))?,
      ends: text("ends", standing.map(|held| &held.ends))?,
      timezone: text("timezone", standing.map(|held| &held.timezone))?,
    };

    Window::read(&written.days, &written.starts, &written.ends, &written.timezone)?;
    written.days.sort_unstable();

    Ok(written)
  }

  // The columns a write gives, in the order the statements name them.
  fn values(&self) -> Result<Vec<sea_orm::Value>, Fault> {
    let days = serde_json::to_string(&self.days).map_err(Refused::failed)?;

    Ok(vec![
      days.into(),
      self.starts.clone().into(),
      self.ends.clone().into(),
      self.timezone.clone().into(),
      (now() * 1000).into(),
    ])
  }
}

/// A window added to a provider from its whole form.
pub async fn added<C: ConnectionTrait>(db: &C, provider: &str, body: &Value) -> Result<Held, Fault> {
  let written = Written::from(body, None)?;

  if of(db, provider).await?.len() >= PEAK_HOURS.most_per_provider {
    return refused(
      "days",
      format!("A provider holds at most {} windows of peak hours.", PEAK_HOURS.most_per_provider),
    );
  }

  let mut values = written.values()?;

  values.push(provider.into());

  let row = one(
    db,
    r#"INSERT INTO "provider_peak_hours" ("days", "starts", "ends", "timezone", "updated_at", "provider")
       VALUES ($1, $2, $3, $4, $5, $6) RETURNING *"#,
    values,
  )
  .await?
  .ok_or_else(|| Refused::failed("the added peak hours were not answered"))?;

  Ok(held(&row)?)
}

/// The fields a change names written over one window of a provider.
pub async fn changed<C: ConnectionTrait>(
  db: &C,
  provider: &str,
  id: &str,
  body: &Value,
) -> Result<Held, Fault> {
  let standing = one_of(db, provider, id).await?;
  let written = Written::from(body, Some(&standing))?;
  let mut values = written.values()?;

  values.push(standing.id.into());
  run(
    db,
    r#"UPDATE "provider_peak_hours"
       SET "days" = $1, "starts" = $2, "ends" = $3, "timezone" = $4, "updated_at" = $5 WHERE "id" = $6"#,
    values,
  )
  .await?;

  one_of(db, provider, id).await
}

/// One window of a provider taken away.
pub async fn removed<C: ConnectionTrait>(db: &C, provider: &str, id: &str) -> Result<(), Fault> {
  let standing = one_of(db, provider, id).await?;

  run(db, r#"DELETE FROM "provider_peak_hours" WHERE "id" = $1"#, vec![standing.id.into()]).await?;

  Ok(())
}

/// A window of an account's own, which holds no id: the account's list for a provider is written whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
  days: Vec<u8>,
  starts: String,
  ends: String,
  timezone: String,
  window: Window,
}

impl Own {
  /// The window as a route answers it, with the occurrence running or to come.
  pub fn view(&self, now: i64) -> Value {
    viewed(None, &self.days, &self.starts, &self.ends, &self.timezone, &self.window, now)
  }
}

/// The windows an account keeps of its own, by provider; a provider it set none for is absent.
pub async fn own_of<C: ConnectionTrait>(
  db: &C,
  account: i64,
) -> Result<BTreeMap<String, Vec<Own>>, Refused> {
  let mut read = BTreeMap::new();

  for row in all(
    db,
    r#"SELECT "provider", "windows" FROM "account_rest_hours" WHERE "account" = $1"#,
    vec![account.into()],
  )
  .await?
  {
    let provider: String = row.try_get("", "provider")?;
    let written: Vec<Written> =
      serde_json::from_str(&row.try_get::<String>("", "windows")?).map_err(Refused::failed)?;
    let windows = written
      .into_iter()
      .map(
        |Written {
           days,
           starts,
           ends,
           timezone,
         }| {
          let window = Window::read(&days, &starts, &ends, &timezone).map_err(|_| {
            Refused::failed(format!(
              "the stored rest hours of account {account} for {provider} do not read"
            ))
          })?;

          Ok(Own {
            days,
            starts,
            ends,
            timezone,
            window,
          })
        },
      )
      .collect::<Result<_, Refused>>()?;

    read.insert(provider, windows);
  }

  Ok(read)
}

/// An account's whole list for a provider written from the body's `windows`, an empty one resting at none.
pub async fn set_own<C: ConnectionTrait>(
  db: &C,
  account: i64,
  provider: &str,
  body: &Value,
) -> Result<(), Fault> {
  let Some(fields) = body.as_object() else {
    return refused("windows", "The body is an object of windows.");
  };

  if let Some(field) = fields.keys().find(|field| *field != "windows") {
    return refused(field, format!("{field} is no field of an account's rest hours."));
  }

  let Some(Value::Array(windows)) = fields.get("windows") else {
    return refused("windows", "windows: a list of windows is needed.");
  };

  if windows.len() > PEAK_HOURS.most_per_provider {
    return refused(
      "windows",
      format!("A provider holds at most {} windows of rest hours.", PEAK_HOURS.most_per_provider),
    );
  }

  let written = windows
    .iter()
    .map(|window| Written::from(window, None))
    .collect::<Result<Vec<_>, _>>()?;

  run(
    db,
    r#"INSERT INTO "account_rest_hours" ("account", "provider", "windows", "updated_at")
       VALUES ($1, $2, $3, $4)
       ON CONFLICT ("account", "provider")
       DO UPDATE SET "windows" = excluded."windows", "updated_at" = excluded."updated_at""#,
    vec![
      account.into(),
      provider.into(),
      serde_json::to_string(&written).map_err(Refused::failed)?.into(),
      (now() * 1000).into(),
    ],
  )
  .await?;

  Ok(())
}

/// An account's list for a provider taken away, leaving the provider's own hours to hold.
pub async fn drop_own<C: ConnectionTrait>(db: &C, account: i64, provider: &str) -> Result<(), Refused> {
  run(
    db,
    r#"DELETE FROM "account_rest_hours" WHERE "account" = $1 AND "provider" = $2"#,
    vec![account.into(), provider.into()],
  )
  .await?;

  Ok(())
}

/// The provider a write of hours names, 404 where no provider holds the name.
pub async fn known_provider(db: &DatabaseConnection, name: String) -> Result<String, Refused> {
  if !ARCHIVE_PROVIDERS.contains(&name.as_str()) && custom_providers::named(db, &name).await?.is_none() {
    return Err(unknown_provider(&name));
  }

  Ok(name)
}

/// The refusal of a name no provider holds.
pub fn unknown_provider(name: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, format!("no provider named {name}"))
}

/// This moment, in epoch seconds.
pub fn now() -> i64 {
  chrono::Utc::now().timestamp()
}
