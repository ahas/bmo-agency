//! The reviewer's first road (docs/agent-roles.md, 「The reviewer role」): its seat is given once a light model of
//! the first registered provider that can answer, and is the person's to change from then on.

use policy::roles::ROLES;
use sea_orm::TransactionTrait;
use store::all;

use crate::control::claude_accounts::{Carrying, Judging, walk_for_user};
use crate::control::harness;
use crate::order::{Entry, Order};
use crate::places::Ground;
use crate::queue::settings;
use crate::road::{self, Ask};
use crate::role_agents::{self, RoleAgent};
use crate::translate::{LINE, on_the_gateway};

// Kept once the road is given, so it is never given again.
pub(crate) const GIVEN: &str = "reviewer_road_given";

/// A provider as one registration of it stands: whom it belongs to and the model it
/// names where the registration is one model's.
struct Registered {
  provider: String,
  owner: Option<i64>,
  model: Option<String>,
}

/// The reviewer's first seat given its road, where it holds none and was never given one; nothing where no
/// registered provider can answer yet.
pub async fn give(ground: &Ground) -> Result<(), String> {
  if settings::get(&ground.db, GIVEN).await.map_err(|why| why.detail)?.is_some() {
    return Ok(());
  }

  let Some(seat) = role_agents::of_role(&ground.db, &ROLES.review)
    .await
    .map_err(|why| why.detail)?
    .into_iter()
    .find(|seat| !seat.declared && seat.owner_account.is_none() && seat.owner_unit.is_none())
  else {
    return Ok(());
  };

  if !seat.roads().is_empty() {
    return Ok(());
  }

  for registered in registered(ground).await? {
    // Platform work is carried on the platform's own supply or an administrator's, never another person's.
    if let Some(owner) = registered.owner
      && !crate::relations::is_admin(ground, owner).await.map_err(|why| why.to_string())?
    {
      continue;
    }
    let Some(agent) = seated(ground, &seat, &registered).await? else {
      continue;
    };

    return keep(ground, &agent).await;
  }

  Ok(())
}

// The road and its mark written together, on the seat as it stands now: a person may have changed it while the
// providers were asked.
async fn keep(ground: &Ground, road: &RoleAgent) -> Result<(), String> {
  let failed = |why: sea_orm::DbErr| why.to_string();
  let txn = ground.db.begin().await.map_err(failed)?;
  let now = role_agents::named(&txn, &road.name).await.map_err(|why| why.detail)?;

  let Some(seat) = now.filter(|seat| seat.roads().is_empty()) else {
    return Ok(());
  };
  let agent = RoleAgent {
    provider: road.provider.clone(),
    model: road.model.clone(),
    effort: road.effort.clone(),
    thinking: road.thinking.clone(),
    owner_account: road.owner_account,
    ..seat
  };

  role_agents::write(&txn, &agent).await.map_err(|why| why.detail)?;
  settings::set(&txn, GIVEN, &agent.name).await.map_err(|why| why.detail)?;
  txn.commit().await.map_err(failed)
}

// Every registration a road may stand on, the first registered first; a provider the deployment itself holds the
// key of was registered at no time and comes after.
async fn registered(ground: &Ground) -> Result<Vec<Registered>, String> {
  let rows = all(
    &ground.db,
    r#"SELECT 'claude-code' AS "provider", "owner_account", NULL AS "model", "added_at"
         FROM "claude_accounts" WHERE "enabled" = 1 AND "owner_account" IS NOT NULL AND "owner_unit" IS NULL
       UNION ALL
       SELECT "road", "owner_account", NULL, "added_at" FROM "personal_supply"
         WHERE "enabled" AND "refused_at" IS NULL AND "owner_account" IS NOT NULL AND "owner_unit" IS NULL
       UNION ALL
       SELECT 'registered', "owner_account", "name", "added_at" FROM "registered_models"
         WHERE "enabled" = 1 AND "reranker" = 0 AND "owner_unit" IS NULL
           AND LOWER("name" || ' ' || "model") NOT LIKE '%embed%'
       ORDER BY "added_at""#,
    vec![],
  )
  .await
  .map_err(|why| why.detail)?;
  let mut found = rows
    .iter()
    .map(|row| {
      Ok(Registered {
        provider: row.try_get("", "provider")?,
        owner: row.try_get("", "owner_account")?,
        model: row.try_get("", "model")?,
      })
    })
    .collect::<Result<Vec<_>, sea_orm::DbErr>>()
    .map_err(|why| why.to_string())?;

  found.extend(
    harness_providers::providers()
      .into_iter()
      .filter(|provider| provider.models_on_gateway() && provider.unregistered().is_none())
      .map(|provider| Registered {
        provider: provider.name().to_owned(),
        owner: None,
        model: None,
      }),
  );

  Ok(found)
}

// The model a provider's registration puts on the seat: the registration's own, else the newest model in service
// that the provider calls light, else its first; none where it offers none now.
async fn model_of(ground: &Ground, registered: &Registered) -> Result<Option<String>, String> {
  if let Some(model) = &registered.model {
    return Ok(Some(model.clone()));
  }

  let provider = harness::named(&registered.provider).map_err(|refused| refused.error)?;
  let offered = match harness::offered(Judging::of(ground), &ground.machine(), provider).await {
    Ok(offered) => offered,
    Err(why) => {
      // A login that answers but has no catalogue read yet is waited for, not passed over for good.
      if let Some(owner) = registered.owner
        && provider.holds_logins()
        && !walk_for_user(Judging::of(ground), Carrying::Own(owner), None)
          .await
          .map_err(|refused| refused.error)?
          .is_empty()
      {
        return Err(format!("{}: {why}", registered.provider));
      }

      return Ok(None);
    }
  };
  let serving: Vec<String> = offered
    .models
    .into_iter()
    .filter(|model| model.in_service != Some(false))
    .map(|model| model.id)
    .filter(|id| !id.contains('@') && !id.contains("embed") && !id.contains("rerank"))
    .collect();
  let light = serving
    .iter()
    .filter(|id| provider.declared().light.iter().any(|prefix| id.starts_with(prefix)))
    .max_by_key(|id| version(id));

  Ok(light.or_else(|| serving.first()).cloned())
}

// The numbers a model's name holds, which order its generations.
fn version(id: &str) -> Vec<u64> {
  id.split(|one: char| !one.is_ascii_digit())
    .filter_map(|part| part.parse().ok())
    .collect()
}

// The seat on the registration's road, where that road can answer now.
async fn seated(
  ground: &Ground,
  seat: &RoleAgent,
  registered: &Registered,
) -> Result<Option<RoleAgent>, String> {
  let runner = registered.provider == crate::lines::runner::PROVIDER;

  if !runner && !on_the_gateway(&registered.provider) {
    return Ok(None);
  }

  let Some(model) = model_of(ground, registered).await? else {
    return Ok(None);
  };
  let declared = harness::named(&registered.provider).map_err(|refused| refused.error)?.declared();
  // The lowest effort where a launch requires one, and no thinking asked of a gateway road.
  let effort = runner.then(|| declared.effort.words.first().cloned()).flatten();
  let thinking = (!runner).then(|| "off".to_owned());
  let entry = Entry {
    provider: registered.provider.clone(),
    account: None,
    model: model.clone(),
    effort: effort.clone(),
    thinking: thinking.clone(),
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  };
  let order = Order {
    entries: vec![entry],
    forced: None,
  };
  let resolution = road::resolve(
    ground,
    &Ask::of(road::Row::Role(&seat.role), LINE, &order)
      .carrying(Carrying::of_owner(registered.owner, None)),
  )
  .await?;

  Ok(resolution.road().is_some().then(|| RoleAgent {
    provider: Some(registered.provider.clone()),
    model: Some(model),
    effort,
    thinking,
    owner_account: registered.owner,
    ..seat.clone()
  }))
}
