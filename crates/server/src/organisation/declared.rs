//! What the declarations give a person, role by role (docs/role-agents.md, 「The agents an account is given」): the
//! declarations of the nearest link of the person's path that declares any agent of the role, their units the
//! nearest first and the platform's last; the role off where none of that link's declarations is switched on.

use std::collections::BTreeMap;

use crate::control::Refused;
use crate::places::Ground;
use crate::role_agents::{self, Group, RoleAgent};

/// The link of the platform's own declarations, as a seat's origin names it.
pub const PLATFORM: &str = "platform";

/// The link of a unit's declarations, as a seat's origin names it.
pub fn unit_link(unit: i64) -> String {
  format!("unit:{unit}")
}

/// What stands for one role for a person.
#[derive(Clone, Debug, PartialEq)]
pub struct Declared {
  /// The link whose declarations stand.
  pub from: String,
  /// That link's declarations of the role, in the order seats are numbered by: the oldest first.
  pub declarations: Vec<RoleAgent>,
}

impl Declared {
  /// Whether the role stands off: none of the link's declarations of it is switched on.
  pub fn off(&self) -> bool {
    !self.declarations.iter().any(|declaration| declaration.enabled)
  }

  /// The groups of the role itself these declarations hold fixed: the instructions and the extensions any of them
  /// fixes, which hold what a person says of the role and of an agent of their own of it.
  pub fn role_fixed(&self) -> Vec<Group> {
    ROLE_GROUPS
      .into_iter()
      .filter(|group| self.declarations.iter().any(|row| row.fixed_groups().contains(group)))
      .collect()
  }

  /// The declarations that give an agent each, the switched-on ones in their order.
  pub fn giving(&self) -> impl Iterator<Item = &RoleAgent> {
    self.declarations.iter().filter(|declaration| declaration.enabled)
  }
}

// The groups a declaration holds fixed of its role, beyond the agents given of it.
const ROLE_GROUPS: [Group; 2] = [Group::Instructions, Group::Extensions];

/// Every role some link of `path` declares, with what stands of it: `path` the person's units, the nearest first.
/// A link that locks a role stands for it over every link below it, the topmost lock first; else the nearest link
/// declaring it stands.
pub fn standing(declarations: &[RoleAgent], path: &[i64]) -> BTreeMap<String, Declared> {
  let mut ordered: Vec<&RoleAgent> = declarations.iter().filter(|row| row.declared).collect();

  ordered.sort_by(|one, other| one.added_at.cmp(&other.added_at).then_with(|| one.name.cmp(&other.name)));

  let links = links_of(path);
  let mut out = BTreeMap::new();

  for role in ordered.iter().map(|row| row.role.clone()) {
    if out.contains_key(&role) {
      continue;
    }

    let of_link = |unit: Option<i64>| -> Vec<RoleAgent> {
      ordered
        .iter()
        .filter(|row| row.role == role && row.owner_unit == unit)
        .map(|row| (*row).clone())
        .collect()
    };
    let locking = links.iter().rev().find(|(unit, _)| of_link(*unit).iter().any(|row| row.locked));
    let chosen = locking.or_else(|| links.iter().find(|(unit, _)| !of_link(*unit).is_empty()));

    if let Some((unit, link)) = chosen {
      out.insert(
        role.clone(),
        Declared {
          from: link.clone(),
          declarations: of_link(*unit),
        },
      );
    }
  }

  out
}

// The links of a path, the nearest unit first and the platform's last.
fn links_of(path: &[i64]) -> Vec<(Option<i64>, String)> {
  path
    .iter()
    .map(|unit| (Some(*unit), unit_link(*unit)))
    .chain(std::iter::once((None, PLATFORM.to_owned())))
    .collect()
}

/// The link above a unit that locks `role`, where one does: `above` the unit's ancestors, the nearest first, the
/// platform's own link after them. A unit's declaration of a locked role is refused (docs/role-agents.md, 「The
/// agents an account is given」).
pub fn locked_above(declarations: &[RoleAgent], role: &str, above: &[i64]) -> Option<String> {
  links_of(above).into_iter().rev().find_map(|(unit, link)| {
    declarations
      .iter()
      .any(|row| row.declared && row.locked && row.role == role && row.owner_unit == unit)
      .then_some(link)
  })
}

/// What stands for the person now, read afresh: their path as the delegation chain answers it; refused 503
/// `access-unchecked` where the account service does not answer it.
pub async fn standing_for(ground: &Ground, person: i64) -> Result<BTreeMap<String, Declared>, Refused> {
  let declarations = role_agents::declarations(&ground.db).await?;
  let path = path_of(ground, person).await?;

  Ok(standing(&declarations, &path))
}

/// The person's path as the delegation chain answers it now, refused 503 `access-unchecked` where it does not.
pub async fn path_of(ground: &Ground, person: i64) -> Result<Vec<i64>, Refused> {
  crate::supply::sources::path_read(ground, person).await.map_err(|why| {
    eprintln!("agency: the path of account {person} was not read: {why}");
    super::unchecked()
  })
}

/// Whether the role stands off for the person, by their organisation or by themselves; refused where what stands for them cannot be read.
pub async fn role_off(ground: &Ground, person: i64, role: &str) -> Result<bool, Refused> {
  Ok(
    standing_for(ground, person).await?.get(role).is_some_and(Declared::off)
      || super::own_roles::switched_off(&ground.db, person, role).await?,
  )
}

/// Which of `asked` are held fixed on an agent: where it is given of a declaration, those that declaration fixes;
/// else, for an agent of an account, the instructions and extensions the declarations standing for that account fix
/// of its role (docs/role-agents.md, 「The agents an account is given」). The account's path is read only where some
/// declaration could hold one of them.
pub async fn held_fixed(
  ground: &Ground,
  agent: &RoleAgent,
  asked: &[Group],
) -> Result<Vec<Group>, Refused> {
  if let Some(from) = agent.declared_from.as_deref()
    && let Some(declaration) = role_agents::named(&ground.db, from).await?.filter(|row| row.declared)
  {
    let fixed = declaration.fixed_groups();

    return Ok(asked.iter().copied().filter(|group| fixed.contains(group)).collect());
  }

  let Some(owner) = agent.owner_account else {
    return Ok(Vec::new());
  };
  let asked: Vec<Group> = asked.iter().copied().filter(|group| ROLE_GROUPS.contains(group)).collect();

  if asked.is_empty() {
    return Ok(Vec::new());
  }

  let declarations = role_agents::declarations(&ground.db).await?;
  let holding = |row: &RoleAgent| {
    row.role == agent.role && row.fixed_groups().iter().any(|group| asked.contains(group))
  };

  if !declarations.iter().any(holding) {
    return Ok(Vec::new());
  }

  let fixed = standing(&declarations, &path_of(ground, owner).await?)
    .get(&agent.role)
    .map(Declared::role_fixed)
    .unwrap_or_default();

  Ok(asked.into_iter().filter(|group| fixed.contains(group)).collect())
}

/// The refusal of a change to an agent that touches a group held fixed on it, made by anyone but the platform's
/// own: the declaration's link alone changes those (docs/role-agents.md, 「The agents an account is given」).
pub async fn fixed_guard(ground: &Ground, agent: &RoleAgent, touched: &[Group]) -> Result<(), Refused> {
  let held: Vec<&str> = held_fixed(ground, agent, touched).await?.into_iter().map(Group::word).collect();

  if held.is_empty() {
    return Ok(());
  }

  Err(
    Refused::new(
      axum::http::StatusCode::FORBIDDEN,
      format!(
        "A declaration holds the {} of {} fixed: its link alone changes them",
        held.join(", "),
        agent.name
      ),
    )
    .with_code("declared-fixed"),
  )
}

/// The groups the fields of a change's body touch.
pub fn touched(body: &serde_json::Value) -> Vec<Group> {
  let fields: Vec<&String> = body.as_object().into_iter().flat_map(|fields| fields.keys()).collect();

  Group::ALL
    .into_iter()
    .filter(|group| fields.iter().any(|field| Group::of_field(field) == Some(*group)))
    .collect()
}
