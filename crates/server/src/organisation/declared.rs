//! What the declarations give a person, role by role (docs/role-agents.md, 「The agents an account is given」): the
//! declarations of the nearest link of the person's path that declares any agent of the role, their units the
//! nearest first and the platform's last; the role off where none of that link's declarations is switched on.

use std::collections::BTreeMap;

use crate::control::Refused;
use crate::places::Ground;
use crate::role_agents::{self, RoleAgent};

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

  /// The declarations that give an agent each, the switched-on ones in their order.
  pub fn giving(&self) -> impl Iterator<Item = &RoleAgent> {
    self.declarations.iter().filter(|declaration| declaration.enabled)
  }
}

/// Every role some link of `path` declares, with what stands of it: `path` the person's units, the nearest first.
pub fn standing(declarations: &[RoleAgent], path: &[i64]) -> BTreeMap<String, Declared> {
  let mut ordered: Vec<&RoleAgent> = declarations.iter().filter(|row| row.declared).collect();

  ordered.sort_by(|one, other| one.added_at.cmp(&other.added_at).then_with(|| one.name.cmp(&other.name)));

  let links: Vec<(Option<i64>, String)> = path
    .iter()
    .map(|unit| (Some(*unit), unit_link(*unit)))
    .chain(std::iter::once((None, PLATFORM.to_owned())))
    .collect();
  let mut out = BTreeMap::new();

  for role in ordered.iter().map(|row| row.role.clone()) {
    if out.contains_key(&role) {
      continue;
    }

    for (unit, link) in &links {
      let of_link: Vec<RoleAgent> = ordered
        .iter()
        .filter(|row| row.role == role && row.owner_unit == *unit)
        .map(|row| (*row).clone())
        .collect();

      if !of_link.is_empty() {
        out.insert(
          role.clone(),
          Declared {
            from: link.clone(),
            declarations: of_link,
          },
        );
        break;
      }
    }
  }

  out
}

/// What stands for the person now, read afresh: their path as the delegation chain answers it, else as it was last
/// read.
pub async fn standing_for(ground: &Ground, person: i64) -> Result<BTreeMap<String, Declared>, Refused> {
  let declarations = role_agents::declarations(&ground.db).await?;
  let path = crate::supply::sources::path_for(ground, person).await;

  Ok(standing(&declarations, &path))
}

/// Whether the role stands off for the person.
pub async fn role_off(ground: &Ground, person: i64, role: &str) -> bool {
  match standing_for(ground, person).await {
    Ok(standing) => standing.get(role).is_some_and(Declared::off),
    Err(_) => false,
  }
}

/// The refusal of a change to an agent given of a fixed declaration, made by anyone but the platform's own: the
/// declaration's link alone changes it (docs/role-agents.md, 「The agents an account is given」).
pub async fn fixed_guard(ground: &Ground, agent: &RoleAgent) -> Result<(), Refused> {
  let Some(from) = agent.declared_from.as_deref() else {
    return Ok(());
  };

  match role_agents::named(&ground.db, from).await? {
    Some(declaration) if declaration.declared && !declaration.editable => Err(
      Refused::new(
        axum::http::StatusCode::FORBIDDEN,
        format!("{} is given of the fixed declaration {from}, which its link alone changes", agent.name),
      )
      .with_code("declared-fixed"),
    ),
    _ => Ok(()),
  }
}
