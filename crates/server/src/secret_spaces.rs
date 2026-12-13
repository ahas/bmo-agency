//! The secret spaces a caller of agency's server reads from (docs/tools.md, 「Whose secret space」): the shared rule
//! of `tool_call::secret_space`, and beside a person's own space the platform's where the account service's relations
//! answer them `viewer` on `agency/secret-space:platform`, as the console's secret store keeps a platform
//! administrator's secrets there unless it is asked for their own folder. What no account and no unit owns reads the
//! platform's space only for a caller whose key holds that relation.

use std::path::Path;

use tool_call::secret_space::SecretSpace;

use crate::Refusal;
use crate::places::Ground;
use crate::platform_reads::{Asker, SECRET_SPACE as PLATFORM_SPACE};

/// The space of a caller filed under `unit`.
pub fn of_unit(unit: i64) -> SecretSpace {
  SecretSpace::Unit(unit)
}

/// The spaces a person's secrets are read from, first to last: their own, then the platform's where the relations
/// answer them `viewer` on `agency/secret-space:platform`, which a platform administrator holds as the account service's
/// rules give them every object. A standing the account service does not answer leaves their own alone, so a person
/// is never shown the platform's space on a guess.
pub async fn of_person(ground: &Ground, account: &str) -> Vec<SecretSpace> {
  let own = SecretSpace::Person(account.to_owned());
  let beside = match account.trim().parse::<i64>() {
    Ok(user) => crate::relations::views(ground, user, PLATFORM_SPACE).await.unwrap_or_else(|why| {
      eprintln!("agency: account {user}'s secrets are read from their own space alone: {why}");
      false
    }),
    Err(_) => false,
  };

  if beside { vec![own, SecretSpace::Platform] } else { vec![own] }
}

/// The platform's own secret space, read for what no account and no unit owns, as `asker` may: refused 403 where the
/// key the read is made under holds no `viewer` on `agency/secret-space:platform`, 503 where the account service does
/// not answer.
pub async fn of_platform(ground: &Ground, asker: &Asker) -> Result<Vec<SecretSpace>, Refusal> {
  asker.holds(ground, "viewer", PLATFORM_SPACE).await?;

  Ok(vec![SecretSpace::Platform])
}

/// The spaces of what `owner` owns: the person's, as `of_person` reads them, and where no account owns it the
/// platform's alone, as `asker` may read it.
pub async fn of_owner(
  ground: &Ground,
  owner: Option<i64>,
  asker: &Asker,
) -> Result<Vec<SecretSpace>, Refusal> {
  match owner {
    Some(owner) => Ok(of_person(ground, &owner.to_string()).await),
    None => of_platform(ground, asker).await,
  }
}

/// The one space a session record names for a person, its tools reading a single folder: the last of `spaces`,
/// the one the console's secret store writes their secrets to unless it is asked for their own folder; none where
/// there is no space at all.
pub fn named(spaces: &[SecretSpace]) -> Option<SecretSpace> {
  spaces.last().cloned()
}

/// The space among `spaces` a secret named `named` stands in under the data root, read in their order: the first
/// holding a file of that name, given by its plain name or its address in that space; the first where none does, and
/// none where there is no space at all.
pub fn holding(spaces: &[SecretSpace], data_root: &Path, named: &str) -> Option<SecretSpace> {
  let named = named.trim();

  spaces
    .iter()
    .find(|space| {
      let name = space.name_at(named).or_else(|| plain(named));

      name.is_some_and(|name| space.folder(data_root).join(name).is_file())
    })
    .or_else(|| spaces.first())
    .cloned()
}

// A name of one file and nothing outside its folder.
fn plain(name: &str) -> Option<&str> {
  (!name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])).then_some(name)
}
