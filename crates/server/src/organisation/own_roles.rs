//! A person's own roles and their changes over the platform's (docs/agent-roles.md, 「A person's own roles」):
//! whether they may make any, which roles they switched off, and which roles cannot be.

use policy::job_review::JOB_REVIEW;
use policy::organisation::ORGANISATION;
use policy::roles::ROLES;
use sea_orm::ConnectionTrait;
use store::one;

use super::own_agents::{self, Permission};
use crate::control::Refused;
use crate::places::Ground;

/// The most characters a seat's name holds.
const SEAT_NAME_MOST: usize = 32;

/// Whether the person may make roles of their own and lay changes over the platform's.
pub async fn may_change(ground: &Ground, person: i64) -> Result<Permission, Refused> {
  own_agents::permission(ground, &ORGANISATION.own_roles.change.key, person).await
}

/// Whether the person switched the role off.
pub async fn switched_off<C: ConnectionTrait>(db: &C, person: i64, role: &str) -> Result<bool, Refused> {
  Ok(
    one(
      db,
      r#"SELECT "off" FROM "role_layers" WHERE "role" = $1 AND "account" = $2 AND "off" <> 0"#,
      vec![role.into(), person.into()],
    )
    .await?
    .is_some(),
  )
}

/// Whether a person's jobs stand on the role, which no person switches off: the role a job runs as where its item
/// names none, and each role a stage of the pipeline names.
pub fn needed(role: &str) -> bool {
  ROLES.job == role || JOB_REVIEW.pipeline.node.iter().any(|node| node.agent == role)
}

/// The key of a person's own role of this name, marked with its owner as their agents are.
pub fn key(name: &str, person: i64) -> String {
  format!("{name}-u{person}")
}

/// The most characters the name of a person's own role holds: its key stays a role's name, and the names of its
/// agents, the key with the person's mark again and a number, are never cut short.
pub fn name_most(person: i64) -> usize {
  let mark = key("", person).len();
  let number = 1 + ORGANISATION.own_agents.most_agents.to_string().len();

  SEAT_NAME_MOST
    .saturating_sub(2 * mark + number)
    .min(ROLES.name_most.saturating_sub(mark))
}
