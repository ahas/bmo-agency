//! The seat of a job's run on a work node (docs/person-nodes.md, 「Who reaches a node」): its tool session record names the shadow
//! this machine keeps of the checkout, and its slot request the checkout on the node.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use sea_orm::ConnectionTrait;
use store::{Fault, all};

use crate::queue::workers::repository_named_by;
use crate::role_agents::{RoleAgent, named};
use crate::watches::links::hyphened;

/// The seat of the job's run a node's shadow at `path` stands for, of the role named where one is; none for any
/// other path, and where two checkouts of that node share the shadow's name.
pub async fn seated<C: ConnectionTrait>(
  db: &C,
  role: Option<&str>,
  path: Option<&str>,
) -> Result<Option<RoleAgent>, Fault> {
  let Some((node, shadow)) = path.and_then(shadow_of) else { return Ok(None) };
  let repositories: BTreeMap<String, Option<String>> =
    all(db, r#"SELECT "name", "node" FROM "repositories""#, vec![])
      .await?
      .iter()
      .map(|row| Ok((row.try_get("", "name")?, row.try_get("", "node")?)))
      .collect::<Result<_, Fault>>()?;
  let requests = all(
    db,
    r#"SELECT "held"."seat", "held"."role", "held"."path", "jobs"."worker_name"
       FROM "role_slot_requests" AS "held" JOIN "jobs" ON "held"."owner" = 'job-' || "jobs"."id"
       WHERE "held"."state" = 'active' AND "held"."seat" IS NOT NULL AND "held"."path" IS NOT NULL
       ORDER BY "held"."sequence" DESC"#,
    vec![],
  )
  .await?;
  let mut seats = Vec::new();
  let mut checkouts = BTreeSet::new();

  for request in &requests {
    let held_role: String = request.try_get("", "role")?;
    let worker: String = request.try_get("", "worker_name")?;
    let checkout: String = request.try_get("", "path")?;
    let trimmed = checkout.trim_end_matches('/');

    if role.is_some_and(|role| role != held_role)
      || node_of(&worker, &repositories) != Some(node)
      || (hyphened(&checkout) != shadow && hyphened(trimmed) != shadow)
    {
      continue;
    }

    seats.push(request.try_get::<String>("", "seat")?);
    checkouts.insert(trimmed.to_owned());
  }

  match seats.first() {
    Some(newest) if checkouts.len() == 1 => named(db, newest).await,
    _ => Ok(None),
  }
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
fn node_of<'a>(worker: &'a str, repositories: &'a BTreeMap<String, Option<String>>) -> Option<&'a str> {
  let repository = repository_named_by(worker, |name| repositories.contains_key(name))?;
  let beside = worker.strip_prefix(repository)?;

  match beside.split_once('@') {
    Some((_, node)) => Some(node),
    None => repositories.get(repository)?.as_deref(),
  }
}
