//! A repository renamed as the policy's renames declare (docs/policy.md, 「The renames」; docs/worker-slots.md, 「A
//! renamed repository」): its row and every record naming its checkouts in one write, then its checkouts'
//! workbenches, and then the job service's items still assigned under its earlier name.

// The job service's own body type for a change of one item.
use bmo_job_client::ItemChange;
use policy::agent_renames::{AGENT_RENAMES, RenamedKind};
use sea_orm::{DatabaseConnection, TransactionTrait};
use store::{Fault, run};

use super::checkout_key;
use super::locks::{lock_path, pane_lock_path, try_hold};
use super::{Ground, dev};
use crate::queue::orderer::JobService;
use crate::repositories;

/// The records that name a checkout by its name, by table and column: the assignments and jobs of it, the runs
/// in it with their clocks and logs, and the slot requests keyed by it.
const CHECKOUT_NAMES: [(&str, &str); 6] = [
  ("assignments", "worker_name"),
  ("jobs", "worker_name"),
  ("runs", "agent"),
  ("run_clocks", "agent"),
  ("agent_log", "agent"),
  ("role_slot_requests", "place_key"),
];

/// How a rename stands after one pass.
#[derive(Debug, PartialEq, Eq)]
pub enum Renamed {
  /// The row was renamed now.
  Now,
  /// No row stands under the earlier name: renamed before, or never there.
  Nothing,
  /// A job holds one of its checkouts, so the rename waits for the next pass.
  PutOff,
}

/// Every repository rename the policy declares carried out as far as it can be now: the row where no job holds
/// its checkouts, and the job service's items once the row stands under its new name.
pub async fn rename_all(ground: &Ground) {
  for rename in AGENT_RENAMES.renames.iter().filter(|rename| rename.kind == RenamedKind::Repository) {
    match rename_repository(ground, &rename.from, &rename.to).await {
      Ok(Renamed::Now) => println!("repository {}: renamed to {}", rename.from, rename.to),
      Ok(Renamed::PutOff) => {
        println!("repository {}: a job holds a checkout, renamed on a later pass", rename.from)
      }
      Ok(Renamed::Nothing) => {}
      Err(why) => eprintln!("repository {}: not renamed to {}: {why}", rename.from, rename.to),
    }

    if let Some(service) = JobService::of(ground.vars()) {
      move_items(ground, &service, &rename.from, &rename.to).await;
    }
  }
}

/// One repository's row renamed with every record naming its checkouts, under each checkout's job lock and pane
/// lock taken without waiting, and its checkouts' workbenches moved after; refused where another repository or one
/// of its checkouts already stands under the new name, whatever supervisor shares it.
pub async fn rename_repository(ground: &Ground, from: &str, to: &str) -> Result<Renamed, String> {
  let db = &ground.db;

  if repositories::exactly_named(db, from)
    .await
    .map_err(|fault| fault.to_string())?
    .is_none()
  {
    return Ok(Renamed::Nothing);
  }

  if taken(db, to).await? {
    return Err(format!("a repository or a checkout already stands under {to}"));
  }

  let checkouts: Vec<_> = crate::queue::workers::workers(db)
    .await
    .map_err(|refusal| refusal.detail)?
    .into_iter()
    .filter(|checkout| checkout.repository() == from)
    .collect();
  let held = crate::queue::holds::held_checkouts(db).await.map_err(|refusal| refusal.detail)?;

  if checkouts.iter().any(|checkout| held.contains(&checkout.name)) {
    return Ok(Renamed::PutOff);
  }

  let mut locks = vec![];

  for checkout in checkouts.iter().filter(|checkout| checkout.node.is_none()) {
    let job = try_hold(&lock_path(&ground.roots.data, &checkout.cwd));
    let pane = try_hold(&pane_lock_path(&ground.roots.data, &checkout.name));
    let (Some(job), Some(pane)) = (job, pane) else {
      return Ok(Renamed::PutOff);
    };

    locks.push((job, pane));
  }

  rename_rows(db, from, to).await.map_err(|fault| fault.to_string())?;

  for checkout in &checkouts {
    if let Some(now) = repositories::renamed(from, to, &checkout.name) {
      move_workbench(ground, &checkout.name, &now);
    }
  }

  Ok(Renamed::Now)
}

/// The rows a repository's rename writes, in one transaction: its own row, which its support checkouts follow,
/// its node checkouts and the supervisors working in it, and every record naming one of its checkouts — its base
/// by the repository's name, a support worktree or a node checkout by that name followed by its own mark.
pub async fn rename_rows(db: &DatabaseConnection, from: &str, to: &str) -> Result<(), Fault> {
  // A name takes only `.` among the marks a pattern reads (policy/workers.toml, `name_pattern`).
  let escaped = from.replace('.', "\\.");
  let checkout = format!("^{escaped}(-w[0-9]+|@.+)?$");
  let listed = format!("(^|,){escaped}(,|$)");
  let rest_from = i64::try_from(from.len()).unwrap_or(i64::MAX).saturating_add(1);
  let writing = db.begin().await?;

  run(
    &writing,
    r#"UPDATE "repositories" SET "name" = $2 WHERE "name" = $1"#,
    vec![from.into(), to.into()],
  )
  .await?;
  run(
    &writing,
    r#"UPDATE "repository_node_checkouts" SET "repository" = $2 WHERE "repository" = $1"#,
    vec![from.into(), to.into()],
  )
  .await?;
  run(
    &writing,
    r#"UPDATE "supervisors" SET "repository" = $2 WHERE "repository" = $1"#,
    vec![from.into(), to.into()],
  )
  .await?;

  for (table, column) in CHECKOUT_NAMES {
    run(
      &writing,
      &format!(
        r#"UPDATE "{table}" SET "{column}" = $2 || substr("{column}", $3::integer) WHERE "{column}" ~ $1"#
      ),
      vec![checkout.clone().into(), to.into(), rest_from.into()],
    )
    .await?;
  }

  // The repository's base prompt choice stands under its checkout's key, which names the repository
  // alone, not a support worktree or a node checkout of it.
  run(
    &writing,
    r#"UPDATE "agent_base_prompts" SET "agent" = $2 WHERE "agent" = $1"#,
    vec![checkout_key(from).into(), checkout_key(to).into()],
  )
  .await?;

  run(
    &writing,
    r#"UPDATE "jobs" SET "named_repositories" = regexp_replace("named_repositories", $1, '\1' || $2 || '\2', 'g')
       WHERE "named_repositories" ~ $1"#,
    vec![listed.into(), to.into()],
  )
  .await?;
  writing.commit().await?;

  Ok(())
}

// Whether another repository or one of its checkouts stands under the name: a supervisor's name is another name
// space and takes none of a repository's (docs/agents.md, 「Two axes」).
async fn taken(db: &DatabaseConnection, name: &str) -> Result<bool, String> {
  let taken = crate::queue::workers::taken_names(db).await.map_err(|refusal| refusal.detail)?;

  Ok(taken.iter().any(|held| held == name))
}

// A checkout's workbench moved to its new name, where it stands and nothing stands there yet.
fn move_workbench(ground: &Ground, from: &str, to: &str) {
  let (before, after) = (dev::workbench(ground, from), dev::workbench(ground, to));

  if !before.exists() {
    return;
  }

  if after.exists() {
    return eprintln!(
      "workbench of {to}: {} already stands, {} is left where it is",
      after.display(),
      before.display()
    );
  }

  if let Err(fault) = std::fs::rename(&before, &after) {
    eprintln!("workbench of {to}: not moved from {}: {fault}", before.display());
  }
}

/// Every item the job service holds assigned under a repository's earlier name moved to its new one, in every
/// state, once the row stands under the new name; a leased item keeps the assignee its lease took it with and is
/// moved on a pass after its lease ends (the job service's docs/api.md, 「While leased」).
pub async fn move_items(ground: &Ground, service: &JobService, from: &str, to: &str) {
  let standing =
    async |name: &str| repositories::exactly_named(&ground.db, name).await.ok().flatten().is_some();

  if standing(from).await || !standing(to).await {
    return;
  }

  let items = match service.every_page("/items", &[("assigneeName", from)]).await {
    Ok(items) => items,
    Err(why) => return eprintln!("items of {from}: not read: {why}"),
  };

  for item in items.iter().filter(|item| item["state"] != "leased") {
    let Some(id) = item["id"].as_i64() else { continue };

    let moved = ItemChange {
      assignee_name: Some(Some(to.to_owned())),
      ..Default::default()
    };

    if let Err(why) = service.change_item(id, &moved).await {
      eprintln!("item #{id}: not moved from {from} to {to}: {why}");
    }
  }
}
