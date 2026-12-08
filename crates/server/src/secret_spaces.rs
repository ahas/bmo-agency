//! The secret spaces a caller of agency's server reads from (docs/tools.md, 「Whose secret space」): the shared rule
//! of `tool_call::secret_space`, and beside a person's own space the platform's where the account service's relations
//! answer them `admin` on the platform, as the console's secret store keeps a platform administrator's secrets
//! there unless it is asked for their own folder.

use std::path::Path;

use tool_call::secret_space::SecretSpace;

use crate::places::Ground;

/// The space of a caller filed under `unit`, the platform's for one of no unit and no account; a person's spaces
/// are `of_person`'s.
pub fn of_unit(unit: Option<i64>) -> SecretSpace {
  SecretSpace::of(unit, None)
}

/// The spaces a person's secrets are read from, first to last: their own, then the platform's where the relations
/// answer them `admin` on the platform. A standing the account service does not answer leaves their own alone,
/// so a person is never shown the platform's space on a guess.
pub async fn of_person(ground: &Ground, account: &str) -> Vec<SecretSpace> {
  let own = SecretSpace::Person(account.to_owned());
  let administrator = match account.trim().parse::<i64>() {
    Ok(user) => crate::relations::is_admin(ground, user).await.unwrap_or_else(|why| {
      eprintln!("agency: account {user}'s secrets are read from their own space alone: {why}");
      false
    }),
    Err(_) => false,
  };

  if administrator { vec![own, SecretSpace::Platform] } else { vec![own] }
}

/// The spaces of what `owner` owns: the person's, as `of_person` reads them, and the platform's alone where no
/// account owns it.
pub async fn of_owner(ground: &Ground, owner: Option<i64>) -> Vec<SecretSpace> {
  match owner {
    Some(owner) => of_person(ground, &owner.to_string()).await,
    None => vec![SecretSpace::Platform],
  }
}

/// The one space a session record names for a person, its tools reading a single folder: the last of `spaces`,
/// the one the console's secret store writes their secrets to unless it is asked for their own folder.
pub fn named(spaces: &[SecretSpace]) -> SecretSpace {
  spaces.last().cloned().unwrap_or(SecretSpace::Platform)
}

/// The space among `spaces` a secret named `named` stands in under the data root, read in their order: the first
/// holding a file of that name, given by its plain name or its address in that space; the first where none does.
pub fn holding(spaces: &[SecretSpace], data_root: &Path, named: &str) -> SecretSpace {
  let named = named.trim();

  spaces
    .iter()
    .find(|space| {
      let name = space.name_at(named).or_else(|| plain(named));

      name.is_some_and(|name| space.folder(data_root).join(name).is_file())
    })
    .or_else(|| spaces.first())
    .cloned()
    .unwrap_or(SecretSpace::Platform)
}

// A name of one file and nothing outside its folder.
fn plain(name: &str) -> Option<&str> {
  (!name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])).then_some(name)
}
