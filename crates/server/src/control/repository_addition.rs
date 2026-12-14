//! A repository a run adds by its session token (docs/repositories.md, 「Who may add and change a repository」):
//! only a supervisor of an account adds one, for that account, naming the fields a run may set, at a path on the
//! account's own ground unless the account is a platform administrator's.

use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use serde_json::Value;

use super::Refused;
use super::person_ground_routes::account_ground;
use super::repository_routes::bad;
use crate::access::Acting;
use crate::places::Ground;
use crate::relations::{Kind, Relation};
use crate::run_acting::{self, Needs};
use crate::supervisors;

/// The fields a run's add may name; every other is set from the console.
const FIELDS: [&str; 4] = ["name", "path", "label", "umbrella"];

fn withheld() -> Refused {
  let next = "Add it from the console's repository tab, or ask a supervisor to.";

  Refused::new(
    StatusCode::FORBIDDEN,
    format!(
      "A session token adds a repository only where it is the token of a supervisor of an account. {next}"
    ),
  )
  .with_code("addition-withheld")
  .with_recourse(
    Some("a supervisor of an account, or a person in the console".to_owned()),
    Some(next.to_owned()),
  )
}

fn outside_ground() -> Refused {
  Refused::new(
    StatusCode::FORBIDDEN,
    "The path is not on your account's own ground: name a directory under its isolation home or an agent's work folder by its absolute path.",
  )
  .with_code("path-outside-ground")
}

async fn resolved(path: &str) -> Option<PathBuf> {
  let path = Path::new(path);

  if !path.is_absolute() {
    return None;
  }

  tokio::fs::canonicalize(path).await.ok()
}

/// `path` with its links followed, where that stands in one of the account's ground folders.
async fn on_ground(ground: &Ground, account: i64, path: &str) -> Result<Option<String>, Refused> {
  let Some(real) = resolved(path).await else { return Ok(None) };

  for folder in account_ground(ground, account).await? {
    if resolved(&folder).await.is_some_and(|folder| real.starts_with(folder)) {
      return Ok(real.into_os_string().into_string().ok());
    }
  }

  Ok(None)
}

/// Whom the add of `holder`'s run acts for, its body judged; the body's path is left as the one that was judged.
pub async fn by_run(ground: &Ground, holder: &str, body: &mut Value) -> Result<Acting, Refused> {
  let account = supervisors::named(&ground.db, holder)
    .await?
    .and_then(|supervisor| supervisor.owner_account)
    .ok_or_else(withheld)?;
  let runs = run_acting::open_of_agent(ground, holder).await?;

  run_acting::judge(ground, &runs, &Needs::on(Relation::Editor, &Kind::Supervisor.object(holder))).await?;

  let acting = Acting::Person(account);

  // A run's call names no `Owner-Key`, so the managed routes' judgement never asks this for it.
  crate::organisation::repositories::may_manage(ground, acting).await?;

  if let Some(field) = body
    .as_object()
    .and_then(|body| body.keys().find(|key| !FIELDS.contains(&key.as_str())))
  {
    return Err(bad(
      field,
      format!(
        "A run adds a repository by its name, path, label and umbrella alone: set {field} from the console."
      ),
    ));
  }

  // A body naming no path is refused by the route in its own words.
  let Some(path) = body.get("path").and_then(Value::as_str).map(str::trim).filter(|path| !path.is_empty())
  else {
    return Ok(acting);
  };

  if !crate::relations::is_admin(ground, account).await? {
    let real = on_ground(ground, account, path).await?.ok_or_else(outside_ground)?;

    body["path"] = real.into();
  }

  Ok(acting)
}
