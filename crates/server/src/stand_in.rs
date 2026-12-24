//! The step a send on a road other than Claude Code's own session goes out on (docs/cache-fallback.md, 「A
//! supervisor's send on a road other than Claude Code」), and a role's run in a place of its own on any road:
//! its model, effort and answer room, resolved for its key.

use harness_providers::Machine;
use harness_providers::registered::Registered;
use policy::work_keys::WORK_KEYS;
use sea_orm::DatabaseConnection;

use crate::control::claude_accounts::Judging;
use crate::control::own_llm::{self, OwnLlmError};
use crate::control::registry::{self, Mapping};
use crate::lines::worker::{Reasoning, effort_of};
use crate::order::Entry;
use crate::places::Ground;

/// Claude Code, the provider whose own session carries a send rather than a step of this module.
pub const CLAUDE: &str = "claude-code";

/// What a step on a road goes out on: its provider, the model and effort its road names, and on a registered
/// model the room its answer is given and whether it thinks.
pub struct Step {
  pub provider: String,
  pub model: String,
  pub effort: String,
  pub thinking: bool,
  /// The most its thinking may spend where its road names a budget, on a program that reads a cap.
  pub thinking_budget: Option<i64>,
  pub answer_tokens: Option<i64>,
}

/// A step's model and effort, as the key is mapped on the provider with its agent's own thinking and
/// effort — the mapping of the supervisor that asked the run where the key is a role that follows it
/// (docs/role-slots.md, 「A role that follows its supervisor」); on a registered model, the registration's
/// own run settings with the answer room the key's work is given — never below the floor its own work
/// declares, nor, where the run thinks, below its thinking floor as far as a quarter of the registration's
/// window allows. Where the step's model is known, the asking supervisor's research setting maps a road it names
/// (docs/supervisors.md, 「The road its researches take」).
pub async fn step_of(
  ground: &Ground,
  machine: &Machine,
  key: &str,
  provider: &str,
  model: Option<&str>,
  reasoning: &Reasoning,
  supervisor: Option<&str>,
) -> Result<Step, String> {
  let db = &ground.db;
  let mapping = match model {
    Some(model) => crate::order::road_entry(db, key, provider, model, supervisor).await?,
    None => crate::order::row_entry(db, key, provider, supervisor).await?,
  };

  step_from(ground, machine, key, provider, mapping, reasoning).await
}

/// The step an entry already read makes for a key on its provider.
pub async fn step_from(
  ground: &Ground,
  machine: &Machine,
  key: &str,
  provider: &str,
  mapping: Entry,
  reasoning: &Reasoning,
) -> Result<Step, String> {
  let db = &ground.db;
  // The road's own switch reaches its provider beside the agent's choice, so a provider that says thinking by an
  // effort word says it (docs/provider-order.md, 「Effort and thinking」).
  let chosen = Reasoning {
    thinking: reasoning.thinking.or(mapping.thinks()),
    level: reasoning.level.clone(),
  };
  let effort =
    effort_of(ground, machine, provider, &mapping.model, mapping.effort.as_deref(), Some(&chosen))
      .await
      .map_err(|why| why.detail)?
      .unwrap_or_default();

  if provider != registry::PROVIDER {
    let held = held_thinking(ground, machine, provider, &mapping.model).await?;
    let found = harness_providers::provider(provider)
      .ok_or_else(|| format!("{provider} is no provider of this build"))?;
    // Whether the step thinks is its provider's answer, which reads its own words (docs/provider-order.md,
    // 「Effort and thinking」).
    let thinking = found.run_thinks(mapping.thinks(), &effort, held);

    return Ok(Step {
      provider: provider.to_owned(),
      model: mapping.model,
      thinking,
      thinking_budget: mapping.thinking_budget,
      effort,
      answer_tokens: mapping.answer_tokens,
    });
  }

  let asked = Mapping {
    model: mapping.model.clone(),
    thinking: mapping.thinks(),
    effort: Some(effort).filter(|effort| !effort.is_empty()),
    answer_tokens: mapping.answer_tokens,
  };

  registered_step(db, key, &asked, mapping.thinking_budget).await
}

/// Whether a provider holds the model a run in a place of its own goes out on (docs/provider-order.md, 「Models
/// a provider holds」), and the model's thinking default where it states one. A provider whose models are the
/// gateway's holds a member of its own road, which states its default; any other holds a model its own
/// catalogue names, read under the login the walk would take first, and states none, so the line's own
/// stands. A catalogue that cannot be read holds nothing against the model.
pub async fn held_thinking(
  ground: &Ground,
  machine: &Machine,
  provider: &str,
  model: &str,
) -> Result<Option<bool>, String> {
  let found = harness_providers::provider(provider)
    .ok_or_else(|| format!("{provider} is no provider of this build"))?;

  if found.models_on_gateway() {
    return harness_providers::member::road_members(machine, provider)
      .map_err(|why| format!("{provider}: {why}"))?
      .into_iter()
      .find(|one| one.member.name == model)
      .map(|one| Some(one.thinking))
      .ok_or_else(|| format!("{provider}: {model} is no member of its road"));
  }

  match crate::control::harness::offered(Judging::of(ground), machine, found).await {
    Ok(offered) if !offered.models.iter().any(|one| one.id == model) => {
      Err(format!("{provider}: {model} is not in its catalogue"))
    }
    _ => Ok(None),
  }
}

/// A step on the registration a caller names rather than the one the key maps to: the registration's own
/// run settings, with the effort the key's agent's own reasoning makes of it, the answer room the key's work
/// is given, and the most its thinking may spend where the road names a budget, as the key's mapped step is.
pub async fn registration_step(
  ground: &Ground,
  key: &str,
  registration: &str,
  reasoning: &Reasoning,
  thinking_budget: Option<i64>,
) -> Result<Step, String> {
  let effort =
    effort_of(ground, &ground.machine(), registry::PROVIDER, registration, None, Some(reasoning))
      .await
      .map_err(|why| why.detail)?;
  let asked = Mapping {
    model: registration.to_owned(),
    thinking: None,
    effort: effort.filter(|effort| !effort.is_empty()),
    answer_tokens: None,
  };

  registered_step(&ground.db, key, &asked, thinking_budget).await
}

// A step on a registered model: its run settings, never below the answer floor the key's work declares, and
// the most its thinking may spend where its road names a budget.
async fn registered_step(
  db: &DatabaseConnection,
  key: &str,
  asked: &Mapping,
  thinking_budget: Option<i64>,
) -> Result<Step, String> {
  let settings = registry::run_settings(db, Some(asked)).await.map_err(|why| why.error)?;
  let profile = WORK_KEYS.profile(key);
  let thinking_floor = match (
    settings.thinking,
    profile.and_then(|one| one.thinking_answer_floor),
    settings.context_tokens,
  ) {
    // a window a card service reports none of caps nothing (docs/own-llm.md, 「The context window」)
    (true, Some(floor), window) => window.map_or(floor, |window| floor.min(window / 4)),
    _ => 0,
  };
  let floor = profile.and_then(|one| one.answer_floor).unwrap_or(0).max(thinking_floor);

  Ok(Step {
    provider: registry::PROVIDER.to_owned(),
    model: settings.model.clone(),
    effort: settings.effort.clone().unwrap_or_default(),
    thinking: settings.thinking,
    thinking_budget,
    answer_tokens: Some(settings.answer_tokens.max(floor)),
  })
}

/// The registration held to the gateway's list, which must offer it as the service's own.
pub async fn listed(ground: &Ground, service: &registry::OwnLlmService, model: &str) -> Result<(), String> {
  let held = async {
    let key = own_llm::credential(&Registered::key_file(&ground.machine()))?;

    own_llm::offers(service, &own_llm::models(service, &key).await?, model)
  };

  held.await.map_err(|why: OwnLlmError| why.said(service))
}
