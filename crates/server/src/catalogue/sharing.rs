//! Who an item reaches: its link, the units it is switched on for, recall, approval and promotion.

use bmo_agency_client::CatalogueApp;
use policy::organisation::ORGANISATION;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;

use super::{Asked, Fault, Reader, entry, headed_links, kept_json, seen_app, spawn_keep};
use crate::chain;
use crate::places::Ground;

// A link the reader writes at: one the listing names for them.
pub(super) async fn link_of(ground: &Ground, reader: &Reader, unit: Option<i64>) -> Result<String, Fault> {
  let mut asked = Asked::default();
  let headed = headed_links(ground, &mut asked, reader).await;
  let link = match (reader, unit) {
    (Reader::Administrator { .. }, None) => "platform".to_owned(),
    (_, Some(unit)) => format!("unit:{unit}"),
    (Reader::Person(_), None) => return Err(Fault::BadRequest("a head names the unit".to_owned())),
  };

  if headed.contains(&link) || matches!(reader, Reader::Administrator { .. }) {
    Ok(link)
  } else {
    Err(Fault::Forbidden(format!("the person heads no {link} of theirs")))
  }
}

/// Whether the organisation asks a head to approve what its people share, read for the person sharing: an item
/// reaching the shelf by any road stands under the same word (docs/person-nodes.md, 「Shared apps」).
pub(crate) async fn share_reviewed(ground: &Ground, person: i64) -> bool {
  let mut asked = Asked::default();

  asked
    .flag(ground, person, ORGANISATION.personal_apps.share_review.key.as_str(), false)
    .await
}

pub(super) async fn write_link(
  ground: &Ground,
  reader: &Reader,
  key: &str,
  link: &str,
  value: Value,
  delegation: &str,
) -> Result<(), Fault> {
  let service = crate::apps::service(ground);
  let caller = reader.person();
  let judged = |answered: chain::Answered| match answered.status {
    status if (200..300).contains(&status) => Ok(()),
    409 => Err(Fault::Locked(format!("a link above {link} holds the setting {key}"))),
    403 => Err(Fault::Forbidden(format!("the person does not write {link}"))),
    _ => Err(Fault::Unchecked),
  };

  judged(
    chain::write_value(&service, key, link, caller, value)
      .await
      .map_err(|_| Fault::Unchecked)?,
  )?;
  judged(
    chain::write_delegation(&service, key, link, caller, delegation)
      .await
      .map_err(|_| Fault::Unchecked)?,
  )
}

// The people standing under a unit, as its subtree answers its head.
async fn members_under(ground: &Ground, unit: i64, head: i64) -> Vec<String> {
  let Ok(read) =
    chain::read(&crate::apps::service(ground), &format!("/units/{unit}/subtree"), Some(head)).await
  else {
    return Vec::new();
  };
  let mut people = BTreeSet::new();

  for one in read.body["units"].as_array().into_iter().flatten() {
    for member in one["members"].as_array().into_iter().flatten() {
      if member["left"] != true
        && let Some(user) = member["user"].as_i64()
      {
        people.insert(user.to_string());
      }
    }

    for head in one["heads"].as_array().into_iter().flatten() {
      if let Some(user) = head["user"].as_i64() {
        people.insert(user.to_string());
      }
    }
  }

  people.into_iter().collect()
}

/// The app turned on or off for a unit the reader heads, locked below where they ask; each member's copy is kept
/// after.
pub async fn switch_unit(
  ground: &Arc<Ground>,
  reader: &Reader,
  id: &str,
  unit: i64,
  on: bool,
  lock: bool,
) -> Result<CatalogueApp, Fault> {
  let (app, view) = seen_app(ground, reader, id).await?;
  let link = link_of(ground, reader, Some(unit)).await?;

  if on && (app.withdrawn.is_some() || !view.approval.approved && view.approval.required) {
    return Err(if app.withdrawn.is_some() {
      Fault::Withdrawn(id.to_owned())
    } else {
      Fault::AwaitingApproval(id.to_owned())
    });
  }

  if on {
    write_link(ground, reader, &app.setting("offered"), &link, Value::Null, "inherit").await?;
  }

  write_link(
    ground,
    reader,
    &app.setting("on"),
    &link,
    Value::Bool(on),
    if lock { "lock" } else { "inherit" },
  )
  .await?;
  spawn_keep(ground, members_under(ground, unit, reader.person()).await);
  entry(ground, reader, id).await
}

/// The app recalled at a unit the reader heads, or at the platform for the administrator: its `offered` off and
/// locked there, and each copy under it taken away as its PC is reached.
pub async fn recall(
  ground: &Arc<Ground>,
  reader: &Reader,
  id: &str,
  unit: Option<i64>,
) -> Result<CatalogueApp, Fault> {
  let (app, view) = seen_app(ground, reader, id).await?;
  let link = link_of(ground, reader, unit).await?;

  write_link(ground, reader, &app.setting("offered"), &link, Value::Bool(false), "lock").await?;

  // At the platform, the rule offering it to its company goes too, since a rule stands over its link's own word.
  if link == "platform" {
    let answered = chain::write_rules(
      &crate::apps::service(ground),
      &app.setting("offered"),
      "platform",
      reader.person(),
      json!([]),
    )
    .await
    .map_err(|_| Fault::Unchecked)?;

    match answered.status {
      status if (200..300).contains(&status) => {}
      403 => return Err(Fault::Forbidden(format!("the person does not write {link}"))),
      _ => return Err(Fault::Unchecked),
    }
  }

  let people = match unit {
    Some(unit) => members_under(ground, unit, reader.person()).await,
    None => app.installs.keys().cloned().collect(),
  };

  spawn_keep(ground, people);
  Ok(entry(ground, reader, id).await.unwrap_or(view))
}

/// The app withdrawn by its owner, its maker or the administrator.
pub async fn withdraw(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  let (_, view) = seen_app(ground, reader, id).await?;

  if !view.may.withdraw {
    return Err(Fault::Forbidden(format!("the app {id} is not the person's to withdraw")));
  }

  kept_json(ground, &["withdraw", "--company", &reader.company().to_string(), id]).await?;
  entry(ground, reader, id).await
}

/// A version approved by a head of the maker's home unit.
pub async fn approve(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  version: &str,
) -> Result<CatalogueApp, Fault> {
  let (app, view) = seen_app(ground, reader, id).await?;

  if !view.may.approve || app.version(version).is_none() {
    return Err(Fault::Forbidden(format!(
      "the version {version} of {id} is not the person's to approve"
    )));
  }

  let by = reader.account();

  kept_json(
    ground,
    &[
      "approve",
      "--company",
      &reader.company().to_string(),
      id,
      "--version",
      version,
      "--by",
      &by,
    ],
  )
  .await?;
  entry(ground, reader, id).await
}

/// The request to make the app a platform app.
pub async fn promote(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  note: &str,
) -> Result<CatalogueApp, Fault> {
  let (_, view) = seen_app(ground, reader, id).await?;

  if !view.may.promote {
    return Err(Fault::Forbidden(format!("the app {id} is not the person's to put forward")));
  }

  let by = reader.account();

  kept_json(
    ground,
    &["promote", "--company", &reader.company().to_string(), id, "--by", &by, "--note", note],
  )
  .await?;
  entry(ground, reader, id).await
}

/// The reader's looking at what was shared with them kept as now.
pub async fn seen(ground: &Ground, reader: &Reader) -> Result<i64, Fault> {
  let read = kept_json(
    ground,
    &["seen", "--company", &reader.company().to_string(), "--account", &reader.account()],
  )
  .await?;

  Ok(read["at"].as_i64().unwrap_or_default())
}

/// Every company's requests to make an app a platform app.
pub async fn promotions(ground: &Ground) -> Result<Value, Fault> {
  kept_json(ground, &["promotions"]).await
}
