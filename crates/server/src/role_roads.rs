//! A role's first road (docs/agent-roles.md, 「A role's first road」): its first agent is given once a light or a
//! main model, as the role declares, of the first registered provider that can answer, and is the person's to
//! change from then on.

use base64::Engine;
use harness_providers::registered::Registered as Gateway;
use policy::providers::Media;
use policy::roles::{FirstRoad, ROLES, Role, Tier};
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde_json::{Value, json};
use store::all;

use crate::control::claude_accounts::{Carrying, Judging, walk_for_user};
use crate::control::harness;
use crate::order::{Entry, Order};
use crate::places::Ground;
use crate::queue::settings;
use crate::road::{self, Ask};
use crate::role_agents::{self, RoleAgent};
use crate::translate::{self, LINE, on_the_gateway};

// Kept once the role's road is given, naming the agent it was given to, so it is never given again.
fn mark(role: &str) -> String {
  format!("{role}_road_given")
}

/// The agent of the role that was given its first road, none where none was.
pub async fn given(db: &impl ConnectionTrait, role: &str) -> Result<Option<String>, crate::Refusal> {
  settings::get(db, &mark(role)).await
}

/// A provider as one registration of it stands: whom it belongs to and the model it
/// names where the registration is one model's.
struct Registration {
  provider: String,
  owner: Option<i64>,
  model: Option<String>,
  /// The model the engine behind a registered one serves.
  upstream: Option<String>,
}

// What a model must do to be given a role: what the feature the role takes asks of it.
#[derive(Clone, Copy, Default)]
struct Owed {
  pictures: bool,
  gateway: bool,
}

fn owed_of(role: &str) -> Owed {
  ROLES
    .functions
    .iter()
    .filter(|function| function.role == role)
    .fold(Owed::default(), |owed, function| Owed {
      pictures: owed.pictures || function.pictures,
      gateway: owed.gateway || function.gateway,
    })
}

/// Every role that declares a first road given it, where its first agent holds none and was never given one;
/// nothing where no registered provider can answer yet. A role that cannot be given keeps no other from it.
pub async fn give(ground: &Ground) -> Result<(), String> {
  let mut failed = Vec::new();

  for role in &ROLES.roles {
    if let Some(declared) = &role.first_road
      && let Err(why) = give_to(ground, role, declared).await
    {
      failed.push(format!("{}: {why}", role.name));
    }
  }

  if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

async fn give_to(ground: &Ground, role: &Role, declared: &FirstRoad) -> Result<(), String> {
  if given(&ground.db, &role.name).await.map_err(|why| why.detail)?.is_some() {
    return Ok(());
  }

  let Some(seat) = role_agents::of_role(&ground.db, &role.name)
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

  for registration in registrations(ground).await? {
    // Platform work is carried on the platform's own supply or an administrator's, never another person's.
    if let Some(owner) = registration.owner
      && !crate::relations::is_admin(ground, owner).await.map_err(|why| why.to_string())?
    {
      continue;
    }
    let Some(agent) = seated(ground, &seat, &registration, declared, owed_of(&role.name)).await? else {
      continue;
    };

    return keep(ground, &agent).await;
  }

  Ok(())
}

// The road and its mark written together, on the agent as it stands now: a person may have changed it while the
// providers were asked. The role's declaration takes the same road where it holds none, so an account given a
// copy of it starts on it.
async fn keep(ground: &Ground, road: &RoleAgent) -> Result<(), String> {
  let failed = |why: sea_orm::DbErr| why.to_string();
  let txn = ground.db.begin().await.map_err(failed)?;
  let now = role_agents::named(&txn, &road.name).await.map_err(|why| why.detail)?;

  let Some(seat) = now.filter(|seat| seat.roads().is_empty()) else {
    return Ok(());
  };
  let onto = |agent: RoleAgent| RoleAgent {
    provider: road.provider.clone(),
    model: road.model.clone(),
    effort: road.effort.clone(),
    thinking: road.thinking.clone(),
    ..agent
  };
  let agent = RoleAgent {
    owner_account: road.owner_account,
    ..onto(seat)
  };

  role_agents::write(&txn, &agent).await.map_err(|why| why.detail)?;

  let declaration = role_agents::named(&txn, &format!("platform-{}", agent.role))
    .await
    .map_err(|why| why.detail)?
    .filter(|declaration| declaration.declared && declaration.roads().is_empty());

  if let Some(declaration) = declaration {
    role_agents::write(&txn, &onto(declaration)).await.map_err(|why| why.detail)?;
  }

  settings::set(&txn, &mark(&agent.role), &agent.name).await.map_err(|why| why.detail)?;
  txn.commit().await.map_err(failed)
}

// Every registration a road may stand on, the first registered first; a provider the deployment itself holds the
// key of was registered at no time and comes after.
async fn registrations(ground: &Ground) -> Result<Vec<Registration>, String> {
  let rows = all(
    &ground.db,
    r#"SELECT 'claude-code' AS "provider", "owner_account", NULL AS "model", NULL AS "upstream", "added_at"
         FROM "claude_accounts" WHERE "enabled" = 1 AND "owner_account" IS NOT NULL AND "owner_unit" IS NULL
       UNION ALL
       SELECT "road", "owner_account", NULL, NULL, "added_at" FROM "personal_supply"
         WHERE "enabled" AND "refused_at" IS NULL AND "owner_account" IS NOT NULL AND "owner_unit" IS NULL
       UNION ALL
       SELECT 'registered', "owner_account", "name", "model", "added_at" FROM "registered_models"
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
      Ok(Registration {
        provider: row.try_get("", "provider")?,
        owner: row.try_get("", "owner_account")?,
        model: row.try_get("", "model")?,
        upstream: row.try_get("", "upstream")?,
      })
    })
    .collect::<Result<Vec<_>, sea_orm::DbErr>>()
    .map_err(|why| why.to_string())?;

  found.extend(
    harness_providers::providers()
      .into_iter()
      .filter(|provider| provider.models_on_gateway() && provider.unregistered().is_none())
      .map(|provider| Registration {
        provider: provider.name().to_owned(),
        owner: None,
        model: None,
        upstream: None,
      }),
  );

  Ok(found)
}

// The models a registration may put on an agent, the one wanted most first: the registration's own, else the
// models in service the provider calls of the tier, newest first, and then the rest as it offers them.
async fn models_of(
  ground: &Ground,
  registration: &Registration,
  tier: Tier,
) -> Result<Vec<String>, String> {
  if let Some(model) = &registration.model {
    return Ok(vec![model.clone()]);
  }

  let provider = harness::named(&registration.provider).map_err(|refused| refused.error)?;
  let offered = match harness::offered(Judging::of(ground), &ground.machine(), provider).await {
    Ok(offered) => offered,
    Err(why) => {
      // A login that answers but has no catalogue read yet is waited for, not passed over for good.
      if let Some(owner) = registration.owner
        && provider.holds_logins()
        && !walk_for_user(Judging::of(ground), Carrying::Own(owner), None)
          .await
          .map_err(|refused| refused.error)?
          .is_empty()
      {
        return Err(format!("{}: {why}", registration.provider));
      }

      return Ok(Vec::new());
    }
  };
  let prefixes = match tier {
    Tier::Light => &provider.declared().light,
    Tier::Main => &provider.declared().main,
  };
  let (mut wanted, rest): (Vec<String>, Vec<String>) = offered
    .models
    .into_iter()
    .filter(|model| model.in_service != Some(false))
    .map(|model| model.id)
    .filter(|id| !id.contains('@') && !id.contains("embed") && !id.contains("rerank"))
    .partition(|id| prefixes.iter().any(|prefix| id.starts_with(prefix)));

  wanted.sort_by_key(|id| std::cmp::Reverse(version(id)));
  wanted.extend(rest);

  Ok(wanted)
}

// The numbers a model's name holds, which order its generations.
fn version(id: &str) -> Vec<u64> {
  id.split(|one: char| !one.is_ascii_digit())
    .filter_map(|part| part.parse().ok())
    .collect()
}

// The agent on the registration's road, where that road can do what is owed and can answer now.
async fn seated(
  ground: &Ground,
  seat: &RoleAgent,
  registration: &Registration,
  declared: &FirstRoad,
  owed: Owed,
) -> Result<Option<RoleAgent>, String> {
  let runner = registration.provider == crate::lines::runner::PROVIDER;

  if !on_the_gateway(&registration.provider) && (owed.gateway || !runner) {
    return Ok(None);
  }

  let mut taken = None;

  for model in models_of(ground, registration, declared.model).await? {
    if !owed.pictures || reads_pictures(ground, registration, &model).await? {
      taken = Some(model);
      break;
    }
  }

  let Some(model) = taken else {
    return Ok(None);
  };
  let words = &harness::named(&registration.provider)
    .map_err(|refused| refused.error)?
    .declared()
    .effort
    .words;
  let effort = declared
    .effort
    .clone()
    .filter(|effort| words.contains(effort))
    .or_else(|| runner.then(|| words.first().cloned()).flatten());
  // A program's own thinking stands unless the role asks it on; a gateway road is told either way.
  let thinking = declared
    .thinking
    .filter(|on| *on || !runner)
    .map(|on| if on { "on" } else { "off" }.to_owned());
  let entry = Entry {
    provider: registration.provider.clone(),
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
      .carrying(Carrying::of_owner(registration.owner, None)),
  )
  .await?;

  Ok(resolution.road().is_some().then(|| RoleAgent {
    provider: Some(registration.provider.clone()),
    model: Some(model),
    effort,
    thinking,
    owner_account: registration.owner.filter(|_| declared.owned),
    ..seat.clone()
  }))
}

// A picture holding the letters `PROBE_WORD`, asked of a registered model no rule says reads pictures.
const PROBE: &[u8] = include_bytes!("picture_probe.png");
const PROBE_WORD: &str = "K7M4";

// Whether the model reads pictures: by its provider's declaration, else, for a registered model, by one question
// asked of it, whose answer is kept. A question nothing answered keeps none, so it is asked again.
async fn reads_pictures(ground: &Ground, registration: &Registration, model: &str) -> Result<bool, String> {
  if road::reads(ground, &registration.provider, model).await.contains(&Media::Image) {
    return Ok(true);
  }
  if registration.provider != crate::control::registry::PROVIDER {
    return Ok(false);
  }

  let kept = format!("picture_probe:{model}:{}", registration.upstream.as_deref().unwrap_or_default());

  if let Some(answer) = settings::get(&ground.db, &kept).await.map_err(|why| why.detail)? {
    return Ok(answer == "reads");
  }

  let key_file = match registration.owner {
    Some(owner) => crate::call_keys::ensure(&ground.db, &ground.roots.data, owner)
      .await
      .map_err(|why| why.detail)?,
    None => Gateway::key_file(&ground.machine()),
  };
  let key = std::fs::read_to_string(&key_file).map_err(|why| format!("{}: {why}", key_file.display()))?;
  let picture = base64::engine::general_purpose::STANDARD.encode(PROBE);
  let question = json!({
    "model": model,
    "max_tokens": 64,
    "chat_template_kwargs": { "enable_thinking": false },
    "messages": [{ "role": "user", "content": [
      { "type": "text", "text": "Which letters and digits does this picture show? Answer with them alone." },
      { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{picture}") } },
    ] }],
  });
  let Ok((status, answer)) = translate::completion(ground, &key, true, &question).await else {
    return Ok(false);
  };
  let reads = match status.as_u16() {
    200 => said(&answer).contains(PROBE_WORD),
    // The engine took the question and refused its shape: it takes no picture.
    400 | 415 | 422 => false,
    _ => return Ok(false),
  };

  settings::set(&ground.db, &kept, if reads { "reads" } else { "reads-none" })
    .await
    .map_err(|why| why.detail)?;

  Ok(reads)
}

// The answer's words, their case and spacing laid aside.
fn said(answer: &Value) -> String {
  answer["choices"][0]["message"]["content"]
    .as_str()
    .unwrap_or_default()
    .chars()
    .filter(|one| one.is_ascii_alphanumeric())
    .collect::<String>()
    .to_ascii_uppercase()
}
