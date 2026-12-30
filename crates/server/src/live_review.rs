//! Whether a supervisor looks back over a live talk once it ends (docs/api.md, 「settings」): the installation's
//! one switch, a settings row, holding for the platform's supervisors and the administrators'.

use sea_orm::ConnectionTrait;

use crate::control::Refused;
use crate::places::Ground;
use crate::queue::settings;
use crate::{Refusal, relations};

pub const ROW: &str = "live_review";

pub async fn on(db: &impl ConnectionTrait) -> Result<bool, Refusal> {
  Ok(settings::get(db, ROW).await?.as_deref() == Some("true"))
}

/// Whether the switch holds for a supervisor of `owner`, the platform's having none. The account service is
/// asked of a person's supervisor alone, and only while the switch is on.
pub async fn applies(ground: &Ground, owner: Option<i64>) -> Result<bool, Refused> {
  if !on(&ground.db).await? {
    return Ok(false);
  }

  match owner {
    None => Ok(true),
    Some(owner) => Ok(relations::is_admin(ground, owner).await?),
  }
}
