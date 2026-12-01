//! How much an agent may take on now (docs/role-agents.md, 「When an agent is busy」): one rule, read from the
//! jobs' rows and the slot requests as they stand, by every place that asks — the queue's standing and the idle
//! agent's notice, a job's launch and a support checkout's growth — so none of them judges an agent free that
//! another judges busy.

use std::collections::{BTreeMap, BTreeSet};

use sea_orm::ConnectionTrait;
use store::{Fault, all};

use crate::order_run::dispatch::JOB_OWNER;
use crate::watches::machine_turn::AT_WORK;

/// How many runs at work an agent carries at once: a job whose turn is on the model is one, and an agent may carry
/// other jobs beside it that wait.
pub const RUNS_AT_WORK: usize = 1;

/// What each agent carries at work, by its name, each in the words a refusal names it by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Carried(BTreeMap<String, Vec<String>>);

impl Carried {
  /// What `agent` carries at work, none where it carries nothing.
  pub fn of(&self, agent: &str) -> &[String] {
    self.0.get(agent).map_or(&[], Vec::as_slice)
  }

  /// Whether `agent` takes one more run now: it carries fewer than the runs at work an agent carries at once.
  pub fn takes_more(&self, agent: &str) -> bool {
    self.of(agent).len() < RUNS_AT_WORK
  }

  /// The agents that take no more now, by name.
  pub fn full(&self) -> Vec<String> {
    self.0.keys().filter(|agent| !self.takes_more(agent)).cloned().collect()
  }

  /// `agent`, with what it carries, as a refusal names a busy agent.
  pub fn told(&self, agent: &str) -> String {
    format!("{agent}, which carries {}", self.of(agent).join(" and "))
  }
}

/// The rule a refusal of a busy agent names, with its limit.
pub fn rule() -> String {
  format!(
    "an agent carries at most {RUNS_AT_WORK} run at work at a time, a job whose turn is on the model counting \
     as one and a job under review, resting on its own background work, in a shell command of its turn or \
     whose item's close merged its commit counting for none"
  )
}

/// What every agent carries at work now, or `agent` alone where one is named: each job naming it that stands
/// starting or running, not in the machine's turn and with no merged close, a job holding its seat; and each slot
/// request let in on it that is at work and that no such job owns, so a job and its own request count once. A job
/// under review counts for none.
pub async fn carried<C: ConnectionTrait>(db: &C, agent: Option<&str>) -> Result<Carried, Fault> {
  let named = agent.map(str::to_owned);
  let jobs = all(
    db,
    r#"SELECT "id", "item_id", "item_agent" FROM "jobs"
       WHERE "item_agent" IS NOT NULL AND "item_agent" <> '' AND NOT "machine_turn" AND NOT "close_merged"
         AND "state" IN ('starting', 'running')
         AND ($1::text IS NULL OR "item_agent" = $1)
       ORDER BY "id""#,
    vec![named.clone().into()],
  )
  .await?;
  let mut carried: BTreeMap<String, Vec<String>> = BTreeMap::new();
  let mut owners = BTreeSet::new();

  for job in &jobs {
    let id: i64 = job.try_get("", "id")?;
    let item: i64 = job.try_get("", "item_id")?;
    let agent: String = job.try_get("", "item_agent")?;

    owners.insert(format!("{JOB_OWNER}{id}"));
    carried.entry(agent).or_default().push(format!("job {id} of item #{item}"));
  }

  let runs = all(
    db,
    &format!(
      r#"SELECT "seat", "owner", "source", "title" FROM "role_slot_requests"
         WHERE "state" = 'active' AND "seat" IS NOT NULL AND {AT_WORK}
           AND ($1::text IS NULL OR "seat" = $1)
         ORDER BY "sequence""#
    ),
    vec![named.into()],
  )
  .await?;

  for run in &runs {
    let owner: String = run.try_get("", "owner")?;

    if owners.contains(&owner) {
      continue;
    }

    let seat: String = run.try_get("", "seat")?;
    let source: String = run.try_get("", "source")?;
    let title: Option<String> = run.try_get("", "title")?;
    let what = match title.filter(|title| !title.trim().is_empty()) {
      Some(title) => format!("a {source} run, {title}"),
      None => format!("a {source} run"),
    };

    carried.entry(seat).or_default().push(what);
  }

  Ok(Carried(carried))
}
