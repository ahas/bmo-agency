//! A role's first road (docs/agent-roles.md, 「A role's first road」): its first agent is given once a light or a
//! main model, as the role declares, of the first registered provider that can answer and do the role's work,
//! and is the person's to change from then on. A road given before models were tried is judged once.

use std::collections::{HashMap, HashSet};

use base64::Engine;
use harness_providers::registered::Registered as Gateway;
use policy::providers::Media;
use policy::role_trials::ROLE_TRIALS;
use policy::roles::{FirstRoad, ROLES, Role, Tier};
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use store::all;

use crate::agent_answers::{sent_under, withheld};
use crate::control::claude_accounts::{Carrying, Judging, walk_for_user};
use crate::control::declarations::laid_on_given;
use crate::control::harness;
use crate::order::{Entry, Order};
use crate::places::Ground;
use crate::queue::settings;
use crate::road::{self, Ask};
use crate::role_agents::{self, RoleAgent};
use crate::role_trials::{self, Asked};
use crate::translate::{LINE, on_the_gateway};

// Kept once the role's road is given, naming the agent it was given to, so it is never given again.
fn mark(role: &str) -> String {
  format!("{role}_road_given")
}

/// The agent of the role that was given its first road, none where none was.
pub async fn given(db: &impl ConnectionTrait, role: &str) -> Result<Option<String>, crate::Refusal> {
  settings::get(db, &mark(role)).await
}

// Kept once the road a role was given has been judged, or was given to a model that passed.
fn tried_mark(role: &str) -> String {
  format!("{role}_road_tried")
}

fn wanting_row(role: &str) -> String {
  format!("{role}_road_wanting")
}

/// A model looked at for a role and why it was not given it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unfit {
  pub provider: String,
  pub model: String,
  /// `wrong-answer`, `no-pictures`, `no-answer`, `not-owner` or `closed`.
  pub code: String,
}

/// Every role that waits for a model that can do its work, with the models looked at.
pub async fn wanting(
  db: &impl ConnectionTrait,
) -> Result<Vec<(&'static Role, Vec<Unfit>)>, crate::Refusal> {
  let mut waiting = Vec::new();

  for role in ROLES.roles.iter().filter(|role| role.first_road.is_some()) {
    if let Some(kept) = settings::get(db, &wanting_row(&role.name)).await? {
      waiting.push((role, serde_json::from_str(&kept).unwrap_or_default()));
    }
  }

  Ok(waiting)
}

/// A provider as one registration of it stands: whom it belongs to and the model it
/// names where the registration is one model's.
#[derive(Clone, PartialEq, Eq, Hash)]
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

// What one pass over the roles has tried: the models asked anew of each registration, and the registrations a
// question went unanswered on, which the pass asks no more.
#[derive(Default)]
struct Pass {
  asked: HashMap<Registration, HashSet<String>>,
  silent: HashSet<Registration>,
}

/// Every role that declares a first road given it, where its first agent holds none and was never given one;
/// nothing where no registered provider can do its work yet. A road an earlier rule gave a model that cannot do
/// it is taken back first. A role that cannot be given keeps no other from it.
pub async fn give(ground: &Ground) -> Result<(), String> {
  let mut failed = Vec::new();
  let mut pass = Pass::default();

  for role in &ROLES.roles {
    let Some(declared) = &role.first_road else {
      continue;
    };
    let judged = correct(ground, role, declared, &mut pass).await;
    let given = match judged {
      Ok(()) => give_to(ground, role, declared, &mut pass).await,
      why => why,
    };

    if let Err(why) = given {
      failed.push(format!("{}: {why}", role.name));
    }
  }

  if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

async fn give_to(
  ground: &Ground,
  role: &Role,
  declared: &FirstRoad,
  pass: &mut Pass,
) -> Result<(), String> {
  if given(&ground.db, &role.name).await.map_err(|why| why.detail)?.is_some() {
    return want(ground, &role.name, None).await;
  }

  let Some(seat) = first_seat(ground, &role.name).await?.filter(|seat| seat.roads().is_empty()) else {
    return want(ground, &role.name, None).await;
  };
  let mut unfit = Vec::new();

  for registration in platform_registrations(ground).await? {
    if let Some(agent) = seated(ground, &seat, &registration, role, declared, pass, &mut unfit).await? {
      keep(ground, &agent).await?;

      return want(ground, &role.name, None).await;
    }
  }

  want(ground, &role.name, Some(&unfit)).await
}

async fn first_seat(ground: &Ground, role: &str) -> Result<Option<RoleAgent>, String> {
  Ok(
    role_agents::of_role(&ground.db, role)
      .await
      .map_err(|why| why.detail)?
      .into_iter()
      .find(|seat| !seat.declared && seat.owner_account.is_none() && seat.owner_unit.is_none()),
  )
}

// Why the role waits, written where it changed; none where it waits no more.
async fn want(ground: &Ground, role: &str, unfit: Option<&[Unfit]>) -> Result<(), String> {
  let row = wanting_row(role);
  let held = settings::get(&ground.db, &row).await.map_err(|why| why.detail)?;
  let now = unfit.map(|unfit| serde_json::to_string(unfit).unwrap_or_default());

  if held == now {
    return Ok(());
  }

  match now {
    Some(now) => settings::set(&ground.db, &row, &now).await,
    None => settings::forget(&ground.db, &row).await,
  }
  .map_err(|why| why.detail)
}

// Platform work is carried on the platform's own supply or an administrator's, never another person's.
async fn platform_registrations(ground: &Ground) -> Result<Vec<Registration>, String> {
  let mut platform = Vec::new();

  for registration in registrations(ground).await? {
    if let Some(owner) = registration.owner
      && !crate::relations::is_admin(ground, owner).await.map_err(|why| why.to_string())?
    {
      continue;
    }

    platform.push(registration);
  }

  Ok(platform)
}

// The road and its marks written together, on the agent as it stands now: a person may have changed it while the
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
    .filter(|declaration| declaration.declared && declaration.roads().is_empty())
    .map(onto);

  if let Some(declaration) = &declaration {
    role_agents::write(&txn, declaration).await.map_err(|why| why.detail)?;
  }

  for row in [(mark(&agent.role), agent.name.as_str()), (tried_mark(&agent.role), agent.name.as_str())] {
    settings::set(&txn, &row.0, row.1).await.map_err(|why| why.detail)?;
  }
  txn.commit().await.map_err(failed)?;

  if let Some(declaration) = declaration {
    laid_on_given(ground, &declaration).await.map_err(|refused| refused.error)?;
  }

  Ok(())
}

// A road given before models were tried, judged once: where it still stands exactly as it was given and its
// model fails the role's trial, it is taken back. Anything a person changed stays, and so does a road no
// question could judge yet, which is judged on a later pass.
async fn correct(
  ground: &Ground,
  role: &Role,
  declared: &FirstRoad,
  pass: &mut Pass,
) -> Result<(), String> {
  let tried = tried_mark(&role.name);

  if settings::get(&ground.db, &tried).await.map_err(|why| why.detail)?.is_some() {
    return Ok(());
  }

  let Some(first) = given(&ground.db, &role.name).await.map_err(|why| why.detail)? else {
    return Ok(());
  };
  let Some(seat) = role_agents::named(&ground.db, &first).await.map_err(|why| why.detail)? else {
    return Ok(());
  };
  let Some((registration, auto)) = first_offered(ground, &seat, role, declared).await? else {
    return Ok(());
  };
  let model = auto.model.clone().unwrap_or_default();
  let fitness = if on_the_gateway(&registration.provider) {
    fitness(ground, &seat, &registration, role, declared, &model, pass).await?
  } else {
    Fitness::Fit
  };

  match fitness {
    // Nothing could be asked now, so the road is judged on a later pass.
    Fitness::Untried | Fitness::Unfit("no-answer" | "closed") => return Ok(()),
    Fitness::Unfit("wrong-answer") => take_back(ground, &role.name, &first, &auto).await?,
    _ => {}
  }

  settings::set(&ground.db, &tried, &first).await.map_err(|why| why.detail)
}

// The road the rule that tried nothing would give: the first registration's first model that reads what the
// role's feature carries. None where that cannot be told now.
async fn first_offered(
  ground: &Ground,
  seat: &RoleAgent,
  role: &Role,
  declared: &FirstRoad,
) -> Result<Option<(Registration, RoleAgent)>, String> {
  let owed = owed_of(&role.name);

  for registration in platform_registrations(ground).await? {
    if !carries(&registration, owed) {
      continue;
    }

    for model in models_of(ground, &registration, declared.model).await? {
      if owed.pictures {
        match reads_pictures(ground, &registration, &model, true).await? {
          None => return Ok(None),
          Some(false) => continue,
          Some(true) => {}
        }
      }

      let agent = drafted(seat, &registration, declared, model)?;

      return Ok(Some((registration, agent)));
    }
  }

  Ok(None)
}

// Whether an agent stands on the one road `auto` gives, nothing of it set besides.
fn untouched(agent: &RoleAgent, auto: &RoleAgent) -> bool {
  (&agent.provider, &agent.model, &agent.effort, &agent.thinking)
    == (&auto.provider, &auto.model, &auto.effort, &auto.thinking)
    && agent.account.is_none()
    && agent.thinking_budget.is_none()
    && agent.answer_tokens.is_none()
    && agent.advisor.is_none()
    && agent.subagent_model.is_none()
    && agent.fallbacks.is_empty()
}

fn emptied(agent: RoleAgent) -> RoleAgent {
  RoleAgent {
    provider: None,
    model: None,
    effort: None,
    thinking: None,
    ..agent
  }
}

// The road taken from the first agent, the role's declaration and the agents given of it, each only where it
// stands as it was given. The first agent is then given a road again, as one never given.
async fn take_back(ground: &Ground, role: &str, first: &str, auto: &RoleAgent) -> Result<(), String> {
  let failed = |why: sea_orm::DbErr| why.to_string();
  let written = |why: store::Fault| why.detail;
  let declared = format!("platform-{role}");
  let txn = ground.db.begin().await.map_err(failed)?;

  let seat = role_agents::named(&txn, first).await.map_err(written)?;

  if let Some(seat) = seat
    && untouched(&seat, auto)
    && seat.owner_account == auto.owner_account
  {
    let seat = RoleAgent {
      owner_account: None,
      ..emptied(seat)
    };

    role_agents::write(&txn, &seat).await.map_err(written)?;
    settings::forget(&txn, &mark(role)).await.map_err(|why| why.detail)?;
  }

  let declaration = role_agents::named(&txn, &declared)
    .await
    .map_err(written)?
    .filter(|declaration| declaration.declared && untouched(declaration, auto))
    .map(emptied);

  if let Some(declaration) = &declaration {
    role_agents::write(&txn, declaration).await.map_err(written)?;
  }

  for copy in role_agents::every(&txn).await.map_err(written)? {
    if copy.declared_from.as_deref() == Some(declared.as_str()) && untouched(&copy, auto) {
      role_agents::write(&txn, &emptied(copy)).await.map_err(written)?;
    }
  }

  txn.commit().await.map_err(failed)?;

  if let Some(declaration) = declaration {
    laid_on_given(ground, &declaration).await.map_err(|refused| refused.error)?;
  }

  Ok(())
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
  let offered = match harness::choosable(Judging::of(ground), &ground.machine(), provider).await {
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

// Whether the registration's roads can carry what the role's feature owes.
fn carries(registration: &Registration, owed: Owed) -> bool {
  let runner = registration.provider == crate::lines::runner::PROVIDER;

  on_the_gateway(&registration.provider) || (!owed.gateway && runner)
}

// The agent on the registration's road on `model`, as the role declares it asked.
fn drafted(
  seat: &RoleAgent,
  registration: &Registration,
  declared: &FirstRoad,
  model: String,
) -> Result<RoleAgent, String> {
  let runner = registration.provider == crate::lines::runner::PROVIDER;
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

  Ok(RoleAgent {
    provider: Some(registration.provider.clone()),
    model: Some(model),
    effort,
    thinking,
    owner_account: registration.owner.filter(|_| declared.owned),
    ..seat.clone()
  })
}

// The agent on the registration's road, on the first of its models that can take the role now.
async fn seated(
  ground: &Ground,
  seat: &RoleAgent,
  registration: &Registration,
  role: &Role,
  declared: &FirstRoad,
  pass: &mut Pass,
  unfit: &mut Vec<Unfit>,
) -> Result<Option<RoleAgent>, String> {
  if !carries(registration, owed_of(&role.name)) {
    return Ok(None);
  }

  for model in models_of(ground, registration, declared.model).await? {
    match fitness(ground, seat, registration, role, declared, &model, pass).await? {
      Fitness::Fit => return drafted(seat, registration, declared, model).map(Some),
      Fitness::Unfit(code) => {
        unfit.push(Unfit {
          provider: registration.provider.clone(),
          model,
          code: code.to_owned(),
        });

        // A registration that answers nothing is asked no more in this pass.
        if code == "no-answer" {
          break;
        }
      }
      Fitness::Untried => {}
    }
  }

  Ok(None)
}

enum Fitness {
  Fit,
  /// Why not, as `Unfit` writes it.
  Unfit(&'static str),
  /// Left to a later pass, this one having tried its share of the registration's models.
  Untried,
}

// Whether the model can take the role now: its road open, reading what the role's feature carries and, on the
// model gateway, passing the role's trial. A program's own models are general ones and are not tried.
async fn fitness(
  ground: &Ground,
  seat: &RoleAgent,
  registration: &Registration,
  role: &Role,
  declared: &FirstRoad,
  model: &str,
  pass: &mut Pass,
) -> Result<Fitness, String> {
  let gateway = on_the_gateway(&registration.provider);
  // A translation's line run by no one's agent goes out under the gateway's key, any other role is asked under
  // the registrant's.
  let asker = RoleAgent {
    owner_account: registration.owner.filter(|_| declared.owned || role.line != LINE),
    ..seat.clone()
  };

  if withheld(ground, asker.owner_account, &registration.provider, model)
    .await
    .map_err(|why| why.detail)?
  {
    return Ok(Fitness::Unfit("not-owner"));
  }

  let entry = Entry {
    provider: registration.provider.clone(),
    account: None,
    model: model.to_owned(),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  };
  let order = Order {
    entries: vec![entry.clone()],
    forced: None,
  };
  let resolution = road::resolve(
    ground,
    &Ask::of(road::Row::Role(&seat.role), LINE, &order)
      .carrying(Carrying::of_owner(registration.owner, None)),
  )
  .await?;
  let Some(taken) = resolution.road() else {
    return Ok(Fitness::Unfit("closed"));
  };

  if owed_of(&role.name).pictures {
    let ask = !pass.silent.contains(registration);

    match reads_pictures(ground, registration, model, ask).await? {
      Some(true) => {}
      Some(false) => return Ok(Fitness::Unfit("no-pictures")),
      None => {
        pass.silent.insert(registration.clone());

        return Ok(Fitness::Unfit("no-answer"));
      }
    }
  }

  if !gateway {
    return Ok(Fitness::Fit);
  }

  let row =
    role_trials::row(declared.trial, &registration.provider, model, &upstream(ground, registration, model));

  match role_trials::kept(&ground.db, &row).await? {
    Some(true) => return Ok(Fitness::Fit),
    Some(false) => return Ok(Fitness::Unfit("wrong-answer")),
    None => {}
  }

  if pass.silent.contains(registration) {
    return Ok(Fitness::Unfit("no-answer"));
  }

  let asked = pass.asked.entry(registration.clone()).or_default();

  if !asked.contains(model) && asked.len() >= ROLE_TRIALS.request.new_models {
    return Ok(Fitness::Untried);
  }

  asked.insert(model.to_owned());

  let (name, key, _) = sent_under(ground, &asker, &entry, taken).await?;

  Ok(match role_trials::run(ground, declared.trial, &row, (&name, &key)).await? {
    Some(true) => Fitness::Fit,
    Some(false) => Fitness::Unfit("wrong-answer"),
    None => {
      pass.silent.insert(registration.clone());
      Fitness::Unfit("no-answer")
    }
  })
}

// The model the engine behind a name serves, so a name pointed elsewhere is tried again.
fn upstream(ground: &Ground, registration: &Registration, model: &str) -> String {
  registration.upstream.clone().unwrap_or_else(|| {
    harness_providers::member::member_named(&ground.machine(), &registration.provider, model)
      .ok()
      .flatten()
      .map(|member| member.model)
      .unwrap_or_default()
  })
}

// A picture holding the letters `PROBE_WORD`, asked of a registered model no rule says reads pictures.
const PROBE: &[u8] = include_bytes!("picture_probe.png");
const PROBE_WORD: &str = "K7M4";

// Whether the model reads pictures: by its provider's declaration, else, for a registered model, by one question
// asked of it where `ask` says, whose answer is kept. A question not asked or unanswered keeps none and answers
// none, so it is asked again.
async fn reads_pictures(
  ground: &Ground,
  registration: &Registration,
  model: &str,
  ask: bool,
) -> Result<Option<bool>, String> {
  if road::reads(ground, &registration.provider, model).await.contains(&Media::Image) {
    return Ok(Some(true));
  }
  if registration.provider != crate::control::registry::PROVIDER {
    return Ok(Some(false));
  }

  let kept = format!("picture_probe:{model}:{}", registration.upstream.as_deref().unwrap_or_default());

  if let Some(answer) = settings::get(&ground.db, &kept).await.map_err(|why| why.detail)? {
    return Ok(Some(answer == "reads"));
  }
  if !ask {
    return Ok(None);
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
    "messages": [{ "role": "user", "content": [
      { "type": "text", "text": "Which letters and digits does this picture show? Answer with them alone." },
      { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{picture}") } },
    ] }],
  });
  let reads = match role_trials::ask(ground, &key, question).await {
    Asked::Answered(answer) => said(&answer).contains(PROBE_WORD),
    // The engine took the question and refused its shape: it takes no picture.
    Asked::Refused => false,
    Asked::Silent => return Ok(None),
  };

  settings::set(&ground.db, &kept, if reads { "reads" } else { "reads-none" })
    .await
    .map_err(|why| why.detail)?;

  Ok(Some(reads))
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
