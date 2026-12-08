//! Whose rows a call changes on the agent management routes (docs/api.md, 「Who a caller acts for」). A caller
//! carrying no `Owner-Key` is the deployment's own, the platform's call, and keeps every row. A caller carrying a
//! key is the person it names, whatever its `Owner-Role`, and what they may change is the account service's
//! relations' word (`crate::relations`): a row filed under an account they edit where they hold `editor` on it, which
//! its owner holds; a row no one owns, and the roles, the platform's presets, where they stand `admin` on the
//! platform; a unit's row where the authority says they head the unit (`crate::organisation::heads`). What they add
//! is filed under their own account. A holder's work stands only on a repository its account edits
//! (「works_on」).

use axum::http::{Method, StatusCode};

use crate::control::{Call, Refused};
use crate::places::Ground;
use crate::relations::Kind;

/// One part of agent management: a kind of route, and the console section of the tab that holds it (the web's
/// `docs/accounts.md`, 「Console sections」). A role's agents stand under the roles section with the roles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
  Supervisors,
  Roles,
  RoleAgents,
  Repositories,
  Models,
  ModelFiles,
}

impl Part {
  const ALL: [Self; 6] = [
    Self::Supervisors,
    Self::Roles,
    Self::RoleAgents,
    Self::Repositories,
    Self::Models,
    Self::ModelFiles,
  ];

  /// The path the part's routes stand under.
  fn root(self) -> &'static str {
    match self {
      Part::Supervisors => "/supervisors",
      Self::Roles => "/roles",
      Part::RoleAgents => "/role-agents",
      Self::Repositories => "/repositories",
      Self::Models => "/models",
      Self::ModelFiles => "/model-catalogue",
    }
  }

  /// The path parameter that names the row a route of this part changes, none for a part whose rows are judged
  /// whatever the path names.
  fn row_param(self) -> Option<&'static str> {
    match self {
      Part::Supervisors => Some("supervisorName"),
      Self::Repositories => Some("repositoryName"),
      Part::RoleAgents => Some("agentName"),
      Self::Models => Some("modelKey"),
      Self::Roles | Self::ModelFiles => None,
    }
  }

  /// Whose the row named is: `Unnamed` for a route naming none — an add, which its route files — or a row the
  /// store does not hold, which its route answers; its object and the account or unit it is filed under, neither for
  /// the platform's; and `Unjudged` for a part whose rows carry their owner on routes of their own.
  async fn row(self, ground: &Ground, name: Option<String>) -> Result<Row, Refused> {
    let db = &ground.db;

    Ok(match (self, name) {
      (Self::Roles, _) => Row::Platform,
      (Self::Models | Self::ModelFiles, _) => Row::Unjudged,
      (_, None) => Row::Unnamed,
      (Self::Supervisors, Some(name)) => {
        crate::supervisors::named(db, &name).await?.map_or(Row::Unnamed, |held| {
          Row::Owned("supervisor", Kind::Supervisor, name, held.owner_account, None)
        })
      }
      (Self::Repositories, Some(name)) => {
        crate::repositories::named(db, &name).await?.map_or(Row::Unnamed, |held| {
          Row::Owned("repository", Kind::Repository, name, held.owner_account, held.owner_unit)
        })
      }
      // A role agent is a seat of its account or of a unit.
      (Self::RoleAgents, Some(name)) => {
        crate::role_agents::named(db, &name).await?.map_or(Row::Unnamed, |held| {
          Row::Owned("role agent", Kind::Agent, name, held.owner_account, held.owner_unit)
        })
      }
    })
  }

  /// The part a path stands under, none for a route of another kind.
  fn of(path: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|part| {
      let root = part.root();

      path == root || path.starts_with(root) && path.as_bytes().get(root.len()) == Some(&b'/')
    })
  }
}

/// Whose the row a managed route changes is (「Part::row」).
enum Row {
  /// A row of the kind named, its object's kind and its name, filed under an account, a unit or, with neither,
  /// the platform's.
  Owned(&'static str, Kind, String, Option<i64>, Option<i64>),
  /// A row no account owns: a role, the platform's preset.
  Platform,
  /// No row the store holds, or none the route names.
  Unnamed,
  /// A row whose owner its own route judges: a registered model's or a model file's.
  Unjudged,
}

/// A console caller's change of a managed route, whose row is judged before the route answers.
pub struct Owning {
  key: Option<String>,
  role: Option<String>,
  part: Part,
  name: Option<String>,
  ground: std::sync::Arc<Ground>,
}

/// The ownership a call's change needs judged (docs/api.md, 「Who a caller acts for」), none for a read, a route of
/// another kind or the platform's own call, which names no key and no role.
pub fn owning(call: &Call, method: &Method, path: &str) -> Option<Owning> {
  let part = Part::of(path)?;
  let named =
    |header: &str| call.header(header).map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
  let (key, role) = (named("owner-key"), named("owner-role"));

  if matches!(method, &Method::GET | &Method::HEAD) || key.is_none() && role.is_none() {
    return None;
  }

  Some(Owning {
    key,
    role,
    part,
    name: part.row_param().and_then(|param| call.param(param)).map(str::to_owned),
    ground: call.shared_ground(),
  })
}

/// Whether a console caller's change reaches a row they may change, as the relations answer: a row they hold no
/// `editor` on is refused, and a row of the platform's and every change of a role where they stand no `admin` on the
/// platform; a route naming no row the store holds goes on to answer. A call naming no person agency reads is
/// refused here.
pub async fn judge(owning: Owning) -> Result<(), Refused> {
  let acting = Acting::keyed(owning.key.as_deref(), owning.role.as_deref())?;

  if owning.part == Part::Repositories {
    crate::organisation::repositories::may_manage(&owning.ground, acting).await?;

    if let Some(name) = &owning.name
      && let Some(held) = crate::repositories::named(&owning.ground.db, name).await?
      && let Some(unit) = held.owner_unit
    {
      return crate::organisation::repositories::heads(&owning.ground, acting, unit, name).await;
    }
  }

  match owning.part.row(&owning.ground, owning.name).await? {
    // A row a unit owns is its heads' alone, the chain's answer of who writes the unit's link; the same rule a
    // unit's repository stands on.
    Row::Owned(kind, _, name, _, Some(unit)) => {
      if crate::organisation::resources::heads(&owning.ground, acting, unit).await? {
        Ok(())
      } else {
        Err(crate::organisation::resources::refused(unit, &format!("the {kind} {name}")))
      }
    }
    Row::Owned(what, kind, name, owner, None) => {
      acting.may_change(&owning.ground, owner, &kind.object(&name), &format!("the {what} {name}")).await
    }
    Row::Platform if acting.with_platform(&owning.ground).await? => Ok(()),
    Row::Platform => Err(forbidden(
      "The signed-in person may not change a role: the roles are the platform's presets, changed by a platform \
       administrator"
        .to_owned(),
    )),
    Row::Unnamed | Row::Unjudged => Ok(()),
  }
}

/// A member's refusal, saying what was asked and why.
fn forbidden(error: String) -> Refused {
  Refused::new(StatusCode::FORBIDDEN, error).with_code("forbidden")
}

/// Whether work held by an account may stand on a repository (docs/api.md, 「assignments and jobs」): a holder of an
/// account where the relations answer it `editor` on the repository, or, on one filed under no account, `admin` on
/// the platform; a holder of no account, the platform's own work, on one filed under no account alone. Refused 403
/// `foreign-repository` naming the repository otherwise; a repository the store does not hold is its route's to
/// answer.
pub async fn works_on(ground: &Ground, account: Option<i64>, repository: &str) -> Result<(), Refused> {
  let Some(held) = crate::repositories::named(&ground.db, repository).await? else {
    return Ok(());
  };

  if let Some(unit) = held.owner_unit {
    return crate::organisation::repositories::works_on_unit(ground, account, unit, repository).await;
  }

  if same_side(ground, account, held.owner_account, &Kind::Repository.object(repository)).await? {
    return Ok(());
  }

  let whose = match held.owner_account {
    Some(_) => "another account's",
    None => "the platform's",
  };
  let holder = match account {
    Some(account) => format!("account {account}'s"),
    None => "the platform's".to_owned(),
  };

  Err(
    Refused::new(
      StatusCode::FORBIDDEN,
      format!("The repository {repository} is {whose}: {holder} work does not stand on it"),
    )
    .with_code("foreign-repository"),
  )
}

/// Whether a holder's account may work on an object filed under `owner`: a holder of no account on what no account
/// owns alone, and a person as the relations answer (`Acting::may_change`).
async fn same_side(
  ground: &Ground,
  account: Option<i64>,
  owner: Option<i64>,
  object: &str,
) -> Result<bool, Refused> {
  match account {
    None => Ok(owner.is_none()),
    Some(user) => Ok(crate::relations::may_edit(ground, user, object, owner.is_none()).await?),
  }
}

/// Whom a call acts for (docs/api.md, 「Who a caller acts for」): the platform — the deployment's own caller
/// carrying no key — on every row; or a person, on what the account service's relations let them reach. A person's
/// standing is never read from `Owner-Role`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acting {
  Person(i64),
  Platform,
}

impl Acting {
  /// Whom the call acts for, or the refusal of a key that names no user id.
  pub fn of(call: &Call) -> impl Future<Output = Result<Self, Refused>> + Send + 'static {
    let acting = Self::keyed(call.header("owner-key").as_deref(), call.header("owner-role").as_deref());

    async move { acting }
  }

  /// Whom a call carrying `key` and `role` acts for: the platform where it carries neither; else the person the key
  /// names. A call naming a role and no key is a console login naming no user, which `Owner-Role` alone never makes
  /// the platform, and is refused.
  pub fn keyed(key: Option<&str>, role: Option<&str>) -> Result<Self, Refused> {
    let named = |text: Option<&str>| text.map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned);
    let unnamed = || {
      Refused::new(StatusCode::FORBIDDEN, "The signed-in person is named by no user id agency reads")
        .with_code("forbidden")
    };

    match (named(key), named(role)) {
      (None, None) => Ok(Self::Platform),
      (Some(key), _) => key.parse::<i64>().map(Self::Person).map_err(|_| unnamed()),
      (None, Some(_)) => Err(unnamed()),
    }
  }

  /// Whether the caller reaches the platform's own rows, filed under no account and no unit, and changes the roles:
  /// the platform, and a person the relations answer `admin` on the platform.
  pub async fn with_platform(self, ground: &Ground) -> Result<bool, Refused> {
    match self {
      Self::Platform => Ok(true),
      Self::Person(user) => Ok(crate::relations::is_admin(ground, user).await?),
    }
  }

  /// Whether the caller may change `object`, a row filed under `owner`, none being the platform's, or the refusal
  /// naming `what` it asked: the platform changes every row; a person a row they hold `editor` on, and one of the
  /// platform's where they stand `admin` on the platform.
  pub async fn may_change(
    self,
    ground: &Ground,
    owner: Option<i64>,
    object: &str,
    what: &str,
  ) -> Result<(), Refused> {
    let Self::Person(user) = self else { return Ok(()) };

    if crate::relations::may_edit(ground, user, object, owner.is_none()).await? {
      return Ok(());
    }

    Err(forbidden(match owner {
      Some(_) => format!("The signed-in person may not change {what}: it is filed under another account"),
      None => format!(
        "The signed-in person may not change {what}: it is the platform's, changed by a platform administrator"
      ),
    }))
  }

  /// The account a row the caller adds is filed under, given the one its body names, none where it names none: the
  /// platform files it where the body says; a person under their own account where the body names none or their
  /// own, and under another account only where the relations answer them `admin` on the platform.
  pub async fn files_under(
    self,
    ground: &Ground,
    named: Option<i64>,
    what: &str,
  ) -> Result<Option<i64>, Refused> {
    let Self::Person(user) = self else { return Ok(named) };

    match named {
      None => Ok(Some(user)),
      Some(named) if named == user => Ok(Some(named)),
      Some(named) if crate::relations::is_admin(ground, user).await? => Ok(Some(named)),
      Some(_) => Err(forbidden(format!(
        "The signed-in person may not file {what} under another account: what they add is filed under their own"
      ))),
    }
  }

  /// The person the call acts for; none for the platform.
  pub fn person(self) -> Option<i64> {
    match self {
      Self::Person(user) => Some(user),
      Self::Platform => None,
    }
  }
}
