//! An idle base checkout's main brought up to the remote's (docs/worker-slots.md, 「The base checkout's main
//! brought up to the remote's」): fast-forwarded in place where the base has it checked out, the branch alone
//! where nothing does, and left where something holds the base, an open file stands in the way, or main is
//! ahead of the remote's; a base on a job's branch main already holds put back on main; and each repository's main
//! copy kept on the remote's main whatever its base stands on (「The main copies」).

use std::path::Path;

use agency_server::places::Ground;
use agency_server::places::base_mains::{Pass, Remote, keep_main_copy};
use agency_server::places::checkouts::Installers;

use crate::support::git::{at, git};
use crate::support::grounds::ground_on;
use crate::support::rows::repository;
use crate::support::scratch::Scratch;

// One pass, read for what it did to the bases alone: the main copies it keeps beside them are read on their own.
async fn pass(ground: &Ground, remote: Remote) -> Result<Pass, String> {
  agency_server::places::base_mains::pass(ground, remote).await.map(|done| Pass {
    copied: vec![],
    ..done
  })
}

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
      copied: vec![],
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
      copied: vec![],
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
      copied: vec![],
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
      copied: vec![],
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

// A repository's main copy stands on the remote's main whatever its base stands on: made at the first pass, moved
// when the remote's main moves though the base is on another branch with a file open, and left where nothing moved
// (docs/worker-slots.md, 「The main copies」).
#[tokio::test]
async fn a_main_copy_follows_the_remote_s_main_whatever_its_base_stands_on() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(scratch.db().clone(), home.path());
  let (base, remote) = base_with_remote(home.path());
  let elsewhere = at(&home.path().join("elsewhere"));
  let root = Path::new(&base).parent().unwrap().to_path_buf();
  let copy =
    agency_server::places::job_trees::main_copy_path(&ground.roots.data, Path::new(&base), &root).unwrap();
  let head = |at: &Path| git(&["-C", &at.to_string_lossy(), "rev-parse", "HEAD"]);

  repository(scratch.db(), "repo", &base, &[]).await;

  let first = agency_server::places::base_mains::pass(&ground, Remote::AsKnown).await.unwrap();

  assert_eq!(first.copied, vec!["repo".to_owned()], "the first pass makes the copy");
  assert_eq!(head(&copy), main_of(&base), "the copy stands on the remote's main");

  // The base left on a branch of someone's with a file open, and main moved from elsewhere.
  on_job_branch(&base, "feature");
  std::fs::write(Path::new(&base).join("draft.txt"), "open\n").unwrap();
  git(&["clone", "-q", &remote, &elsewhere]);

  let far = pushed(&elsewhere, "far.txt");
  let moved = agency_server::places::base_mains::pass(&ground, Remote::Fetched).await.unwrap();

  assert_eq!(moved.copied, vec!["repo".to_owned()], "{moved:?}");
  assert_eq!(head(&copy), far, "the copy follows the remote's main");
  assert!(copy.join("far.txt").exists(), "the copy's tree is main's");
  assert!(!copy.join("draft.txt").exists(), "what is open in the base never reaches the copy");
  assert_eq!(standing(&base), "feature", "the base stays where it stands");

  let still = agency_server::places::base_mains::pass(&ground, Remote::Fetched).await.unwrap();

  assert!(still.copied.is_empty(), "a copy on the remote's main is left: {still:?}");
}

// A main copy is marked, moved under the lock its mark is, and set up once per commit, whoever moved it
// (docs/worker-slots.md, 「The main copies」).
#[test]
fn a_main_copy_is_marked_held_still_and_set_up_once_whoever_moved_it() {
  let home = tempfile::tempdir().unwrap();
  let (base, _) = base_with_remote(home.path());
  let copy = home.path().join("mains/repo");
  let at = copy.to_string_lossy().into_owned();
  let ran = home.path().join("ran");
  let broken = home.path().join("broken");
  // `sh run worktree:setup` runs the committed file `run`, which counts itself and fails while `broken` stands.
  let installers = Installers {
    bun: "sh".into(),
    testbed: "bmo-testbed".into(),
    data_root: home.path().join("data"),
  };
  let script = format!("echo x >> '{}'\ntest ! -e '{}'\n", ran.display(), broken.display());

  std::fs::write(Path::new(&base).join("run"), script).unwrap();
  std::fs::write(Path::new(&base).join("package.json"), r#"{"scripts":{"worktree:setup":"sh run"}}"#)
    .unwrap();
  git(&["-C", &base, "add", "run", "package.json"]);
  git(&["-C", &base, "commit", "-q", "-m", "setup"]);
  git(&["-C", &base, "push", "-q", "origin", "HEAD:main"]);

  let keep = || keep_main_copy(&base, &copy, &installers).unwrap();
  let runs = || std::fs::read_to_string(&ran).unwrap_or_default().lines().count();
  let head = || git(&["-C", &at, "rev-parse", "HEAD"]);

  assert!(keep(), "the copy is made");

  let mark = Path::new(&git(&["-C", &at, "rev-parse", "--absolute-git-dir"])).join("bmo-main-copy");
  let marked = || std::fs::read_to_string(&mark).unwrap();

  assert_eq!((marked(), runs()), (head(), 1));

  std::fs::remove_file(&mark).unwrap();
  assert!(!keep(), "a copy already there is only marked");
  assert_eq!((marked(), runs()), (head(), 1));

  // Moved as the testbed moves it.
  let landed = pushed(&base, "first.txt");

  git(&["-C", &at, "checkout", "-q", "--detach", "--force", &landed]);
  assert!(!keep());
  assert!(!keep());
  assert_eq!((marked(), runs()), (landed.clone(), 2), "set up once");

  let next = pushed(&base, "second.txt");
  let reader = std::fs::File::open(&mark).unwrap();

  reader.lock_shared().unwrap();
  assert!(!keep(), "a copy held still is left for a later pass");
  assert_eq!((head(), runs()), (landed, 2));
  reader.unlock().unwrap();
  std::fs::write(&broken, "").unwrap();
  assert!(keep());
  assert!(!keep());
  assert_eq!((head(), marked(), runs()), (next.clone(), next, 3), "a failed setup is not run again");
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
