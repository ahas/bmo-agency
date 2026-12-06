//! An idle base checkout's main brought up to the remote's (docs/worker-slots.md, 「The base checkout's main
//! brought up to the remote's」): fast-forwarded in place where the base has it checked out, the branch alone
//! where nothing does, and left where something holds the base, an open file stands in the way, or main is
//! ahead of the remote's; and a base on a job's branch main already holds put back on main.

use std::path::Path;

use agency_server::places::base_mains::{Pass, Remote, pass};

use crate::support::git::{at, git};
use crate::support::grounds::ground_on;
use crate::support::rows::repository;
use crate::support::scratch::Scratch;

// A base checkout on main with one commit, following a bare remote that holds the same.
fn base_with_remote(home: &Path) -> (String, String) {
  let base = at(&home.join("repo"));
  let remote = at(&home.join("remote.git"));

  git(&["init", "-q", "-b", "main", &base]);
  git(&["-C", &base, "commit", "-q", "--allow-empty", "-m", "start"]);
  git(&["clone", "-q", "--bare", &base, &remote]);
  git(&["-C", &base, "remote", "add", "origin", &remote]);
  git(&["-C", &base, "fetch", "-q", "origin"]);
  git(&["-C", &base, "branch", "-q", "-u", "origin/main", "main"]);

  (base, remote)
}

// A commit adding `file`, made in `checkout` and pushed onto the remote's main; the commit.
fn pushed(checkout: &str, file: &str) -> String {
  std::fs::write(Path::new(checkout).join(file), "landed\n").unwrap();
  git(&["-C", checkout, "add", file]);
  git(&["-C", checkout, "commit", "-q", "-m", file]);
  git(&["-C", checkout, "push", "-q", "origin", "HEAD:main"]);

  git(&["-C", checkout, "rev-parse", "HEAD"])
}

fn main_of(base: &str) -> String {
  git(&["-C", base, "rev-parse", "refs/heads/main"])
}

#[tokio::test]
async fn a_close_from_a_support_worktree_moves_the_idle_base_checkout_unless_something_stands_in_its_way() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(scratch.db().clone(), home.path());
  let (base, _) = base_with_remote(home.path());
  let support = format!("{base}-w2");

  git(&["-C", &base, "worktree", "add", "-q", "--detach", &support, "main"]);
  repository(scratch.db(), "repo", &base, &[]).await;

  let landed = pushed(&support, "first.txt");

  assert_ne!(main_of(&base), landed, "the push leaves the base's main behind");

  // Held: the base stays where it is.
  scratch
    .run(
      r#"INSERT INTO "assignments" ("item_id", "holder_name", "worker_name", "state", "created_at", "changed_at")
         VALUES (5, 'harness', 'repo', 'held', 0, 0)"#,
      vec![],
    )
    .await;
  assert_eq!(pass(&ground, Remote::AsKnown).await.unwrap(), Pass::default());
  assert_ne!(main_of(&base), landed, "a held base is not moved");

  scratch.run(r#"DELETE FROM "assignments""#, vec![]).await;
  std::fs::write(Path::new(&base).join("draft.txt"), "open\n").unwrap();

  assert_eq!(
    pass(&ground, Remote::AsKnown).await.unwrap(),
    Pass {
      moved: vec!["repo".into()],
      returned: vec![],
      refused: vec![],
    }
  );
  assert_eq!(
    main_of(&base),
    landed,
    "the idle base's main is fast-forwarded from what the push recorded"
  );
  assert!(Path::new(&base).join("first.txt").exists(), "the checkout moved with its main");
  assert!(Path::new(&base).join("draft.txt").exists(), "what was open stays open");

  // An open file the next commit would overwrite: git moves nothing, and the base is named.
  let next = pushed(&support, "second.txt");

  std::fs::write(Path::new(&base).join("second.txt"), "mine\n").unwrap();
  assert_eq!(
    pass(&ground, Remote::AsKnown).await.unwrap(),
    Pass {
      moved: vec![],
      returned: vec![],
      refused: vec!["repo".into()],
    }
  );
  assert_eq!(main_of(&base), landed);

  std::fs::remove_file(Path::new(&base).join("second.txt")).unwrap();
  pass(&ground, Remote::AsKnown).await.unwrap();
  assert_eq!(main_of(&base), next);

  // A main ahead of the remote's is left as it stands.
  git(&["-C", &base, "commit", "-q", "--allow-empty", "-m", "not pushed"]);

  let ahead = main_of(&base);

  assert_eq!(pass(&ground, Remote::Fetched).await.unwrap(), Pass::default());
  assert_eq!(main_of(&base), ahead);
}

#[tokio::test]
async fn a_push_from_elsewhere_is_fetched_and_a_base_on_a_landed_jobs_branch_comes_back_to_main() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(scratch.db().clone(), home.path());
  let (base, remote) = base_with_remote(home.path());
  let elsewhere = at(&home.path().join("elsewhere"));

  git(&["clone", "-q", &remote, &elsewhere]);
  // The base left on a job's branch with a commit main does not hold yet, as a job worked in it leaves it.
  on_job_branch(&base, "work/7");
  repository(scratch.db(), "repo", &base, &[]).await;

  let landed = pushed(&base, "job.txt");

  // A push from elsewhere carries the job's commit and one more, as a close from another checkout lands it.
  git(&["-C", &elsewhere, "pull", "-q", "origin", "main"]);

  let far = pushed(&elsewhere, "far.txt");

  assert_eq!(
    pass(&ground, Remote::AsKnown).await.unwrap(),
    Pass {
      moved: vec!["repo".into()],
      returned: vec!["repo".into()],
      refused: vec![],
    },
    "what the job's own push recorded moves main, and the spent branch gives the base back"
  );
  assert_eq!(main_of(&base), landed);
  assert_eq!(standing(&base), "main", "the checkout follows main once main holds all of its branch");
  assert_eq!(
    git(&["-C", &base, "rev-parse", "refs/heads/work/7"]),
    landed,
    "the branch stays in the repository"
  );
  assert!(
    !Path::new(&base).join("far.txt").exists(),
    "a push this machine has not fetched is unknown to it"
  );

  assert_eq!(
    pass(&ground, Remote::Fetched).await.unwrap(),
    Pass {
      moved: vec!["repo".into()],
      returned: vec![],
      refused: vec![],
    }
  );
  assert_eq!(main_of(&base), far, "main is brought up once fetched");
  assert!(Path::new(&base).join("far.txt").exists(), "the checkout on main moved with it");
}

#[tokio::test]
async fn a_base_on_a_branch_that_is_not_spent_or_not_a_jobs_stays_where_it_stands() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(scratch.db().clone(), home.path());
  let (base, _) = base_with_remote(home.path());

  repository(scratch.db(), "repo", &base, &[]).await;

  // Not a job's branch.
  on_job_branch(&base, "feature");
  assert_eq!(pass(&ground, Remote::AsKnown).await.unwrap(), Pass::default());
  assert_eq!(standing(&base), "feature");

  // Detached.
  git(&["-C", &base, "switch", "-q", "--detach"]);
  assert_eq!(pass(&ground, Remote::AsKnown).await.unwrap(), Pass::default());
  assert_eq!(standing(&base), "", "a detached base stays detached");

  // A job's branch, with something open.
  on_job_branch(&base, "work/8-0123abcd");
  std::fs::write(Path::new(&base).join("draft.txt"), "open\n").unwrap();
  assert_eq!(pass(&ground, Remote::AsKnown).await.unwrap(), Pass::default());
  assert_eq!(standing(&base), "work/8-0123abcd", "an open file keeps the base where it is");
  std::fs::remove_file(Path::new(&base).join("draft.txt")).unwrap();

  // Held.
  scratch
    .run(
      r#"INSERT INTO "assignments" ("item_id", "holder_name", "worker_name", "state", "created_at", "changed_at")
         VALUES (8, 'harness', 'repo', 'held', 0, 0)"#,
      vec![],
    )
    .await;
  assert_eq!(pass(&ground, Remote::AsKnown).await.unwrap(), Pass::default());
  assert_eq!(standing(&base), "work/8-0123abcd", "a held base is not moved");
  scratch.run(r#"DELETE FROM "assignments""#, vec![]).await;

  // A commit main does not hold.
  git(&["-C", &base, "commit", "-q", "--allow-empty", "-m", "not landed"]);
  assert_eq!(pass(&ground, Remote::AsKnown).await.unwrap(), Pass::default());
  assert_eq!(
    standing(&base),
    "work/8-0123abcd",
    "work main does not hold keeps the base on its branch"
  );
}

// The base put on a new branch where it stands, its main written down beside it as a launch writes it.
fn on_job_branch(base: &str, branch: &str) {
  git(&["-C", base, "switch", "-q", "-c", branch]);
  git(&["-C", base, "config", &format!("branch.{branch}.bmo-main"), "main"]);
}

// The branch the checkout stands on, empty where it is detached.
fn standing(base: &str) -> String {
  git(&["-C", base, "branch", "--show-current"])
}
