//! What the `work/` branches of one base really clash on (docs/worker-slots.md, 「An item's workspace」), read off
//! git alone: each branch's own files and its clash with main, and for each pair what git cannot merge. A branch
//! is read placed on main, merged onto it as a commit standing on it, and a branch stacked on another's work is
//! read from that work on.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::{Command, Stdio};

use super::checkouts::git_with;

// The name, address and date of the commit a placed branch is made, so that one tree on one main is one commit.
const PLACED_BY: [(&str, &str); 6] = [
  ("GIT_AUTHOR_NAME", "workspace"),
  ("GIT_AUTHOR_EMAIL", "workspace@localhost"),
  ("GIT_AUTHOR_DATE", "@0 +0000"),
  ("GIT_COMMITTER_NAME", "workspace"),
  ("GIT_COMMITTER_EMAIL", "workspace@localhost"),
  ("GIT_COMMITTER_DATE", "@0 +0000"),
];

/// One item's branch as read against main.
#[derive(Clone, Debug)]
pub struct Branch {
  head: String,
  placed: String,
  /// The files the branch itself changes, those open in its checkout among them.
  pub own: BTreeSet<String>,
  /// The item whose branch this one is stacked on.
  pub lower: Option<i64>,
  /// The files it clashes with main on, those the work below it already clashes on left out.
  pub main_clash: BTreeSet<String>,
  // Every file it clashes with main on, and the files it holds only from the work below it.
  unmergeable: BTreeSet<String>,
  below: BTreeSet<String>,
}

/// Two items whose own files meet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
  pub items: [i64; 2],
  /// The files both change, those either clashes with main on left out.
  pub files: Vec<String>,
  /// The files git cannot merge between the two.
  pub clash: Vec<String>,
  /// The files they would clash on that either already clashes with main on.
  pub masked: Vec<String>,
}

struct Git<'a> {
  base: &'a str,
  main: String,
  placed: RefCell<HashMap<String, (String, BTreeSet<String>)>>,
}

// What a git command answered, where it exited 0 or 1: the codes a question is answered with.
fn ask(cwd: &str, args: &[&str]) -> Result<(bool, String), String> {
  let done = Command::new("git")
    .arg("-C")
    .arg(cwd)
    .args(args)
    .stdin(Stdio::null())
    .output()
    .map_err(|why| format!("git: {why}"))?;

  match done.status.code() {
    Some(code @ (0 | 1)) => Ok((code == 0, String::from_utf8_lossy(&done.stdout).into_owned())),
    _ => Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&done.stderr).trim())),
  }
}

fn read(cwd: &str, args: &[&str]) -> Result<String, String> {
  match ask(cwd, args)? {
    (true, said) => Ok(said),
    (false, _) => Err(format!("git {} failed", args.join(" "))),
  }
}

// The paths of a `-z` listing.
fn paths(said: &str) -> impl Iterator<Item = String> + '_ {
  said.split('\0').filter(|path| !path.is_empty()).map(str::to_owned)
}

impl<'a> Git<'a> {
  fn new(base: &'a str, main: &str) -> Result<Self, String> {
    let main = read(base, &["rev-parse", "--verify", &format!("{main}^{{commit}}")])?.trim().to_owned();

    Ok(Self {
      base,
      main,
      placed: RefCell::default(),
    })
  }

  fn landed(&self, commit: &str) -> Result<bool, String> {
    Ok(ask(self.base, &["merge-base", "--is-ancestor", commit, &self.main])?.0)
  }

  // The tree two commits merge to and the files that would not merge.
  fn merge(
    &self,
    one: &str,
    other: &str,
    from: Option<&str>,
  ) -> Result<(String, BTreeSet<String>), String> {
    let from = from.map(|from| format!("--merge-base={from}"));
    let mut args = vec!["merge-tree", "--write-tree", "--name-only", "--no-messages", "-z"];

    args.extend(from.as_deref());
    args.extend([one, other]);

    let (_, said) = ask(self.base, &args)?;
    let mut fields = paths(&said);
    let tree = fields
      .next()
      .ok_or_else(|| format!("git merge-tree of {one} and {other} wrote no tree"))?;

    Ok((tree, fields.collect()))
  }

  // `commit` merged onto main as a commit standing on main, and the files that would not merge.
  fn place(&self, commit: &str) -> Result<(String, BTreeSet<String>), String> {
    if let Some(known) = self.placed.borrow().get(commit) {
      return Ok(known.clone());
    }

    let placed = if self.landed(commit)? {
      (self.main.clone(), BTreeSet::new())
    } else {
      let (tree, clash) = self.merge(&self.main, commit, None)?;
      let env = PLACED_BY.map(|(name, value)| (name, Path::new(value)));
      let made = git_with(self.base, &["commit-tree", &tree, "-p", &self.main, "-m", "placed"], &env)?;

      (made, clash)
    };

    self.placed.borrow_mut().insert(commit.to_owned(), placed.clone());

    Ok(placed)
  }

  fn differing(&self, one: &str, other: &str) -> Result<BTreeSet<String>, String> {
    let said = read(self.base, &["diff", "--name-only", "--no-renames", "-z", one, other])?;

    Ok(paths(&said).collect())
  }

  // When the branch first held each commit of its reflog, its creation entry ranking after any other.
  fn held(&self, item: i64) -> Result<HashMap<String, (bool, i64)>, String> {
    let branch = format!("refs/heads/work/{item}");
    let said = read(
      self.base,
      &[
        "log",
        "--walk-reflogs",
        "--no-show-signature",
        "--date=unix",
        "--format=%H %gd",
        &branch,
        "--",
      ],
    )?;
    let entries: Vec<(&str, i64)> = said
      .lines()
      .filter_map(|line| {
        let (commit, selector) = line.split_once(' ')?;
        let at = selector.rsplit_once("@{")?.1.strip_suffix('}')?.parse().ok()?;

        Some((commit, at))
      })
      .collect();
    let mut held: HashMap<String, (bool, i64)> = HashMap::new();

    for (at, (commit, time)) in entries.iter().enumerate() {
      let entry = (at + 1 == entries.len(), *time);
      let known = held.entry((*commit).to_owned()).or_insert(entry);

      *known = entry.min(*known);
    }

    Ok(held)
  }
}

// The nearest commit under `head` that another branch held before this one did, and that branch's item.
fn stacked_on(
  git: &Git,
  item: i64,
  head: &str,
  held: &BTreeMap<i64, HashMap<String, (bool, i64)>>,
) -> Result<Option<(i64, String)>, String> {
  let commits = read(git.base, &["rev-list", "--topo-order", head, &format!("^{}", git.main)])?;

  Ok(commits.lines().find_map(|commit| {
    let mine = held.get(&item).and_then(|log| log.get(commit)).copied().unwrap_or((true, i64::MAX));
    let (first, other) = held
      .iter()
      .filter(|(other, _)| **other != item)
      .filter_map(|(other, log)| Some((*log.get(commit)?, *other)))
      .min()?;

    ((first, other) < (mine, item)).then(|| (other, commit.to_owned()))
  }))
}

// What stands open in the checkout at `path`, tracked or not.
fn open_files(path: &str) -> Result<BTreeSet<String>, String> {
  let changed = read(path, &["diff", "--name-only", "--no-renames", "-z", "HEAD"])?;
  let untracked = read(path, &["ls-files", "--others", "--exclude-standard", "-z"])?;

  Ok(paths(&changed).chain(paths(&untracked)).collect())
}

/// The `work/` branch of each of `items` the base holds, read against `main`. A git call that fails is an error.
pub fn branches(base: &str, main: &str, items: &BTreeSet<i64>) -> Result<BTreeMap<i64, Branch>, String> {
  let said = read(
    base,
    &[
      "for-each-ref",
      "--format=%(refname:short)%09%(objectname)%09%(worktreepath)",
      "refs/heads/work/",
    ],
  )?;
  let found: Vec<(i64, &str, &str)> = said
    .lines()
    .filter_map(|line| {
      let mut fields = line.splitn(3, '\t');
      let item = fields.next()?.strip_prefix("work/")?.parse().ok()?;

      Some((item, fields.next()?, fields.next()?))
    })
    .filter(|(item, ..)| items.contains(item))
    .collect();

  if found.is_empty() {
    return Ok(BTreeMap::new());
  }

  let git = Git::new(base, main)?;
  let held = found
    .iter()
    .map(|(item, ..)| Ok((*item, git.held(*item)?)))
    .collect::<Result<BTreeMap<_, _>, String>>()?;
  let mut read = BTreeMap::new();

  for (item, head, path) in found {
    let (placed, unmergeable) = git.place(head)?;
    let lower = stacked_on(&git, item, head, &held)?;
    let (under, under_clash) = match &lower {
      Some((_, commit)) => git.place(commit)?,
      None => (git.main.clone(), BTreeSet::new()),
    };
    let mut own = git.differing(&under, &placed)?;

    // A worktree whose folder is gone holds nothing open.
    if Path::new(path).is_dir() {
      own.extend(open_files(path)?);
    }

    let below = git.differing(&git.main, &under)?.difference(&own).cloned().collect();

    read.insert(
      item,
      Branch {
        head: head.to_owned(),
        placed,
        own,
        lower: lower.map(|(item, _)| item),
        main_clash: unmergeable.difference(&under_clash).cloned().collect(),
        unmergeable,
        below,
      },
    );
  }

  Ok(read)
}

/// Every pair of `branches`, the lower item first, whose own files meet.
pub fn pairs(base: &str, main: &str, branches: &BTreeMap<i64, Branch>) -> Result<Vec<Pair>, String> {
  if branches.len() < 2 {
    return Ok(vec![]);
  }

  let git = Git::new(base, main)?;
  let mut found = vec![];

  for (item, one) in branches {
    for (other, two) in branches.range(item + 1..) {
      let shared: Vec<&String> = one.own.intersection(&two.own).collect();

      if shared.is_empty() {
        continue;
      }

      let (_, bases) = ask(base, &["merge-base", "--all", &one.head, &two.head])?;
      let mut from = git.main.clone();

      for commit in bases.lines() {
        if !git.landed(commit)? {
          from = git.place(commit)?.0;
          break;
        }
      }

      let (_, clash) = git.merge(&one.placed, &two.placed, Some(&from))?;
      let against_main = |file: &String| one.unmergeable.contains(file) || two.unmergeable.contains(file);
      let (masked, clash): (Vec<String>, Vec<String>) = clash
        .into_iter()
        .filter(|file| !one.below.contains(file) && !two.below.contains(file))
        .partition(against_main);

      found.push(Pair {
        items: [*item, *other],
        files: shared.into_iter().filter(|file| !against_main(file)).cloned().collect(),
        clash,
        masked,
      });
    }
  }

  Ok(found)
}

/// Which of two items merges after the other where one's branch is stacked on the other's, followed through the
/// branches between them.
pub fn later(branches: &BTreeMap<i64, Branch>, [one, two]: [i64; 2]) -> Option<i64> {
  let stacked = |upper: i64, under: i64| {
    std::iter::successors(Some(upper), |item| branches.get(item)?.lower)
      .skip(1)
      .take(branches.len())
      .any(|item| item == under)
  };

  match (stacked(one, two), stacked(two, one)) {
    (true, false) => Some(one),
    (false, true) => Some(two),
    _ => None,
  }
}
