//! A checkout's submodules brought onto the commits its index pins (docs/worker-slots.md, 「Names and
//! places」): a pin standing on a branch outside the submodule's default branch, and a pin no remote
//! holds while the base checkout's own copy of the submodule does, are fetched and landed where the
//! place is a worktree grown off that base, from the base's copy alone where no remote answers.

use agency_server::places::checkouts::{Installers, bring_submodules, bring_up, ensure_support_checkout};

use crate::support::common::alone::alone;
use crate::support::git::{at, git};
use crate::support::grounds::ground_on;
use crate::support::rows::repository;
use crate::support::scratch::Scratch;

use std::path::Path;

// The commits a base checkout's main pins for its three submodules: `plain` on its remote's default
// branch, `side` on another branch of its remote, and `unpushed` at a commit made in the base's own
// copy and never pushed to its remote.
struct Pins {
  plain: String,
  side: String,
  unpushed: String,
}

// A base checkout with those three submodules standing at their pins, and the bare remotes that hold
// what they were pushed.
fn base_with_pins(home: &Path) -> (String, Pins) {
  let repo = home.join("repo");

  git(&["init", "-q", "-b", "main", &at(&repo)]);
  git(&["-C", &at(&repo), "commit", "-q", "--allow-empty", "-m", "start"]);

  // One leaf with a default branch and a side branch, and a bare remote for each of the submodules.
  let leaf = home.join("leaf");

  git(&["init", "-q", "-b", "main", &at(&leaf)]);
  git(&["-C", &at(&leaf), "commit", "-q", "--allow-empty", "-m", "leaf start"]);

  let plain = git(&["-C", &at(&leaf), "rev-parse", "HEAD"]);

  git(&["-C", &at(&leaf), "checkout", "-q", "-b", "side"]);
  git(&["-C", &at(&leaf), "commit", "-q", "--allow-empty", "-m", "on the side"]);

  let side = git(&["-C", &at(&leaf), "rev-parse", "HEAD"]);

  git(&["init", "-q", "--bare", "-b", "main", &at(&home.join("plain.git"))]);
  git(&["init", "-q", "--bare", "-b", "main", &at(&home.join("side.git"))]);

  git(&["-C", &at(&leaf), "push", "-q", &at(&home.join("plain.git")), "main"]);
  git(&["-C", &at(&leaf), "push", "-q", &at(&home.join("side.git")), "main"]);
  git(&["-C", &at(&leaf), "push", "-q", &at(&home.join("side.git")), "side"]);

  // Each submodule added at its remote, then stood where its pin will be recorded: the side branch, and
  // a commit its remote never receives.
  git(&["-C", &at(&repo), "submodule", "add", "-q", &at(&home.join("plain.git")), "plain"]);
  git(&["-C", &at(&repo), "submodule", "add", "-q", &at(&home.join("side.git")), "side"]);
  git(&["-C", &at(&repo), "submodule", "add", "-q", &at(&home.join("plain.git")), "unpushed"]);

  git(&["-C", &at(&repo.join("side")), "checkout", "-q", "side"]);
  git(&["-C", &at(&repo.join("unpushed")), "commit", "-q", "--allow-empty", "-m", "never pushed"]);

  git(&["-C", &at(&repo), "add", "plain", "side", "unpushed"]);
  git(&["-C", &at(&repo), "commit", "-q", "-m", "pins three"]);

  let unpushed = git(&["-C", &at(&repo.join("unpushed")), "rev-parse", "HEAD"]);
  let pins = Pins {
    plain,
    side,
    unpushed,
  };

  (at(&repo), pins)
}

#[test]
fn a_grown_place_lands_each_pin_whatever_branch_it_stands_on() {
  let Some(_run) = alone(module_path!(), "a_grown_place_lands_each_pin_whatever_branch_it_stands_on")
  else {
    return;
  };

  // Submodule remotes on this machine are local paths, whose transport git lets only when it is told
  // so: the allowance stands in this process's own environment, so it reaches the setup's git runs too.
  unsafe { std::env::set_var("GIT_ALLOW_PROTOCOL", "file") };

  let home = tempfile::tempdir().unwrap();
  let (repo, pins) = base_with_pins(home.path());
  let place = home.path().join("repo-w2");

  git(&["-C", &repo, "worktree", "add", "-q", "--detach", &at(&place), "main"]);

  bring_submodules(&place, true).unwrap();

  for (name, pin) in [("plain", pins.plain), ("side", pins.side), ("unpushed", pins.unpushed)] {
    assert_eq!(
      git(&["-C", &at(&place.join(name)), "rev-parse", "HEAD"]),
      pin,
      "{name} stands at the commit its pin records",
    );
  }
}

#[test]
fn a_grown_place_lands_each_pin_from_the_base_copy_when_no_remote_answers() {
  let Some(_run) =
    alone(module_path!(), "a_grown_place_lands_each_pin_from_the_base_copy_when_no_remote_answers")
  else {
    return;
  };

  unsafe { std::env::set_var("GIT_ALLOW_PROTOCOL", "file") };

  let home = tempfile::tempdir().unwrap();
  let (repo, pins) = base_with_pins(home.path());
  let place = home.path().join("repo-w2");

  // The submodules' remotes are gone, as an address the machine cannot reach is: only the base's own
  // copies hold the pins.
  for remote in ["plain.git", "side.git"] {
    std::fs::remove_dir_all(home.path().join(remote)).unwrap();
  }

  git(&["-C", &repo, "worktree", "add", "-q", "--detach", &at(&place), "main"]);

  bring_submodules(&place, true).unwrap();

  for (name, pin, remote) in [
    ("plain", pins.plain, "plain.git"),
    ("side", pins.side, "side.git"),
    ("unpushed", pins.unpushed, "plain.git"),
  ] {
    let copy = place.join(name);

    assert_eq!(git(&["-C", &at(&copy), "rev-parse", "HEAD"]), pin, "{name} stands at its pin");
    assert_eq!(
      git(&["-C", &at(&copy), "rev-parse", "--show-toplevel"]),
      at(&copy),
      "{name} is a repository of its own",
    );
    assert_eq!(
      git(&["-C", &at(&copy), "remote", "get-url", "origin"]),
      at(&home.path().join(remote)),
      "{name} names its declared address as its remote again",
    );
  }

  assert_eq!(
    git(&["-C", &repo, "config", "submodule.plain.url"]),
    at(&home.path().join("plain.git")),
    "the shared configuration keeps the declared address",
  );
}

#[test]
fn a_standing_support_worktree_is_brought_up_to_main_only_where_nothing_in_it_is_open() {
  let home = tempfile::tempdir().unwrap();
  let repo = home.path().join("repo");
  let place = home.path().join("repo-w2");
  let open = home.path().join("repo-w3");
  let ahead = home.path().join("repo-w4");

  git(&["init", "-q", "-b", "main", &at(&repo)]);
  std::fs::write(repo.join("file.txt"), "one\n").unwrap();
  git(&["-C", &at(&repo), "add", "file.txt"]);
  git(&["-C", &at(&repo), "commit", "-q", "-m", "start"]);

  for worktree in [&place, &open, &ahead] {
    git(&["-C", &at(&repo), "worktree", "add", "-q", "--detach", &at(worktree), "main"]);
  }

  // Main moves on past them; one holds a tracked change, one a commit main does not hold.
  git(&["-C", &at(&repo), "commit", "-q", "--allow-empty", "-m", "landed"]);
  std::fs::write(open.join("file.txt"), "changed\n").unwrap();
  git(&["-C", &at(&ahead), "commit", "-q", "--allow-empty", "-m", "a job's own"]);

  let tip = git(&["-C", &at(&repo), "rev-parse", "main"]);
  let head = |worktree: &Path| git(&["-C", &at(worktree), "rev-parse", "HEAD"]);
  let open_before = head(&open);
  let ahead_before = head(&ahead);

  let installers = Installers {
    bun: "bun".to_owned(),
    testbed: "bmo-testbed".to_owned(),
    data_root: home.path().join("data"),
  };

  for worktree in [&place, &open, &ahead] {
    bring_up(&at(&repo), &at(worktree), &installers).unwrap();
  }

  assert_eq!(head(&place), tip, "a clean worktree stands on main now");
  assert_eq!(head(&open), open_before, "a worktree with a tracked change is left as it stands");
  assert_eq!(
    head(&ahead),
    ahead_before,
    "a worktree holding a commit main does not is left as it stands"
  );
  assert_eq!(std::fs::read_to_string(open.join("file.txt")).unwrap(), "changed\n");
}

#[test]
fn a_worktree_standing_on_a_branch_is_not_brought_up_to_main() {
  let home = tempfile::tempdir().unwrap();
  let repo = home.path().join("repo");
  let place = home.path().join("repo-w2");

  git(&["init", "-q", "-b", "main", &at(&repo)]);
  git(&["-C", &at(&repo), "commit", "-q", "--allow-empty", "-m", "start"]);
  git(&["-C", &at(&repo), "worktree", "add", "-q", "-b", "work/7", &at(&place), "main"]);

  let before = git(&["-C", &at(&place), "rev-parse", "HEAD"]);

  git(&["-C", &at(&repo), "commit", "-q", "--allow-empty", "-m", "landed"]);

  let installers = Installers {
    bun: "bun".to_owned(),
    testbed: "bmo-testbed".to_owned(),
    data_root: home.path().join("data"),
  };

  bring_up(&at(&repo), &at(&place), &installers).unwrap();

  assert_eq!(git(&["-C", &at(&place), "symbolic-ref", "--short", "HEAD"]), "work/7");
  assert_eq!(git(&["-C", &at(&place), "rev-parse", "HEAD"]), before);
}

#[tokio::test]
async fn a_launch_makes_a_disconnected_checkout_anew_and_keeps_its_work() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let base = home.path().join("repo");
  let worktree = home.path().join("data/workbench/repo-w2/tree/repo");
  let ground = ground_on(scratch.db().clone(), home.path());

  git(&["init", "-q", "-b", "main", &at(&base)]);
  std::fs::write(base.join("held"), "committed\n").unwrap();
  git(&["-C", &at(&base), "add", "held"]);
  git(&["-C", &at(&base), "commit", "-q", "-m", "start"]);
  git(&["-C", &at(&base), "worktree", "add", "-q", "--detach", &at(&worktree)]);
  repository(scratch.db(), "repo", &at(&base), &[]).await;
  scratch
    .run(
      r#"INSERT INTO "support_checkouts" ("repository", "slot", "made_at", "path") VALUES ('repo', 2, 0, $1)"#,
      vec![at(&worktree).into()],
    )
    .await;
  std::fs::write(worktree.join("draft"), "nowhere else\n").unwrap();
  std::fs::remove_dir_all(base.join(".git/worktrees/repo")).unwrap();

  ensure_support_checkout(&ground, "repo-w2").await.unwrap();

  assert_eq!(
    git(&["-C", &at(&worktree), "rev-parse", "HEAD"]),
    git(&["-C", &at(&base), "rev-parse", "main"])
  );
  assert_eq!(git(&["-C", &at(&worktree), "status", "--porcelain"]), "");

  let kept = std::fs::read_dir(home.path().join("data/workbench/repo-w2/kept"))
    .unwrap()
    .next()
    .unwrap()
    .unwrap()
    .path();

  assert_eq!(std::fs::read_to_string(kept.join("draft")).unwrap(), "nowhere else\n");
}
