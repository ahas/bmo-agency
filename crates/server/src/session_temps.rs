//! This machine's pass over the temporary folders of ended sessions (docs/sessions.md, 「A session's temporary
//! folders」): the sessions agency keeps whatever their folders' age, the pass itself once its span has gone by,
//! what it came to, and a folder past the named size told once.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use ::session_temps::{Large, Report, Rules, Running, folder_name, sweep};
use harness_providers::provider;
use policy::fill_marks;
use policy::job_notices::JOB_NOTICES;
use policy::session_temps::SESSION_TEMPS;
use serde::{Deserialize, Serialize};
use store::all;

use crate::apart_sessions::{self, Kept};
use crate::control::claude_accounts::login_homes;
use crate::notice_settings::{SESSION_TEMP_KEEP_HOURS, SESSION_TEMP_LARGE_GB};
use crate::outbox::{self, Keep, Notice};
use crate::places::Ground;
use crate::queue::orderer::Orderer;
use crate::queue::settings;

/// The settings row holding what this machine's last pass came to.
pub const RECORD_KEY: &str = "session_temps:this-machine";
// The settings row holding the large folders already told.
const TOLD_KEY: &str = "session_temps_told:this-machine";
// The event a large folder is told as.
const LARGE: &str = "session-temp-large";
const BYTES_PER_GB: u64 = 1_000_000_000;

/// What a pass came to and when it ran, as its settings row keeps it.
#[derive(Serialize, Deserialize)]
pub struct Recorded {
  pub at: i64,
  pub report: Report,
}

// The sessions one query names in its `session` column.
async fn column(ground: &Ground, sql: &str, values: Vec<sea_orm::Value>) -> Result<Vec<String>, String> {
  let rows = all(&ground.db, sql, values).await.map_err(|fault| fault.to_string())?;

  rows
    .iter()
    .filter_map(|row| {
      row.try_get::<Option<String>>("", "session").map_err(|why| why.to_string()).transpose()
    })
    .collect()
}

// The roles' sessions the next run of their key would resume, their record still standing.
async fn resumable(ground: &Ground, now: i64) -> Result<Vec<String>, String> {
  let rows = all(
    &ground.db,
    // The row `apart_sessions::take` would hand each key's next run.
    r#"SELECT DISTINCT ON ("role", "path", "provider", "model", "command_key", "agent") * FROM "role_sessions"
       WHERE "dropped" = 0 AND "held" = 0 AND "answered_at" IS NOT NULL
       ORDER BY "role", "path", "provider", "model", "command_key", "agent", "answered_at" DESC"#,
    vec![],
  )
  .await
  .map_err(|fault| fault.to_string())?;
  let machine = ground.machine();
  let logins = login_homes(&ground.db, &machine).await.map_err(|refused| refused.error)?;
  let mut sessions = vec![];

  for row in rows {
    let kept = Kept::of(&row).map_err(|fault| fault.to_string())?;

    if !apart_sessions::valid(&kept, now) {
      continue;
    }

    // A provider that names no record cannot say it is gone.
    let records = provider(&kept.provider).map_or_else(Vec::new, |one| {
      one.session_records(&machine, &logins, Path::new(&kept.path), &kept.session, &kept.model)
    });

    if records.is_empty() || records.iter().any(|record| record.exists()) {
      sessions.push(kept.session);
    }
  }

  Ok(sessions)
}

// The sessions the workers hold on their lines and have set aside.
async fn held_by_workers(ground: &Ground) -> Result<Vec<String>, String> {
  #[derive(Deserialize)]
  struct Named {
    id: Option<String>,
  }

  let rows = all(
    &ground.db,
    r#"SELECT "key", "value" FROM "settings"
       WHERE starts_with("key", 'agent_session:') OR starts_with("key", 'agent_session_shelf:')"#,
    vec![],
  )
  .await
  .map_err(|fault| fault.to_string())?;
  let mut sessions = vec![];

  for row in rows {
    let key: String = row.try_get("", "key").map_err(|why| why.to_string())?;
    let value: String = row.try_get("", "value").map_err(|why| why.to_string())?;
    let unread = |why: serde_json::Error| format!("the setting {key} cannot be read: {why}");
    let named: Vec<Named> = if key.starts_with("agent_session_shelf:") {
      serde_json::from_str::<std::collections::BTreeMap<String, Named>>(&value)
        .map_err(unread)?
        .into_values()
        .collect()
    } else {
      vec![serde_json::from_str(&value).map_err(unread)?]
    };

    sessions.extend(named.into_iter().filter_map(|one| one.id));
  }

  Ok(sessions)
}

/// The sessions whose folders stay whatever their age: those of the jobs at work, those a run had open or a role
/// answered on since `since`, the supervisors', the ones a role's next run would resume and the workers'. Any
/// read that fails is an error, never a shorter list.
pub async fn keep_list(ground: &Ground, since: i64, now: i64) -> Result<Vec<String>, String> {
  let mut sessions: BTreeSet<String> = BTreeSet::new();

  sessions.extend(crate::job_facts::live_sessions(&ground.db).await.map_err(|fault| fault.to_string())?);
  sessions.extend(
    column(
      ground,
      r#"SELECT "session" FROM "run_liveness" WHERE "ended_at" IS NULL OR "ended_at" >= $1
         UNION SELECT "session" FROM "role_sessions" WHERE "answered_at" >= $1
         UNION SELECT "harness_session" FROM "room_sessions"
         UNION SELECT "session_id" FROM "own_room_sessions"
         UNION SELECT "session_id" FROM "supervisors""#,
      vec![since.into()],
    )
    .await?,
  );
  sessions.extend(resumable(ground, now).await?);
  sessions.extend(held_by_workers(ground).await?);
  sessions.retain(|session| !session.is_empty());

  Ok(sessions.into_iter().collect())
}

fn gigabytes(bytes: u64) -> String {
  format!("{:.1}", bytes as f64 / BYTES_PER_GB as f64)
}

fn said(report: &Report) -> String {
  let held = report
    .held
    .map_or_else(String::new, |held| format!("; nothing removed: {}", word(held)));
  let unconfirmed = if report.names_unconfirmed { "; names under s/ not confirmed" } else { "" };

  format!(
    "session temps: {} folder(s), {} GB removed; {} folder(s), {} GB kept; {} failure(s){held}{unconfirmed}",
    report.removed.folders,
    gigabytes(report.removed.bytes),
    report.kept.folders,
    gigabytes(report.kept.bytes),
    report.failures.len(),
  )
}

// The kebab-case word a reason is written as.
fn word(reason: impl Serialize) -> String {
  serde_json::to_value(reason)
    .ok()
    .and_then(|value| value.as_str().map(str::to_owned))
    .unwrap_or_default()
}

// The runs on record of the session a folder is named for.
async fn runs_of(ground: &Ground, folder: &str) -> Result<String, String> {
  let name = Path::new(folder).file_name().and_then(|name| name.to_str()).unwrap_or_default();
  let under_s = Path::new(folder).parent().is_some_and(|parent| parent.ends_with("s"));
  let name = if under_s { name.to_owned() } else { folder_name(name) };
  let rows = all(&ground.db, r#"SELECT DISTINCT "session", "run" FROM "run_liveness""#, vec![])
    .await
    .map_err(|fault| fault.to_string())?;
  let mut runs = BTreeSet::new();

  for row in rows {
    let session: Option<String> = row.try_get("", "session").map_err(|why| why.to_string())?;

    if session.is_some_and(|session| folder_name(&session) == name) {
      runs.insert(row.try_get::<String>("", "run").map_err(|why| why.to_string())?);
    }
  }

  Ok(if runs.is_empty() {
    JOB_NOTICES.session_temp_no_run.clone()
  } else {
    runs.into_iter().collect::<Vec<_>>().join(", ")
  })
}

async fn tell(ground: &Ground, large: &Large) -> Result<(), String> {
  let stood = large.kept.map_or_else(
    || JOB_NOTICES.session_temp_removed.clone(),
    |why| fill_marks(&JOB_NOTICES.session_temp_kept, &[("why", &word(why))]),
  );
  let order = fill_marks(
    &JOB_NOTICES.session_temp_large_order,
    &[
      ("path", &large.path),
      ("size", &gigabytes(large.bytes)),
      ("runs", &runs_of(ground, &large.path).await?),
      ("stood", &stood),
    ],
  );
  let body = crate::watches::availability::owner_instruction(
    LARGE,
    &format!("{LARGE}:{}", large.path),
    format!("A session's temporary folder is large: {}", large.path),
    order,
    &Orderer::default(),
  );

  outbox::owe(&ground.db, ground.vars(), Notice::instruction(body, Keep::Once)).await
}

/// Each large folder told once while it stands.
pub async fn tell_large(ground: &Ground, large: &[Large]) -> Result<(), String> {
  let kept = settings::get(&ground.db, TOLD_KEY).await.map_err(|refusal| refusal.detail)?;
  let mut told: BTreeSet<String> =
    kept.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();

  for one in large {
    if !told.contains(&one.path) {
      tell(ground, one).await?;
      told.insert(one.path.clone());
    }
  }

  // A folder's mark goes with the folder, after the loop: one removed by this pass was already told.
  told.retain(|path| Path::new(path).exists());

  let written = if told.is_empty() {
    settings::forget(&ground.db, TOLD_KEY).await
  } else {
    let text = serde_json::to_string(&told).map_err(|why| why.to_string())?;

    settings::set(&ground.db, TOLD_KEY, &text).await
  };

  written.map_err(|refusal| refusal.detail)
}

/// One pass over the folders under the temporary folder `base` at `now`, what it came to logged and kept; none
/// where the span since the last has not gone by, or on a copy of the data root, whose store knows nothing of the
/// sessions the machine's folders belong to.
pub async fn pass(
  ground: &Ground,
  base: &Path,
  now: i64,
  look: impl FnOnce() -> Running + Send + 'static,
) -> Result<Option<Report>, String> {
  if ground.copy().is_some() {
    return Ok(None);
  }

  let last = settings::get(&ground.db, RECORD_KEY).await.map_err(|refusal| refusal.detail)?;
  let span = i64::try_from(SESSION_TEMPS.pass_seconds.saturating_mul(1000)).unwrap_or(i64::MAX);

  if last
    .and_then(|text| serde_json::from_str::<Recorded>(&text).ok())
    .is_some_and(|last| now.saturating_sub(last.at) < span)
  {
    return Ok(None);
  }

  let hours = SESSION_TEMP_KEEP_HOURS.read(&ground.db).await?.unwrap_or(SESSION_TEMPS.keep_hours);
  let large = SESSION_TEMP_LARGE_GB.read(&ground.db).await?.unwrap_or(SESSION_TEMPS.large_gb);
  let keep_secs = hours.saturating_mul(3600);
  let since = now.saturating_sub(i64::try_from(keep_secs.saturating_mul(1000)).unwrap_or(i64::MAX));
  let rules = Rules {
    keep_secs,
    large_bytes: large.saturating_mul(BYTES_PER_GB),
    keep: keep_list(ground, since, now).await?,
  };
  let base = base.to_path_buf();
  let moment = UNIX_EPOCH + Duration::from_millis(u64::try_from(now).unwrap_or_default());
  // A pass reads every file under the folders, so it stands off the runtime's own threads.
  let report = tokio::task::spawn_blocking(move || sweep(&base, &rules, moment, look))
    .await
    .map_err(|why| format!("the pass did not finish: {why}"))?;

  println!("{}", said(&report));

  let recorded = serde_json::to_string(&Recorded {
    at: now,
    report: report.clone(),
  })
  .map_err(|why| why.to_string())?;

  settings::set(&ground.db, RECORD_KEY, &recorded)
    .await
    .map_err(|refusal| refusal.detail)?;
  tell_large(ground, &report.large).await?;

  Ok(Some(report))
}
