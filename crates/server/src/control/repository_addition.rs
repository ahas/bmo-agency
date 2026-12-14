//! A repository a run adds or changes by its session token (docs/repositories.md, 「Who may add and change a
//! repository」): only a supervisor of an account does, acting for that account, naming the fields a run may set,
//! at a path on the account's own ground unless the account is a platform administrator's.

use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use serde_json::Value;

use super::Refused;
use super::person_ground_routes::account_ground;
use super::repository_routes::bad;
use crate::access::{self, Acting, Part};
use crate::places::Ground;
use crate::run_acting;

/// The fields a run's add may name; every other is set from the console.
const ADDED: [&str; 4] = ["name", "path", "label", "umbrella"];

/// The fields a run's change may name. `devCommand` and `prefixDocuments` stay the console's: agency runs the one
/// and reads the other as its own user, outside the account's isolation (docs/account-isolation.md).
const CHANGED: [&str; 5] = ["path", "label", "umbrella", "preamble", "rules"];

fn withheld() -> Refused {
  let next = "Do it in the console's repository tab, or ask a supervisor to.";

  Refused::new(
    StatusCode::FORBIDDEN,
    format!(
      "A session token adds or changes a repository only where it is the token of a supervisor of an account. {next}"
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

fn only(body: &Value, fields: &[&str], does: &str) -> Result<(), Refused> {
  match body
    .as_object()
    .and_then(|body| body.keys().find(|key| !fields.contains(&key.as_str())))
  {
    Some(field) => Err(bad(field, format!("A run {does} alone: set {field} from the console."))),
    None => Ok(()),
  }
}

/// The path a body names, judged against the account's ground and left as the one that was judged.
async fn keep_on_ground(ground: &Ground, account: i64, body: &mut Value) -> Result<(), Refused> {
  // A body naming no path is the route's to judge in its own words.
  let Some(path) = body.get("path").and_then(Value::as_str).map(str::trim).filter(|path| !path.is_empty())
  else {
    return Ok(());
  };

  if !crate::relations::is_admin(ground, account).await? {
    let real = on_ground(ground, account, path).await?.ok_or_else(outside_ground)?;

    body["path"] = real.into();
  }

  Ok(())
}

/// Whom the add of `holder`'s run acts for, its body judged; the body's path is left as the one that was judged.
pub async fn by_run(ground: &Ground, holder: &str, body: &mut Value) -> Result<Acting, Refused> {
  let account = run_acting::supervisor_account(ground, holder).await?.ok_or_else(withheld)?;
  let acting = Acting::Person(account);

  // A run's call names no `Owner-Key`, so the managed routes' judgement never asks this for it.
  crate::organisation::repositories::may_manage(ground, acting).await?;
  only(body, &ADDED, "adds a repository by its name, path, label and umbrella")?;
  keep_on_ground(ground, account, body).await?;

  Ok(acting)
}

/// The change `holder`'s run asks of the repository `name`, judged as its account's change in the console is, then
/// its body; the body's path is left as the one that was judged.
pub async fn change_by_run(
  ground: &Ground,
  holder: &str,
  name: &str,
  body: &mut Value,
) -> Result<(), Refused> {
  let account = run_acting::supervisor_account(ground, holder).await?.ok_or_else(withheld)?;

  access::judge_as(ground, Acting::Person(account), Part::Repositories, Some(name.to_owned())).await?;
  only(body, &CHANGED, "changes a repository's path, label, umbrella, preamble and rules")?;
  keep_on_ground(ground, account, body).await
}
