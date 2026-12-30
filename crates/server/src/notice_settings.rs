//! The queue notices' spans and sizes, the subagent cap and the background work's processor and memory shares the
//! owner may change at any time (docs/api.md, 「settings」): each a settings row of agency's own, read from the
//! store at each use, its default the policy's where no row says one. A row
//! that does not read as a whole number at least the setting's least is no word, and the default stands.

use policy::background_memory::BACKGROUND_MEMORY;
use policy::background_processors::BACKGROUND_PROCESSORS;
use policy::job_notices::JOB_NOTICES;
use policy::job_review::JOB_REVIEW;
use policy::providers::claude_code::CLAUDE_CODE;
use policy::session_temps::SESSION_TEMPS;
use sea_orm::ConnectionTrait;

use crate::queue::settings;

/// The owner's own settings row of the flush minutes.
pub const MINUTES_KEY: &str = "deploy_flush_minutes";

/// One setting: the field a caller reads and writes it by, the settings row it stands in, its default where no row
/// says one (none for no bound), and the least value a caller may set.
pub struct NoticeSetting {
  pub field: &'static str,
  pub row: &'static str,
  default: fn() -> Option<u64>,
  least: fn() -> u64,
}

const ONE: fn() -> u64 = || 1;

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

/// How long a job may stand under review with no send running before its orderer is told again, in seconds.
pub const REVIEW_RETELL_SECONDS: NoticeSetting = NoticeSetting {
  field: "reviewRetellSeconds",
  row: "review_retell_seconds",
  default: || Some(JOB_REVIEW.review_retell_seconds.unsigned_abs()),
  least: ONE,
};

/// How long a job may stand under review with no send running before the owner's room is told as well, in
/// seconds.
pub const REVIEW_RAISE_SECONDS: NoticeSetting = NoticeSetting {
  field: "reviewRaiseSeconds",
  row: "review_raise_seconds",
  default: || Some(JOB_REVIEW.review_raise_seconds.unsigned_abs()),
  least: ONE,
};

/// How long a job may stand under review with no send running before it gives its checkout and seat up, in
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

/// The environment variable a program reads how many subagents it may run at once from.
pub const CONCURRENT_SUBAGENTS_VARIABLE: &str = "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS";

/// How many subagents a session may run at once, its default the policy's job variable.
pub const MAX_SUBAGENTS: NoticeSetting = NoticeSetting {
  field: "maxSubagents",
  row: "max_subagents",
  default: || Some(default_max_subagents()),
  least: ONE,
};

/// The subagent cap the policy names.
pub fn default_max_subagents() -> u64 {
  CLAUDE_CODE
    .launch
    .job_variables
    .get(CONCURRENT_SUBAGENTS_VARIABLE)
    .and_then(|value| value.parse().ok())
    .expect("the policy names the subagent cap as a whole number")
}

/// The subagent cap in force.
pub async fn max_subagents(db: &impl ConnectionTrait) -> u64 {
  MAX_SUBAGENTS.in_force(db).await.unwrap_or_else(default_max_subagents)
}

/// The share of the machine's physical cores the background work is bound to, in percent.
pub const BACKGROUND_PROCESSOR_PERCENT: NoticeSetting = NoticeSetting {
  field: "backgroundProcessorPercent",
  row: "background_processor_percent",
  default: || Some(BACKGROUND_PROCESSORS.percent),
  least: ONE,
};

/// The share of the machine's memory the background work is capped at, in percent.
pub const BACKGROUND_MEMORY_PERCENT: NoticeSetting = NoticeSetting {
  field: "backgroundMemoryPercent",
  row: "background_memory_percent",
  default: || Some(BACKGROUND_MEMORY.percent),
  least: ONE,
};

/// How many hours a session's temporary folder stays past the latest change in it.
pub const SESSION_TEMP_KEEP_HOURS: NoticeSetting = NoticeSetting {
  field: "sessionTempKeepHours",
  row: "session_temp_keep_hours",
  default: || Some(SESSION_TEMPS.keep_hours),
  least: ONE,
};

/// The size in GB past which a session's temporary folder is named to the owner.
pub const SESSION_TEMP_LARGE_GB: NoticeSetting = NoticeSetting {
  field: "sessionTempLargeGb",
  row: "session_temp_large_gb",
  default: || Some(SESSION_TEMPS.large_gb),
  least: ONE,
};

/// Every setting, in the order the settings route answers them.
pub const ALL: [NoticeSetting; 14] = [
  NOTICE_RETELL_SECONDS,
  NOTICE_OWE_GRACE_SECONDS,
  WAIT_RETELL_SECONDS,
  WAIT_RAISE_SECONDS,
  REVIEW_RETELL_SECONDS,
  REVIEW_RAISE_SECONDS,
  REVIEW_PARK_SECONDS,
  STARTING_SECONDS,
  DEPLOY_STALE_MINUTES,
  MAX_SUBAGENTS,
  BACKGROUND_PROCESSOR_PERCENT,
  BACKGROUND_MEMORY_PERCENT,
  SESSION_TEMP_KEEP_HOURS,
  SESSION_TEMP_LARGE_GB,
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
    self.read(db).await.unwrap_or_else(|_| (self.default)())
  }

  /// The value in force, or why the store cannot say: for a caller the default must not stand in for.
  pub async fn read(&self, db: &impl ConnectionTrait) -> Result<Option<u64>, String> {
    let held = settings::get(db, self.row)
      .await
      .map_err(|why| format!("the setting {} cannot be read: {}", self.field, why.detail))?;

    Ok(
      held
        .and_then(|text| text.trim().parse::<u64>().ok())
        .filter(|value| self.takes(*value))
        .or_else(self.default),
    )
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

/// The settings row that says whether a job's report is examined by its orderer (docs/api.md, 「settings」).
pub const ORDERER_EXAMINES_ROW: &str = "orderer_examines";

/// Whether a job's report is examined by its orderer: the settings row where it says `true` or `false`, else the
/// policy's default.
pub async fn orderer_examines(db: &impl sea_orm::ConnectionTrait) -> bool {
  match crate::queue::settings::get(db, ORDERER_EXAMINES_ROW).await.ok().flatten().as_deref() {
    Some("true") => true,
    Some("false") => false,
    _ => JOB_REVIEW.orderer_examines,
  }
}

/// A setting that lists unit name patterns: the field a caller reads and writes it by, the settings row it
/// stands in as a JSON array, and the words refusing another value.
pub struct UnitsSetting {
  pub field: &'static str,
  pub row: &'static str,
  pub refusal: &'static str,
}

/// The unit name patterns the owner spares from the background work's bounds.
pub const BACKGROUND_SPARED_UNITS: UnitsSetting = UnitsSetting {
  field: "backgroundSparedUnits",
  row: "background_spared_units",
  refusal: "The spared units are a list of unit name patterns, or null for none.",
};

/// The unit name patterns the owner keeps from being swapped out, beside the policy's.
pub const UNSWAPPED_UNITS: UnitsSetting = UnitsSetting {
  field: "unswappedUnits",
  row: "unswapped_units",
  refusal: "The unswapped units are a list of unit name patterns, or null for none.",
};

/// Every list of unit name patterns the settings route answers.
pub const UNIT_LISTS: [UnitsSetting; 2] = [BACKGROUND_SPARED_UNITS, UNSWAPPED_UNITS];

impl UnitsSetting {
  /// The patterns the owner names, none where no row says any, or why the row cannot be read.
  pub async fn read(&self, db: &impl ConnectionTrait) -> Result<Vec<String>, String> {
    let unread = |why: String| format!("the setting {} cannot be read: {why}", self.field);
    let held = crate::queue::settings::get(db, self.row).await.map_err(|why| unread(why.to_string()))?;

    held.map_or_else(
      || Ok(Vec::new()),
      |text| serde_json::from_str(&text).map_err(|why| unread(why.to_string())),
    )
  }

  /// The patterns the owner names, a row that cannot be read naming none.
  pub async fn in_force(&self, db: &impl ConnectionTrait) -> Vec<String> {
    self.read(db).await.unwrap_or_default()
  }
}

/// The flush minutes in force: the platform's word on the chain where it says one, else the settings row that
/// stood until the value moved, else the policy's (docs/api.md, 「settings」).
pub async fn deploy_flush_minutes(ground: &crate::places::Ground) -> i64 {
  let Some(standing) =
    crate::chain_settings::of(&policy::organisation::ORGANISATION.settings.deploy_flush_minutes.key)
  else {
    return JOB_NOTICES.deploy_flush_minutes;
  };

  crate::chain_settings::text(ground, &standing)
    .await
    .ok()
    .flatten()
    .and_then(|value| value.trim().parse::<i64>().ok())
    .filter(|minutes| *minutes > 0)
    .unwrap_or(JOB_NOTICES.deploy_flush_minutes)
}
