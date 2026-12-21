//! What agency reads off the account service's delegation chain for an organisation beside the prompt layers and
//! the supply sources: the agents an account is given as it is made ready (docs/role-agents.md, 「The agents an
//! account is given」), and who may add and change repositories and which a unit owns (docs/repositories.md,
//! 「Who may add and change a repository」 and 「An organisation's repository」); and a person's own changes over the
//! agents their organisation supplies (docs/role-agents.md, 「A person's own agents」).

pub mod composition;
pub mod declared;
pub mod own_agents;
pub mod own_roles;
pub mod repositories;
pub mod resources;

use axum::http::StatusCode;

use crate::control::Refused;

/// The refusal of a check the account service did not answer: nothing is guessed.
pub fn unchecked() -> Refused {
  Refused::new(
    StatusCode::SERVICE_UNAVAILABLE,
    &policy::control_words::CONTROL_WORDS.organisation_supply.unchecked,
  )
  .with_code("access-unchecked")
}

/// Whether the caller heads the unit: the SDK's reach over a unit's rows (bmo-app-sdk's `docs/service.md`, 「The
/// reach over a service's rows」), so the person heads it where the chain answers the unit's link of `key` to them
/// as one who writes it now, a lock above withholding it; the platform's call always does. Where the account
/// service does not answer, nothing is guessed.
pub async fn heads(
  ground: &crate::places::Ground,
  acting: crate::access::Acting,
  key: &str,
  unit: i64,
) -> Result<bool, Refused> {
  let chain = resources::chain(ground);
  bmo_app_service::Reach::new(&chain, key, resources::acting_of(acting))
    .writes_unit(unit)
    .await
    .map_err(|_| unchecked())
}
