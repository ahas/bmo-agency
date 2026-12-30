//! The pass over the temporary folders of ended sessions (docs/sessions.md, 「A session's temporary folders」): the
//! sessions agency keeps whatever their folders' age, the pass itself once its span has gone by, on this machine
//! and on every ready node, what it came to, and a folder past the named size told once.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use ::session_temps::{Large, Report, Rules, Running, folder_name, sweep};
use harness_providers::provider;
use node_link::connect::SWEPT_TEMPS_FILE;
use node_link::frame::Frame;
use policy::fill_marks;
use policy::job_notices::JOB_NOTICES;
use policy::session_temps::SESSION_TEMPS;
use serde::{Deserialize, Serialize};
use store::all;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use crate::apart_sessions::{self, Kept};
use crate::control::claude_accounts::login_homes;
use crate::notice_settings::{SESSION_TEMP_KEEP_HOURS, SESSION_TEMP_LARGE_GB};
use crate::outbox::{self, Keep, Notice};
use crate::places::Ground;
use crate::queue::orderer::Orderer;
use crate::queue::settings;

/// The settings row holding what this machine's last pass came to.
pub const RECORD_KEY: &str = "session_temps:this-machine";
// The name this machine's told folders are kept under, beside each node's.
const THIS_MACHINE: &str = "this-machine";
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

async fn tell(ground: &Ground, node: Option<&str>, large: &Large) -> Result<(), String> {
  let shown = node.map_or_else(
    || large.path.clone(),
    |node| fill_marks(&JOB_NOTICES.session_temp_on_node, &[("path", &large.path), ("node", node)]),
  );
  let stood = large.kept.map_or_else(
    || JOB_NOTICES.session_temp_removed.clone(),
    |why| fill_marks(&JOB_NOTICES.session_temp_kept, &[("why", &word(why))]),
  );
  let order = fill_marks(
    &JOB_NOTICES.session_temp_large_order,
    &[
      ("path", &shown),
      ("size", &gigabytes(large.bytes)),
      ("runs", &runs_of(ground, &large.path).await?),
      ("stood", &stood),
    ],
  );
  let body = crate::watches::availability::owner_instruction(
    LARGE,
    &format!("{LARGE}:{shown}"),
    format!("A session's temporary folder is large: {shown}"),
    order,
    &Orderer::default(),
  );

  outbox::owe(&ground.db, ground.vars(), Notice::instruction(body, Keep::Once)).await
}

/// Each large folder of this machine's, or of the node named, told once while it stands.
pub async fn tell_large(ground: &Ground, node: Option<&str>, large: &[Large]) -> Result<(), String> {
  let key = format!("session_temps_told:{}", node.unwrap_or(THIS_MACHINE));
  let kept = settings::get(&ground.db, &key).await.map_err(|refusal| refusal.detail)?;
  let mut told: BTreeSet<String> =
    kept.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();

  for one in large {
    if !told.contains(&one.path) {
      tell(ground, node, one).await?;
      told.insert(one.path.clone());
    }
  }

  // A folder's mark goes with the folder, after the loop: one removed by this pass was already told. A node's
  // folder is seen only through its report, which names each large one that stayed.
  told.retain(|path| match node {
    None => Path::new(path).exists(),
    Some(_) => large.iter().any(|one| one.path == *path && one.kept.is_some()),
  });

  let written = if told.is_empty() {
    settings::forget(&ground.db, &key).await
  } else {
    let text = serde_json::to_string(&told).map_err(|why| why.to_string())?;

    settings::set(&ground.db, &key, &text).await
  };

  written.map_err(|refusal| refusal.detail)
}

async fn recorded(ground: &Ground, key: &str) -> Result<Option<Recorded>, String> {
  let kept = settings::get(&ground.db, key).await.map_err(|refusal| refusal.detail)?;

  Ok(kept.and_then(|text| serde_json::from_str(&text).ok()))
}

async fn record(ground: &Ground, key: &str, came: &Recorded) -> Result<(), String> {
  let text = serde_json::to_string(came).map_err(|why| why.to_string())?;

  settings::set(&ground.db, key, &text).await.map_err(|refusal| refusal.detail)
}

// A node's answer its link left in `folder`, logged, told and kept where it is not the one already kept.
async fn take_in(ground: &Ground, node: &str, folder: &Path) -> Result<(), String> {
  let Some(answer) = std::fs::read_to_string(folder.join(SWEPT_TEMPS_FILE))
    .ok()
    .and_then(|text| serde_json::from_str::<Recorded>(&text).ok())
  else {
    return Ok(());
  };
  let key = format!("session_temps:{node}");

  if recorded(ground, &key).await?.is_some_and(|last| last.at == answer.at) {
    return Ok(());
  }

  println!("{} on node {node}", said(&answer.report));
  tell_large(ground, Some(node), &answer.report.large).await?;
  record(ground, &key, &answer).await
}

// The next pass asked of a node through its link's control socket.
async fn ask(folder: &Path, asked: i64, rules: &Rules) -> Result<(), String> {
  let line = Frame::SweepTemps {
    asked,
    rules: rules.clone(),
  }
  .line();
  let exchange = async {
    let mut stream = UnixStream::connect(folder.join("control.sock")).await?;

    stream.write_all(line.as_bytes()).await?;

    let mut answer = String::new();

    BufReader::new(stream).read_line(&mut answer).await?;

    Ok::<_, std::io::Error>(answer)
  };
  let answer = tokio::time::timeout(Duration::from_secs(SESSION_TEMPS.ask_seconds), exchange)
    .await
    .map_err(|_| "its link did not answer".to_owned())?
    .map_err(|why| format!("its link is down: {why}"))?;
  let taken = serde_json::from_str::<serde_json::Value>(&answer)
    .is_ok_and(|answer| answer.get("ok").and_then(serde_json::Value::as_bool) == Some(true));

  taken
    .then_some(())
    .ok_or_else(|| "its link is down or older than this request".to_owned())
}

// Every ready node's last answer taken in, then the next pass asked of it. No node's failure stops another's.
async fn nodes(ground: &Ground, rules: &Rules, now: i64) -> Result<(), String> {
  let ready = all(
    &ground.db,
    r#"SELECT "node" FROM "node_workplaces" WHERE "state" = 'ready' ORDER BY "node""#,
    vec![],
  )
  .await
  .map_err(|fault| fault.to_string())?;

  for row in ready {
    let node: String = row.try_get("", "node").map_err(|why| why.to_string())?;
    let folder = ground.roots.data.join("nodes").join(&node);

    if let Err(why) = take_in(ground, &node, &folder).await {
      eprintln!("session temps: {node}: {why}");
    }

    if let Err(why) = ask(&folder, now, rules).await {
      eprintln!("session temps: {node} was not asked: {why}");
    }
  }

  Ok(())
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

  let span = i64::try_from(SESSION_TEMPS.pass_seconds.saturating_mul(1000)).unwrap_or(i64::MAX);

  if recorded(ground, RECORD_KEY)
    .await?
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
  let here = rules.clone();
  // A pass reads every file under the folders, so it stands off the runtime's own threads.
  let report = tokio::task::spawn_blocking(move || sweep(&base, &here, moment, look))
    .await
    .map_err(|why| format!("the pass did not finish: {why}"))?;

  println!("{}", said(&report));

  let came = Recorded { at: now, report };

  record(ground, RECORD_KEY, &came).await?;
  tell_large(ground, None, &came.report.large).await?;
  nodes(ground, &rules, now).await?;

  Ok(Some(came.report))
}
