//! An item's workspace (docs/worker-slots.md, 「An item's workspace」): what its job's branch holds in every
//! repository it stands in, read off git in the base checkouts on this machine — where it is checked out, how far it
//! stands from the remote's main, the files it changes and its diff, and the dev server of the checkout standing on
//! it — and the files two items at work change alike, with those git could not merge; and the item's checkouts
//! cleaned once no job of it is at work.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Stdio;

use bmo_agency_client::{
  WorkspaceBranch as BranchReading, WorkspaceDevServer as DevServer, WorkspaceFile as ChangedFile,
  WorkspaceOverlap as Overlap,
};
use policy::workers::WORKERS;

use super::Ground;
use super::base_mains::main_and_remote;
use super::checkouts::{git_at, main_branch};
use super::loan_branch::{self, job_branch};
use crate::Refusal;

// A repository whose base is a git checkout on this machine.
#[derive(Clone, Debug)]
struct Base {
  name: String,
  path: String,
}

async fn bases(ground: &Ground) -> Result<Vec<Base>, Refusal> {
  Ok(
    crate::repositories::every(&ground.db)
      .await
      .map_err(|fault| Refusal::failed(fault.to_string()))?
      .into_iter()
      .filter(|repository| !repository.umbrella && repository.node.as_deref().is_none_or(str::is_empty))
      .map(|repository| Base {
        path: crate::queue::paths::resolve(&repository.path).to_string_lossy().into_owned(),
        name: repository.name,
      })
      .filter(|base| Path::new(&base.path).join(".git").exists())
      .collect(),
  )
}

// The main a base's branches are read against: the remote's where git here knows it, else the base's own.
fn compared_main(base: &str) -> String {
  let main = main_branch(base);

  if let Some((_, follows)) = main_and_remote(base) {
    let theirs = format!("refs/remotes/{follows}/{main}");

    if git_at(base, &["rev-parse", "--verify", "--quiet", &theirs]).is_ok() {
      return theirs;
    }
  }

  format!("refs/heads/{main}")
}

// The `work/` branches a base holds, by the item each is of.
fn work_branches(base: &str) -> BTreeMap<i64, String> {
  git_at(base, &["for-each-ref", "--format=%(refname:short)", "refs/heads/work/"])
    .unwrap_or_default()
    .lines()
    .filter_map(|branch| Some((branch.strip_prefix("work/")?.parse::<i64>().ok()?, branch.to_owned())))
    .collect()
}

// The folder standing on a branch, where a worktree of the base has it checked out.
fn standing_path(base: &str, branch: &str) -> Option<String> {
  git_at(base, &["for-each-ref", "--format=%(worktreepath)", &format!("refs/heads/{branch}")])
    .ok()
    .filter(|path| !path.is_empty())
}

// The lines `git diff --numstat` prints, read by their tab-separated fields: git's own fixed record, which no
// library reads.
fn numstat(said: &str, open: bool) -> Vec<ChangedFile> {
  said
    .lines()
    .filter_map(|line| {
      let mut fields = line.splitn(3, '\t');
      let (added, removed, path) = (fields.next()?, fields.next()?, fields.next()?);

      Some(ChangedFile {
        path: path.to_owned(),
        added: added.parse().ok(),
        removed: removed.parse().ok(),
        open,
      })
    })
    .collect()
}

// The files a branch changes against `main`: its commits since they parted, and, where `path` stands on it, what
// is open there, tracked or not.
fn changed_files(base: &str, main: &str, branch: &str, path: Option<&str>) -> Vec<ChangedFile> {
  let Ok(parted) = git_at(base, &["merge-base", main, branch]) else {
    return vec![];
  };
  let mut files =
    numstat(&git_at(base, &["diff", "--numstat", &parted, branch]).unwrap_or_default(), false);

  if let Some(path) = path {
    let open = numstat(&git_at(path, &["diff", "--numstat", "HEAD"]).unwrap_or_default(), true);
    let untracked = git_at(path, &["ls-files", "--others", "--exclude-standard"]).unwrap_or_default();

    for file in open.into_iter().chain(untracked.lines().map(|path| ChangedFile {
      path: path.to_owned(),
      added: None,
      removed: None,
      open: true,
    })) {
      match files.iter_mut().find(|known| known.path == file.path) {
        Some(known) => known.open = true,
        None => files.push(file),
      }
    }
  }

  files.sort_by(|one, other| one.path.cmp(&other.path));
  files
}

// The branch's diff against main, whole, with what is open where `path` stands on it.
fn whole_patch(base: &str, main: &str, branch: &str, path: Option<&str>) -> Result<String, String> {
  let parted = git_at(base, &["merge-base", main, branch])?;

  match path {
    Some(path) => git_at(path, &["diff", "--no-color", &parted]),
    None => git_at(base, &["diff", "--no-color", &parted, branch]),
  }
}

// The branch's diff against main, with what is open where `path` stands on it, cut at the policy's bound.
fn patch(base: &str, main: &str, branch: &str, path: Option<&str>) -> (String, bool) {
  let whole = whole_patch(base, main, branch, path).unwrap_or_default();
  let most = WORKERS.workspace_patch_most;

  match whole.char_indices().nth(most) {
    Some((cut, _)) => (whole[..cut].to_owned(), true),
    None => (whole, false),
  }
}

// One branch read whole, the dev server left for the caller.
fn read_branch(base: &Base, branch: &str) -> BranchReading {
  let main = compared_main(&base.path);
  let path = standing_path(&base.path, branch);
  let counts = git_at(&base.path, &["rev-list", "--left-right", "--count", &format!("{main}...{branch}")])
    .unwrap_or_default();
  let mut counts = counts.split_whitespace().map(|count| count.parse::<i64>().unwrap_or(0));
  let (behind, ahead) = (counts.next().unwrap_or(0), counts.next().unwrap_or(0));
  let files = changed_files(&base.path, &main, branch, path.as_deref());
  let (patch, patch_cut) = patch(&base.path, &main, branch, path.as_deref());

  BranchReading {
    repository: base.name.clone(),
    branch: branch.to_owned(),
    checkout: None,
    landed: ahead == 0 && !files.iter().any(|file| file.open),
    path,
    main: main.trim_start_matches("refs/remotes/").trim_start_matches("refs/heads/").to_owned(),
    ahead,
    behind,
    files,
    patch,
    patch_cut,
    dev_server: None,
  }
}

/// Every repository the item's branch stands in, read whole, with the checkout standing on it named and its dev
/// server read.
pub async fn branches(ground: &Ground, item: i64) -> Result<Vec<BranchReading>, Refusal> {
  let branch = job_branch(item);
  let bases = bases(ground).await?;
  let workers = crate::queue::workers::workers(&ground.db).await?;
  let named = branch.clone();
  let mut readings = tokio::task::spawn_blocking(move || {
    bases
      .iter()
      .filter(|base| work_branches(&base.path).values().any(|held| *held == named))
      .map(|base| read_branch(base, &named))
      .collect::<Vec<_>>()
  })
  .await
  .map_err(|why| Refusal::failed(why.to_string()))?;

  for reading in &mut readings {
    let Some(path) = reading.path.as_deref() else { continue };
    let Some(worker) = workers.iter().find(|worker| same_place(&worker.cwd, path)) else {
      continue;
    };

    reading.checkout = Some(worker.name.clone());
    reading.dev_server = dev_server(ground, &worker.name).await;
  }

  Ok(readings)
}

// The dev server a checkout stands on, where its repository names a dev command.
async fn dev_server(ground: &Ground, worker: &str) -> Option<DevServer> {
  let row = super::AgentRow::checkout_named(&ground.db, worker).await.ok()??;

  super::dev::dev_command(ground, &row).await.ok()??;

  let server = super::dev::server_of(ground, worker).await.ok()?;
  let group = crate::verbs::dev_servers::standing_group(ground, &server);
  let addresses = match group {
    Some(group) => tokio::task::spawn_blocking(move || listening(group)).await.unwrap_or_default(),
    None => vec![],
  };
  let log = super::dev::workbench(ground, &server).join(crate::verbs::dev_servers::DEV_SERVER_LOG);

  let log_tail = tail(&log, WORKERS.workspace_log_lines);

  Some(DevServer {
    checkout: server,
    running: group.is_some(),
    addresses,
    log: log.to_string_lossy().into_owned(),
    log_tail,
  })
}

// The last `lines` lines of a log, read from its end so a long log is never read whole.
fn tail(log: &Path, lines: usize) -> Vec<String> {
  use std::io::{Read, Seek, SeekFrom};

  let Ok(mut file) = std::fs::File::open(log) else { return vec![] };
  let length = file.metadata().map(|meta| meta.len()).unwrap_or(0);
  let from = length.saturating_sub(64 * 1024);
  let mut read = Vec::new();

  if file.seek(SeekFrom::Start(from)).is_err() || file.read_to_end(&mut read).is_err() {
    return vec![];
  }

  let text = String::from_utf8_lossy(&read);
  let all: Vec<&str> = text.lines().collect();

  all[all.len().saturating_sub(lines)..].iter().map(|line| (*line).to_owned()).collect()
}

/// The addresses the processes of a group listen on over TCP, as the kernel's socket tables name them, each
/// `http://<host>:<port>` with a wildcard bind read as the loopback.
pub fn listening(group: i32) -> Vec<String> {
  let Ok(processes) = procfs::process::all_processes() else { return vec![] };
  let sockets: BTreeSet<u64> = processes
    .flatten()
    .filter(|process| process.stat().is_ok_and(|stat| stat.pgrp == group))
    .filter_map(|process| process.fd().ok())
    .flat_map(|fds| fds.flatten().collect::<Vec<_>>())
    .filter_map(|fd| match fd.target {
      procfs::process::FDTarget::Socket(inode) => Some(inode),
      _ => None,
    })
    .collect();
  let tables = [procfs::net::tcp(), procfs::net::tcp6()];
  let mut addresses: BTreeSet<String> = BTreeSet::new();

  for entry in tables.into_iter().flatten().flatten() {
    if entry.state != procfs::net::TcpState::Listen || !sockets.contains(&entry.inode) {
      continue;
    }

    let host = match entry.local_address.ip() {
      ip if ip.is_unspecified() => "127.0.0.1".to_owned(),
      std::net::IpAddr::V6(ip) => format!("[{ip}]"),
      ip => ip.to_string(),
    };

    addresses.insert(format!("http://{host}:{}", entry.local_address.port()));
  }

  addresses.into_iter().collect()
}

// Whether two paths name one directory, however each is spelled.
pub(crate) fn same_place(one: &str, other: &str) -> bool {
  match (std::fs::canonicalize(one), std::fs::canonicalize(other)) {
    (Ok(one), Ok(other)) => one == other,
    _ => one == other,
  }
}

// The files git cannot merge on their own between two branches: `git merge-tree --write-tree` answers 1 with the
// tree and then the conflicted paths, one to a line.
fn clash(base: &str, one: &str, other: &str) -> Vec<String> {
  let done = std::process::Command::new("git")
    .args(["-C", base, "merge-tree", "--write-tree", "--name-only", "--no-messages", one, other])
    .stdin(Stdio::null())
    .output();

  match done {
    Ok(done) if done.status.code() == Some(1) => String::from_utf8_lossy(&done.stdout)
      .lines()
      .skip(1)
      .filter(|line| !line.is_empty())
      .map(str::to_owned)
      .collect(),
    _ => vec![],
  }
}

/// The files the items at work change alike, by repository and pair of items, each pair once.
pub async fn overlaps(ground: &Ground) -> Result<Vec<Overlap>, Refusal> {
  let at_work: BTreeSet<i64> = crate::queue::holds::jobs_at_work(&ground.db)
    .await?
    .into_iter()
    .map(|(_, item, _)| item)
    .collect();

  if at_work.len() < 2 {
    return Ok(vec![]);
  }

  let bases = bases(ground).await?;

  tokio::task::spawn_blocking(move || {
    let mut found = vec![];

    for base in &bases {
      let main = compared_main(&base.path);
      let branches: Vec<(i64, String, BTreeSet<String>)> = work_branches(&base.path)
        .into_iter()
        .filter(|(item, _)| at_work.contains(item))
        .map(|(item, branch)| {
          let path = standing_path(&base.path, &branch);
          let files = changed_files(&base.path, &main, &branch, path.as_deref());

          (item, branch, files.into_iter().map(|file| file.path).collect::<BTreeSet<String>>())
        })
        .filter(|(_, _, files)| !files.is_empty())
        .collect();

      for (at, (item, branch, files)) in branches.iter().enumerate() {
        for (other, other_branch, other_files) in &branches[at + 1..] {
          let shared: Vec<String> = files.intersection(other_files).cloned().collect();

          if shared.is_empty() {
            continue;
          }

          found.push(Overlap {
            repository: base.name.clone(),
            items: vec![*item, *other],
            files: shared,
            clash: clash(&base.path, branch, other_branch),
          });
        }
      }
    }

    found
  })
  .await
  .map_err(|why| Refusal::failed(why.to_string()))
}

/// The item's checkouts cleaned once no job of it is at work (docs/worker-slots.md, 「An item's workspace」): in
/// each support checkout standing on its branch that nothing holds, the dev server it stands on taken down, what
/// the item's ended runs left running there taken down, and the checkout cleared as an ended job's is — what is
/// open parked on the branch, the checkout detached and the branch deleted where main holds it — then taken away as
/// an idle one is; a landed branch no checkout stands on deleted. Answers what it did, one line each.
pub async fn clean(ground: &Ground, item: i64) -> Result<Vec<String>, Refusal> {
  let branch = job_branch(item);
  let mut lines = vec![];

  for reading in branches(ground, item).await? {
    let base = bases(ground)
      .await?
      .into_iter()
      .find(|base| base.name == reading.repository)
      .map(|base| base.path)
      .unwrap_or_default();

    let Some(path) = reading.path.clone() else {
      let (base_at, held) = (base.clone(), branch.clone());
      let main = tokio::task::spawn_blocking(move || {
        let main = main_branch(&base_at);

        loan_branch::drop_if_landed(&base_at, &base_at, &main, &held);
        main
      })
      .await
      .map_err(|why| Refusal::failed(why.to_string()))?;

      lines.push(format!(
        "{}: {branch} stands in no checkout; deleted where {main} holds it",
        reading.repository
      ));
      continue;
    };

    let Some(worker) = reading.checkout.clone() else {
      lines.push(format!("{}: {path} is no checkout agency holds, left as it stands", reading.repository));
      continue;
    };

    if !crate::queue::holds::is_free(&ground.db, &worker).await? {
      lines.push(format!("{}: {worker} is held, left as it stands", reading.repository));
      continue;
    }

    if let Some(server) = &reading.dev_server {
      crate::verbs::dev_servers::take_down(ground, &server.checkout).await;
      lines.push(format!("{}: the dev server of {} taken down", reading.repository, server.checkout));
    }

    if ground.roots.own_data_root() {
      lines.extend(crate::run_groups::sweep(&ground.roots.data, Some(Path::new(&path))).await);
    }

    let row = crate::queue::workers::worker_row(&ground.db, &worker).await?;

    if !row.as_ref().is_some_and(|row| row.is_support() && !row.umbrella) {
      lines.push(format!("{}: {worker} is a base checkout, left on {branch}", reading.repository));
      continue;
    }

    let (at, base_at) = (path.clone(), base.clone());
    let cleared = tokio::task::spawn_blocking(move || loan_branch::clear(&at, &base_at, item))
      .await
      .map_err(|why| Refusal::failed(why.to_string()))?;

    match cleared {
      Ok(()) => lines.push(format!(
        "{}: {worker} cleared, its work kept on {branch} where main lacks it",
        reading.repository
      )),
      Err(why) => {
        lines.push(format!("{}: {worker} could not be cleared: {why}", reading.repository));
        continue;
      }
    }

    match super::idle_supports::take_away_now(ground, &worker).await {
      Ok(true) => lines.push(format!("{}: {worker}'s worktree taken away", reading.repository)),
      Ok(false) => {
        lines.push(format!("{}: {worker}'s worktree stays, held or holding open work", reading.repository))
      }
      Err(why) => lines.push(format!("{}: {worker}'s worktree stays: {why}", reading.repository)),
    }
  }

  Ok(lines)
}

// The setting a pair's overlap was told under, holding the files it was told with.
const OVERLAP_TOLD_PREFIX: &str = "workspace-overlap-told:";

/// Started once a job's send has ended: each overlap between items at work told to the orderer of the later item,
/// once for each set of files the pair shares. Only on agency's own data root and with a receiver to tell.
pub fn after_send(ground: &std::sync::Arc<Ground>) {
  if !ground.roots.own_data_root() || crate::outbox::Receiver::of(ground.vars()).is_none() {
    return;
  }

  let ground = ground.clone();

  tokio::spawn(async move {
    if let Err(why) = tell_overlaps(&ground).await {
      eprintln!("agency: the workspaces' overlaps were not told: {why}");
    }
  });
}

/// Each overlap between items at work that git cannot merge cleanly, told once for each set of files the pair shares
/// and clashes on, to the orderer of the later item. An overlap that merges cleanly is told to no one.
pub async fn tell_overlaps(ground: &Ground) -> Result<(), String> {
  use policy::job_notices::JOB_NOTICES;

  let db = &ground.db;
  let vars = ground.vars();

  for overlap in overlaps(ground).await.map_err(|why| why.detail)? {
    let [item, other] = overlap.items[..] else { continue };
    let key = format!("{OVERLAP_TOLD_PREFIX}{}:{item}:{other}", overlap.repository);
    let files = overlap.files.join(", ");

    if overlap.clash.is_empty() {
      crate::queue::settings::forget(db, &key).await.map_err(|why| why.detail)?;
      continue;
    }

    let told = format!("{files}|{}", overlap.clash.join(", "));

    if crate::queue::settings::get(db, &key).await.map_err(|why| why.detail)?.as_deref()
      == Some(told.as_str())
    {
      continue;
    }

    let clash = policy::fill_marks(&JOB_NOTICES.overlap_clash, &[("files", &overlap.clash.join(", "))]);
    let order = policy::fill_marks(
      &JOB_NOTICES.overlap_order,
      &[
        ("item", &item.to_string()),
        ("other", &other.to_string()),
        ("repository", &overlap.repository),
        ("files", &files),
        ("clash", &clash),
      ],
    );
    let orderer =
      crate::queue::orderer::orderer_of_job(vars, &serde_json::json!({ "itemId": other })).await;
    let notice = crate::outbox::instruction(
      &format!("workspace-overlap-{item}"),
      other,
      &orderer,
      format!("Job#{item} and Job#{other} change the same files"),
      order,
    );

    crate::outbox::owe(db, vars, crate::outbox::Notice::instruction(notice, crate::outbox::Keep::Once))
      .await
      .map_err(|why| why.to_string())?;
    crate::queue::settings::set(db, &key, &told).await.map_err(|why| why.detail)?;
    println!(
      "workspace: items #{item} and #{other} change the same files in {}, owed to the orderer",
      overlap.repository
    );
  }

  Ok(())
}

/// The change the item's branch holds in one repository, read whole.
#[derive(Clone, Debug)]
pub struct BranchChange {
  pub repository: String,
  /// The checkout standing on the branch, where one of the workers does.
  pub checkout: Option<String>,
  pub diff: String,
}

/// The item's branch in every repository it stands in, each with its diff read whole and never cut. A repository
/// whose branches, merge-base or diff cannot be read is an error naming it.
pub async fn changes(ground: &Ground, item: i64) -> Result<Vec<BranchChange>, Refusal> {
  let read = read_branches(ground, item, |base, main, branch, path| {
    whole_patch(&base.path, main, branch, path)
      .map_err(|why| format!("{}: the diff of {branch} against {main} could not be read: {why}", base.name))
  })
  .await?;

  Ok(
    read
      .into_iter()
      .map(|(repository, checkout, diff)| BranchChange {
        repository,
        checkout,
        diff,
      })
      .collect(),
  )
}

/// What the item's branch changed in one repository since the commit a judgement was made on.
#[derive(Clone, Debug)]
pub struct BranchSince {
  pub repository: String,
  /// The checkout standing on the branch, where one of the workers does.
  pub checkout: Option<String>,
  /// The change since the judged commit, none where that commit cannot be read in the repository.
  pub since: Option<SinceDiff>,
}

#[derive(Clone, Debug)]
pub struct SinceDiff {
  /// The diff: what the branch changed since the judged commit, what main brought in left out; of a repository the
  /// judgement did not name, the whole diff against main.
  pub diff: String,
  /// The repository had no judged commit, so `diff` is the whole change.
  pub fresh: bool,
  /// The files the rebase could not carry the judged change onto cleanly; `diff` holds each of them whole against
  /// main, with no conflict marker.
  pub conflicted: Vec<String>,
}

/// The item's branch in every repository it stands in, each with what it changed since the commit `judged` names
/// for it, by the name the repository's testbed declaration gives, else by its row's name. What main brought in
/// since is left out, so a rebase shows only the work's own change; a file the judged change cannot be carried onto
/// the new main in is given whole. A repository `judged` does not name is given whole and marked fresh, and one
/// whose judged commit cannot be read has no `since`. A repository whose branches cannot be listed is an error.
pub async fn changes_since(
  ground: &Ground,
  item: i64,
  judged: &BTreeMap<String, String>,
) -> Result<Vec<BranchSince>, Refusal> {
  let judged = judged.clone();
  let read = read_branches(ground, item, move |base, main, branch, path| {
    let name = crate::deployed::declared_name(Path::new(&base.path)).unwrap_or_else(|| base.name.clone());

    match judged.get(&name) {
      None => whole_patch(&base.path, main, branch, path)
        .map(|diff| {
          Some(SinceDiff {
            diff,
            fresh: true,
            conflicted: Vec::new(),
          })
        })
        .map_err(|why| {
          format!("{}: the diff of {branch} against {main} could not be read: {why}", base.name)
        }),
      Some(commit) => Ok(since_patch(&base.path, main, branch, path, commit)),
    }
  })
  .await?;

  Ok(
    read
      .into_iter()
      .map(|(repository, checkout, since)| BranchSince {
        repository,
        checkout,
        since,
      })
      .collect(),
  )
}

// The change on `branch` since `judged`, with what main brought in left out: the judged change carried onto the
// merge-base `branch` stands on now, and the branch read against that. None where git cannot read it.
fn since_patch(
  base: &str,
  main: &str,
  branch: &str,
  path: Option<&str>,
  judged: &str,
) -> Option<SinceDiff> {
  git_at(base, &["rev-parse", "--verify", "--quiet", &format!("{judged}^{{commit}}")]).ok()?;

  let parted = git_at(base, &["merge-base", main, branch]).ok()?;
  let before = git_at(base, &["merge-base", main, judged]).ok()?;
  let carried = std::process::Command::new("git")
    .arg("-C")
    .arg(base)
    .args(["merge-tree", "--write-tree", "--name-only", "--no-messages", "-z"])
    .arg(format!("--merge-base={before}"))
    .args([parted.as_str(), judged])
    .stdin(Stdio::null())
    .output()
    .ok()?;

  // Exit 1 is a conflict, not a failure: the tree is still written and the conflicted files follow it.
  if !matches!(carried.status.code(), Some(0 | 1)) {
    return None;
  }

  let mut fields = carried
    .stdout
    .split(|byte| *byte == 0)
    .map(|field| String::from_utf8_lossy(field).into_owned());
  let tree = fields.next().filter(|tree| !tree.is_empty())?;
  let conflicted: BTreeSet<String> = fields.filter(|file| !file.is_empty()).collect();
  let mut against = vec!["diff".to_owned(), "--no-color".to_owned(), tree];
  let mut whole = vec!["diff".to_owned(), "--no-color".to_owned(), parted];

  if path.is_none() {
    against.push(branch.to_owned());
    whole.push(branch.to_owned());
  }

  against.push("--".to_owned());
  whole.push("--".to_owned());

  if !conflicted.is_empty() {
    against.push(".".to_owned());
  }

  for file in &conflicted {
    against.push(format!(":(exclude,literal){file}"));
    whole.push(format!(":(literal){file}"));
  }

  let cwd = path.unwrap_or(base);
  let run = |args: &[String]| git_at(cwd, &args.iter().map(String::as_str).collect::<Vec<_>>());
  let mut diff = run(&against).ok()?;

  if !conflicted.is_empty() {
    let rest = run(&whole).ok()?;

    if !diff.is_empty() && !rest.is_empty() {
      diff.push('\n');
    }

    diff.push_str(&rest);
  }

  Some(SinceDiff {
    diff,
    fresh: false,
    conflicted: conflicted.into_iter().collect(),
  })
}

// The item's branch in every repository it stands in, each read by `read` with the base, the main it is compared
// against, the branch and the checkout standing on it, and the worker standing on that checkout.
async fn read_branches<T, F>(
  ground: &Ground,
  item: i64,
  read: F,
) -> Result<Vec<(String, Option<String>, T)>, Refusal>
where
  T: Send + 'static,
  F: Fn(&Base, &str, &str, Option<&str>) -> Result<T, String> + Send + 'static,
{
  let branch = job_branch(item);
  let bases = bases(ground).await?;
  let workers = crate::queue::workers::workers(&ground.db).await?;
  let named = branch.clone();
  let read = tokio::task::spawn_blocking(move || {
    let mut reads = Vec::new();

    for base in bases {
      let held = git_at(&base.path, &["for-each-ref", "--format=%(refname:short)", "refs/heads/work/"])
        .map_err(|why| format!("{}: its branches could not be listed: {why}", base.name))?;

      if !held.lines().any(|name| name == named) {
        continue;
      }

      let path = standing_path(&base.path, &named);
      let main = compared_main(&base.path);
      let read = read(&base, &main, &named, path.as_deref())?;

      reads.push((base.name, path, read));
    }

    Ok::<_, String>(reads)
  })
  .await
  .map_err(|why| Refusal::failed(why.to_string()))?
  .map_err(Refusal::failed)?;

  Ok(
    read
      .into_iter()
      .map(|(repository, path, read)| {
        let checkout = path.as_deref().and_then(|path| {
          workers
            .iter()
            .find(|worker| same_place(&worker.cwd, path))
            .map(|worker| worker.name.clone())
        });

        (repository, checkout, read)
      })
      .collect(),
  )
}
