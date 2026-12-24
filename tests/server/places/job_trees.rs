//! A job tree's links to what its job holds (docs/worker-slots.md, 「A checkout lent to a job」): a consumer's tree
//! reaches a lent library's checkout where it reaches the library, the library's tree reaches the consumer's, and
//! both read their base checkouts again once nothing is held, the base checkouts themselves untouched; a base with a
//! main copy is read at the copy, and a leftover worktree is left unlinked (「The main copies」).

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use agency_server::places::job_trees::{Held, clear_disconnected, mirror, take_away, wire};
use agency_server::places::locks::{try_hold, worktrees_lock_path};
use agency_server::queue::workers::Worker;

use crate::support::git::{at, git};

struct Layout {
  root: tempfile::TempDir,
  real: PathBuf,
  consumer: PathBuf,
  library: PathBuf,
}

impl Layout {
  // Base checkouts of a library and two consumers under `real/bmo`, and a support checkout of the consumer and of
  // the library each in a job tree of its own, the library's saying which it is in a file.
  fn new() -> Self {
    let root = tempfile::tempdir().unwrap();
    let real = root.path().join("real");

    for folder in ["bmo/base/chat", "bmo/base/sdk", "bmo/services/receiver", "bmo/services/telegram"] {
      std::fs::create_dir_all(real.join(folder)).unwrap();
    }

    std::fs::write(real.join("bmo/base/chat/who"), "base").unwrap();

    let consumer = root.path().join("receiver-w2/tree/bmo/services/receiver");
    let library = root.path().join("chat-w2/tree/bmo/base/chat");

    for (checkout, base) in [(&consumer, "bmo/services/receiver"), (&library, "bmo/base/chat")] {
      mirror(&shown(checkout), &shown(&real.join(base))).unwrap();
      std::fs::create_dir_all(checkout).unwrap();
    }

    std::fs::write(library.join("who"), "lent").unwrap();

    Self {
      root,
      real,
      consumer,
      library,
    }
  }

  fn base(&self, below: &str) -> String {
    shown(&self.real.join(below))
  }

  fn held_library(&self) -> Held {
    Held {
      base: self.base("bmo/base/chat"),
      cwd: shown(&self.library),
    }
  }

  fn held_consumer(&self) -> Held {
    Held {
      base: self.base("bmo/services/receiver"),
      cwd: shown(&self.consumer),
    }
  }
}

fn shown(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn linked(path: &Path) -> Option<PathBuf> {
  std::fs::read_link(path).ok()
}

#[test]
fn a_consumer_s_tree_reaches_the_lent_library_where_it_reaches_the_library() {
  let layout = Layout::new();
  let consumer = shown(&layout.consumer);

  wire(&consumer, &layout.base("bmo/services/receiver"), &[layout.held_library()]).unwrap();

  let base = layout.consumer.join("../../base");

  assert!(!base.symlink_metadata().unwrap().file_type().is_symlink());
  assert_eq!(linked(&base.join("chat")), Some(layout.library.clone()));
  assert_eq!(linked(&base.join("sdk")), Some(layout.real.join("bmo/base/sdk")));
  assert_eq!(std::fs::read_to_string(base.join("chat/who")).unwrap(), "lent");
  assert_eq!(std::fs::read_to_string(layout.real.join("bmo/base/chat/who")).unwrap(), "base");
  assert!(layout.real.join("bmo/base/chat").symlink_metadata().unwrap().is_dir());
}

#[test]
fn the_lent_library_s_tree_reaches_the_consumer_that_borrowed_it() {
  let layout = Layout::new();

  wire(&shown(&layout.library), &layout.base("bmo/base/chat"), &[layout.held_consumer()]).unwrap();

  let services = layout.library.join("../../services");

  assert_eq!(linked(&services.join("receiver")), Some(layout.consumer.clone()));
  assert_eq!(linked(&services.join("telegram")), Some(layout.real.join("bmo/services/telegram")));
}

#[test]
fn a_tree_whose_job_holds_nothing_beside_reads_its_base_checkouts_again() {
  let layout = Layout::new();
  let consumer = shown(&layout.consumer);
  let base = layout.base("bmo/services/receiver");

  wire(&consumer, &base, &[layout.held_library()]).unwrap();
  wire(&consumer, &base, &[]).unwrap();

  assert_eq!(linked(&layout.consumer.join("../../base")), Some(layout.real.join("bmo/base")));
  assert_eq!(std::fs::read_to_string(layout.consumer.join("../../base/chat/who")).unwrap(), "base");
}

#[test]
fn a_link_an_earlier_job_left_goes_for_what_is_held_now() {
  let layout = Layout::new();
  let consumer = shown(&layout.consumer);
  let base = layout.consumer.join("../../base");
  let elsewhere = layout.root.path().join("chat-w3/tree/bmo/base/chat");

  std::fs::create_dir_all(&elsewhere).unwrap();
  std::fs::remove_file(&base).unwrap();
  std::fs::create_dir(&base).unwrap();
  std::os::unix::fs::symlink(&elsewhere, base.join("chat")).unwrap();

  wire(&consumer, &layout.base("bmo/services/receiver"), &[layout.held_library()]).unwrap();

  assert_eq!(linked(&base.join("chat")), Some(layout.library.clone()));
  assert_eq!(linked(&base.join("sdk")), Some(layout.real.join("bmo/base/sdk")));
}

#[test]
fn a_checkout_standing_in_no_job_tree_is_left_as_it_stands() {
  let layout = Layout::new();
  let base = layout.base("bmo/services/receiver");

  wire(&base, &base, &[layout.held_library()]).unwrap();

  assert!(layout.real.join("bmo/base/chat").symlink_metadata().unwrap().is_dir());
  assert_eq!(std::fs::read_to_string(layout.real.join("bmo/base/chat/who")).unwrap(), "base");
}

// A main copy standing for `below` under the workbench's main copies: a worktree's `.git` file and a file saying
// which it is.
fn main_copy(layout: &Layout, below: &str) -> PathBuf {
  let copy = layout.root.path().join("mains").join(below);

  std::fs::create_dir_all(&copy).unwrap();
  std::fs::write(copy.join(".git"), "gitdir: elsewhere\n").unwrap();
  std::fs::write(copy.join("who"), "main").unwrap();

  copy
}

#[test]
fn a_sibling_with_a_main_copy_is_read_at_its_main_copy() {
  let layout = Layout::new();
  let copy = main_copy(&layout, "bmo/base/chat");

  wire(&shown(&layout.consumer), &layout.base("bmo/services/receiver"), &[]).unwrap();

  let base = layout.consumer.join("../../base");

  assert!(
    !base.symlink_metadata().unwrap().file_type().is_symlink(),
    "a folder holding a copy is real"
  );
  assert_eq!(linked(&base.join("chat")), Some(copy));
  assert_eq!(linked(&base.join("sdk")), Some(layout.real.join("bmo/base/sdk")), "no copy, the base");
  assert_eq!(std::fs::read_to_string(base.join("chat/who")).unwrap(), "main");
}

#[test]
fn a_lent_checkout_is_read_over_its_main_copy() {
  let layout = Layout::new();

  main_copy(&layout, "bmo/base/chat");
  wire(
    &shown(&layout.consumer),
    &layout.base("bmo/services/receiver"),
    &[layout.held_library()],
  )
  .unwrap();

  assert_eq!(linked(&layout.consumer.join("../../base/chat")), Some(layout.library.clone()));

  wire(&shown(&layout.consumer), &layout.base("bmo/services/receiver"), &[]).unwrap();

  assert_eq!(
    std::fs::read_to_string(layout.consumer.join("../../base/chat/who")).unwrap(),
    "main",
    "given back, the copy again"
  );
}

#[test]
fn a_leftover_worktree_is_left_unlinked() {
  let layout = Layout::new();
  let leftover = layout.real.join("bmo/services/receiver-old");

  std::fs::create_dir_all(&leftover).unwrap();
  std::fs::write(leftover.join(".git"), "gitdir: elsewhere\n").unwrap();
  std::os::unix::fs::symlink(&leftover, layout.consumer.join("../receiver-old")).unwrap();

  wire(&shown(&layout.consumer), &layout.base("bmo/services/receiver"), &[]).unwrap();

  assert!(
    layout.consumer.join("../receiver-old").symlink_metadata().is_err(),
    "no link to a leftover worktree"
  );
  assert_eq!(
    linked(&layout.consumer.join("../telegram")),
    Some(layout.real.join("bmo/services/telegram")),
    "a base no copy stands for is read as it stands"
  );
  assert!(leftover.join(".git").exists(), "the leftover itself is untouched");
}

#[test]
fn a_worktree_standing_in_the_tree_keeps_its_own_links() {
  let layout = Layout::new();
  let standing = layout.consumer.join("../reviewed");
  let installed = layout.root.path().join("installed");

  std::fs::create_dir_all(&standing).unwrap();
  std::fs::write(standing.join(".git"), "gitdir: elsewhere\n").unwrap();
  std::os::unix::fs::symlink(&installed, standing.join("node_modules")).unwrap();

  wire(
    &shown(&layout.consumer),
    &layout.base("bmo/services/receiver"),
    &[layout.held_library()],
  )
  .unwrap();

  assert_eq!(linked(&standing.join("node_modules")), Some(installed));
}

#[test]
fn a_mirrored_repository_s_folder_is_still_settled() {
  let layout = Layout::new();
  let consumer = shown(&layout.consumer);
  let base = layout.base("bmo/services/receiver");

  std::fs::create_dir(layout.real.join("bmo/base/.git")).unwrap();
  wire(&consumer, &base, &[layout.held_library()]).unwrap();
  wire(&consumer, &base, &[]).unwrap();

  assert_eq!(linked(&layout.consumer.join("../../base")), Some(layout.real.join("bmo/base")));
}

// Whether some thread stands waiting for the `flock` of this file, as the kernel lists it.
fn waited_for(path: &Path) -> bool {
  let inode = format!(":{} ", std::fs::metadata(path).unwrap().ino());

  std::fs::read_to_string("/proc/locks")
    .unwrap()
    .lines()
    .any(|line| line.contains("-> FLOCK") && line.contains(&inode))
}

#[test]
fn a_worktree_is_taken_away_only_once_the_repository_s_lock_is_free() {
  let home = tempfile::tempdir().unwrap();
  let base = home.path().join("repo");
  let worktree = home.path().join("repo-w2");

  git(&["init", "-q", &at(&base)]);
  git(&["-C", &at(&base), "commit", "-q", "--allow-empty", "-m", "start"]);
  git(&["-C", &at(&base), "worktree", "add", "-q", "--detach", &at(&worktree)]);

  let lock = worktrees_lock_path(&at(&base)).unwrap();
  let held = try_hold(&lock).unwrap();
  let checkout = Worker {
    name: "repo-w2".into(),
    label: "repo-w2".into(),
    cwd: at(&worktree),
    support_of: Some("repo".into()),
    support_slot: Some(2),
    node: None,
    umbrella: false,
  };
  let (done, finished) = mpsc::channel();
  let base_cwd = at(&base);

  std::thread::spawn(move || done.send(take_away(&checkout, &base_cwd)));

  let deadline = Instant::now() + Duration::from_secs(30);

  while !waited_for(&lock) {
    assert!(finished.try_recv().is_err(), "it went past a lock somebody else holds");
    assert!(Instant::now() < deadline, "it never came to the lock");
    std::thread::yield_now();
  }

  assert!(worktree.join(".git").exists(), "the folder stands while the lock is held");
  drop(held);

  assert_eq!(finished.recv_timeout(Duration::from_secs(30)).unwrap(), Ok(true));
  assert!(!worktree.exists(), "the folder goes");
  assert!(!base.join(".git/worktrees/repo-w2").exists(), "and its registration with it");
}

// A base with one committed file and a support worktree of it in a job tree of its own.
struct Lost {
  home: tempfile::TempDir,
  base: PathBuf,
  worktree: PathBuf,
}

impl Lost {
  fn new() -> Self {
    let home = tempfile::tempdir().unwrap();
    let base = home.path().join("repo");
    let worktree = home.path().join("data/workbench/repo-w2/tree/repo");

    git(&["init", "-q", &at(&base)]);
    std::fs::write(base.join("held"), "committed\n").unwrap();
    git(&["-C", &at(&base), "add", "held"]);
    git(&["-C", &at(&base), "commit", "-q", "-m", "start"]);
    git(&["-C", &at(&base), "worktree", "add", "-q", "--detach", &at(&worktree)]);

    Self {
      home,
      base,
      worktree,
    }
  }

  fn unregister(&self) {
    std::fs::remove_dir_all(self.base.join(".git/worktrees/repo")).unwrap();
  }

  fn clear(&self) {
    clear_disconnected(&at(&self.worktree), &at(&self.base)).unwrap();
  }

  fn kept(&self) -> Vec<PathBuf> {
    std::fs::read_dir(self.home.path().join("data/workbench/repo-w2/kept"))
      .map_or_else(|_| Vec::new(), |entries| entries.map(|entry| entry.unwrap().path()).collect())
  }
}

#[test]
fn a_disconnected_folder_holding_nothing_new_is_deleted() {
  let lost = Lost::new();

  lost.unregister();
  lost.clear();

  assert!(!lost.worktree.exists());
  assert!(lost.kept().is_empty());
}

#[test]
fn a_disconnected_folder_holding_work_is_moved_to_kept() {
  let lost = Lost::new();

  std::fs::write(lost.worktree.join("draft"), "nowhere else\n").unwrap();
  lost.unregister();
  lost.clear();

  let kept = lost.kept();

  assert!(!lost.worktree.exists());
  assert_eq!(kept.len(), 1);
  assert_eq!(std::fs::read_to_string(kept[0].join("draft")).unwrap(), "nowhere else\n");
  assert!(!kept[0].join(".git").exists());
}

#[test]
fn the_folder_that_took_the_registration_is_left_as_it_stands() {
  let lost = Lost::new();
  let other = lost.home.path().join("other/repo");

  lost.unregister();
  git(&["-C", &at(&lost.base), "worktree", "add", "-q", "--detach", &at(&other)]);
  assert!(
    std::fs::read_to_string(lost.base.join(".git/worktrees/repo/gitdir"))
      .unwrap()
      .contains("other/repo"),
    "the registration's name was taken again"
  );
  std::fs::write(other.join("open"), "the other's\n").unwrap();

  let state = || {
    (
      git(&["-C", &at(&other), "rev-parse", "HEAD"]),
      git(&["-C", &at(&other), "status", "--porcelain"]),
    )
  };
  let before = state();

  lost.clear();

  assert!(!lost.worktree.exists());
  assert_eq!(state(), before);
}

#[test]
fn a_connected_folder_is_not_touched() {
  let lost = Lost::new();

  lost.clear();

  assert!(lost.worktree.join(".git").exists());
  assert!(lost.kept().is_empty());
}

#[test]
fn a_commit_only_the_lost_folder_holds_counts_as_work() {
  let lost = Lost::new();
  let moved = lost.home.path().join("data/workbench/repo-w3");

  std::fs::write(lost.worktree.join("committed-here"), "on no branch\n").unwrap();
  git(&["-C", &at(&lost.worktree), "add", "committed-here"]);
  git(&["-C", &at(&lost.worktree), "commit", "-q", "-m", "on no branch"]);
  std::fs::rename(lost.home.path().join("data/workbench/repo-w2"), &moved).unwrap();

  clear_disconnected(&at(&moved.join("tree/repo")), &at(&lost.base)).unwrap();

  let kept = std::fs::read_dir(moved.join("kept")).unwrap().next().unwrap().unwrap().path();

  assert_eq!(std::fs::read_to_string(kept.join("committed-here")).unwrap(), "on no branch\n");
}
