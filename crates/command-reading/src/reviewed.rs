//! Whether a commit is the code a pull-request review job reviews (docs/live-claude-guard.md). What git cannot
//! answer is no: the guard this opens a way through refuses what it cannot tell.

/// What git answers in a folder, or why it failed.
pub type Git<'a> = &'a dyn Fn(&str, &[&str]) -> Result<String, String>;

/// A review item's word on the code under review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
  /// The head the item was filed for, where it names one.
  pub head: Option<String>,
}

// Where `origin`'s main stands, the first of them a repository has.
const MAINS: [&str; 3] =
  ["refs/remotes/origin/HEAD", "refs/remotes/origin/main", "refs/remotes/origin/master"];

/// Whether `commit`, as `git` in `folder` reads it, is code under `review`: not in `origin`'s main, and no earlier
/// commit of the head the review was filed for.
pub fn is_reviewed(folder: &str, commit: &str, review: &Review, git: Git<'_>) -> bool {
  let Some(commit) = resolved(folder, commit, git) else { return false };
  let Some(main) = MAINS.iter().find_map(|name| resolved(folder, name, git)) else {
    return false;
  };

  if !is_outside(folder, &commit, &main, git) {
    return false;
  }

  match &review.head {
    None => true,
    Some(head) => resolved(folder, head, git)
      .is_some_and(|head| commit == head || is_outside(folder, &commit, &head, git)),
  }
}

fn resolved(folder: &str, name: &str, git: Git<'_>) -> Option<String> {
  git(folder, &["rev-parse", "--verify", "--end-of-options", &format!("{name}^{{commit}}")]).ok()
}

// Whether `tip` does not reach `commit`. Asked as a listing, since `merge-base --is-ancestor` fails alike for
// no and for an error.
fn is_outside(folder: &str, commit: &str, tip: &str, git: Git<'_>) -> bool {
  git(folder, &["rev-list", "--max-count=1", commit, &format!("^{tip}")])
    .is_ok_and(|listed| !listed.is_empty())
}
