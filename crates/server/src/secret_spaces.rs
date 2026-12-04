//! The secret space a caller of agency's server stands in (docs/tools.md, 「Whose secret space」): the shared rule of
//! `tool_call::secret_space`, a person's standing asked of the account service on the server's own road to it.

use tool_call::account_service::AccountService;
use tool_call::secret_space::{SecretSpace, Unreadable, administrator_in, standing_path};

use crate::places::Ground;

/// Whether the account service answers the person a platform administrator; unreadable where it does not answer.
pub async fn administrator(service: &AccountService, account: String) -> Result<bool, Unreadable> {
  let answered = crate::chain::read(service, &standing_path(&account), None).await.map_err(|why| {
    eprintln!("agency: account {account}'s standing was not read: {why}");
    Unreadable
  })?;

  administrator_in(answered.status, &answered.body)
}

/// The space of a caller filed under `unit` or acting for `account`, the platform's for one of neither.
pub async fn of(
  ground: &Ground,
  unit: Option<i64>,
  account: Option<&str>,
) -> Result<SecretSpace, Unreadable> {
  let service = crate::apps::service(ground);

  SecretSpace::of(unit, account, |account| administrator(&service, account)).await
}

/// The space of what `owner` owns, the platform's where no account owns it.
pub async fn of_owner(ground: &Ground, owner: Option<i64>) -> Result<SecretSpace, Unreadable> {
  of(ground, None, owner.map(|owner| owner.to_string()).as_deref()).await
}
