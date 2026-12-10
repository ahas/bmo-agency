//! The queue notices' spans and sizes the owner may change at any time (docs/api.md, 「settings」): each a settings
//! row of agency's own, read from the store at each use, its default the policy's where no row says one. A row
//! that does not read as a whole number at least the setting's least is no word, and the default stands.

use policy::job_notices::JOB_NOTICES;
use policy::job_review::JOB_REVIEW;
use sea_orm::ConnectionTrait;

use crate::queue::settings;

/// One setting: the field a caller reads and writes it by, the settings row it stands in, its default where no row
/// says one (none for no bound), and the least value a caller may set.
pub struct NoticeSetting {
  pub field: &'static str,
  pub row: &'static str,
  default: fn() -> Option<u64>,
  least: fn() -> u64,
}

const ONE: fn() -> u64 = || 1;

/// The most waiting items the queue's standing lists; none by default, every waiting item listed.
pub const STANDING_MOST_ITEMS: NoticeSetting = NoticeSetting {
  field: "standingMostItems",
  row: "standing_most_items",
  default: || None,
  least: ONE,
};

/// How long the standing a minute pass read is carried, in seconds.
pub const STANDING_FRESH_SECONDS: NoticeSetting = NoticeSetting {
  field: "standingFreshSeconds",
  row: "standing_fresh_seconds",
  default: || Some(JOB_NOTICES.catalogue.fresh_seconds),
  least: ONE,
};

/// How long a standing notice waits after it was last told before it is told again, in seconds; never shorter
/// than the sender's pass, which tells it.
pub const NOTICE_RETELL_SECONDS: NoticeSetting = NoticeSetting {
  field: "noticeRetellSeconds",
  row: "notice_retell_seconds",
  default: || Some(JOB_NOTICES.retell_seconds),
  least: || JOB_NOTICES.send_seconds,
};

/// How long after a change the sender waits before it owes a notice the change's own path did not, in seconds;
/// past the receiver's answer wait, so a notice still being handed is not owed twice.
pub const NOTICE_OWE_GRACE_SECONDS: NoticeSetting = NoticeSetting {
  field: "noticeOweGraceSeconds",
  row: "notice_owe_grace_seconds",
  default: || Some(JOB_NOTICES.owe_grace_seconds),
  least: || JOB_NOTICES.answer_seconds + 1,
};

/// How long after it was last told a job still waiting is told again, in seconds.
pub const WAIT_RETELL_SECONDS: NoticeSetting = NoticeSetting {
  field: "waitRetellSeconds",
  row: "wait_retell_seconds",
  default: || Some(JOB_NOTICES.wait_retell_seconds.unsigned_abs()),
  least: ONE,
};

/// How long a job waits before the owner is told of its wait as well, in seconds.
pub const WAIT_RAISE_SECONDS: NoticeSetting = NoticeSetting {
  field: "waitRaiseSeconds",
  row: "wait_raise_seconds",
  default: || Some(JOB_NOTICES.wait_raise_seconds.unsigned_abs()),
  least: ONE,
};

/// How long a job may stand under review with no turn running before its orderer is told again, in seconds.
pub const REVIEW_RETELL_SECONDS: NoticeSetting = NoticeSetting {
  field: "reviewRetellSeconds",
  row: "review_retell_seconds",
  default: || Some(JOB_REVIEW.review_retell_seconds.unsigned_abs()),
  least: ONE,
};

/// How long a job may stand under review with no turn running before the owner's room is told as well, in
/// seconds.
pub const REVIEW_RAISE_SECONDS: NoticeSetting = NoticeSetting {
  field: "reviewRaiseSeconds",
  row: "review_raise_seconds",
  default: || Some(JOB_REVIEW.review_raise_seconds.unsigned_abs()),
  least: ONE,
};

/// How long a job may stand under review with no turn running before it gives its checkout and seat up, in
/// seconds.
pub const REVIEW_PARK_SECONDS: NoticeSetting = NoticeSetting {
  field: "reviewParkSeconds",
  row: "review_park_seconds",
  default: || Some(JOB_REVIEW.review_park_seconds.unsigned_abs()),
  least: ONE,
};

/// How long a job stands starting before its orderer is told once more, in seconds.
pub const STARTING_SECONDS: NoticeSetting = NoticeSetting {
  field: "startingSeconds",
  row: "starting_seconds",
  default: || Some(JOB_NOTICES.starting_seconds),
  least: ONE,
};

/// How long a commit waits for its batch deployment before it is told as not going live, in minutes.
pub const DEPLOY_STALE_MINUTES: NoticeSetting = NoticeSetting {
  field: "deployStaleMinutes",
  row: "deploy_stale_minutes",
  default: || Some(JOB_NOTICES.deploy_stale_minutes.unsigned_abs()),
  least: ONE,
};

/// How many of a failed deployment's journal lines its notice carries.
pub const DEPLOY_JOURNAL_LINES: NoticeSetting = NoticeSetting {
  field: "deployJournalLines",
  row: "deploy_journal_lines",
  default: || Some(JOB_NOTICES.deploy_journal_lines as u64),
  least: ONE,
};

/// Every setting, in the order the settings route answers them.
pub const ALL: [NoticeSetting; 12] = [
  STANDING_MOST_ITEMS,
  STANDING_FRESH_SECONDS,
  NOTICE_RETELL_SECONDS,
  NOTICE_OWE_GRACE_SECONDS,
  WAIT_RETELL_SECONDS,
  WAIT_RAISE_SECONDS,
  REVIEW_RETELL_SECONDS,
  REVIEW_RAISE_SECONDS,
  REVIEW_PARK_SECONDS,
  STARTING_SECONDS,
  DEPLOY_STALE_MINUTES,
  DEPLOY_JOURNAL_LINES,
];

impl NoticeSetting {
  /// The least value a caller may set.
  pub fn least(&self) -> u64 {
    (self.least)()
  }

  /// Whether `value` is one a caller may set.
  pub fn takes(&self, value: u64) -> bool {
    value >= self.least()
  }

  /// The value in force: the row's where it says one a caller may set, else the default; a store that cannot be
  /// read leaves the default standing.
  pub async fn in_force(&self, db: &impl ConnectionTrait) -> Option<u64> {
    let held = settings::get(db, self.row).await.ok().flatten();

    held
      .and_then(|text| text.trim().parse::<u64>().ok())
      .filter(|value| self.takes(*value))
      .or_else(self.default)
  }

  /// The value in force where the setting always has one, as milliseconds.
  pub async fn millis(&self, db: &impl ConnectionTrait) -> i64 {
    let seconds = self.in_force(db).await.unwrap_or(u64::MAX / 1000);

    i64::try_from(seconds.saturating_mul(1000)).unwrap_or(i64::MAX / 2)
  }

  /// The value in force where the setting always has one, as a whole number of its own unit.
  pub async fn whole(&self, db: &impl ConnectionTrait) -> i64 {
    i64::try_from(self.in_force(db).await.unwrap_or(u64::MAX)).unwrap_or(i64::MAX)
  }

  /// The value in force as a count.
  pub async fn count(&self, db: &impl ConnectionTrait) -> usize {
    usize::try_from(self.in_force(db).await.unwrap_or(u64::MAX)).unwrap_or(usize::MAX)
  }

  /// The value written as the row, or the row given back to the default where `value` is none.
  pub async fn write(&self, db: &impl ConnectionTrait, value: Option<u64>) -> Result<(), String> {
    let written = match value {
      Some(value) => settings::set(db, self.row, &value.to_string()).await,
      None => settings::forget(db, self.row).await,
    };

    written.map_err(|why| why.detail)
  }
}
