//! What agency's design allows, as relations (docs/account-isolation.md, 「A unit's key」): the unit's
//! `relations.toml` declared to the account service under the key of `service:agency` as the server starts, and the
//! judgement of a call that carries a key of another unit or of agency's own processes: the key must hold `viewer`
//! (a read) or `editor` (any other method) on the door of the route's first path segment, and where the call names a
//! person with `Owner-Key`, `act_for` on that person.

use std::time::Duration;

use axum::http::{Method, StatusCode};
use bmo_chain::{Chain, Designed};
use tool_call::account_service::{AccountService, Mode, NAMESPACE};

use crate::control::{Refused, forbidden};
use crate::places::Ground;

/// The unit's own relations, compiled into the binary.
pub const RELATIONS: &str = include_str!("../../../relations.toml");

/// How long the declaration waits before it asks the account service again.
const ASK_AGAIN: Duration = Duration::from_secs(5);

/// The relations a `relations.toml` text holds, each with its subject, relation, object and why.
pub fn read(text: &str) -> Result<Vec<Designed>, String> {
  bmo_chain::read_designed(text)
}

/// The relations the unit declares.
pub fn lines() -> Result<Vec<Designed>, String> {
  read(RELATIONS)
}

/// The unit's relations declared to the account service as soon as it answers; a refusal is said once and the
/// declaration stops. Nothing is declared where no account service is named or the platform mode judges nothing, and
/// where the unit holds no key the declaration is said missing.
pub async fn declare(service: &AccountService, data_root: &std::path::Path) {
  if service.mode != Mode::Console || service.address.is_empty() || service.token.is_empty() {
    return;
  }

  let lines = match lines() {
    Ok(lines) => lines,
    Err(why) => return eprintln!("agency: the relations are not declared: {why}"),
  };
  let key = match bmo_chain::identity_key(data_root, NAMESPACE) {
    Ok(key) => key,
    Err(why) => return eprintln!("agency: the relations are not declared: {why}"),
  };

  if let Err(why) = crate::chain::of(service).declare_when_answered(&key, &lines, ASK_AGAIN).await {
    eprintln!("agency: the relations are not declared: {why}");
  }
}

/// The door a route is: the relation a call must hold on the object of the route's first path segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Door {
  pub relation: &'static str,
  pub object: String,
}

impl Door {
  /// The door of the route `method` `pattern`: `viewer` for a read, `editor` for any other method, on
  /// `agency/route:<first segment>`.
  pub fn of(method: &Method, pattern: &str) -> Self {
    let segment = pattern.trim_start_matches('/').split('/').next().unwrap_or_default();
    let segment = if segment.is_empty() { "root" } else { segment };

    Self {
      relation: if matches!(method, &Method::GET | &Method::HEAD) { "viewer" } else { "editor" },
      object: format!("{NAMESPACE}/route:{segment}"),
    }
  }
}

/// The unit a key belongs to, whatever it holds, for a call on a path no route answers: refused 401 for a key the
/// account service does not know or where none is named, and 503 where it does not answer.
pub async fn known(ground: &Ground, key: &str) -> Result<String, Refused> {
  let chain = judging(ground)?;
  let door = Door::of(&Method::GET, "/");

  match chain.check_caller(key, door.relation, &door.object, None).await {
    Ok(answer) => answer.caller.ok_or_else(unauthorized),
    Err(why) => {
      eprintln!("agency: a caller's key was not checked: {why}");

      Err(unchecked())
    }
  }
}

// The account service that judges keys; refused 401 where the platform judges nothing or none is named.
fn judging(ground: &Ground) -> Result<Chain, Refused> {
  let service = crate::apps::service(ground);

  if service.mode != Mode::Console {
    return Err(unauthorized());
  }

  let chain: Chain = crate::chain::of(&service);

  if !chain.named() {
    return Err(unauthorized());
  }

  Ok(chain)
}

fn unauthorized() -> Refused {
  Refused::new(StatusCode::UNAUTHORIZED, "unauthorized")
}

/// The unit a key belongs to, where it holds the door and, naming `person`, may act for them: refused 403 for a key
/// the account service does not know or one that holds no such relation, 401 where no account service is named, and
/// 503 where it does not answer, so nothing is allowed on a call that could not be judged.
pub async fn judge(
  ground: &Ground,
  key: &str,
  door: &Door,
  person: Option<i64>,
) -> Result<String, Refused> {
  let chain = judging(ground)?;
  let acting = person.map(|person| format!("{NAMESPACE}/user:{person}"));
  let door_check = chain.check_caller(key, door.relation, &door.object, None);
  let person_check = async {
    match &acting {
      Some(object) => chain.check_caller(key, "act_for", object, None).await.map(Some),
      None => Ok(None),
    }
  };
  let (door_answer, person_answer) = tokio::join!(door_check, person_check);
  let (door_answer, person_answer) = match (door_answer, person_answer) {
    (Ok(door), Ok(person)) => (door, person),
    (Err(why), _) | (_, Err(why)) => {
      eprintln!("agency: a caller's key was not checked: {why}");

      return Err(unchecked());
    }
  };
  let Some(caller) = door_answer.caller else {
    return Err(forbidden("The key names no unit the account service knows".to_owned()));
  };

  if !door_answer.holds {
    return Err(forbidden(format!("The unit {caller} holds no {} on {}", door.relation, door.object)));
  }

  if let (Some(person), Some(answer)) = (person, person_answer)
    && !answer.holds
  {
    return Err(forbidden(format!("The unit {caller} may not act for the person {person}")));
  }

  Ok(caller)
}

/// Whether the unit behind `key` holds `relation` on `object`, as the account service answers; refused 503 where it does
/// not answer, so nothing is allowed on a check that could not be made.
pub async fn holds(ground: &Ground, key: &str, relation: &str, object: &str) -> Result<bool, Refused> {
  let service = crate::apps::service(ground);
  let chain: Chain = crate::chain::of(&service);

  chain
    .check_caller(key, relation, object, None)
    .await
    .map(|answer| answer.holds)
    .map_err(|why| {
      eprintln!("agency: a caller's key was not checked: {why}");

      unchecked()
    })
}

fn unchecked() -> Refused {
  Refused::new(
    StatusCode::SERVICE_UNAVAILABLE,
    "Whether the caller may do this could not be checked: the account service did not answer",
  )
  .with_code("access-unchecked")
}
