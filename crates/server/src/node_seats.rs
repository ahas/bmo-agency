//! The seat of a job's run on a work node (docs/person-nodes.md, 「Who reaches a node」): its tool session record
//! names the shadow this machine keeps of the checkout, and its slot request the checkout on the node. A shadow's
//! name does not tell every two paths apart, so a name two checkouts share tells no seat.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use sea_orm::ConnectionTrait;
use store::{Fault, one};

use crate::job_facts::seat_requests;
use crate::queue::workers::{every_checkout, repository_named_by};
use crate::role_agents::{RoleAgent, named};
use crate::watches::links::{hyphened, node_path};

/// The seat of the job's run a node's shadow at `path` stands for, of the role named where one is. The shadow's
/// name has to tell one checkout at one folder, among every checkout registered on that node and every one a
/// job's standing or unfinished request there names; the seat is then that of the newest active request of them.
/// None for any other path, and where the name tells two or none.
pub async fn seated<C: ConnectionTrait>(
  db: &C,
  role: Option<&str>,
  path: Option<&str>,
) -> Result<Option<RoleAgent>, Fault> {
  let Some((node, shadow)) = path.and_then(shadow_of) else { return Ok(None) };
  let home: Option<String> =
    match one(db, r#"SELECT "home" FROM "node_workplaces" WHERE "node" = $1"#, vec![node.into()]).await? {
      Some(row) => row.try_get("", "home")?,
      None => None,
    };
  let workers = every_checkout(db).await?;
  let repositories: BTreeMap<&str, Option<&str>> = workers
    .iter()
    .filter(|worker| !worker.is_support())
    .map(|worker| (worker.name.as_str(), worker.node.as_deref()))
    .collect();
  let mut checkouts: BTreeSet<(String, String)> = workers
    .iter()
    .filter(|worker| worker.node.as_deref() == Some(node))
    .filter_map(|worker| Some((worker.name.clone(), folder_of(&worker.cwd, home.as_deref(), shadow)?)))
    .collect();
  let mut seat = None;

  for request in seat_requests(db).await? {
    if node_of(&request.checkout, &repositories) != Some(node) {
      continue;
    }

    let Some(folder) = folder_of(&request.path, home.as_deref(), shadow) else { continue };

    if request.active && role.is_none_or(|role| role == request.role) {
      seat = seat.or(request.seat);
    }
    checkouts.insert((request.checkout, folder));
  }

  match seat {
    Some(seat) if checkouts.len() == 1 => named(db, &seat).await,
    _ => Ok(None),
  }
}

// The folder a checkout's path names on its node, its `~` read as `home`, where the shadow's name may stand for
// it: as written or so read, a trailing separator apart.
fn folder_of(path: &str, home: Option<&str>, shadow: &str) -> Option<String> {
  let read = node_path(path, home);
  let kept = |path: &str| hyphened(path).trim_end_matches('-') == shadow.trim_end_matches('-');

  (kept(path) || kept(&read)).then(|| read.trim_end_matches('/').to_owned())
}

// The node and the checkout's hyphened name of a path that ends as a node's shadow here does.
fn shadow_of(path: &str) -> Option<(&str, &str)> {
  let mut parts = Path::new(path).components().rev().map(|part| match part {
    Component::Normal(part) => part.to_str(),
    _ => None,
  });
  let shadow = parts.next()??;
  let kept = parts.next()??;
  let node = parts.next()??;
  let nodes = parts.next()??;

  (kept == "shadow" && nodes == "nodes").then_some((node, shadow))
}

// The node a checkout stands on: the one its name ends with, else its repository's own.
fn node_of<'a>(worker: &'a str, repositories: &BTreeMap<&str, Option<&'a str>>) -> Option<&'a str> {
  let repository = repository_named_by(worker, |name| repositories.contains_key(name))?;
  let beside = worker.strip_prefix(repository)?;

  match beside.split_once('@') {
    Some((_, node)) => Some(node),
    None => *repositories.get(repository)?,
  }
}
