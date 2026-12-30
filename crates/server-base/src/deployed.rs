//! What a checkout's testbed declaration and its deployment record say: the repository's name, its deploy root and
//! whether a commit of it is live.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use sea_orm::DatabaseConnection;
use serde::Deserialize;
use serde_json::Value;

/// The testbed declaration at a checkout's root, and the records a deployment keeps under its deploy root (the
/// testbed's docs/deploy.md, 「The places」).
const DECLARATION: &str = "testbed.toml";

const DEPLOYED: &str = "deployed.json";

/// The testbed declaration at a checkout's root, as far as the rest reads it: the repository's name and
/// its deploy root.
#[derive(Deserialize)]
struct Declaration {
  name: Option<String>,
  deploy: Option<Deploy>,
}

#[derive(Deserialize)]
struct Deploy {
  root: Option<String>,
}

/// What the file a declaration was read from stood as: it is read again only where this differs.
#[derive(PartialEq, Eq)]
struct Stand {
  modified: SystemTime,
  length: u64,
  inode: u64,
}

fn stand_of(path: &Path) -> Option<Stand> {
  use std::os::unix::fs::MetadataExt;

  let meta = std::fs::metadata(path).ok()?;

  Some(Stand {
    modified: meta.modified().ok()?,
    length: meta.len(),
    inode: meta.ino(),
  })
}

type Held = HashMap<PathBuf, (Stand, Arc<Declaration>)>;

/// The declaration at `checkout`'s root, parsed again only where its file's modification time, length or inode
/// changed since it was last read; none where the file is absent or does not read. What did not read is never
/// kept: the next call reads the file again.
fn declaration(checkout: &Path) -> Option<Arc<Declaration>> {
  static HELD: OnceLock<Mutex<Held>> = OnceLock::new();

  let path = checkout.join(DECLARATION);
  let held = HELD.get_or_init(Mutex::default);
  let forget = |path: &Path| {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(path);
  };

  let Some(stand) = stand_of(&path) else {
    forget(&path);

    return None;
  };

  if let Some((was, declaration)) = held.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&path)
    && *was == stand
  {
    return Some(declaration.clone());
  }

  let declaration = std::fs::read_to_string(&path)
    .ok()
    .and_then(|text| toml::from_str::<Declaration>(&text).ok())
    .map(Arc::new);
  let Some(declaration) = declaration else {
    forget(&path);

    return None;
  };

  held
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner())
    .insert(path, (stand, declaration.clone()));

  Some(declaration)
}

/// The name the testbed declaration in `checkout` gives its repository.
pub fn declared_name(checkout: &Path) -> Option<String> {
  declaration(checkout)?.name.clone().filter(|name| !name.is_empty())
}

/// The deploy root the testbed declaration in `checkout` names, a leading `~/` read against `home`.
pub fn deploy_root(checkout: &Path, home: &Path) -> Option<PathBuf> {
  let root = declaration(checkout)?.deploy.as_ref()?.root.clone()?;

  Some(root.strip_prefix("~/").map_or_else(|| PathBuf::from(&root), |rest| home.join(rest)))
}

/// The checkouts a repository's commits are read in, by the name it goes by: each base checkout `bases` names
/// with its repository row's name, by the name its testbed declaration gives, else by that row's name.
pub fn checkouts_by_name<'a>(
  bases: impl IntoIterator<Item = (&'a str, &'a Path)>,
) -> BTreeMap<String, PathBuf> {
  bases
    .into_iter()
    .map(|(row, base)| (declared_name(base).unwrap_or_else(|| row.to_owned()), base.to_path_buf()))
    .collect()
}

/// The base checkouts of the repositories on this machine, by the name each goes by; none where the rows do not
/// read.
pub async fn local_checkouts(db: &DatabaseConnection) -> BTreeMap<String, PathBuf> {
  match crate::repositories::every(db).await {
    Ok(rows) => checkouts_by_name(
      rows
        .iter()
        .filter(|row| row.node.is_none())
        .map(|row| (row.name.as_str(), Path::new(&row.path))),
    ),
    Err(why) => {
      eprintln!("the repositories' checkouts: the repositories were not read: {}", why.detail);

      BTreeMap::new()
    }
  }
}

/// The JSON a file holds; none where it does not read.
pub fn read_json(path: &Path) -> Option<Value> {
  serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Whether `commit` is `deployed` or an ancestor of it, as git answers in `checkout`; none where git cannot
/// tell, a commit the checkout does not hold among them.
pub async fn held_by(checkout: &Path, commit: &str, deployed: &str) -> Option<bool> {
  let status = tokio::process::Command::new("git")
    .args(["merge-base", "--is-ancestor", commit, deployed])
    .current_dir(checkout)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .status()
    .await
    .ok()?;

  match status.code() {
    Some(0) => Some(true),
    Some(1) => Some(false),
    _ => None,
  }
}

/// Whether `commit` is live, as the deployment record of the repository in `checkout` reads: the commit that runs
/// is it or, as git answers in `checkout`, holds it; none where the record or git cannot tell.
pub async fn live(checkout: &Path, commit: &str, home: &Path) -> Option<bool> {
  let root = deploy_root(checkout, home)?;
  let deployed = read_json(&root.join(DEPLOYED))?["commit"].as_str()?.to_owned();

  match deployed == commit {
    true => Some(true),
    false => held_by(checkout, commit, &deployed).await,
  }
}
