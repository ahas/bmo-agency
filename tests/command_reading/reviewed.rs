//! Which commit a pull-request review job may stand up: the pull request's code, never main's nor what the head
//! it was filed for has passed, and nothing where git cannot tell.

use agency_server::places::checkouts::git_at;
use command_reading::reviewed::{Review, is_reviewed};

use crate::support::git::{at, git};

struct Repository {
  folder: tempfile::TempDir,
}

impl Repository {
  fn new() -> Self {
    let repository = Self {
      folder: tempfile::tempdir().unwrap(),
    };

    repository.git(&["init", "--quiet", "--initial-branch=main"]);
    repository
  }

  fn git(&self, args: &[&str]) -> String {
    let folder = at(self.folder.path());
    let mut all = vec!["-C", folder.as_str()];

    all.extend_from_slice(args);
    git(&all)
  }

  fn commit(&self, subject: &str) -> String {
    self.git(&["commit", "--quiet", "--allow-empty", "-m", subject]);
    self.git(&["rev-parse", "HEAD"])
  }

  fn is_reviewed(&self, commit: &str, head: Option<&str>) -> bool {
    let review = Review {
      head: head.map(str::to_owned),
    };

    is_reviewed(&at(self.folder.path()), commit, &review, &git_at)
  }
}

#[test]
fn the_pull_request_s_code_is_the_reviewed_one_and_older_code_is_not() {
  let repository = Repository::new();
  let fork = repository.commit("fork");

  repository.git(&["switch", "--quiet", "-c", "pull"]);
  let earlier = repository.commit("earlier");
  let head = repository.commit("head");

  repository.git(&["switch", "--quiet", "main"]);
  let main = repository.commit("main goes on");

  repository.git(&["update-ref", "refs/remotes/origin/main", &main]);
  repository.git(&["switch", "--quiet", "--detach", &head]);
  repository.git(&["merge", "--quiet", "--no-edit", &main]);
  let merged = repository.git(&["rev-parse", "HEAD"]);

  for filed in [Some(head.as_str()), None] {
    assert!(repository.is_reviewed(&head, filed), "the head");
    assert!(repository.is_reviewed(&merged, filed), "the head with main merged in");
    assert!(!repository.is_reviewed(&main, filed), "main");
    assert!(!repository.is_reviewed("origin/main", filed), "main by its ref");
    assert!(!repository.is_reviewed(&fork, filed), "where it forked");
    assert!(!repository.is_reviewed("refs/pull/1/head", filed), "a ref that is not there");
  }

  assert!(!repository.is_reviewed(&earlier, Some(&head)), "behind the filed head");
  assert!(repository.is_reviewed(&earlier, None), "no head filed to be behind");
  assert!(!repository.is_reviewed(&head, Some(&"0".repeat(40))), "a filed head git does not hold");
}

#[test]
fn nothing_is_the_reviewed_code_where_origin_has_no_main() {
  let repository = Repository::new();

  repository.commit("fork");
  repository.git(&["switch", "--quiet", "-c", "pull"]);
  let head = repository.commit("head");

  assert!(!repository.is_reviewed(&head, None));
}
