//! `bmo-agency node person`: the records of the nodes each account stands on, listed, shown, added, changed and taken
//! away one at a time (docs/person-nodes.md, 「Working an account's records」), as the binding service sets them
//! through the boundary.

use std::path::Path;

use clap::Subcommand;
use sea_orm::DatabaseConnection;

use super::{Answer, VerbError, service};
use crate::peers::node::NodeService;
use crate::person_nodes::{self, Marks, PersonNode};

/// The steps of `node person`, each record keyed by its account and its node, the node by its key.
#[derive(Subcommand, Clone, Debug)]
pub enum PersonNodeVerb {
  /// Every record, or one account's, each marked own, co-owned and default where it is.
  List { account: Option<String> },
  /// One record whole.
  Show { account: String, node: String },
  /// A record the account does not hold yet, each mark off unless named.
  Add {
    account: String,
    node: String,
    /// The node is the account's own machine: it has one, and another account comes onto it only co-owned.
    #[arg(long)]
    own: bool,
    /// The node is co-owned with other accounts, each under a root of its own there.
    #[arg(long, alias = "shared")]
    co_owned: bool,
    /// The node is the account's default node, the one its runs are placed on.
    #[arg(long)]
    default: bool,
  },
  /// The marks named changed on a record that stands, every other mark kept as it stands.
  Set {
    account: String,
    node: String,
    #[arg(long, value_name = "true|false")]
    own: Option<bool>,
    #[arg(long, alias = "shared", value_name = "true|false")]
    co_owned: Option<bool>,
    #[arg(long, value_name = "true|false")]
    default: Option<bool>,
  },
  /// One record taken away, or every record of the account with --all.
  Remove {
    account: String,
    #[arg(required_unless_present = "all")]
    node: Option<String>,
    #[arg(long, conflicts_with = "node")]
    all: bool,
  },
}

/// The step asked on the store at the data root and the node service the deployment names. The verb is the
/// deployment's own call, which a unit's node does not take: whether the account stands in the unit is the chain's
/// to say, so such a designation goes through `PUT /person-nodes/{ownerAccount}` (docs/person-nodes.md, 「An
/// organisation's nodes」).
pub async fn person_node(data_root: &Path, verb: PersonNodeVerb) -> Result<Answer, VerbError> {
  let service = service(data_root).await?;
  let nodes = super::node_service(data_root, &service);

  let mode = tool_call::account_service::Mode::read(data_root);
  let relations = crate::relations::Relations::new(tool_call::account_service::AccountService::read(
    data_root,
    mode,
    |name| std::env::var(name).ok(),
  ));

  person_node_on(&service.db, nodes.as_ref(), &relations, verb).await
}

/// The step asked on the store, the node service and the account service's relations given.
pub async fn person_node_on(
  db: &DatabaseConnection,
  nodes: &dyn NodeService,
  relations: &crate::relations::Relations,
  verb: PersonNodeVerb,
) -> Result<Answer, VerbError> {
  match verb {
    PersonNodeVerb::List { account } => listing(db, account.as_deref()).await,
    PersonNodeVerb::Show { account, node } => {
      let record = standing(db, &account, &node).await?;

      Ok(Answer::from(vec![
        format!("account   {}", record.owner_account),
        format!("node      {}", record.node),
        format!("own       {}", record.own),
        format!("co-owned  {}", record.co_owned),
        format!("default   {}", record.is_default),
        format!("set at    {}", record.set_at),
      ]))
    }
    PersonNodeVerb::Add {
      account,
      node,
      own,
      co_owned,
      default,
    } => {
      if person_nodes::record_of(db, &account, &node).await.map_err(refused)?.is_some() {
        return Err(VerbError::Refused(format!(
          "account {account} already stands on {node}: change its marks with node person set {account} {node}"
        )));
      }

      let added = written(
        db,
        nodes,
        relations,
        &account,
        &node,
        Marks {
          co_owned,
          own,
          default,
        },
      )
      .await?;

      Ok(Answer::from(vec![format!("added {}", line(&added))]))
    }
    PersonNodeVerb::Set {
      account,
      node,
      own,
      co_owned,
      default,
    } => {
      if own.is_none() && co_owned.is_none() && default.is_none() {
        return Err(VerbError::Refused(
          "name a mark to change: --own, --co-owned or --default, each true or false".to_owned(),
        ));
      }

      let Some(record) = person_nodes::record_of(db, &account, &node).await.map_err(refused)? else {
        return Err(VerbError::Refused(format!(
          "account {account} has no record on {node}: add one with node person add {account} {node}"
        )));
      };
      let marks = Marks {
        co_owned: co_owned.unwrap_or(record.co_owned),
        own: own.unwrap_or(record.own),
        default: default.unwrap_or(record.is_default),
      };
      let set = written(db, nodes, relations, &account, &node, marks).await?;

      Ok(Answer::from(vec![format!("set {}", line(&set))]))
    }
    PersonNodeVerb::Remove {
      account,
      node: Some(node),
      ..
    } => {
      if !person_nodes::clear_one(db, &account, &node).await.map_err(refused)? {
        return Err(not_found(&account, &node));
      }

      Ok(Answer::from(vec![format!("account {account}: its record on {node} taken away")]))
    }
    PersonNodeVerb::Remove {
      account,
      node: None,
      ..
    } => {
      if !person_nodes::clear(db, &account).await.map_err(refused)? {
        return Err(VerbError::Refused(format!(
          "account {account} has no node: node person list lists every account's nodes"
        )));
      }

      Ok(Answer::from(vec![format!("account {account}: every record taken away")]))
    }
  }
}

fn refused(refusal: crate::Refusal) -> VerbError {
  VerbError::Refused(refusal.detail)
}

fn not_found(account: &str, node: &str) -> VerbError {
  VerbError::Refused(format!(
    "account {account} has no record on {node}: node person list {account} lists its nodes"
  ))
}

/// A record as one line: its account, its node and the marks it holds.
fn line(record: &PersonNode) -> String {
  let own = if record.own { " (own)" } else { "" };
  let co_owned = if record.co_owned { " (co-owned)" } else { "" };
  let default = if record.is_default { " (default)" } else { "" };

  format!("{:<12} {}{own}{co_owned}{default}", record.owner_account, record.node)
}

async fn listing(db: &DatabaseConnection, account: Option<&str>) -> Result<Answer, VerbError> {
  let every = person_nodes::every(db).await.map_err(refused)?;
  let kept: Vec<String> = every
    .iter()
    .filter(|record| account.is_none_or(|account| record.owner_account == account))
    .map(line)
    .collect();

  if !kept.is_empty() {
    return Ok(Answer::from(kept));
  }

  Ok(Answer::from(vec![match account {
    Some(account) => {
      format!("account {account} has no node record: add one with node person add {account} <node>")
    }
    None => "no account has a node".to_owned(),
  }]))
}

async fn standing(db: &DatabaseConnection, account: &str, node: &str) -> Result<PersonNode, VerbError> {
  person_nodes::record_of(db, account, node)
    .await
    .map_err(refused)?
    .ok_or_else(|| not_found(account, node))
}

/// The record written with the marks given, where the node may be the account's: a node the node service keeps
/// that it reserves for no service, a node no hub link reaches held unmarked unless the relations answer the account
/// `admin` on the platform, no unit's node, and none another account's record holds unless both are co-owned.
async fn written(
  db: &DatabaseConnection,
  nodes: &dyn NodeService,
  relations: &crate::relations::Relations,
  account: &str,
  node: &str,
  marks: Marks,
) -> Result<PersonNode, VerbError> {
  let platform_admin = match account.parse::<i64>() {
    Ok(user) => relations.is_admin(user).await.map_err(|why| VerbError::Refused(why.to_string()))?,
    Err(_) => false,
  };
  let unanswered = |fault: crate::peers::PeerFault| VerbError::Refused(fault.to_string());

  if let Some(why) = person_nodes::refusal(nodes, node, marks, platform_admin).await.map_err(unanswered)? {
    return Err(VerbError::Refused(why));
  }

  if !person_nodes::units_of(db, node).await.map_err(refused)?.is_empty() {
    return Err(VerbError::Refused(format!(
      "{node} is an organisation unit's node: designate an account onto it through PUT /person-nodes, which asks \
       the chain whether the account stands in the unit"
    )));
  }

  person_nodes::set(db, account, node, marks)
    .await
    .map_err(refused)?
    .map_err(|taken| VerbError::Refused(taken.to_string()))
}
