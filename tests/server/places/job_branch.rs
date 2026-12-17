//! A job's own branch (docs/worker-slots.md, 「A job's own branch」): cut from the remote's main fetched just
//! before, a branch a close landed deleted as the checkout moves on, and the testbed's declared setup run where
//! the repository names no setup script, its failing line alone failing the move.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use agency_server::places::checkouts::Installers;
use agency_server::places::loan_branch::{drop_if_landed, put_on_branch, standing_branch};

use crate::support::git::{at, git};

// A repository's base checkout following a bare remote, a support worktree of it detached at main, and a second
// clone that moves the remote's main on its own, as another job's close does.
struct Repository {
  base: String,
  worktree: String,
  other: String,
}

fn repository(home: &Path) -> Repository {
  let (remote, base, worktree, other) =
    (home.join("remote.git"), home.join("repo"), home.join("repo-w2"), home.join("other"));

  git(&["init", "-q", "--bare", "-b", "main", &at(&remote)]);
  git(&["init", "-q", "-b", "main", &at(&base)]);
  std::fs::write(base.join("file.txt"), "one\n").unwrap();
  git(&["-C", &at(&base), "add", "file.txt"]);
  git(&["-C", &at(&base), "commit", "-q", "-m", "start"]);
  git(&["-C", &at(&base), "remote", "add", "origin", &at(&remote)]);
  git(&["-C", &at(&base), "push", "-q", "--set-upstream", "origin", "main"]);
  git(&["-C", &at(&base), "worktree", "add", "-q", "--detach", &at(&worktree), "main"]);
  git(&["clone", "-q", &at(&remote), &at(&other)]);

  Repository {
    base: at(&base),
    worktree: at(&worktree),
    other: at(&other),
  }
}

// A commit landed on the remote's main from the other clone, its id answered.
fn landed_elsewhere(repository: &Repository, message: &str) -> String {
  git(&["-C", &repository.other, "pull", "-q", "--ff-only"]);
  git(&["-C", &repository.other, "commit", "-q", "--allow-empty", "-m", message]);
  git(&["-C", &repository.other, "push", "-q", "origin", "main"]);

  git(&["-C", &repository.other, "rev-parse", "HEAD"])
}

// The programs a setup runs, the testbed a stand-in script that exits with `code`.
fn installers(home: &Path, code: i32) -> Installers {
  let testbed = home.join(format!("testbed-{code}"));

  std::fs::write(&testbed, format!("#!/bin/sh\necho \"setup said $1\"\nexit {code}\n")).unwrap();
  std::fs::set_permissions(&testbed, std::fs::Permissions::from_mode(0o755)).unwrap();

  Installers {
    bun: "bun".to_owned(),
    testbed: at(&testbed),
    data_root: home.join("data"),
  }
}

#[test]
fn a_new_job_branch_is_cut_from_the_remote_s_main_fetched_just_before() {
  let home = tempfile::tempdir().unwrap();
  let repository = repository(home.path());
  let landed = landed_elsewhere(&repository, "another job's close");

  assert!(
    put_on_branch(&repository.worktree, &repository.base, "work/7", &installers(home.path(), 0)).unwrap()
  );

  assert_eq!(standing_branch(&repository.worktree).as_deref(), Some("work/7"));
  assert_eq!(
    git(&["-C", &repository.worktree, "rev-parse", "HEAD"]),
    landed,
    "it starts at the remote's main"
  );
  assert_eq!(git(&["-C", &repository.base, "config", "--get", "branch.work/7.bmo-main"]), "main");
  assert!(
    git(&["-C", &repository.base, "config", "--get-regexp", "^branch\\.work/7\\."])
      .lines()
      .count()
      == 1,
    "the branch follows no remote branch, so a push never lands it by accident"
  );
}

// A commit made on the base's own main and never pushed is nobody's reviewed work: a new job's branch is cut from
// the remote's main all the same, so its close never carries that commit onto the remote.
#[test]
fn a_commit_the_base_never_pushed_stays_out_of_a_new_job_branch() {
  let home = tempfile::tempdir().unwrap();
  let repository = repository(home.path());
  let landed = landed_elsewhere(&repository, "another job's close");

  git(&["-C", &repository.base, "pull", "-q", "--ff-only", "origin", "main"]);
  git(&[
    "-C",
    &repository.base,
    "commit",
    "-q",
    "--allow-empty",
    "-m",
    "the owner's own, not pushed",
  ]);

  assert!(
    put_on_branch(&repository.worktree, &repository.base, "work/9", &installers(home.path(), 0)).unwrap()
  );

  assert_eq!(
    git(&["-C", &repository.worktree, "rev-parse", "HEAD"]),
    landed,
    "it starts at the remote's main, not at the base's unpushed commit"
  );
}

#[test]
fn a_branch_a_close_landed_is_deleted_as_the_checkout_moves_on_and_one_still_open_is_kept() {
  let home = tempfile::tempdir().unwrap();
  let repository = repository(home.path());
  let tools = installers(home.path(), 0);

  put_on_branch(&repository.worktree, &repository.base, "work/7", &tools).unwrap();
  git(&["-C", &repository.worktree, "commit", "-q", "--allow-empty", "-m", "the job's work"]);
  // The close pushes the branch's commits onto the remote's main.
  git(&["-C", &repository.worktree, "push", "-q", "origin", "HEAD:main"]);

  put_on_branch(&repository.worktree, &repository.base, "work/8", &tools).unwrap();
  git(&["-C", &repository.worktree, "commit", "-q", "--allow-empty", "-m", "unlanded work"]);

  let branches = git(&["-C", &repository.base, "branch", "--list", "work/*", "--format=%(refname:short)"]);

  assert_eq!(branches, "work/8", "the landed branch is gone");

  drop_if_landed(&repository.worktree, &repository.base, "main", "work/8");

  assert_eq!(standing_branch(&repository.worktree).as_deref(), Some("work/8"), "an open branch stays");
}

#[test]
fn a_commit_on_a_detached_head_is_carried_onto_the_job_s_branch() {
  let home = tempfile::tempdir().unwrap();
  let repository = repository(home.path());
  let tools = installers(home.path(), 0);
  let commit_detached = |message: &str| {
    git(&["-C", &repository.worktree, "checkout", "-q", "--detach"]);
    git(&["-C", &repository.worktree, "commit", "-q", "--allow-empty", "-m", message]);

    git(&["-C", &repository.worktree, "rev-parse", "HEAD"])
  };

  put_on_branch(&repository.worktree, &repository.base, "work/7", &tools).unwrap();

  let ahead = commit_detached("the job's work");

  assert!(put_on_branch(&repository.worktree, &repository.base, "work/7", &tools).unwrap());
  assert_eq!(standing_branch(&repository.worktree).as_deref(), Some("work/7"));
  assert_eq!(
    git(&["-C", &repository.base, "rev-parse", "work/7"]),
    ahead,
    "the branch moved up to it"
  );

  let other = commit_detached("more work");

  assert!(put_on_branch(&repository.worktree, &repository.base, "work/8", &tools).unwrap());
  assert_eq!(standing_branch(&repository.worktree).as_deref(), Some("work/8"));
  assert_eq!(git(&["-C", &repository.base, "rev-parse", "work/8"]), other, "the branch is made there");
  assert_eq!(git(&["-C", &repository.base, "config", "--get", "branch.work/8.bmo-main"]), "main");

  git(&["-C", &repository.worktree, "checkout", "-q", "--detach", "main"]);

  let aside = commit_detached("work beside the branch");
  let refused = put_on_branch(&repository.worktree, &repository.base, "work/7", &tools)
    .expect_err("a branch the HEAD does not carry on from is not moved");

  assert!(refused.contains(&aside) && refused.contains(&ahead), "{refused}");
  assert_eq!(git(&["-C", &repository.worktree, "rev-parse", "HEAD"]), aside);
  assert_eq!(git(&["-C", &repository.base, "rev-parse", "work/7"]), ahead);
}

#[test]
fn the_declared_setup_runs_where_no_script_is_named_and_only_its_failing_line_fails_the_move() {
  let home = tempfile::tempdir().unwrap();
  let repository = repository(home.path());

  std::fs::write(Path::new(&repository.base).join("testbed.toml"), "[test]\nsetup = []\n").unwrap();
  git(&["-C", &repository.base, "add", "testbed.toml"]);
  git(&["-C", &repository.base, "commit", "-q", "-m", "declare the testbed"]);
  git(&["-C", &repository.base, "push", "-q", "origin", "main"]);

  // Exit 2 is an older testbed that knows no `setup`: said and passed.
  assert!(
    put_on_branch(&repository.worktree, &repository.base, "work/7", &installers(home.path(), 2)).unwrap()
  );

  let failed =
    put_on_branch(&repository.worktree, &repository.base, "work/8", &installers(home.path(), 75))
      .expect_err("a failing declared line fails the move");

  assert!(failed.contains("setup said setup"), "{failed}");
}
