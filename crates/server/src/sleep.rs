//! The agents' sleep (docs/sleep.md): once a day, at its hour on the deployment's clock and within the policy's
//! window, each supervisor with something in its brain to sleep on is run once apart from its sessions, on its own
//! road, while no card stands under a claim: its brain is tended first and waited for up to a while, then the run is
//! repeated until nothing is left, and what it answers is written into its brain as one summary and told to its owner
//! in one record-only line. The supervisors due sleep side by side. A window that ends with no sleep, and a tending
//! that leaves needed memories out of reach, are alerted; a last try a restart cut is made once more. The judgement
//! of when is a function of the moment it is handed, so a test drives it with any clock; what reaches outside agency
//! stands behind `Night`.

use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};

use agent_session::{Conversation, Scope, Send as SessionSend, SendContext, Sessions, Start};
use bmo_brain_client::Tending;
use chrono::{DateTime, Duration as Span, NaiveDateTime, Timelike};
use futures_util::future::join_all;
use policy::sleep::{SLEEP, Sleep};
use sea_orm::{ConnectionTrait, QueryResult};
use serde::de::Error;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use store::{Fault, all, one, run};

use crate::herdr_backend::Shared;
use crate::lines::Trees;
use crate::outbox::{self, Keep, Notice, Receiver};
use crate::peers::brain::Pending;
use crate::places::Ground;
use crate::queue::orderer::Orderer;
use crate::queue::settings as kept;
use crate::road;

/// The folder beneath a supervisor's own folder a sleep's conversation goes out in.
const FOLDER: &str = "sleep";

/// The folder a supervisor's sleep goes out in: one of its own beneath the supervisor's own folder, apart from
/// every session the supervisor keeps, which a node the supervisor stands on makes beside that folder
/// (docs/sleep.md, 「The run」).
pub fn folder(data_root: &std::path::Path, agent: &str) -> std::path::PathBuf {
  harness_machine::supervisor_prompt::homes(data_root).join(agent).join(FOLDER)
}

const HOUR_MS: i64 = 60 * 60 * 1_000;
const MINUTE_MS: i64 = 60 * 1_000;

// How many readings of a tending under way fail one after another before the sleep goes on without it.
const UNREAD_MOST: u32 = 5;

/// The settings row what the last sleep left waiting is kept in, followed by the supervisor's name.
pub const LEFT: &str = "sleep_left:";

// The day of a try under way, so one a restart cut is known.
const TRYING: &str = "sleep_trying:";

// The day a tending was run for while it waits to be judged.
const UNJUDGED: &str = "sleep_tending:";

/// The settings rows a supervisor's alerts are kept told in, each followed by its name.
pub const MISSED_TOLD: &str = "sleep_missed_told:";
pub const UNREACHED_TOLD: &str = "sleep_unreached_told:";

/// A supervisor's sleep as its setting and its record hold it; a supervisor with no row sleeps at the policy's
/// hour and has never slept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
  pub on: bool,
  /// Its own hour, none for the policy's.
  pub hour: Option<u32>,
  /// The day it last slept for, `YYYY-MM-DD`.
  pub slept_on: Option<String>,
  /// The moment it last tried, in epoch milliseconds.
  pub tried_at: Option<i64>,
}

impl Default for Setting {
  fn default() -> Self {
    Self {
      on: true,
      hour: None,
      slept_on: None,
      tried_at: None,
    }
  }
}

impl Setting {
  fn of(row: &QueryResult) -> Result<Self, Fault> {
    let on: Option<bool> = row.try_get("", "on")?;
    let hour: Option<i32> = row.try_get("", "hour")?;

    Ok(Self {
      on: on.unwrap_or(true),
      hour: hour.and_then(|hour| u32::try_from(hour).ok()),
      slept_on: row.try_get("", "slept_on")?,
      tried_at: row.try_get("", "tried_at")?,
    })
  }
}

/// What the clock makes of a supervisor at a moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Judged {
  /// Its setting says it does not sleep.
  Off,
  /// The moment stands outside its window.
  Outside,
  /// It already slept for the day this window is for.
  Slept,
  /// It tried within this hour already; the next hour of the window tries again.
  TriedThisHour,
  /// It is due to sleep for the day named.
  Due { date: String },
}

/// The moment on the deployment's clock.
fn local(at: i64, offset_hours: i32) -> NaiveDateTime {
  DateTime::from_timestamp_millis(at).unwrap_or_default().naive_utc() + Span::hours(i64::from(offset_hours))
}

/// Whether a supervisor sleeps now: its window opens at its hour and runs the policy's hours on, the day it is for
/// the date the window began on, one try an hour.
pub fn judged(setting: &Setting, rules: &Sleep, now: i64) -> Judged {
  if !setting.on {
    return Judged::Off;
  }

  let hour = setting.hour.unwrap_or(rules.hour) % 24;
  let here = local(now, rules.utc_offset_hours);
  let into = (here.hour() + 24 - hour) % 24;

  if into >= rules.window_hours {
    return Judged::Outside;
  }

  let date = day(here - Span::hours(i64::from(into)));

  if setting.slept_on.as_deref() == Some(date.as_str()) {
    return Judged::Slept;
  }

  if tried_this_hour(setting, now) {
    return Judged::TriedThisHour;
  }

  Judged::Due { date }
}

fn day(moment: NaiveDateTime) -> String {
  moment.date().format("%Y-%m-%d").to_string()
}

// The deployment's clock is whole hours off UTC, so an hour of it is an hour of epoch milliseconds.
fn tried_this_hour(setting: &Setting, now: i64) -> bool {
  setting
    .tried_at
    .is_some_and(|tried| tried.div_euclid(HOUR_MS) == now.div_euclid(HOUR_MS))
}

// The day a supervisor is due for: its window's, or once past that window the day whose try was cut off.
fn due(setting: &Setting, rules: &Sleep, now: i64, trying: Option<&str>) -> Option<String> {
  match judged(setting, rules, now) {
    Judged::Due { date } => Some(date),
    Judged::Outside if !tried_this_hour(setting, now) => {
      let date = day(local(window(setting, rules, now).0, rules.utc_offset_hours));
      let cut = trying == Some(date.as_str()) && setting.slept_on.as_deref() != Some(date.as_str());

      cut.then_some(date)
    }
    _ => None,
  }
}

/// The latest window to have begun by the moment, from its first moment to the one past its last.
pub fn window(setting: &Setting, rules: &Sleep, now: i64) -> (i64, i64) {
  let hour = setting.hour.unwrap_or(rules.hour) % 24;
  let into = (local(now, rules.utc_offset_hours).hour() + 24 - hour) % 24;
  let since = (now.div_euclid(HOUR_MS) - i64::from(into)) * HOUR_MS;

  (since, since + i64::from(rules.window_hours) * HOUR_MS)
}

/// The instruction a sleep is asked, for the day named whose window began at `since`.
pub fn instruction(rules: &Sleep, date: &str, since: i64) -> String {
  policy::fill_marks(
    &rules.instruction,
    &[
      ("date", date),
      ("budget", &rules.budget_tokens.to_string()),
      ("since", &since.to_string()),
    ],
  )
}

/// What one send of a sleep answers: the summary, the counts and what still waits. A sleep of several sends is
/// the sum of them, with the last one's `left`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Report {
  pub summary: String,
  #[serde(default, deserialize_with = "count")]
  pub learned: i64,
  #[serde(default, deserialize_with = "count")]
  pub merged: i64,
  #[serde(default, deserialize_with = "count")]
  pub closed: i64,
  /// What it settled beside those: pairs set apart, rows confirmed, episodes that came to nothing.
  #[serde(default, deserialize_with = "count")]
  pub checked: i64,
  /// An answer that names none as a number does not read, so it is never taken for a finished sleep.
  #[serde(deserialize_with = "waiting")]
  pub left: i64,
}

// A whole number, written as one or as a string holding only one.
fn whole(value: &Value) -> Option<i64> {
  match value {
    Value::Number(number) => number.as_i64(),
    Value::String(text) => text.trim().parse().ok(),
    _ => None,
  }
}

// A count of what was done only reports, so one that is no number is none rather than a sleep that failed.
fn count<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
  Ok(whole(&Value::deserialize(deserializer)?).unwrap_or(0))
}

fn waiting<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
  whole(&Value::deserialize(deserializer)?)
    .filter(|left| *left >= 0)
    .ok_or_else(|| D::Error::custom("`left` is not a whole number of 0 or more"))
}

impl Report {
  fn settled(&self) -> i64 {
    self.learned + self.merged + self.closed + self.checked
  }
}

/// The report a sleep's answer holds: the one JSON object it was asked for, read by the JSON reader from its first
/// opening brace to its last closing one, since a model may put the object inside a fence or a sentence; why
/// where that does not read or holds no summary.
pub fn report_of(answer: &str) -> Result<Report, String> {
  let object = answer
    .find('{')
    .zip(answer.rfind('}'))
    .and_then(|(start, end)| answer.get(start..=end))
    .ok_or_else(|| "the sleep's answer holds no JSON object".to_owned())?;
  let report: Report =
    serde_json::from_str(object).map_err(|why| format!("the sleep's report does not read: {why}"))?;

  if report.summary.trim().is_empty() {
    return Err("the sleep's report has an empty `summary`".to_owned());
  }

  Ok(report)
}

/// The receiver's record-only line a sleep is told by.
pub fn line(agent: &str, date: &str, report: &Report) -> Value {
  json!({
    "code": "slept",
    "agent": agent,
    "date": date,
    "learned": report.learned,
    "merged": report.merged,
    "closed": report.closed,
  })
}

/// A boxed answer of `Night`.
pub type Going<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

/// What the owner is alerted of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Alert {
  /// The window of the day named ended with no sleep.
  Missed { date: String, why: String },
  /// The tending left more than the policy's share of the needed memories out of reach.
  Unreached { unreached: i64, needed: i64 },
}

/// What a sleep reaches outside agency's own store.
pub trait Night: Send + Sync {
  /// The moment now, in epoch milliseconds.
  fn now(&self) -> i64 {
    crate::now_ms()
  }
  /// The wait between two readings of a tending under way.
  fn pause(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
  /// A tending of the agent's brain started or gone on with; none where there is none to run.
  fn tend<'a>(&'a self, agent: &'a str) -> Going<'a, Option<Tending>>;
  /// How the latest tending of the agent's brain stands.
  fn tending<'a>(&'a self, agent: &'a str) -> Going<'a, Option<Tending>>;
  /// The owner of the agent alerted.
  fn alert<'a>(&'a self, agent: &'a str, alert: Alert) -> Going<'a, ()>;
  /// Whether any card of any node stands under a claim now.
  fn claimed(&self) -> Going<'_, bool>;
  /// What the agent's brain holds to sleep on; none where it has no brain.
  fn pending<'a>(&'a self, agent: &'a str) -> Going<'a, Option<Pending>>;
  /// The sleep run on the agent's road apart from its sessions, answered with its words.
  fn sleep<'a>(&'a self, agent: &'a str, instruction: &'a str) -> Going<'a, String>;
  /// The summary written into the agent's brain.
  fn summary<'a>(&'a self, agent: &'a str, date: &'a str, summary: &'a str) -> Going<'a, ()>;
  /// The owner told in one record-only line.
  fn tell<'a>(&'a self, agent: &'a str, line: Value) -> Going<'a, ()>;
}

/// What became of a supervisor due to sleep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
  /// A card stood under a claim, so the sleep was put off to the next hour.
  Claimed,
  /// The supervisor has no brain.
  NoBrain,
  /// Its brain held nothing to sleep on, so the day counts as slept with no run.
  Rested,
  /// It slept, its summary written; `told` says whether the owner's line was kept.
  Slept { report: Report, told: bool },
  /// The sleep did not go out or did not answer as asked; the next hour of the window tries again.
  Failed(String),
}

impl Outcome {
  /// Whether the day counts as slept.
  pub fn slept(&self) -> bool {
    matches!(self, Self::Rested | Self::Slept { .. })
  }
}

// Whether a tending is still to end: under way, or cut off by a restart of the brain.
fn unended(tending: &Tending) -> bool {
  tending.running || tending.ended_at.is_none()
}

/// The agent's brain tended and waited for until the tending ends or `until` passes; one cut off by a restart of
/// the brain is asked for again. None where there is none to run or the brain could not be asked: the sleep goes on
/// without it.
async fn tended(night: &dyn Night, agent: &str, until: i64) -> Option<Tending> {
  let mut state = match night.tend(agent).await {
    Ok(state) => state?,
    Err(why) => {
      eprintln!("sleep {agent}: its brain was not tended: {why}");

      return None;
    }
  };
  let mut unread = 0;

  while unended(&state) && night.now() < until {
    night.pause().await;

    let read = if state.running { night.tending(agent).await } else { night.tend(agent).await };

    match read {
      Ok(Some(next)) => {
        state = next;
        unread = 0;
      }
      Ok(None) => break,
      Err(why) => {
        unread += 1;

        if unread == UNREAD_MOST {
          eprintln!("sleep {agent}: its tending was not read: {why}");
          break;
        }
      }
    }
  }

  if let Some(error) = &state.error {
    eprintln!("sleep {agent}: its tending failed {} times, last: {error}", state.counts.failed);
  }

  Some(state)
}

/// What one try of a sleep came to, and the tending it ran first as last read.
#[derive(Debug)]
pub struct Tried {
  pub outcome: Outcome,
  pub tending: Option<Tending>,
  /// Whether the sleep went on before its tending ended.
  pub outran: bool,
}

/// The sleep's sends, one after another until nothing is left, one neither settles anything nor leaves less than
/// the one before, or `until` passes.
async fn slept_through(night: &dyn Night, agent: &str, asked: &str, until: i64) -> Result<Report, String> {
  let mut whole = Report::default();
  let mut summaries = vec![];
  let mut left_before = None;

  loop {
    let answer = night.sleep(agent, asked).await?;
    let report = report_of(&answer)?;
    let stalled = report.settled() <= 0 && left_before.is_some_and(|before| report.left >= before);

    left_before = Some(report.left);

    summaries.push(report.summary.trim().to_owned());
    whole.learned += report.learned;
    whole.merged += report.merged;
    whole.closed += report.closed;
    whole.checked += report.checked;
    whole.left = report.left;

    if report.left == 0 || stalled || night.now() >= until {
      whole.summary = summaries.join(" ");

      return Ok(whole);
    }
  }
}

/// One supervisor's sleep for the day named, whose window runs from `since` to `until`, through what it reaches.
pub async fn sleep_one(
  night: &dyn Night,
  rules: &Sleep,
  agent: &str,
  date: &str,
  (since, until): (i64, i64),
  left_before: bool,
) -> Tried {
  let mut tending = None;
  let outcome = async {
    match night.claimed().await {
      Ok(false) => {}
      Ok(true) => return Outcome::Claimed,
      Err(why) => return Outcome::Failed(format!("the cards could not be read: {why}")),
    }

    let pending = match night.pending(agent).await {
      Ok(None) => return Outcome::NoBrain,
      Ok(Some(pending)) => pending,
      Err(why) => return Outcome::Failed(format!("the brain could not be read: {why}")),
    };

    let waited = night.now() + rules.tending_wait_minutes * MINUTE_MS;

    tending = tended(night, agent, until.min(waited)).await;

    let open = tending.as_ref().is_some_and(|tending| tending.counts.open > 0);

    if !pending.any() && !open && !left_before {
      return Outcome::Rested;
    }

    let report = match slept_through(night, agent, &instruction(rules, date, since), until).await {
      Ok(report) => report,
      Err(why) => return Outcome::Failed(why),
    };

    if let Err(why) = night.summary(agent, date, &report.summary).await {
      return Outcome::Failed(format!("the summary was not written: {why}"));
    }

    let told = match night.tell(agent, line(agent, date, &report)).await {
      Ok(()) => true,
      Err(why) => {
        eprintln!("sleep {agent}: the owner's line was not kept: {why}");

        false
      }
    };

    Outcome::Slept { report, told }
  }
  .await;
  let outran = tending.as_ref().is_some_and(unended);

  if outran {
    match night.tending(agent).await {
      Ok(Some(last)) => tending = Some(last),
      Ok(None) => {}
      Err(why) => eprintln!("sleep {agent}: its tending was not read: {why}"),
    }
  }

  Tried {
    outcome,
    tending,
    outran,
  }
}

fn unkept(why: crate::Refusal) -> Fault {
  Fault::new(why.detail)
}

// Alerts once a day where the window has no later try. An alert that was not kept is left untold.
async fn missed<C: ConnectionTrait>(
  db: &C,
  night: &dyn Night,
  rules: &Sleep,
  agent: &str,
  date: &str,
  outcome: &Outcome,
  (at, until): (i64, i64),
) -> Result<(), String> {
  let fault = |why: crate::Refusal| why.detail;
  let why = match outcome {
    Outcome::Failed(why) => why.clone(),
    Outcome::Claimed => "a card stood under a claim".to_owned(),
    _ => return Ok(()),
  };
  // The next try is the first pass of another hour.
  let next_pass = night.now() + rules.tick_seconds as i64 * 1_000;
  let next = ((at.div_euclid(HOUR_MS) + 1) * HOUR_MS).max(next_pass);
  let key = format!("{MISSED_TOLD}{agent}");

  if next < until || kept::get(db, &key).await.map_err(fault)?.as_deref() == Some(date) {
    return Ok(());
  }

  let alert = Alert::Missed {
    date: date.to_owned(),
    why,
  };

  night.alert(agent, alert).await?;
  kept::set(db, &key, date).await.map_err(fault)
}

// An ended tending judged: alerted once each time a tending turns to leaving too much out of reach, and owed no
// longer. One still to end, or whose alert was not kept, stays owed for a later pass.
async fn weighed<C: ConnectionTrait>(
  db: &C,
  night: &dyn Night,
  rules: &Sleep,
  agent: &str,
  date: &str,
  tending: &Tending,
) -> Result<(), String> {
  if unended(tending) {
    return Ok(());
  }

  let fault = |why: crate::Refusal| why.detail;
  let (unreached, needed) = (tending.counts.unreached, tending.counts.needed);
  let key = format!("{UNREACHED_TOLD}{agent}");

  if needed > 0 {
    if unreached * 100 <= needed * rules.unreached_percent {
      kept::forget(db, &key).await.map_err(fault)?;
    } else if kept::get(db, &key).await.map_err(fault)?.is_none() {
      night.alert(agent, Alert::Unreached { unreached, needed }).await?;
      kept::set(db, &key, date).await.map_err(fault)?;
    }
  }

  kept::forget(db, &format!("{UNJUDGED}{agent}")).await.map_err(fault)
}

// The tending an earlier try did not judge, one a restart cut among them, read again. The pairs it left open are
// left for the next sleep, which its own tending no longer counts.
async fn owed<C: ConnectionTrait>(
  db: &C,
  night: &dyn Night,
  rules: &Sleep,
  agent: &str,
) -> Result<(), Fault> {
  let key = format!("{UNJUDGED}{agent}");
  let date = match kept::get(db, &key).await.map_err(unkept)? {
    Some(date) => date,
    None => match kept::get(db, &format!("{TRYING}{agent}")).await.map_err(unkept)? {
      Some(date) => date,
      None => return Ok(()),
    },
  };

  match night.tending(agent).await {
    Ok(Some(tending)) => {
      if !unended(&tending) && tending.counts.open > 0 {
        let left = tending.counts.open.to_string();

        kept::set(db, &format!("{LEFT}{agent}"), &left).await.map_err(unkept)?;
      }

      if let Err(why) = weighed(db, night, rules, agent, &date, &tending).await {
        eprintln!("sleep {agent}: its owner was not alerted: {why}");
      }
    }
    Ok(None) => kept::forget(db, &key).await.map_err(unkept)?,
    Err(why) => eprintln!("sleep {agent}: its tending was not read: {why}"),
  }

  Ok(())
}

/// Every supervisor with its sleep setting, the default where it has none.
pub async fn settings<C: ConnectionTrait>(db: &C) -> Result<Vec<(String, Setting)>, Fault> {
  all(
    db,
    r#"SELECT s."name", z."on", z."hour", z."slept_on", z."tried_at" FROM "supervisors" s
       LEFT JOIN "supervisor_sleep" z ON z."agent" = s."name" ORDER BY s."name""#,
    vec![],
  )
  .await?
  .iter()
  .map(|row| Ok((row.try_get::<String>("", "name")?, Setting::of(row)?)))
  .collect()
}

/// One supervisor's sleep setting, the default where it has none.
pub async fn setting<C: ConnectionTrait>(db: &C, agent: &str) -> Result<Setting, Fault> {
  match one(
    db,
    r#"SELECT "on", "hour", "slept_on", "tried_at" FROM "supervisor_sleep" WHERE "agent" = $1"#,
    vec![agent.into()],
  )
  .await?
  {
    Some(row) => Setting::of(&row),
    None => Ok(Setting::default()),
  }
}

/// A supervisor's setting written: whether it sleeps and its own hour, none for the policy's.
pub async fn set<C: ConnectionTrait>(
  db: &C,
  agent: &str,
  on: bool,
  hour: Option<u32>,
) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "supervisor_sleep" ("agent", "on", "hour") VALUES ($1, $2, $3)
       ON CONFLICT ("agent") DO UPDATE SET "on" = $2, "hour" = $3"#,
    vec![agent.into(), on.into(), hour.map(|hour| hour as i32).into()],
  )
  .await
  .map(|_| ())
}

async fn tried<C: ConnectionTrait>(db: &C, agent: &str, at: i64) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "supervisor_sleep" ("agent", "tried_at") VALUES ($1, $2)
       ON CONFLICT ("agent") DO UPDATE SET "tried_at" = $2"#,
    vec![agent.into(), at.into()],
  )
  .await
  .map(|_| ())
}

async fn slept<C: ConnectionTrait>(db: &C, agent: &str, date: &str) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "supervisor_sleep" ("agent", "slept_on") VALUES ($1, $2)
       ON CONFLICT ("agent") DO UPDATE SET "slept_on" = $2"#,
    vec![agent.into(), date.into()],
  )
  .await
  .map(|_| ())
}

/// The supervisors a pass is at work for, which every other pass leaves alone.
#[derive(Debug, Default)]
pub struct Underway(Mutex<HashSet<String>>);

impl Underway {
  fn take<'a>(&'a self, agent: &'a str) -> Option<Held<'a>> {
    let mut names = self.0.lock().unwrap_or_else(PoisonError::into_inner);

    // Built only for a name taken: a guard dropped here would wait on the lock held and give the name up.
    names.insert(agent.to_owned()).then(|| Held { names: self, agent })
  }
}

struct Held<'a> {
  names: &'a Underway,
  agent: &'a str,
}

impl Drop for Held<'_> {
  fn drop(&mut self) {
    self.names.0.lock().unwrap_or_else(PoisonError::into_inner).remove(self.agent);
  }
}

// One supervisor's turn of a pass: what it owes judged, then its sleep where it is due, the try and the day slept
// recorded; none where it is not due.
async fn turn<C: ConnectionTrait>(
  db: &C,
  night: &dyn Night,
  rules: &Sleep,
  agent: &str,
  now: i64,
) -> Result<Option<Outcome>, Fault> {
  owed(db, night, rules, agent).await?;

  // Read once the name is held, so a try another pass has just ended is seen.
  let setting = setting(db, agent).await?;
  let at = now.max(night.now());
  let trying_key = format!("{TRYING}{agent}");
  let trying = kept::get(db, &trying_key).await.map_err(unkept)?;
  let Some(date) = due(&setting, rules, at, trying.as_deref()) else {
    return Ok(None);
  };
  let (since, until) = window(&setting, rules, at);

  // Marked before the try is recorded, so a cut between the two still leaves it to be made again.
  kept::set(db, &trying_key, &date).await.map_err(unkept)?;
  tried(db, agent, at).await?;

  let left_key = format!("{LEFT}{agent}");
  let left_before = kept::get(db, &left_key).await.map_err(unkept)?.is_some_and(|left| left != "0");
  let came_to = sleep_one(night, rules, agent, &date, (since, until), left_before).await;

  // A failed run leaves the pairs its tending left open, which the next try's tending no longer counts, and so
  // does a run that went on before its tending had left them.
  let open = came_to.tending.as_ref().map_or(0, |tending| tending.counts.open);
  let left = match &came_to.outcome {
    Outcome::Slept { report, .. } => Some(report.left),
    Outcome::Failed(_) if open > 0 => Some(open),
    _ => None,
  };
  let unseen = (came_to.outran && open > 0).then_some(open);

  if let Some(left) = left.max(unseen) {
    kept::set(db, &left_key, &left.to_string()).await.map_err(unkept)?;
  }

  if came_to.outcome.slept() {
    slept(db, agent, &date).await?;
  }

  let alerted = missed(db, night, rules, agent, &date, &came_to.outcome, (at, until)).await;

  if let Err(why) = &alerted {
    eprintln!("sleep {agent}: its owner was not alerted: {why}");
  }

  if let Some(tending) = &came_to.tending {
    kept::set(db, &format!("{UNJUDGED}{agent}"), &date).await.map_err(unkept)?;

    if let Err(why) = weighed(db, night, rules, agent, &date, tending).await {
      eprintln!("sleep {agent}: its owner was not alerted: {why}");
    }
  }

  if alerted.is_ok() {
    kept::forget(db, &trying_key).await.map_err(unkept)?;
  }

  let outcome = came_to.outcome;

  match &outcome {
    Outcome::Slept { report, told } => println!(
      "sleep {agent}: slept for {date}: {} learned, {} merged, {} closed, {} left{}",
      report.learned,
      report.merged,
      report.closed,
      report.left,
      if *told { "" } else { "; the owner was not told" }
    ),
    Outcome::Rested => println!("sleep {agent}: nothing to sleep on for {date}"),
    Outcome::Claimed => println!("sleep {agent}: a card stands under a claim; tried again next hour"),
    Outcome::NoBrain => {}
    Outcome::Failed(why) => eprintln!("sleep {agent}: did not sleep for {date}: {why}"),
  }

  Ok(Some(outcome))
}

/// One pass of the clock at the moment named: every supervisor due sleeps, all side by side, save one another pass
/// is still at work for; what became of each one due, by its name. One's fault in the store is said and ends its
/// turn alone.
pub async fn pass<C: ConnectionTrait>(
  db: &C,
  night: &dyn Night,
  rules: &Sleep,
  underway: &Underway,
  now: i64,
) -> Result<Vec<(String, Outcome)>, Fault> {
  let turns = settings(db).await?.into_iter().map(|(agent, _)| async move {
    let _held = underway.take(&agent)?;

    match turn(db, night, rules, &agent, now).await {
      Ok(outcome) => outcome.map(|outcome| (agent.clone(), outcome)),
      Err(fault) => {
        eprintln!("sleep {agent}: {}", fault.detail);

        None
      }
    }
  });

  Ok(join_all(turns).await.into_iter().flatten().collect())
}

/// What a sleep reaches in a running agency: the arbiter's master, the brain, the supervisor's road and its
/// sessions, and the receiver.
pub struct Nightly {
  pub ground: Arc<Ground>,
  pub sessions: Shared,
}

impl Nightly {
  async fn claimed_now(&self) -> Result<bool, String> {
    let Some(master) = crate::cards::master_of(&self.ground).await else {
      return Ok(false);
    };
    let picture = master.picture().await.map_err(|why| format!("{why:?}"))?;

    Ok(claimed_in(&picture))
  }

  // An instruction to the private room of the account that owns the supervisor, else the deployment owner's.
  async fn alerted_now(&self, agent: &str, alert: Alert) -> Result<(), String> {
    let supervisor = crate::supervisors::named(&self.ground.db, agent).await.map_err(|why| why.detail)?;
    let account = supervisor.and_then(|supervisor| supervisor.owner_account);
    let to = Orderer {
      room: Receiver::room_of(self.ground.vars(), account).await,
      ..Orderer::default()
    };
    let (event, summary, order) = words(&SLEEP, agent, &alert);
    let body = crate::watches::availability::owner_instruction(
      event,
      &format!("{event}:{agent}"),
      summary,
      order,
      &to,
    );

    outbox::owe(&self.ground.db, self.ground.vars(), Notice::instruction(body, Keep::Once)).await
  }

  async fn slept_now(&self, agent: &str, instruction: &str) -> Result<String, String> {
    let supervisor = crate::supervisors::named(&self.ground.db, agent)
      .await
      .map_err(|why| why.detail)?
      .ok_or_else(|| format!("no supervisor named {agent} is held"))?;
    let order = supervisor.order();
    // A supervisor's send walks the logins its supply took, its owner's otherwise.
    let ask =
      road::Ask::of(road::Row::Supervisor(agent), "chat", &order).carrying(crate::supply::carrying(
        crate::supply::chosen_for(&self.ground.roots.data, agent).as_ref(),
        crate::control::claude_accounts::Carrying::of_owner(supervisor.owner_account, None),
      ));
    let resolution = road::resolve(&self.ground, &ask).await?;
    let Some(taken) = resolution.road() else {
      return Err(resolution.sentence());
    };
    let folder = folder(&Trees::of(&self.ground).data, agent);

    std::fs::create_dir_all(&folder).map_err(|why| format!("{}: {why}", folder.display()))?;

    let session = self
      .sessions
      .start(Start {
        agent: agent.to_owned(),
        scope: Scope::Conversation(Conversation {
          provider: taken.provider.clone(),
          model: taken.model.clone(),
          cwd: folder.to_string_lossy().into_owned(),
        }),
      })
      .await
      .map_err(|why| format!("the sleep's session did not start: {why:?}"))?;
    let ended = self
      .sessions
      .send(SessionSend {
        session: session.id.clone(),
        prompt: instruction.to_owned(),
        context: SendContext::default(),
      })
      .await;

    if let Err(why) = self.sessions.end(&session.id).await {
      eprintln!("sleep {agent}: its session did not end: {why:?}");
    }

    let ended = ended.map_err(|why| format!("the sleep's send did not go out: {why:?}"))?;

    ended
      .answer
      .filter(|answer| !answer.trim().is_empty())
      .ok_or_else(|| ended.reason.unwrap_or_else(|| "the sleep's send answered nothing".to_owned()))
  }
}

/// An alert's event, its summary and the order it is told with.
pub fn words(rules: &Sleep, agent: &str, alert: &Alert) -> (&'static str, String, String) {
  match alert {
    Alert::Missed { date, why } => (
      "sleep-missed",
      format!("{agent} did not sleep for {date}"),
      policy::fill_marks(&rules.missed_order, &[("agent", agent), ("date", date), ("why", why)]),
    ),
    Alert::Unreached { unreached, needed } => (
      "tending-unreached",
      format!("Needed memories of {agent} are out of reach"),
      policy::fill_marks(
        &rules.unreached_order,
        &[
          ("agent", agent),
          ("unreached", &unreached.to_string()),
          ("needed", &needed.to_string()),
          ("percent", &rules.unreached_percent.to_string()),
        ],
      ),
    ),
  }
}

/// Whether any card of any node of the master's picture stands under a claim.
pub fn claimed_in(picture: &Value) -> bool {
  picture["nodes"].as_array().into_iter().flatten().any(|node| {
    node["cards"]
      .as_array()
      .into_iter()
      .flatten()
      .any(|card| card.get("claim").is_some_and(|claim| !claim.is_null()))
  })
}

impl Night for Nightly {
  fn pause(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
    Box::pin(tokio::time::sleep(std::time::Duration::from_secs(SLEEP.tending_poll_seconds)))
  }

  fn tend<'a>(&'a self, agent: &'a str) -> Going<'a, Option<Tending>> {
    Box::pin(async move { self.ground.peers.brain.tend(agent).await.map_err(|why| why.to_string()) })
  }

  fn tending<'a>(&'a self, agent: &'a str) -> Going<'a, Option<Tending>> {
    Box::pin(async move { self.ground.peers.brain.tending(agent).await.map_err(|why| why.to_string()) })
  }

  fn alert<'a>(&'a self, agent: &'a str, alert: Alert) -> Going<'a, ()> {
    Box::pin(self.alerted_now(agent, alert))
  }

  fn claimed(&self) -> Going<'_, bool> {
    Box::pin(self.claimed_now())
  }

  fn pending<'a>(&'a self, agent: &'a str) -> Going<'a, Option<Pending>> {
    Box::pin(async move { self.ground.peers.brain.pending(agent).await.map_err(|why| why.to_string()) })
  }

  fn sleep<'a>(&'a self, agent: &'a str, instruction: &'a str) -> Going<'a, String> {
    Box::pin(self.slept_now(agent, instruction))
  }

  fn summary<'a>(&'a self, agent: &'a str, date: &'a str, summary: &'a str) -> Going<'a, ()> {
    Box::pin(async move {
      self.ground.peers.brain.slept(agent, date, summary).await.map_err(|why| why.to_string())
    })
  }

  fn tell<'a>(&'a self, agent: &'a str, line: Value) -> Going<'a, ()> {
    Box::pin(async move {
      match Receiver::of(self.ground.vars()) {
        Some(receiver) => receiver.keep_line(agent, &line).await,
        None => Err("the deployment names no receiver".to_owned()),
      }
    })
  }
}
