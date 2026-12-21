//! Who reaches the resources filed under an organisation unit (docs/api.md, 「Who a caller acts for」;
//! docs/repositories.md, 「An organisation's repository」): the SDK's reach over a service's rows (bmo-app-sdk's
//! `docs/service.md`, 「The reach over a service's rows」), judged by the chain's `agency.unit-resources.manage`,
//! whose unit link its heads write. What stays agency's is what its own tables hold: whose an agent's log is, read
//! off the agents and the runs, and the owners an aggregate read filters its queries by.

use std::collections::HashMap;

use axum::http::StatusCode;
use bmo_app_service::{Chain, Narrowing, Owner};
use policy::organisation::ORGANISATION;

use crate::access::Acting;
use crate::control::{Call, Refused};
use crate::places::Ground;

pub fn key() -> &'static str {
  &ORGANISATION.resources.key
}

/// The delegation chain a reach is judged on, as agency asks it.
pub fn chain(ground: &Ground) -> Chain {
  crate::chain::of(&crate::apps::service(ground))
}

/// Whether the caller heads the unit: the platform's call, or the person the chain answers this unit's link to.
pub async fn heads(ground: &Ground, acting: Acting, unit: i64) -> Result<bool, Refused> {
  super::heads(ground, acting, key(), unit).await
}

/// The refusal of a row filed under a unit the caller does not head, saying whose it is to change.
pub fn refused(unit: i64, what: &str) -> Refused {
  bmo_app_service::refused(&Owner::unit(unit), what).into()
}

/// Who the call acts for, as the SDK's reach reads it: a person as the person they are, the platform's own rows
/// they reach being agency's to add (「Reach」).
pub(super) fn acting_of(acting: Acting) -> bmo_app_service::Acting {
  match acting {
    Acting::Service => bmo_app_service::Acting::Service,
    Acting::Person(person) => bmo_app_service::Acting::Person(person),
  }
}

/// The caller's reach over the rows of agent management, the SDK's reach on agency's kind, and for a caller with the
/// platform, a person the relations answer `admin` on it among them, the platform's own rows besides, those filed
/// under no account and no unit, where a list names no owner (docs/api.md, 「Who a caller acts for」).
pub struct Reach<'a> {
  ground: &'a Ground,
  reach: bmo_app_service::Reach<'a>,
  acting: Acting,
  narrowed: bool,
  platform_only: bool,
  platform_rows: Option<bool>,
}

impl<'a> Reach<'a> {
  pub fn new(ground: &'a Ground, chain: &'a Chain, acting: Acting) -> Self {
    Self {
      ground,
      reach: bmo_app_service::Reach::new(chain, key(), acting_of(acting)),
      acting,
      narrowed: false,
      platform_only: false,
      platform_rows: None,
    }
  }

  /// Whether the platform's own rows stand in the reach, asked of the relations once.
  async fn platform_rows(&mut self) -> Result<bool, Refused> {
    if let Some(known) = self.platform_rows {
      return Ok(known);
    }

    let known = !self.narrowed && self.acting.with_platform(self.ground).await?;
    self.platform_rows = Some(known);

    Ok(known)
  }

  /// The reach of a list call, narrowed by its `ownerAccount`, `unit` and `unitSubtree=true` parameters, or by
  /// `platform=true` to the platform's own rows alone (docs/api.md, 「Who a caller acts for」).
  pub async fn listed(
    ground: &'a Ground,
    chain: &'a Chain,
    acting: Acting,
    account: Option<&str>,
    unit: Option<&str>,
    subtree: Option<&str>,
    platform: Option<&str>,
  ) -> Result<Self, Refused> {
    if let Some(platform) = platform {
      platform_alone(ground, acting, platform, account.or(unit).or(subtree).is_some()).await?;
    }

    let narrowed = account.is_some() || unit.is_some();
    let narrowing = Narrowing {
      owner_account: account.map(str::to_owned),
      unit: unit.map(str::to_owned),
      unit_subtree: subtree.map(str::to_owned),
    };

    Ok(Self {
      ground,
      reach: bmo_app_service::Reach::listed(chain, key(), acting_of(acting), &narrowing).await?,
      acting,
      narrowed,
      platform_only: platform.is_some(),
      platform_rows: platform.map(|_| true),
    })
  }

  /// The reach of a list call, narrowed by the parameters its query names. The query is read before the
  /// future, which holds no reference to the call across an await.
  pub(crate) fn of_call(
    acting: Acting,
    call: &'a Call,
    chain: &'a Chain,
  ) -> impl Future<Output = Result<Self, Refused>> + Send {
    let ground = call.ground();
    let account = call.query("ownerAccount");
    let unit = call.query("unit");
    let subtree = call.query("unitSubtree");
    let platform = call.query("platform");

    async move {
      let (account, unit) = (account.as_deref(), unit.as_deref());

      Self::listed(ground, chain, acting, account, unit, subtree.as_deref(), platform.as_deref()).await
    }
  }

  /// Whether the caller reaches a row by its two owner columns and, for a narrowed list, its parameters name it.
  pub async fn reaches_row(
    &mut self,
    owner_account: Option<i64>,
    owner_unit: Option<i64>,
  ) -> Result<bool, Refused> {
    if self.platform_only {
      return Ok(owner_account.is_none() && owner_unit.is_none());
    }

    if owner_account.is_none() && owner_unit.is_none() && self.platform_rows().await? {
      return Ok(true);
    }

    Ok(self.reach.reads(&Owner::columns(owner_account, owner_unit)).await?)
  }

  /// The agents whose log a member reaches, from the names a log read stands on: a name's owner is the owners
  /// of its agent row where the agency still holds one, else the owners a ledger run of that agent was opened
  /// on, else neither, which is the platform's own and stands in no member's log. The platform's call keeps
  /// every name (docs/api.md, 「Who a caller acts for」).
  pub async fn reached_agents(&mut self, names: &[String]) -> Result<Vec<String>, Refused> {
    if names.is_empty() {
      return Ok(Vec::new());
    }

    if matches!(self.reach.acting(), bmo_app_service::Acting::Service) {
      return Ok(names.to_vec());
    }

    let held = store::all(
      &self.ground.db,
      r#"SELECT 1 AS "first", "name", "owner_account", NULL::bigint AS "owner_unit" FROM "supervisors"
           WHERE "name" IN (SELECT jsonb_array_elements_text($1::jsonb))
         UNION ALL
         SELECT 2, "name", "owner_account", "owner_unit" FROM "role_agents"
           WHERE "name" IN (SELECT jsonb_array_elements_text($1::jsonb))
         UNION ALL
         SELECT DISTINCT 3, "agent", "owner_account", "owner_unit" FROM "runs"
           WHERE "agent" IN (SELECT jsonb_array_elements_text($1::jsonb))
         ORDER BY 2, 1"#,
      vec![serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()).into()],
    )
    .await?;
    let mut owners: HashMap<String, (Option<i64>, Option<i64>)> = HashMap::new();

    for row in held.iter() {
      let name: String = row.try_get("", "name")?;
      let pair = (
        row.try_get::<Option<i64>>("", "owner_account")?,
        row.try_get::<Option<i64>>("", "owner_unit")?,
      );

      owners.entry(name).or_insert(pair);
    }

    let platform_rows = self.platform_rows().await?;
    let pair = |name: &String| owners.get(name).copied().unwrap_or((None, None));
    let (platform, others): (Vec<String>, Vec<String>) =
      names.iter().cloned().partition(|name| platform_rows && pair(name) == (None, None));
    let kept = self.reach.keep(others, |name: &String| {
      let (account, unit) = pair(name);

      Owner::columns(account, unit)
    });
    let kept = kept.await?;

    Ok(
      names
        .iter()
        .filter(|name| platform.contains(name) || kept.contains(name))
        .cloned()
        .collect(),
    )
  }

  /// The owner pairs a member's aggregate read keeps, from the pairs the data shows: the accounts and units
  /// the caller reaches, written for the read's queries to filter by. The platform's call narrows nothing and
  /// answers none here, which its reads read as no filter at all (docs/api.md, 「Who a caller acts for」).
  pub async fn owners_among(
    &mut self,
    pairs: &[(Option<i64>, Option<i64>)],
  ) -> Result<Option<Owners>, Refused> {
    if matches!(self.reach.acting(), bmo_app_service::Acting::Service) {
      return Ok(None);
    }

    let mut accounts = Vec::new();
    let mut units = Vec::new();

    for (account, unit) in pairs.iter().copied() {
      if !self.reaches_row(account, unit).await? {
        continue;
      }

      match (account, unit) {
        (Some(account), _) if !accounts.contains(&account) => accounts.push(account),
        (None, Some(unit)) if !units.contains(&unit) => units.push(unit),
        _ => {}
      }
    }

    Ok(Some(Owners {
      accounts,
      units,
      platform: self.platform_rows().await?,
    }))
  }
}

// Whether a list may be asked for the platform's own rows alone: `platform=true` beside no other axis, by a
// caller who reaches those rows.
async fn platform_alone(ground: &Ground, acting: Acting, value: &str, beside: bool) -> Result<(), Refused> {
  let bad = |sentence| Err(Refused::new(StatusCode::BAD_REQUEST, sentence));

  if value != "true" {
    return bad("platform is read as true alone");
  }

  if beside {
    return bad("platform stands beside neither ownerAccount nor unit");
  }

  if !acting.with_platform(ground).await? {
    return Err(
      Refused::new(StatusCode::FORBIDDEN, "The platform's own rows are listed for its administrator alone")
        .with_code("forbidden"),
    );
  }

  Ok(())
}

/// The owners a member's aggregate read keeps: the accounts and the units standing under the pairs the data
/// shows that the caller reaches. The predicate is written into a query as whole numbers only, which is why
/// these carry no parameters of their own.
pub struct Owners {
  accounts: Vec<i64>,
  units: Vec<i64>,
  platform: bool,
}

impl Owners {
  /// The rows kept, as SQL over the two owner columns named by `account` and `unit`: one's own account's, or a
  /// unit's the caller heads; the platform's rows, filed under neither, stand for the administrator's call and the
  /// platform's.
  pub fn predicate(&self, account: &str, unit: &str) -> String {
    let accounts = owned(&self.accounts);
    let units = owned(&self.units);
    let platform = match self.platform {
      true => format!(" OR ({account} IS NULL AND {unit} IS NULL)"),
      false => String::new(),
    };

    format!(r#"({account} = ANY({accounts}) OR ({account} IS NULL AND {unit} = ANY({units})){platform})"#)
  }
}

// A list of whole numbers as a SQL array; an empty one is typed, so the comparison still reads.
fn owned(ids: &[i64]) -> String {
  match ids.is_empty() {
    true => "ARRAY[]::bigint[]".to_owned(),
    false => format!("ARRAY[{}]", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")),
  }
}
