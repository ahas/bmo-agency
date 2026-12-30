//! OpenRouter: present where the gateway's key file and its members' key files stand private under the data
//! root, and its models the members of its road (docs/provider-presence.md). Its program is Claude Code on
//! agency's gateway.

use harness_machine::members::Member;
use policy::providers::Declared;
use policy::providers::openrouter::OPENROUTER;
use serde_json::Value;

use crate::balance::{Balance, OffersBalance, Requests, figure, key_in_file};
use crate::member;
use crate::{Machine, PlaceCache, Provider};

pub struct OpenRouter;

/// OpenRouter's reasoning effort for a run that does not reason.
const NO_THINKING: &str = "none";

/// The end of a model id OpenRouter serves at no cost.
const FREE_SUFFIX: &str = ":free";

// OpenRouter's balance: asked with the member's key file, the credits bought less the credits used, in the
// currency its policy names; and beside it the day's allowance of free-model requests. OpenRouter still
// answers its free models on a spent balance, so the balance closes only a member that costs: one whose
// `free` is false, or that leaves `free` out and names no free model id.
impl OffersBalance for OpenRouter {
  fn spent_closes(&self, machine: &Machine, model: &str) -> bool {
    !member::free(machine, self.name(), model, |member| self.unstated_free(member))
  }

  fn unstated_free(&self, member: &Member) -> bool {
    member.model.ends_with(FREE_SUFFIX)
  }

  fn declared(&self) -> &'static policy::providers::Balance {
    &OPENROUTER.balance
  }

  fn key(&self, machine: &Machine) -> Result<String, String> {
    key_in_file(&machine.data_root().join("env").join(&OPENROUTER.presence.key_file))
  }

  fn read(&self, answer: &Value) -> Result<Balance, String> {
    let data = answer.get("data").ok_or("the answer states no credits")?;
    let credits = figure(data.get("total_credits")).ok_or("the answer states no total credits")?;
    let usage = figure(data.get("total_usage")).ok_or("the answer states no total usage")?;

    Ok(Balance {
      amount: credits - usage,
      currency: OPENROUTER.balance.currency.clone().unwrap_or_default(),
    })
  }

  // The day's allowance of free-model requests, as the key's own answer states it.
  fn requests(&self, answer: &Value) -> Option<Requests> {
    let stated = answer.get("data")?.get("free_model_daily_requests")?;
    let count = |name: &str| stated.get(name).and_then(Value::as_i64);

    Some(Requests {
      used: count("used")?,
      limit: count("limit")?,
      left: count("remaining")?,
      scope: OPENROUTER.balance.requests_scope.clone(),
    })
  }
}

impl Provider for OpenRouter {
  fn name(&self) -> &'static str {
    "openrouter"
  }

  fn effort_without_thinking(&self) -> bool {
    false
  }

  fn key_file(&self) -> Option<&'static str> {
    Some(OPENROUTER.presence.key_file.as_str())
  }

  fn balance(&self) -> Option<&'static dyn OffersBalance> {
    Some(&OpenRouter)
  }

  fn declared(&self) -> &'static Declared {
    &OPENROUTER.declared
  }

  // No member publishes a cache lifetime, so nothing keeps a place warm.
  fn place_cache(&self, _model: &str, _upstream: Option<&str>) -> Result<PlaceCache, String> {
    Err(
      "OpenRouter's members publish no cache lifetime, so there is no clock to keep one warm by."
        .to_owned(),
    )
  }

  member::gateway_member!(OPENROUTER);

  // `none` is OpenRouter's reasoning effort for a run that does not reason.
  fn run_thinks(&self, switch: Option<bool>, effort: &str, held: Option<bool>) -> bool {
    switch.unwrap_or_else(|| effort != NO_THINKING && crate::level_thinks(effort, held))
  }
}
