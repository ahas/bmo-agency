//! The roads an agent's questions were passed over (docs/own-llm.md, 「An agent answers as a model」): what the
//! last try of each failed on, kept until that road answers again, and how a screen is told of it.

use policy::roads::ROADS;
use serde::{Deserialize, Serialize};

use crate::order::Entry;
use crate::places::Ground;
use crate::queue::settings;
use crate::road::{Answer, Closed, Resolution};

/// Why a road ahead of the one answering was passed over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Passed {
  pub provider: String,
  pub model: String,
  /// `not-owner`, `closed`, `refused` or `failed`.
  pub code: &'static str,
  pub why: String,
  /// When the failure was met, none for a road that was not tried.
  pub at: Option<i64>,
}

/// A road as the last question on it failed.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Failure {
  provider: String,
  model: String,
  account: Option<String>,
  /// Whether it was refused for a limit or a login, else it failed to answer.
  barred: bool,
  why: String,
  at: i64,
}

impl Failure {
  fn is(&self, entry: &Entry) -> bool {
    (&self.provider, &self.model, &self.account) == (&entry.provider, &entry.model, &entry.account)
  }
}

/// The failures one agent's roads stand on.
#[derive(Default)]
pub(crate) struct Failures {
  row: String,
  held: Vec<Failure>,
}

impl Failures {
  /// The agent's, none where they cannot be read: they tell a screen and never decide an answer.
  pub(crate) async fn of(ground: &Ground, agent: &str) -> Self {
    let row = format!("agent_road_failed:{agent}");
    let held = settings::get(&ground.db, &row)
      .await
      .unwrap_or_else(|why| {
        eprintln!("{row}: {}", why.detail);
        None
      })
      .and_then(|kept| serde_json::from_str(&kept).ok())
      .unwrap_or_default();

    Self { row, held }
  }

  pub(crate) async fn failed(&mut self, ground: &Ground, entry: &Entry, barred: bool, why: &str) {
    let same = |held: &Failure| held.is(entry) && held.barred == barred && held.why == why;

    if self.held.iter().any(same) {
      return;
    }

    self.held.retain(|held| !held.is(entry));
    self.held.push(Failure {
      provider: entry.provider.clone(),
      model: entry.model.clone(),
      account: entry.account.clone(),
      barred,
      why: why.to_owned(),
      at: crate::now_ms(),
    });
    self.keep(ground).await;
  }

  pub(crate) async fn answered(&mut self, ground: &Ground, entry: &Entry) {
    if self.held.iter().any(|held| held.is(entry)) {
      self.held.retain(|held| !held.is(entry));
      self.keep(ground).await;
    }
  }

  // A row that cannot be written costs the screen its account and the question nothing.
  async fn keep(&self, ground: &Ground) {
    let written = if self.held.is_empty() {
      settings::forget(&ground.db, &self.row).await
    } else {
      let held = serde_json::to_string(&self.held).unwrap_or_default();

      settings::set(&ground.db, &self.row, &held).await
    };

    if let Err(why) = written {
      eprintln!("{}: {}", self.row, why.detail);
    }
  }

  /// The roads of `entries` that failed, closed.
  pub(crate) fn closed<'a>(&'a self, entries: &'a [Entry]) -> impl Iterator<Item = Closed> + 'a {
    entries.iter().filter_map(|entry| {
      self.held.iter().find(|held| held.is(entry)).map(|held| closing(entry, &held.why))
    })
  }
}

/// The road of an entry closed for a reason, that road alone.
pub(crate) fn closing(entry: &Entry, why: &str) -> Closed {
  Closed {
    account: entry.account.clone(),
    model: Some(entry.model.clone()),
    ..Closed::plain(&entry.provider, why)
  }
}

/// The roads of a resolution ahead of the one that answers, each with why.
pub(crate) fn passed(resolution: &Resolution, unreached: &[Closed], failures: &Failures) -> Vec<Passed> {
  resolution
    .steps
    .iter()
    .map_while(|step| match &step.answer {
      Answer::Cannot(closed) => Some((&step.entry, closed)),
      Answer::Can(_) => None,
    })
    .map(|(entry, closed)| {
      let withheld = unreached.iter().any(|one| one.closes(entry));
      let failed = failures.held.iter().find(|held| held.is(entry) && !withheld);
      let code = match failed {
        _ if withheld => "not-owner",
        Some(held) if held.barred => "refused",
        Some(_) => "failed",
        None => "closed",
      };

      Passed {
        provider: entry.provider.clone(),
        model: entry.model.clone(),
        code,
        why: if withheld { ROADS.reasons.not_owner.clone() } else { closed.reason.clone() },
        at: failed.map(|held| held.at),
      }
    })
    .collect()
}
