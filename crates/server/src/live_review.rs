//! Whether a supervisor looks back over a live talk once it ends (docs/api.md, 「settings」): the installation's
//! one switch, a settings row, holding for the platform's supervisors and the administrators'.

use std::time::Duration;

use axum::http::StatusCode;
use sea_orm::{ConnectionTrait, TransactionTrait};
use store::run;

use crate::Refusal;
use crate::control::Refused;
use crate::places::Ground;
use crate::queue::settings;
use crate::relations::{self, Tuple};

pub const ROW: &str = "live_review";

/// The owners who had the review on while each supervisor held its own, the platform as null, kept by the
/// store's migration until `carry` has settled them.
pub const OWNERS_ROW: &str = "live_review_owners";

const CARRY_RETRY: Duration = Duration::from_secs(5);

pub async fn on(db: &impl ConnectionTrait) -> Result<bool, Refusal> {
  Ok(settings::get(db, ROW).await?.as_deref() == Some("true"))
}

/// Whether the switch holds for a supervisor of `owner`, the platform's having none. The account service is
/// asked of a person's supervisor alone, and only while the switch is on.
pub async fn applies(ground: &Ground, owner: Option<i64>) -> Result<bool, Refused> {
  // Read before the switch, so that a carry committing between the two reads cannot make this answer off.
  if settings::get(&ground.db, OWNERS_ROW).await?.is_some() {
    let why = "Who the live talk review holds for is not settled yet: the account service has not said who is \
               an administrator";

    return Err(Refused::new(StatusCode::SERVICE_UNAVAILABLE, why).with_code("access-unchecked"));
  }

  if !on(&ground.db).await? {
    return Ok(false);
  }

  match owner {
    None => Ok(true),
    Some(owner) => Ok(relations::is_admin(ground, owner).await?),
  }
}

/// The owners the migration kept, carried to the switch: on where one of them is the platform or an
/// administrator, a switch already stored left as it is. Nothing changes where this fails.
pub async fn carry(ground: &Ground) -> Result<(), String> {
  let said = |why: Refusal| why.detail;
  let Some(kept) = settings::get(&ground.db, OWNERS_ROW).await.map_err(said)? else {
    return Ok(());
  };
  let owners: Vec<Option<i64>> =
    serde_json::from_str(&kept).map_err(|why| format!("{OWNERS_ROW}: {why}"))?;
  let on = owners.contains(&None) || {
    let admins: Vec<Tuple> = owners.into_iter().flatten().map(Tuple::admin).collect();
    let held = relations::of(ground).checks(&admins).await.map_err(|why| why.to_string())?;

    held.contains(&true)
  };
  let written = ground.db.begin().await.map_err(|why| why.to_string())?;

  if on {
    run(
      &written,
      r#"INSERT INTO "settings" ("key", "value") VALUES ($1, 'true') ON CONFLICT ("key") DO NOTHING"#,
      vec![ROW.into()],
    )
    .await
    .map_err(|why| why.to_string())?;
  }
  settings::forget(&written, OWNERS_ROW).await.map_err(said)?;

  written.commit().await.map_err(|why| why.to_string())
}

/// `carry` tried until it holds.
pub async fn carry_until_held(ground: &Ground) {
  while let Err(why) = carry(ground).await {
    eprintln!("agency: the live talk reviews kept from before: {why}");
    tokio::time::sleep(CARRY_RETRY).await;
  }
}
