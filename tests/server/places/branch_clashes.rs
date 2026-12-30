//! What the work branches of one base clash on (docs/worker-slots.md, 「An item's workspace」).

use std::collections::{BTreeMap, BTreeSet};

use agency_server::places::branch_clashes::{Branch, Pair, branches, later, pairs};

use crate::support::git::{at, git, git_in, init_repository};

const MAIN: &str = "refs/heads/main";

struct Base {
  _home: tempfile::TempDir,
  path: std::path::PathBuf,
}

impl Base {
  // Main holding `a.txt` and `b.txt`, nine lines each.
  fn new() -> Self {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("repo");
    let base = Self { _home: home, path };

    init_repository(&base.path);
    base.commit(&[("a.txt", &lines(&[])), ("b.txt", &lines(&[]))]);
    base
  }

  fn commit(&self, files: &[(&str, &str)]) {
    for (file, text) in files {
      std::fs::write(self.path.join(file), text).unwrap();
    }

    git_in(&self.path, &["add", "-A"]);
    git_in(&self.path, &["commit", "-q", "-m", "work"]);
  }

  fn switch(&self, args: &[&str]) {
    git_in(&self.path, &[&["switch", "-q"], args].concat());
  }

  // `work/<item>` cut from `from`, holding one commit of `files`; main stands checked out after.
  fn work(&self, item: i64, from: &str, files: &[(&str, &str)]) {
    self.switch(&["-c", &format!("work/{item}"), from]);
    self.commit(files);
    self.switch(&["main"]);
  }

  fn read(&self, items: &[i64]) -> (BTreeMap<i64, Branch>, Vec<Pair>) {
    let items: BTreeSet<i64> = items.iter().copied().collect();
    let base = at(&self.path);
    let read = branches(&base, MAIN, &items).unwrap();
    let found = pairs(&base, MAIN, &read).unwrap();

    (read, found)
  }
}

// Nine lines numbered, with those `changed` names replaced.
fn lines(changed: &[(usize, &str)]) -> String {
  (1..=9)
    .map(|at| {
      let line = changed.iter().find(|(line, _)| *line == at);

      line.map_or_else(|| format!("{at}\n"), |(_, text)| format!("{text}\n"))
    })
    .collect()
}

fn set(files: &BTreeSet<String>) -> Vec<&str> {
  files.iter().map(String::as_str).collect()
}

#[test]
fn a_real_clash_is_named_also_where_one_branch_clashes_with_main_on_another_file() {
  let base = Base::new();

  base.work(7, "main", &[("a.txt", &lines(&[(2, "seven")])), ("b.txt", &lines(&[(5, "seven")]))]);
  base.work(8, "main", &[("b.txt", &lines(&[(5, "eight")]))]);
  base.commit(&[("a.txt", &lines(&[(2, "main")]))]);

  let (read, found) = base.read(&[7, 8]);

  assert_eq!(set(&read[&7].main_clash), ["a.txt"]);
  assert!(read[&8].main_clash.is_empty());
  assert_eq!(
    found,
    [Pair {
      items: [7, 8],
      files: vec!["b.txt".into()],
      clash: vec!["b.txt".into()],
      masked: vec![],
    }]
  );
}

#[test]
fn a_file_that_clashes_with_main_appears_in_no_pair() {
  let base = Base::new();

  base.work(7, "main", &[("a.txt", &lines(&[(2, "seven")]))]);
  base.work(8, "main", &[("a.txt", &lines(&[(2, "eight")]))]);
  base.work(9, "main", &[("a.txt", &lines(&[(8, "nine")]))]);
  git_in(&base.path, &["merge", "-q", "--squash", "work/8"]);
  git_in(&base.path, &["commit", "-q", "-m", "eight landed"]);

  let (read, found) = base.read(&[7, 9]);

  assert_eq!(set(&read[&7].main_clash), ["a.txt"]);
  assert_eq!(
    found,
    [Pair {
      items: [7, 9],
      files: vec![],
      clash: vec![],
      masked: vec![],
    }]
  );
}

#[test]
fn two_branches_stacked_on_a_third_share_only_what_each_added() {
  let base = Base::new();

  base.work(5, "main", &[("a.txt", &lines(&[(2, "five")]))]);
  base.work(7, "work/5", &[("b.txt", &lines(&[(2, "seven")]))]);
  base.work(8, "work/5", &[("b.txt", &lines(&[(8, "eight")]))]);

  let shared = |found: &[Pair]| {
    let pair = found.iter().find(|pair| pair.items == [7, 8]).unwrap();

    (pair.files.clone(), pair.clash.clone())
  };
  let (read, found) = base.read(&[5, 7, 8]);

  assert_eq!((read[&7].lower, read[&8].lower, read[&5].lower), (Some(5), Some(5), None));
  assert_eq!(set(&read[&7].own), ["b.txt"]);
  assert_eq!(shared(&found), (vec!["b.txt".into()], vec![]));
  assert_eq!(found.len(), 1, "{found:?}");
  assert_eq!((later(&read, [5, 7]), later(&read, [7, 8])), (Some(7), None));

  // The third one rewritten: the two still stand on what it held.
  base.switch(&["work/5"]);
  std::fs::write(base.path.join("a.txt"), lines(&[(2, "five again")])).unwrap();
  git_in(&base.path, &["commit", "-q", "-a", "--amend", "-m", "rewritten"]);
  base.switch(&["main"]);

  let (read, found) = base.read(&[5, 7, 8]);

  assert_eq!((read[&7].lower, read[&8].lower), (Some(5), Some(5)));
  assert_eq!(set(&read[&8].own), ["b.txt"]);
  assert_eq!(shared(&found), (vec!["b.txt".into()], vec![]));
  assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_rename_against_an_edit_of_the_same_line_is_still_a_clash() {
  let base = Base::new();

  base.switch(&["-c", "work/7"]);
  git(&["-C", &at(&base.path), "mv", "a.txt", "c.txt"]);
  base.commit(&[("c.txt", &lines(&[(2, "seven")]))]);
  base.switch(&["main"]);
  base.work(8, "main", &[("a.txt", &lines(&[(2, "eight")]))]);

  let (_, found) = base.read(&[7, 8]);

  assert_eq!(found[0].files, ["a.txt"]);
  assert_eq!(found[0].clash, ["c.txt"]);
}
