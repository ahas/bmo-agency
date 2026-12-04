//! The checkouts jobs work in, as the repositories hold them (docs/worker-slots.md): each repository's base
//! checkout, the support checkouts its launches have made beside it, and the checkouts it keeps on the work
//! nodes. A checkout is a place, never an agent: it is read off
//! its repository's row and the support checkouts it has recorded.

use sea_orm::{DatabaseConnection, QueryResult};
use serde::Serialize;
use store::{all, one};

use crate::Refusal;
use crate::events::Event;
use crate::repositories::{self, Repository};

/// A repository removed (docs/api.md, 「Events」): a consumer lets go what it lent its checkouts, such as a
/// checkout lease.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerRemoved {
  pub worker: String,
}

impl Event for WorkerRemoved {
  const NAME: &'static str = "repository.deleted";
}

/// One checkout as the queue reads it: its name, the label a screen shows, its path, the repository it is a
/// support worktree or a node checkout of, its slot among the support worktrees and the node it stands on.
#[derive(Clone, Debug)]
pub struct Worker {
  pub name: String,
  pub label: String,
  pub cwd: String,
  pub support_of: Option<String>,
  pub support_slot: Option<i64>,
  /// The work node it stands on, none for this machine.
  pub node: Option<String>,
  /// Whether it is an umbrella's checkout, whose own tree its jobs never write (docs/worker-slots.md, 「An
  /// umbrella repository」).
  pub umbrella: bool,
}

impl Worker {
  /// Whether it is a support worktree or a node checkout rather than a base.
  pub fn is_support(&self) -> bool {
    self.support_of.as_deref().is_some_and(|base| !base.is_empty())
  }

  /// The repository it is a checkout of: its base's for a support worktree or a node checkout, its own name for
  /// a base.
  pub fn repository(&self) -> &str {
    self.support_of.as_deref().filter(|base| !base.is_empty()).unwrap_or(&self.name)
  }

  /// Whether it answers an assignee, the name an assignment or an item gives (docs/api.md, 「assignments and
  /// jobs」).
  pub fn answers_to(&self, assignee: &str) -> bool {
    answers_to(&self.name, self.repository(), assignee)
  }

  /// Whether a job may work in it: a support checkout or a node checkout, or a base on a work node; a base on
  /// this machine stands on main for its repository and takes no job (docs/worker-slots.md, 「The base checkout
  /// and the support checkouts」).
  pub fn takes_jobs(&self) -> bool {
    self.is_support() || self.node.is_some()
  }

  /// Whether it is a repository's checkout on a node rather than a numbered worktree here (docs/work-nodes.md,
  /// 「A checkout on a node」).
  pub fn is_node_checkout(&self) -> bool {
    self.node.is_some() && self.support_slot.is_none()
  }

  /// The checkout whose dev server this one's jobs stand on: an umbrella's support checkout works in the
  /// umbrella's own folder, so its jobs share the umbrella's one server, its workbench and its ports; every other
  /// checkout runs its own (docs/worker-slots.md, 「Dev servers」).
  pub fn dev_checkout(&self) -> &str {
    if self.umbrella && self.is_support() { self.repository() } else { &self.name }
  }

  /// A repository's base checkout.
  pub fn base(repository: &Repository) -> Self {
    Self {
      name: repository.name.clone(),
      label: repository.label.clone().unwrap_or_else(|| repository.name.clone()),
      cwd: repository.path.clone(),
      support_of: None,
      support_slot: None,
      node: repository.node.clone().filter(|node| !node.is_empty()),
      umbrella: repository.umbrella,
    }
  }
}

/// Whether a checkout, by its name and its repository's, answers an assignee: the checkout it names, or, where it
/// names a repository, any checkout of that repository — its base, a support worktree or a node checkout.
/// An assignee naming a name its repository stood under before a rename answers as the name it has now
/// (docs/policy.md, 「The renames」).
pub fn answers_to(checkout: &str, repository: &str, assignee: &str) -> bool {
  let answers = |name: &str| checkout == name || repository == name;

  answers(assignee) || repositories::now_named(assignee).is_some_and(|now| answers(&now))
}

/// The name a caller gave for a checkout or a repository, as the store holds it now: the name itself where a
/// checkout stands under it or is of a repository by it, else the name a declared rename moved it to where that
/// one stands, else the name as given (docs/policy.md, 「The renames」).
pub fn standing_name(checkouts: &[Worker], name: &str) -> String {
  standing_name_by(checkouts, name, repositories::now_named)
}

/// The name a caller gave, as the store holds it now, by the renames `now_named` reads.
pub fn standing_name_by(
  checkouts: &[Worker],
  name: &str,
  now_named: impl Fn(&str) -> Option<String>,
) -> String {
  let stands = |wanted: &str| {
    checkouts
      .iter()
      .any(|checkout| checkout.name == wanted || checkout.repository() == wanted)
  };

  if stands(name) {
    return name.to_owned();
  }

  now_named(name).filter(|now| stands(now)).unwrap_or_else(|| name.to_owned())
}

/// A support worktree's name.
pub fn support_name(base: &str, slot: i64) -> String {
  format!("{base}-w{slot}")
}

/// A support worktree's directory as it stood before each one kept its own folder under the data root: beside the
/// base's checkout. A record holding no folder of its own stands there until its job's end takes it away.
fn support_path(base_cwd: &str, slot: i64) -> String {
  format!("{}-w{slot}", super::paths::resolve(base_cwd).display())
}

/// The folder a support checkout's job tree stands in, inside its workbench (docs/worker-slots.md, 「Names and
/// places」).
pub const JOB_TREE: &str = "tree";

/// Where a support checkout of a base on this machine is made, under the data root's workbench folder of its own
/// name: an empty folder for a base that is no git checkout; for a git checkout, the base's path below `root`,
/// mirrored under the job tree, so the sibling repositories the code reaches by relative paths stand where it looks
/// for them (「Names and places」). A base outside `root` stands at the tree's top.
pub fn job_tree_path(
  data_root: &std::path::Path,
  name: &str,
  base_cwd: &str,
  root: Option<&std::path::Path>,
) -> String {
  let top = data_root.join("workbench").join(name).join(JOB_TREE);
  let base = super::paths::resolve(base_cwd);
  let below = root
    .and_then(|root| base.strip_prefix(root).ok())
    .filter(|below| below.components().next().is_some());

  match below {
    Some(below) => top.join(below),
    None => top,
  }
  .to_string_lossy()
  .into_owned()
}

/// A job tree's top and the real folder it mirrors, read off a support checkout's folder and its base's: the
/// checkout ends in the base's last folders below a folder named the job tree, and the mirrored folder is the
/// base's path less those. None for a checkout that stands in no job tree.
pub fn job_tree_of(cwd: &str, base_cwd: &str) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
  let (cwd, base) = (super::paths::resolve(cwd), super::paths::resolve(base_cwd));
  let at: Vec<_> = cwd.components().collect();
  let of: Vec<_> = base.components().collect();

  (1..at.len().min(of.len())).find_map(|depth| {
    let (top, below) = at.split_at(at.len() - depth);
    let mirrored = &of[..of.len() - depth];

    (top.last()?.as_os_str() == JOB_TREE && below == &of[of.len() - depth..])
      .then(|| (top.iter().collect(), mirrored.iter().collect()))
  })
}

/// What a support worktree is called on a screen.
fn support_label(base_label: &str, slot: i64) -> String {
  format!("{base_label}#{slot}")
}

/// What a repository's checkout on a node is called on a screen.
pub fn node_checkout_label(base_label: &str, node_label: &str) -> String {
  format!("{base_label}@{node_label}")
}

/// A repository's checkout on a node's name.
pub fn node_checkout_name(base: &str, node: &str) -> String {
  format!("{base}@{node}")
}

/// The repository a checkout's name says it belongs to: the repository's own name for its base, the name
/// before `-w<n>` for a support worktree and before `@<node>` for a node checkout, whichever names a
/// repository `held` holds; none for a checkout no repository holds. The name alone settles it, so a
/// checkout the repository no longer stands, such as a support worktree past its present count, still
/// belongs to it.
pub fn repository_named_by(checkout: &str, held: impl Fn(&str) -> bool) -> Option<&str> {
  let support_base = checkout
    .rsplit_once("-w")
    .filter(|(_, slot)| slot.parse::<i64>().is_ok())
    .map(|(base, _)| base);
  let node_base = checkout.split_once('@').map(|(base, _)| base);

  [Some(checkout), support_base, node_base].into_iter().flatten().find(|name| held(name))
}

/// What a repository's support checkout is when it is the one at `slot`: the folder its record keeps, else one
/// beside the base as a record made before the folders moved under the data root has it, or for an umbrella the
/// umbrella's own folder, which none of its jobs writes (docs/worker-slots.md, 「An umbrella repository」).
pub fn support_worker(base: &Worker, slot: i64, path: Option<&str>) -> Worker {
  let cwd = if base.umbrella {
    super::paths::resolve(&base.cwd).display().to_string()
  } else {
    path
      .filter(|path| !path.is_empty())
      .map_or_else(|| support_path(&base.cwd, slot), str::to_owned)
  };

  Worker {
    name: support_name(&base.name, slot),
    label: support_label(&base.label, slot),
    cwd,
    support_of: Some(base.name.clone()),
    support_slot: Some(slot),
    node: base.node.clone(),
    umbrella: base.umbrella,
  }
}

/// The support checkouts every repository's launches have recorded, as their rows read.
const RECORDED: &str =
  r#"SELECT "repository", "slot", "path" FROM "support_checkouts" ORDER BY "repository", "slot""#;

// The slots a repository's support checkouts stand at, each with the folder its record keeps: the ones its
// launches recorded.
fn support_slots(repository: &Repository, recorded: &[QueryResult]) -> Vec<(i64, Option<String>)> {
  recorded
    .iter()
    .filter(|row| row.try_get::<String>("", "repository").is_ok_and(|of| of == repository.name))
    .filter_map(|row| {
      Some((
        row.try_get::<i64>("", "slot").ok()?,
        row.try_get::<Option<String>>("", "path").ok().flatten(),
      ))
    })
    .collect()
}

// A repository's checkouts after its base: its support worktrees by slot, then its node checkouts.
fn supports(
  repository: &Repository,
  base: &Worker,
  recorded: &[QueryResult],
  nodes: &[QueryResult],
) -> Vec<Worker> {
  let mut held: Vec<Worker> = support_slots(repository, recorded)
    .into_iter()
    .map(|(slot, path)| support_worker(base, slot, path.as_deref()))
    .collect();

  for row in nodes {
    let (Ok(repository), Ok(node), Ok(path)) = (
      row.try_get::<String>("", "repository"),
      row.try_get::<String>("", "node"),
      row.try_get::<String>("", "path"),
    ) else {
      continue;
    };

    if repository == base.name {
      held.push(Worker {
        name: node_checkout_name(&base.name, &node),
        label: node_checkout_label(&base.label, &node),
        cwd: path,
        support_of: Some(base.name.clone()),
        support_slot: None,
        node: Some(node),
        umbrella: false,
      });
    }
  }

  held
}

/// Every checkout, each repository's base followed by its support worktrees and node checkouts.
pub async fn workers(db: &DatabaseConnection) -> Result<Vec<Worker>, Refusal> {
  let nodes =
    all(db, r#"SELECT * FROM "repository_node_checkouts" ORDER BY "repository", "node""#, vec![]).await?;
  let recorded = all(db, RECORDED, vec![]).await?;
  let mut workers = vec![];

  for repository in repositories::every(db).await? {
    let base = Worker::base(&repository);
    let beside = supports(&repository, &base, &recorded, &nodes);

    workers.push(base);
    workers.extend(beside);
  }

  Ok(workers)
}

/// Whether a checkout of that name stands.
pub async fn is_worker(db: &DatabaseConnection, name: &str) -> Result<bool, Refusal> {
  Ok(worker_row(db, name).await?.is_some())
}

/// One checkout as it stands, by its name or by a name it stood under before its repository's rename
/// (docs/policy.md, 「The renames」).
pub async fn worker_row(db: &DatabaseConnection, name: &str) -> Result<Option<Worker>, Refusal> {
  let standing = workers(db).await?;
  let named = |wanted: &str| standing.iter().find(|worker| worker.name == wanted).cloned();

  Ok(named(name).or_else(|| repositories::now_named(name).and_then(|now| named(&now))))
}

/// The checkout standing at a path, by name, where a repository's checkout stands there: what a run working at
/// that path is handed the repository's own for (docs/repositories.md, 「What a run in a repository is
/// handed」).
pub async fn checkout_at(db: &DatabaseConnection, path: &str) -> Result<Option<String>, Refusal> {
  let at = super::paths::resolve(path);

  Ok(
    workers(db)
      .await?
      .into_iter()
      .find(|worker| super::paths::resolve(&worker.cwd) == at)
      .map(|worker| worker.name),
  )
}

/// The repository a checkout is of: the base's own name, or the repository a support worktree or a node
/// checkout stands beside.
pub async fn repository_of(db: &DatabaseConnection, checkout: &str) -> Result<Option<Repository>, Refusal> {
  let Some(worker) = worker_row(db, checkout).await? else {
    return Ok(None);
  };
  let base = worker.support_of.unwrap_or(worker.name);

  Ok(repositories::named(db, &base).await?)
}

/// The repository every checkout is of, by the checkout's name: a base's own name, or the repository a support
/// worktree or a node checkout stands beside.
pub async fn repositories_by_checkout(
  db: &DatabaseConnection,
) -> Result<std::collections::HashMap<String, String>, Refusal> {
  Ok(
    workers(db)
      .await?
      .into_iter()
      .map(|worker| {
        let repository = worker.support_of.clone().unwrap_or_else(|| worker.name.clone());

        (worker.name, repository)
      })
      .collect(),
  )
}

/// Every name a repository or one of its checkouts stands under: the names a new repository may not take. A
/// supervisor's name is another name space and takes none of them (docs/agents.md, 「Two axes」).
pub async fn taken_names(db: &DatabaseConnection) -> Result<Vec<String>, Refusal> {
  let mut names: Vec<String> = workers(db).await?.into_iter().map(|worker| worker.name).collect();

  names.sort();
  names.dedup();

  Ok(names)
}

/// The checkouts a repository's settings ask for now, by name: its support worktrees within its count and its
/// node checkouts. The support checkouts follow the row, so nothing is written to settle them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Settled {
  pub added: Vec<String>,
  pub removed: Vec<String>,
}

/// Every checkout's name, read in whatever connection a caller holds, the built-in left out: each repository's
/// base, its support worktrees and its node checkouts.
pub async fn workers_in<C: sea_orm::ConnectionTrait>(db: &C) -> Result<Vec<String>, Refusal> {
  let nodes =
    all(db, r#"SELECT * FROM "repository_node_checkouts" ORDER BY "repository", "node""#, vec![]).await?;
  let rows = all(db, r#"SELECT * FROM "repositories" ORDER BY "name""#, vec![]).await?;
  let recorded = all(db, RECORDED, vec![]).await?;
  let mut names = vec![];

  for row in &rows {
    let repository = Repository::of(row)?;
    let base = Worker::base(&repository);

    names.push(base.name.clone());
    names.extend(supports(&repository, &base, &recorded, &nodes).into_iter().map(|worker| worker.name));
  }

  Ok(names)
}

/// One repository's checkouts, by name: the base under the repository's own name, then its support worktrees
/// by slot, then its node checkouts; nothing for a name no repository row holds.
pub async fn checkouts_of<C: sea_orm::ConnectionTrait>(
  db: &C,
  repository: &str,
) -> Result<Vec<String>, Refusal> {
  let Some(row) =
    one(db, r#"SELECT * FROM "repositories" WHERE "name" = $1"#, vec![repository.into()]).await?
  else {
    return Ok(vec![]);
  };
  let repository = Repository::of(&row)?;
  let base = Worker::base(&repository);
  let recorded = all(db, RECORDED, vec![]).await?;
  let nodes =
    all(db, r#"SELECT * FROM "repository_node_checkouts" ORDER BY "repository", "node""#, vec![]).await?;
  let mut names = vec![base.name.clone()];

  names.extend(supports(&repository, &base, &recorded, &nodes).into_iter().map(|worker| worker.name));

  Ok(names)
}
