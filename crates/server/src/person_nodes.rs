//! An account's node (docs/person-nodes.md, 「Which node is a person's」): the records agency keeps of the nodes an
//! account stands on, one a node, set by the service that binds the account to its machine, else the account's
//! isolation node on this machine (docs/account-isolation.md), the newest record placing its runs; the supervisors
//! and role runs placed there by it; the wait of a
//! run of it while the node's link is not heard, placed again by the present record on every ask, told, stopped and
//! bounded; several accounts
//! sharing one node, each under a root of its own (「Several accounts on one node」); and who reaches a node (「Who
//! reaches a node」).

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use policy::person_nodes::PERSON_NODES;
use policy::resident_run::RESIDENT_RUN;
use sea_orm::{ConnectionTrait, DatabaseConnection};
use serde::Serialize;
use store::{all, one, run};

use crate::Refusal;
use crate::peers::PeerFault;
use crate::peers::machines::{Machines, NodeKind};

/// One account's node as its record holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonNode {
  pub owner_account: String,
  pub node: String,
  /// Whether the node is co-owned with other accounts for the account, which lets other accounts' co-owned records
  /// name it too and gives the account a root of its own there.
  pub co_owned: bool,
  /// Whether this is the account's own machine, the node it is bound to, which takes another account only co-owned
  /// on its owner's call.
  pub own: bool,
  /// Whether this is the account's default node, the one its runs are placed on; one an account at most.
  #[serde(rename = "default")]
  pub is_default: bool,
  /// When it was set, in epoch milliseconds.
  pub set_at: i64,
}

fn of_row(row: &sea_orm::QueryResult) -> Result<PersonNode, sea_orm::DbErr> {
  Ok(PersonNode {
    owner_account: row.try_get("", "owner_account")?,
    node: row.try_get("", "node")?,
    co_owned: row.try_get("", "co_owned")?,
    own: row.try_get("", "own")?,
    is_default: row.try_get("", "is_default")?,
    set_at: row.try_get("", "set_at")?,
  })
}

/// The folder under a node's workplace root the roots of the accounts sharing the node stand in.
const ACCOUNTS_DIR: &str = "accounts";

/// The workplace root of an account sharing a node, as the node reads it, under the node's own root.
pub fn account_root(node_root: &str, account: &str) -> String {
  format!("{node_root}/{ACCOUNTS_DIR}/{account}")
}

/// The folder an account sharing a node keeps its supervisors' homes in, under the node's workplace root.
pub fn account_home_folder(account: &str) -> String {
  format!("{ACCOUNTS_DIR}/{account}/supervisor-homes")
}

/// Every account's node, by account.
pub async fn every(db: &DatabaseConnection) -> Result<Vec<PersonNode>, Refusal> {
  let rows = all(db, r#"SELECT * FROM "person_nodes" ORDER BY "owner_account", "node""#, vec![]).await?;

  Ok(rows.iter().map(of_row).collect::<Result<_, _>>()?)
}

/// The record of an account on a node, where one stands.
pub async fn record_of<C: ConnectionTrait>(
  db: &C,
  account: &str,
  node: &str,
) -> Result<Option<PersonNode>, Refusal> {
  let row = one(
    db,
    r#"SELECT * FROM "person_nodes" WHERE "owner_account" = $1 AND "node" = $2"#,
    vec![account.into(), node.into()],
  )
  .await?;

  Ok(row.as_ref().map(of_row).transpose()?)
}

/// The node an account's runs stand on: its isolation node on this machine, whatever nodes its records name, since a
/// person's PC is a resource its programs reach through the hub and holds no session; every account is placed so
/// alike (docs/account-isolation.md, 「The scope」).
pub async fn node_of<C: ConnectionTrait>(_db: &C, account: &str) -> Result<Option<String>, Refusal> {
  Ok(placed_for(Some(account)))
}

/// The PC an account's records name, a resource its programs reach and where its personal tools and its local AIs
/// stand: its default node, else its own node, else the newest of the nodes its records name; none where they name
/// none (docs/person-nodes.md, 「A person's PC」).
pub async fn pc_of<C: ConnectionTrait>(db: &C, account: &str) -> Result<Option<String>, Refusal> {
  let row = one(
    db,
    r#"SELECT "node" FROM "person_nodes"
       WHERE "owner_account" = $1 ORDER BY "is_default" DESC, "own" DESC, "set_at" DESC, "node" LIMIT 1"#,
    vec![account.into()],
  )
  .await?;

  Ok(row.map(|row| row.try_get::<String>("", "node")).transpose()?)
}

/// The node a supervisor's program stands on: the one its account's runs stand on, none for a supervisor of no
/// account, for one serving the platform and for a name that is no supervisor's.
pub async fn supervisor_node<C: ConnectionTrait>(
  db: &C,
  supervisor: &str,
) -> Result<Option<String>, Refusal> {
  Ok(crate::supervisors::named(db, supervisor).await?.and_then(|row| {
    supervisor_placed(row.owner_account.map(|account| account.to_string()).as_deref(), row.serves_platform)
  }))
}

/// The node a supervisor of `account` stands on: this machine for one serving the platform, by that role and
/// whichever account it is filed under, since the platform's operators reach the deployment there
/// (docs/supervisors.md, 「Serving the platform」); its account's node for any other.
pub fn supervisor_placed(account: Option<&str>, serves_platform: bool) -> Option<String> {
  if serves_platform {
    return None;
  }

  placed_for(account)
}

/// The node the runs of an account stand on, whatever node its records or its agent's home name: its isolation
/// node on this machine for every account alike, since a person's PC is a resource and holds
/// no session (docs/account-isolation.md, 「The scope」); none for no account, whose runs are the deployment's own.
pub fn placed_for(account: Option<&str>) -> Option<String> {
  account.map(crate::account_isolation::node_name)
}

/// Why a record cannot name a node: another account's record names it, and the two are not both co-owned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
  pub node: String,
  /// The account whose record names the node.
  pub by: String,
}

impl std::fmt::Display for Taken {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(
      out,
      "{} is account {}'s node; accounts own a node together only where each one's record is co-owned: mark both \
       co-owned, or choose another node",
      self.node, self.by
    )
  }
}

/// The marks a record is set with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
  pub co_owned: bool,
  pub own: bool,
  pub default: bool,
}

impl Marks {
  /// Whether the marks name the node the account's PC: `own` names the account's own machine and `default`
  /// marks the PC its programs reach first.
  pub fn names_pc(self) -> bool {
    self.own || self.default
  }
}

/// One node of an account set, beside the ones its other records name: `own` marks it the account's own
/// machine, which the account has one of; any other record is a designation, the account onto a node it may
/// co-own with others; `default` marks the node its runs are placed on, clearing the mark on its others. Why it
/// cannot be: the node is another account's own machine and this record claims it as its own too, or another
/// account's record names it and the two are not both co-owned.
pub async fn set(
  db: &DatabaseConnection,
  account: &str,
  node: &str,
  marks: Marks,
) -> Result<Result<PersonNode, Taken>, Refusal> {
  let Marks {
    co_owned,
    own,
    default,
  } = marks;
  let taken = one(
    db,
    r#"SELECT "owner_account" FROM "person_nodes"
       WHERE "node" = $1 AND "owner_account" <> $2 AND (($4 AND "own") OR NOT ($3 AND "co_owned"))
       ORDER BY "own" DESC, "owner_account" LIMIT 1"#,
    vec![node.into(), account.into(), co_owned.into(), own.into()],
  )
  .await?;

  if let Some(row) = taken {
    return Ok(Err(Taken {
      node: node.to_owned(),
      by: row.try_get("", "owner_account")?,
    }));
  }

  let at = crate::now_ms();

  if own {
    run(
      db,
      r#"DELETE FROM "person_nodes" WHERE "owner_account" = $1 AND "own" AND "node" <> $2"#,
      vec![account.into(), node.into()],
    )
    .await?;
  }

  if default {
    run(
      db,
      r#"UPDATE "person_nodes" SET "is_default" = false
         WHERE "owner_account" = $1 AND "is_default" AND "node" <> $2"#,
      vec![account.into(), node.into()],
    )
    .await?;
  }

  run(
    db,
    r#"INSERT INTO "person_nodes" ("owner_account", "node", "co_owned", "own", "is_default", "set_at")
       VALUES ($1, $2, $3, $4, $5, $6)
       ON CONFLICT ("owner_account", "node") DO UPDATE SET "co_owned" = $3, "own" = $4, "is_default" = $5, "set_at" = $6"#,
    vec![account.into(), node.into(), co_owned.into(), own.into(), default.into(), at.into()],
  )
  .await?;

  Ok(Ok(PersonNode {
    owner_account: account.to_owned(),
    node: node.to_owned(),
    co_owned,
    own,
    is_default: default,
    set_at: at,
  }))
}

/// Whether an account's record names `node` co-owned, which gives the account a root of its own there.
pub async fn co_owns<C: ConnectionTrait>(db: &C, account: &str, node: &str) -> Result<bool, Refusal> {
  let row = one(
    db,
    r#"SELECT 1 AS "one" FROM "person_nodes" WHERE "owner_account" = $1 AND "node" = $2 AND "co_owned""#,
    vec![account.into(), node.into()],
  )
  .await?;

  Ok(row.is_some())
}

/// Each supervisor of an account whose record names `node` co-owned, with that account, by name: the supervisors whose
/// folders stand under their account's root on the node.
pub async fn sharing_supervisors<C: ConnectionTrait>(
  db: &C,
  node: &str,
) -> Result<Vec<(String, String)>, Refusal> {
  let rows = all(
    db,
    r#"SELECT s."name", p."owner_account" FROM "supervisors" s
       JOIN "person_nodes" p ON p."owner_account" = s."owner_account"::text
       WHERE p."node" = $1 AND p."co_owned"
       ORDER BY s."name""#,
    vec![node.into()],
  )
  .await?;

  Ok(
    rows
      .iter()
      .map(|row| Ok((row.try_get("", "name")?, row.try_get("", "owner_account")?)))
      .collect::<Result<_, sea_orm::DbErr>>()?,
  )
}

/// An account's node taken away, every record of it; whether it had one.
pub async fn clear(db: &DatabaseConnection, account: &str) -> Result<bool, Refusal> {
  Ok(run(db, r#"DELETE FROM "person_nodes" WHERE "owner_account" = $1"#, vec![account.into()]).await? > 0)
}

/// One node taken from an account, the rest of its records standing; whether that pair stood.
pub async fn clear_one(db: &DatabaseConnection, account: &str, node: &str) -> Result<bool, Refusal> {
  Ok(
    run(
      db,
      r#"DELETE FROM "person_nodes" WHERE "owner_account" = $1 AND "node" = $2"#,
      vec![account.into(), node.into()],
    )
    .await?
      > 0,
  )
}

/// Why a node cannot stand in an account's record with the marks given, or none where it can. The node service
/// keeps the node; a node it reserves for a service is a platform administrator's account's alone to hold, since a
/// person holding one would turn a platform machine into an owned node; and a node no hub link reaches is no PC,
/// so a record naming one carries neither `own` nor `default` unless the account is an administrator's, whose own
/// machine this one may be. `administrator` is whether the relations answer the account `admin` on the platform.
pub async fn refusal(
  nodes: &dyn Machines,
  node: &str,
  marks: Marks,
  administrator: bool,
) -> Result<Option<String>, PeerFault> {
  let kept = nodes.node_reads().await?.into_iter().find(|read| read.name == node);

  Ok(match kept {
    None => Some(format!(
      "{node} is no node the node service keeps: name one the console's node screen lists, or join the machine to the \
       hub first"
    )),
    // A platform administrator's account holds a node reserved for a service, which no other account may, and marks
    // this machine's entry as its own. A PC is reached through its hub link; a node reached over SSH alone lends
    // its account reach by itself.
    Some(read) if !administrator => match read.role {
      Some(role) => Some(format!(
        "{node} is reserved for {role}, so it is no account's own machine: name another node; only a \
           platform administrator frees a reserved node"
      )),
      None if read.kind != NodeKind::Hub && marks.names_pc() => Some(format!(
        "{node} is no hub node, so it is no PC of the account: a record naming it carries neither `own` nor \
           `default`; name a hub node the console's node screen lists for that mark, or hold {node} unmarked"
      )),
      None => None,
    },
    Some(_) => None,
  })
}

/// The nodes `account` reaches, in the node service's own order: every node the account's records name, and
/// where `administrator` the platform's shared nodes besides, a node no account's record and no unit's names.
/// A node the list no longer keeps is left out. This is the whole reach rule of `docs/person-nodes.md`,
/// 「Who reaches a node」, read at once by a service above that lists machines for a person.
pub async fn reached(
  db: &DatabaseConnection,
  nodes: &dyn Machines,
  account: &str,
  administrator: bool,
) -> Result<Vec<String>, Refusal> {
  let records = names(
    all(
      db,
      r#"SELECT "node" FROM "person_nodes" WHERE "owner_account" = $1"#,
      vec![account.into()],
    )
    .await?,
  )?;
  let named = names(all(db, r#"SELECT DISTINCT "node" FROM "person_nodes""#, vec![]).await?)?;
  let held = names(all(db, r#"SELECT DISTINCT "node" FROM "unit_nodes""#, vec![]).await?)?;

  Ok(
    nodes
      .node_reads()
      .await?
      .into_iter()
      .filter(|read| {
        records.contains(&read.name)
          || (administrator && !named.contains(&read.name) && !held.contains(&read.name))
      })
      .map(|read| read.name)
      .collect(),
  )
}

/// The `node` column of each row, as one set.
fn names(rows: Vec<sea_orm::QueryResult>) -> Result<BTreeSet<String>, Refusal> {
  rows
    .iter()
    .map(|row| row.try_get("", "node").map_err(Refusal::from))
    .collect::<Result<BTreeSet<String>, _>>()
}

/// The node each supervisor stands on, by name: its owner account's isolation node, none for a supervisor of a unit
/// and for one serving the platform.
pub async fn supervisors_placed(db: &DatabaseConnection) -> Result<Vec<(String, Option<String>)>, Refusal> {
  let rows = all(
    db,
    r#"SELECT "name", "owner_account"::text AS "account", "serves_platform" FROM "supervisors" ORDER BY "name""#,
    vec![],
  )
  .await?;
  let mut placed = Vec::new();

  for row in &rows {
    let account: Option<String> = row.try_get("", "account")?;
    let serves_platform = row.try_get::<i64>("", "serves_platform")? != 0;

    placed.push((row.try_get("", "name")?, supervisor_placed(account.as_deref(), serves_platform)));
  }

  Ok(placed)
}

/// Every account a supervisor serving no platform or a role agent belongs to, each once: the accounts whose runs
/// may be placed on their isolation node.
pub async fn accounts_placed(db: &DatabaseConnection) -> Result<Vec<String>, Refusal> {
  let rows = all(
    db,
    r#"SELECT "owner_account"::text AS "account" FROM "supervisors"
         WHERE "owner_account" IS NOT NULL AND "serves_platform" = 0
       UNION SELECT "owner_account"::text AS "account" FROM "role_agents" WHERE "owner_account" IS NOT NULL
       ORDER BY "account""#,
    vec![],
  )
  .await?;

  Ok(rows.iter().map(|row| row.try_get("", "account")).collect::<Result<_, _>>()?)
}

/// Where a role run stands and for whom: its account, and that account's node.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunPlaced {
  pub account: Option<String>,
  pub node: Option<String>,
}

/// The account a role run is of, read off the seat its slot holds at the folder it works in, and the node that
/// account's record places it on; neither for a run of no account.
pub async fn run_placed<C: ConnectionTrait>(
  db: &C,
  role: Option<&str>,
  cwd: &str,
) -> Result<RunPlaced, Refusal> {
  let seat = crate::role_agents::seated_at(db, role, Some(cwd)).await?;
  placed_of(db, seat.and_then(|seat| seat.owner_account)).await
}

/// The account a run `supervisor` asks on no seat is of, the one its row names, and that account's node; neither
/// for a name no supervisor is held under or one of no account.
pub async fn asker_placed<C: ConnectionTrait>(db: &C, supervisor: &str) -> Result<RunPlaced, Refusal> {
  let row = crate::supervisors::named(db, supervisor).await?;

  placed_of(db, row.and_then(|row| row.owner_account)).await
}

async fn placed_of<C: ConnectionTrait>(db: &C, owner: Option<i64>) -> Result<RunPlaced, Refusal> {
  let Some(account) = owner.map(|owner| owner.to_string()) else {
    return Ok(RunPlaced::default());
  };
  let node = node_of(db, &account).await?;

  Ok(RunPlaced {
    account: Some(account),
    node,
  })
}

/// The accounts whose record names `node`, and the account an isolation node is named for, by account; none for a
/// node that is no person's.
pub async fn owners_of<C: ConnectionTrait>(db: &C, node: &str) -> Result<Vec<String>, Refusal> {
  let rows = all(
    db,
    r#"SELECT "owner_account" FROM "person_nodes" WHERE "node" = $1 ORDER BY "owner_account""#,
    vec![node.into()],
  )
  .await?;
  let mut owners: Vec<String> =
    rows.iter().map(|row| row.try_get("", "owner_account")).collect::<Result<_, _>>()?;

  if let Some(isolation) = crate::account_isolation::Isolation::of_node(node)
    && !owners.contains(&isolation.account)
  {
    owners.push(isolation.account);
    owners.sort();
  }

  Ok(owners)
}

/// The account `node` belongs to as a machine, as `machine_owner_of` judges it among the node's owners; none where
/// it is no account's or that account is not a number.
pub async fn machine_owner<C: ConnectionTrait>(db: &C, node: &str) -> Result<Option<i64>, Refusal> {
  let owners = owners_of(db, node).await?;

  Ok(machine_owner_of(db, node, &owners).await?.and_then(|account| account.parse().ok()))
}

/// The account `node` belongs to as a machine, among its `owners`: the one whose record marks it its own machine,
/// else the one owner where a single account owns it; none otherwise.
async fn machine_owner_of<C: ConnectionTrait>(
  db: &C,
  node: &str,
  owners: &[String],
) -> Result<Option<String>, Refusal> {
  let own = one(
    db,
    r#"SELECT "owner_account" FROM "person_nodes" WHERE "node" = $1 AND "own" ORDER BY "owner_account" LIMIT 1"#,
    vec![node.into()],
  )
  .await?;

  if let Some(row) = own {
    return Ok(Some(row.try_get("", "owner_account")?));
  }

  Ok(match owners {
    [only] => Some(only.clone()),
    _ => None,
  })
}

/// A caller as its tool session's record names it: the record's holder, and the role and the folder its labels
/// hold, where they hold them.
#[derive(Clone, Copy, Debug)]
pub struct Caller<'a> {
  pub agent: &'a str,
  pub role: Option<&'a str>,
  pub checkout: Option<&'a str>,
}

/// What a caller acts as: the account it acts for, none for the deployment's own, whether it holds the
/// administrator's grant, which a supervisor of an account the relations answer `admin` on the platform alone does,
/// and the organisation unit its agent row is filed under where that row names no account, whose secret space such a
/// caller is handed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActingFor {
  pub account: Option<String>,
  pub administrator: bool,
  pub unit: Option<i64>,
  /// Whether the caller is a supervisor serving the platform (docs/supervisors.md, 「Serving the platform」).
  pub platform: bool,
}

impl ActingFor {
  /// The administrator's grants a tool session's record for this caller holds: the policy's for an
  /// administrator's supervisor, none for any other.
  pub fn grants(&self) -> Vec<String> {
    if self.administrator {
      policy::person_nodes::PERSON_NODES.administrator_grants.clone()
    } else {
      Vec::new()
    }
  }

  /// The capabilities that operate the platform a tool session's record for this caller holds: the policy's and the
  /// placed tools' for an administrator's supervisor, none for any other.
  pub fn capabilities(&self, lines: &crate::lines::plugged::Lines) -> Vec<String> {
    if self.administrator {
      let mut held = policy::person_nodes::PERSON_NODES.administrator_capabilities.clone();

      held.extend(lines.administrator_capabilities());
      held
    } else {
      Vec::new()
    }
  }

  /// The tool host's namespaces a tool session's record for this caller names beside its line's: the policy's for
  /// an administrator's supervisor, none for any other.
  pub fn namespaces(&self) -> Vec<String> {
    if self.administrator {
      policy::person_nodes::PERSON_NODES.administrator_namespaces.clone()
    } else {
      Vec::new()
    }
  }
}

/// What a caller acts as. Its account is the supervisor's it is, else the role agent's
/// of its name, else the seat's its run holds at its role and folder, each by its `ownerAccount`. It holds the
/// administrator's grant where it is a supervisor of an account `relations` answer `admin` on the platform; a caller
/// asking no relations, which reads the account alone, and a check unanswered hold none. A thrown-away session's
/// place is read as its session's agent.
pub async fn acting_for<C: ConnectionTrait>(
  db: &C,
  data_root: &Path,
  caller: Caller<'_>,
  relations: Option<&crate::relations::Relations>,
) -> Result<ActingFor, Refusal> {
  let agent =
    crate::apart_places::session_agent(data_root, caller.agent).unwrap_or_else(|| caller.agent.to_owned());

  if let Some(supervisor) = crate::supervisors::named(db, &agent).await? {
    let account = supervisor.owner_account.map(|account| account.to_string());
    let administrator = match (supervisor.owner_account, relations) {
      (Some(user), Some(relations)) => relations.is_admin(user).await.unwrap_or_else(|why| {
        eprintln!(
          "{agent}: whether account {user} stands as a platform administrator went unanswered: {why}"
        );
        false
      }),
      _ => false,
    };

    return Ok(ActingFor {
      administrator,
      account,
      unit: None,
      platform: supervisor.serves_platform,
    });
  }

  let seat = match crate::role_agents::named(db, &agent).await? {
    Some(seat) => Some(seat),
    None if caller.role.is_none() && caller.checkout.is_none() => None,
    None => crate::role_agents::seated_at(db, caller.role, caller.checkout).await?,
  };
  let account = seat.as_ref().and_then(|seat| seat.owner_account).map(|account| account.to_string());
  let unit = seat
    .as_ref()
    .filter(|seat| seat.owner_account.is_none())
    .and_then(|seat| seat.owner_unit);

  Ok(ActingFor {
    account,
    administrator: false,
    unit,
    platform: false,
  })
}

/// Whether a caller reaches a node (docs/api.md, 「person-nodes」).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Access {
  pub node: String,
  pub owners: Vec<String>,
  /// The account the machine belongs to, which answers for what is changed on it: the one whose record marks the
  /// node its own machine, else the one owner where a single account owns it; none on a node several accounts
  /// co-own with none of them marking it its own, and on a node no account owns.
  pub machine_owner: Option<String>,
  /// Whether the node is shared: no account's record and no unit's names it, so it is the platform's own.
  pub shared: bool,
  /// The units holding the node, by id.
  pub units: Vec<i64>,
  pub agent: String,
  /// The account the caller acts for; none for the deployment's own.
  pub account: Option<String>,
  /// Whether it holds the administrator's grant, which a supervisor of an account the relations answer `admin` on
  /// the platform holds: where it is true, `account` names that account.
  pub administrator: bool,
  pub reaches: bool,
  /// The node path of the workplace root of the caller's account, where its record names the node co-owned and the
  /// node's workplace is set up; the node tool runs the caller's command inside it.
  pub root: Option<String>,
}

/// Whether `caller` reaches `node` (docs/person-nodes.md, 「Who reaches a node」): where its account owns the node,
/// or where it holds the administrator's grant and the node is shared. The grant stands on an account: it is
/// answered true only of a caller standing under an account the relations answer `admin` on the platform, which
/// `acting_for` then answers as the caller's `account`, so the grant names no account beside the read's own. It
/// reaches no other owned node: an administrator holds nothing on a node by being one.
pub async fn access<C: ConnectionTrait>(
  db: &C,
  data_root: &Path,
  node: &str,
  caller: Caller<'_>,
  relations: &crate::relations::Relations,
) -> Result<Access, Refusal> {
  let owners = owners_of(db, node).await?;
  let machine_owner = machine_owner_of(db, node, &owners).await?;
  let units = units_of(db, node).await?;
  let shared = owners.is_empty() && units.is_empty();
  let ActingFor {
    account,
    administrator,
    ..
  } = acting_for(db, data_root, caller, Some(relations)).await?;
  let owns = |account: &str| owners.iter().any(|owner| owner == account);
  let reaches = account.as_deref().is_some_and(owns) || administrator && shared;
  let root = match &account {
    Some(account) if co_owns(db, account, node).await? => crate::watches::links::node_root(db, node)
      .await?
      .map(|node_root| account_root(&node_root, account)),
    _ => None,
  };

  Ok(Access {
    node: node.to_owned(),
    owners,
    machine_owner,
    shared,
    units,
    agent: caller.agent.to_owned(),
    account,
    administrator,
    reaches,
    root,
  })
}

/// One unit's node as its record holds it (docs/person-nodes.md, 「An organisation's nodes」).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitNode {
  pub unit: i64,
  pub node: String,
  /// When it was given, in epoch milliseconds.
  pub set_at: i64,
}

/// Every unit's nodes, by unit and node.
pub async fn unit_nodes<C: ConnectionTrait>(db: &C) -> Result<Vec<UnitNode>, Refusal> {
  let rows = all(db, r#"SELECT * FROM "unit_nodes" ORDER BY "unit", "node""#, vec![]).await?;

  Ok(
    rows
      .iter()
      .map(|row| {
        Ok(UnitNode {
          unit: row.try_get("", "unit")?,
          node: row.try_get("", "node")?,
          set_at: row.try_get("", "set_at")?,
        })
      })
      .collect::<Result<_, sea_orm::DbErr>>()?,
  )
}

/// The units holding `node`, by id.
pub async fn units_of<C: ConnectionTrait>(db: &C, node: &str) -> Result<Vec<i64>, Refusal> {
  let rows = all(
    db,
    r#"SELECT "unit" FROM "unit_nodes" WHERE "node" = $1 ORDER BY "unit""#,
    vec![node.into()],
  )
  .await?;

  Ok(rows.iter().map(|row| row.try_get("", "unit")).collect::<Result<_, _>>()?)
}

/// A node given to a unit, beside the ones it holds; the account whose own machine it is where it is one.
pub async fn give_unit(
  db: &DatabaseConnection,
  unit: i64,
  node: &str,
) -> Result<Result<UnitNode, Taken>, Refusal> {
  let own = one(
    db,
    r#"SELECT "owner_account" FROM "person_nodes" WHERE "node" = $1 AND "own" ORDER BY "owner_account" LIMIT 1"#,
    vec![node.into()],
  )
  .await?;

  if let Some(row) = own {
    return Ok(Err(Taken {
      node: node.to_owned(),
      by: row.try_get("", "owner_account")?,
    }));
  }

  let at = crate::now_ms();

  run(
    db,
    r#"INSERT INTO "unit_nodes" ("unit", "node", "set_at") VALUES ($1, $2, $3)
       ON CONFLICT ("unit", "node") DO UPDATE SET "set_at" = $3"#,
    vec![unit.into(), node.into(), at.into()],
  )
  .await?;

  Ok(Ok(UnitNode {
    unit,
    node: node.to_owned(),
    set_at: at,
  }))
}

/// A node taken from a unit; whether the pair stood. The designations onto it stand.
pub async fn take_unit(db: &DatabaseConnection, unit: i64, node: &str) -> Result<bool, Refusal> {
  Ok(
    run(
      db,
      r#"DELETE FROM "unit_nodes" WHERE "unit" = $1 AND "node" = $2"#,
      vec![unit.into(), node.into()],
    )
    .await?
      > 0,
  )
}

/// The accounts whose record names `node`, each with whether it is that account's own machine.
pub async fn records_on<C: ConnectionTrait>(db: &C, node: &str) -> Result<Vec<(String, bool)>, Refusal> {
  let rows = all(
    db,
    r#"SELECT "owner_account", "own" FROM "person_nodes" WHERE "node" = $1 ORDER BY "owner_account""#,
    vec![node.into()],
  )
  .await?;

  Ok(
    rows
      .iter()
      .map(|row| Ok((row.try_get("", "owner_account")?, row.try_get("", "own")?)))
      .collect::<Result<_, sea_orm::DbErr>>()?,
  )
}

/// Who sets a record or gives a unit a node: the deployment's own call, or a person, an administrator among them
/// judged as the person they are, with whether the relations answer them `admin` on the platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setter {
  Deployment,
  Person { person: i64, administrator: bool },
}

impl Setter {
  /// Whether the call is the platform's: the deployment's own or a platform administrator's.
  pub fn platform(self) -> bool {
    matches!(
      self,
      Self::Deployment
        | Self::Person {
          administrator: true,
          ..
        }
    )
  }

  pub fn person(self) -> Option<i64> {
    match self {
      Self::Deployment => None,
      Self::Person { person, .. } => Some(person),
    }
  }
}

/// What holds a node: the units holding it, and the accounts whose record names it, each with whether it is that
/// account's own machine.
#[derive(Clone, Copy, Debug)]
pub struct Held<'a> {
  pub node: &'a str,
  pub units: &'a [i64],
  pub records: &'a [(String, bool)],
}

/// Why a record cannot be set on the call made (docs/person-nodes.md, 「An organisation's nodes」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetRefused {
  /// A unit's node, and the account stands in none of its units.
  NotInUnit {
    node: String,
    units: Vec<i64>,
    account: String,
  },
  /// A unit's node, and the person setting it heads none of its units.
  NotHead {
    node: String,
    units: Vec<i64>,
    person: i64,
  },
  /// Another account's own machine, and the call is not its owner's.
  OwnMachine { node: String, owner: String },
  /// A shared node, and the call is not the platform's.
  Shared { node: String },
  /// A node accounts own, and the person setting it is none of them.
  NotOwner {
    node: String,
    owners: Vec<String>,
    person: i64,
  },
}

fn units_named(units: &[i64]) -> String {
  units.iter().map(i64::to_string).collect::<Vec<_>>().join(", unit ")
}

impl std::fmt::Display for SetRefused {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::NotInUnit {
        node,
        units,
        account,
      } => write!(
        out,
        "{node} is held by unit {}, and account {account} stands in none of them: an organisation's node takes \
         its own people alone",
        units_named(units)
      ),
      Self::NotHead {
        node,
        units,
        person,
      } => write!(
        out,
        "{node} is held by unit {}: only a head of that unit designates anyone onto it, and person {person} heads \
         none of them",
        units_named(units)
      ),
      Self::OwnMachine { node, owner } => {
        write!(
          out,
          "{node} is account {owner}'s own machine: only its owner names another account onto it"
        )
      }
      Self::Shared { node } => write!(
        out,
        "{node} is a shared node, the platform's: only a platform administrator designates its first owner"
      ),
      Self::NotOwner {
        node,
        owners,
        person,
      } => write!(
        out,
        "{node} is owned by account {}: only one of its owners names another account onto it, and person \
         {person} is none of them",
        owners.join(", account ")
      ),
    }
  }
}

/// Whether `setter` may set `account`'s record on the node `held` describes: a unit's node takes the unit's own
/// people, those `standing` in a holding unit, on the deployment's own call or that of a person who `heads` a
/// holding unit; any other node with owners takes another account on the deployment's own call or an owner's, a
/// person's own machine on its own owner's alone, so an account comes onto it only on an owner's call, its own
/// call changing a record it already holds; a node no
/// record names takes its first owner on the platform's call. The administrator is judged as the person it is
/// wherever the node has an owner or a unit, so it designates no one onto a node it does not own.
pub fn may_set(
  setter: Setter,
  account: &str,
  held: &Held<'_>,
  standing: &[i64],
  heads: bool,
) -> Result<(), SetRefused> {
  let node = held.node.to_owned();

  if !held.units.is_empty() {
    if !held.units.iter().any(|unit| standing.contains(unit)) {
      return Err(SetRefused::NotInUnit {
        node,
        units: held.units.to_vec(),
        account: account.to_owned(),
      });
    }

    return match setter.person() {
      Some(person) if !heads => Err(SetRefused::NotHead {
        node,
        units: held.units.to_vec(),
        person,
      }),
      _ => Ok(()),
    };
  }

  let person = setter.person().map(|person| person.to_string());
  let own = held.records.iter().find(|(owner, own)| *own && owner != account);

  if let Some((owner, _)) = own {
    return if person.as_deref() == Some(owner.as_str()) {
      Ok(())
    } else {
      Err(SetRefused::OwnMachine {
        node,
        owner: owner.clone(),
      })
    };
  }

  if held.records.is_empty() {
    return if setter.platform() { Ok(()) } else { Err(SetRefused::Shared { node }) };
  }

  match (setter, person) {
    (Setter::Deployment, _) => Ok(()),
    (_, Some(person)) if held.records.iter().any(|(owner, _)| *owner == person) => Ok(()),
    (Setter::Person { person, .. }, _) => Err(SetRefused::NotOwner {
      node,
      owners: held.records.iter().map(|(owner, _)| owner.clone()).collect(),
      person,
    }),
  }
}

/// Whether `setter` may take `account`'s record on the node `held` describes away: the deployment's own call; the
/// account's own; the owner of the node's own machine; a head of a unit holding it, the administrator judged as the
/// person it is. Every one of an account's records taken at once is the deployment's or the account's own call.
pub fn may_clear(
  setter: Setter,
  account: &str,
  held: Option<&Held<'_>>,
  heads: bool,
) -> Result<(), SetRefused> {
  let Some(person) = setter.person() else { return Ok(()) };

  if person.to_string() == account {
    return Ok(());
  }

  let Some(held) = held else {
    return Err(SetRefused::NotOwner {
      node: String::new(),
      owners: vec![account.to_owned()],
      person,
    });
  };

  if !held.units.is_empty() {
    return if heads {
      Ok(())
    } else {
      Err(SetRefused::NotHead {
        node: held.node.to_owned(),
        units: held.units.to_vec(),
        person,
      })
    };
  }

  match held.records.iter().find(|(_, own)| *own) {
    Some((owner, _)) if *owner == person.to_string() => Ok(()),
    Some((owner, _)) => Err(SetRefused::OwnMachine {
      node: held.node.to_owned(),
      owner: owner.clone(),
    }),
    None => Err(SetRefused::NotOwner {
      node: held.node.to_owned(),
      owners: vec![account.to_owned()],
      person,
    }),
  }
}

/// Why an agent cannot make `node` its home, given the node's owners, or none where it can (docs/role-agents.md,
/// 「What an agent is」): an agent runs on an owned node alone, one its account is among the owners of, and an agent
/// of no account, the deployment's own, on one owned by an account the relations answer `admin` on the platform,
/// `platform_owner`, where the caller found one; a shared node takes none.
pub fn home_refused(
  node: &str,
  owners: &[String],
  account: Option<&str>,
  platform_owner: Option<&str>,
) -> Option<String> {
  if owners.is_empty() {
    return Some(format!(
      "{node} is a shared node, owned by no account: an agent runs only on a node its account owns, so designate \
       the agent's account onto {node} as an owner first, name a node it owns, or leave homeNode null for this \
       machine"
    ));
  }

  let standing = account.or(platform_owner);

  if standing.is_some_and(|account| owners.iter().any(|owner| owner == account)) {
    return None;
  }

  let whose = match account {
    Some(account) => format!("account {account}"),
    None => "the deployment, which stands on the nodes of a platform administrator's account,".to_owned(),
  };

  Some(format!(
    "{node} belongs to account {}; an agent of {whose} cannot stand there, whoever writes it: name a node it \
     owns, or designate its account onto {node} as an owner",
    owners.join(", account ")
  ))
}

/// Where a run stands as the store says now: on a node, or on this machine where the node is none; or nowhere,
/// since the agent it was carried for no longer stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
  On(Option<String>),
  Gone,
}

/// What a run's wait for its node came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Waited {
  /// It goes on, on the node named, or on this machine where none is.
  On(Option<String>),
  /// The agent it was carried for no longer stands.
  Gone,
  /// A stop standing over its run ended the wait.
  Stopped,
  /// It waited past its bound: why, naming the node and how long its link went unheard.
  Overdue(String),
}

/// What a run's wait for its node asks and tells as it goes (docs/person-nodes.md, 「Which node is a person's」).
pub trait NodeWait {
  /// Whether the node's link was heard from lately.
  fn heard(&self, node: &str) -> bool;
  /// The run's placement as the present records give it.
  fn present(&mut self) -> impl Future<Output = Result<Placement, Refusal>> + Send;
  /// Whether a stop stands over the run.
  fn stopped(&mut self) -> impl Future<Output = bool> + Send;
  /// The wait told: the node it waits on now and the moment it began waiting, or none once it waits no more.
  fn told(&mut self, waiting: Option<(&str, i64)>) -> impl Future<Output = ()> + Send;
}

// How long a link went unheard, as its reason says it.
fn spoken(waited: Duration) -> String {
  match waited.as_secs() {
    seconds if seconds >= 60 && seconds % 60 == 0 => format!("{} minutes", seconds / 60),
    seconds => format!("{seconds} seconds"),
  }
}

/// Why a send ends once its node's link went unheard for the while named.
pub fn unheard_past(node: &str, waited: Duration) -> String {
  format!("{node}'s link was not heard for {}, so the send ends without starting", spoken(waited))
}

/// How long a send standing in a place waits for its node: a live talk's the talk's own bound, any other's the
/// policy's.
pub fn wait_bound_of(place: &str) -> Duration {
  match crate::supervisor_run::own_rooms::talk_place_room(place) {
    Some(_) => Duration::from_millis(RESIDENT_RUN.live_take_bound_ms),
    None => Duration::from_secs(PERSON_NODES.wait_bound_seconds),
  }
}

/// Waits while the node a run stands on is not heard from, asking again every `every`, and reads the run's
/// placement afresh before each ask (docs/person-nodes.md, 「Which node is a person's」): a node heard from goes on
/// at once, a placement naming another node, or none, is followed, an agent gone ends the wait, a stop standing
/// over the run ends it, and so does a wait past `bound`. A placement that cannot be read leaves the node as it
/// was. The wait is told as it begins and as it moves to another node, and told cleared once it ends.
pub async fn until_placed(
  run: &str,
  mut node: Option<String>,
  wait: &mut impl NodeWait,
  every: Duration,
  bound: Duration,
) -> Waited {
  let began = tokio::time::Instant::now();
  let since = crate::now_ms();
  let mut waited_on: Option<String> = None;

  let came = loop {
    let Some(unheard) = node.as_deref().filter(|node| !wait.heard(node)).map(str::to_owned) else {
      if waited_on.is_some() {
        println!("{run}: {} is heard, so it goes on", node.as_deref().unwrap_or("this machine"));
      }

      break Waited::On(node);
    };

    if waited_on.as_deref() != Some(unheard.as_str()) {
      println!("{run}: waits for {unheard}, whose link is not heard");
      wait.told(Some((&unheard, since))).await;
      waited_on = Some(unheard.clone());
    }

    let waited = began.elapsed();

    if waited >= bound {
      let why = unheard_past(&unheard, bound);

      println!("{run}: {why}");
      break Waited::Overdue(why);
    }

    tokio::time::sleep(every.min(bound - waited)).await;

    if wait.stopped().await {
      println!("{run}: a stop stands over it, so it waits for {unheard} no more");
      break Waited::Stopped;
    }

    match wait.present().await {
      Ok(Placement::Gone) => {
        println!("{run}: the agent it was carried for no longer stands, so it waits no more");
        break Waited::Gone;
      }
      Ok(Placement::On(now)) => {
        if now != node {
          println!(
            "{run}: placed again on {} by the present record",
            now.as_deref().unwrap_or("this machine")
          );
        }

        node = now;
      }
      Err(why) => eprintln!("{run}: where it stands could not be read again: {}", why.detail),
    }
  };

  if waited_on.is_some() {
    wait.told(None).await;
  }

  came
}
