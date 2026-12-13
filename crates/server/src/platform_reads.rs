//! What agency keeps for the platform itself: the supply the deployment's own runs go out on, `agency/supply:platform`,
//! and the secret space no account and no unit owns, `agency/secret-space:platform` (docs/account-isolation.md,
//! 「Relations」). Neither is the default of a caller that names no one: a read of either asks the account service
//! whether the key the read is made under holds `viewer` on it, and a caller that does not is refused 403. Agency's own
//! processes ask under the key of the unit, which `relations.toml` gives both rows; a call a unit makes under its own
//! key asks under that one.

use axum::http::StatusCode;
use bmo_chain::Chain;
use tool_call::account_service::Mode;

use crate::Refusal;
use crate::places::Ground;

/// The supply the deployment's own runs, those of no account, go out on.
pub const SUPPLY: &str = "agency/supply:platform";

/// The secret space no account and no unit owns.
pub const SECRET_SPACE: &str = "agency/secret-space:platform";

/// Whose key a read of the platform's own is made under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asker {
  /// Agency's own processes, under the key of the unit.
  Own,
  /// A unit calling under a key of its own.
  Key(String),
}

impl Asker {
  /// Whether the asker's key holds `relation` on `object`, as the account service answers it; nothing is asked of a
  /// deployment that judges no permission. Refused 403 where the key holds none, 503 where the unit holds no key or the
  /// account service does not answer, so nothing is allowed on a read that could not be judged.
  pub async fn holds(&self, ground: &Ground, relation: &str, object: &str) -> Result<(), Refusal> {
    let service = crate::apps::service(ground);

    if service.mode != Mode::Console {
      return Ok(());
    }

    let chain: Chain = crate::chain::of(&service);
    let key = match self {
      Self::Own => service.key.clone(),
      Self::Key(key) => Some(key.clone()),
    };
    let unchecked = |why: String| {
      eprintln!("agency: the platform's own was not read: {why}");

      Refusal::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "access-unchecked",
        "Whether the caller may read the platform's own could not be checked: the account service did not answer",
      )
    };

    let Some(key) = key.filter(|_| chain.named()) else {
      return Err(unchecked("agency holds no key or the account service is not named".to_owned()));
    };

    match chain.check_caller(&key, relation, object, None).await {
      Ok(answer) if answer.holds => Ok(()),
      Ok(answer) => Err(Refusal::forbidden(
        "forbidden",
        format!(
          "{} holds no {relation} on {object}",
          answer
            .caller
            .as_deref()
            .map_or("The caller's key".to_owned(), |caller| format!("The unit {caller}")),
        ),
      )),
      Err(why) => Err(unchecked(why.to_string())),
    }
  }
}
