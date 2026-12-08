//! The secret space a caller of agency's server stands in (docs/tools.md, 「Whose secret space」): the shared rule of
//! `tool_call::secret_space`.

use tool_call::secret_space::SecretSpace;

/// The space of a caller filed under `unit` or acting for `account`, the platform's for one of neither.
pub fn of(unit: Option<i64>, account: Option<&str>) -> SecretSpace {
  SecretSpace::of(unit, account)
}

/// The space of what `owner` owns, the platform's where no account owns it.
pub fn of_owner(owner: Option<i64>) -> SecretSpace {
  of(None, owner.map(|owner| owner.to_string()).as_deref())
}
