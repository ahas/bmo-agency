//! `bmo-agency node person`: the node each account's runs stand on, listed, set or taken away
//! (docs/person-nodes.md, 「Which node is a person's」), as the binding service sets it through the boundary.

use std::path::Path;

use super::{Answer, VerbError, service};
use crate::person_nodes;

/// Every account's node with no account named; the node named set for the account with the marks given — co-owned
/// with other accounts, its own machine, its default node — or its nodes taken away. The verb is the deployment's
/// own call, which a unit's node does not take: whether the account stands in the unit is the chain's to say, so
/// such a designation goes through `PUT /person-nodes/{ownerAccount}` (docs/person-nodes.md, 「An organisation's
/// nodes」).
pub async fn person_node(
  data_root: &Path,
  account: Option<String>,
  node: Option<String>,
  marks: person_nodes::Marks,
  clear: bool,
) -> Result<Answer, VerbError> {
  let service = service(data_root).await?;
  let db = &service.db;
  let refused = |refusal: crate::Refusal| VerbError::Refused(refusal.detail);

  match (account, node, clear) {
    (None, None, false) => {
      let every = person_nodes::every(db).await.map_err(refused)?;

      if every.is_empty() {
        return Ok(Answer::from(vec!["no account has a node".to_owned()]));
      }

      Ok(Answer::from(
        every
          .iter()
          .map(|one| {
            let co_owned = if one.co_owned { " (co-owned)" } else { "" };
            let own = if one.own { " (own)" } else { "" };
            let default = if one.is_default { " (default)" } else { "" };

            format!("{:<12} {}{own}{co_owned}{default}", one.owner_account, one.node)
          })
          .collect::<Vec<_>>(),
      ))
    }
    (Some(account), None, true) if marks == person_nodes::Marks::default() => {
      if !person_nodes::clear(db, &account).await.map_err(refused)? {
        return Err(VerbError::Refused(format!("account {account} has no node")));
      }

      Ok(Answer::from(vec![format!("account {account}: its runs stand on this machine again")]))
    }
    (Some(account), Some(node), false) => {
      let unanswered = |fault: crate::peers::PeerFault| VerbError::Refused(fault.to_string());

      let nodes = super::node_service(data_root, &service);

      let administrators =
        crate::account_isolation::owners_own(db, &account).await.map_err(refused)?;

      if let Some(why) = person_nodes::refusal(nodes.as_ref(), &node, administrators).await.map_err(unanswered)? {
        return Err(VerbError::Refused(why));
      }

      let units = person_nodes::units_of(db, &node).await.map_err(refused)?;

      if !units.is_empty() {
        return Err(VerbError::Refused(format!(
          "{node} is an organisation unit's node: designate an account onto it through PUT /person-nodes, which asks \
           the chain whether the account stands in the unit"
        )));
      }

      if let Err(taken) = person_nodes::set(db, &account, &node, marks).await.map_err(refused)? {
        return Err(VerbError::Refused(taken.to_string()));
      }

      let alongside = match (marks.own, marks.co_owned) {
        (true, _) => ", its own machine",
        (false, true) => ", co-owned with other accounts",
        (false, false) => "",
      };
      let alongside = if marks.default { format!("{alongside}, its default node") } else { alongside.to_owned() };

      Ok(Answer::from(vec![format!("account {account}: its runs stand on {node}{alongside}")]))
    }
    _ => Err(VerbError::Refused(
      "name an account and a node to set, with --own for the account's own machine, --co-owned to own the node \
       with other accounts and --default for the node its runs are placed on, an account with --clear to take its \
       nodes away, or nothing to list"
        .into(),
    )),
  }
}
