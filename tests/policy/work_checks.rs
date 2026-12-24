//! The checks a store is seeded with (docs/job-review.md, "The worker's word that the work is done"): the
//! policy reads, and each default command passes and fails on a repository made for it.

use std::path::Path;
use std::process::Command;

use policy::work_checks::*;
use regex::Regex;
use tempfile::TempDir;

// Two syllables of Hangul, built from their code points so no source line holds them.
fn hangul() -> String {
  [0xd55c, 0xae00].iter().map(|code| char::from_u32(*code).unwrap()).collect()
}

fn command_of(name: &str) -> &'static str {
  &WORK_CHECKS
    .seed
    .iter()
    .find(|seed| seed.name == name)
    .unwrap_or_else(|| panic!("no seed {name}"))
    .command
}

fn git(dir: &Path, args: &[&str]) -> String {
  let out = Command::new("git")
    .args([
      "-c",
      "user.name=tester",
      "-c",
      "user.email=tester@example.com",
      "-c",
      "commit.gpgsign=false",
    ])
    .args(args)
    .current_dir(dir)
    .output()
    .unwrap();

  assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));

  String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn write(dir: &Path, files: &[(&str, &str)]) {
  for (name, text) in files {
    let path = dir.join(name);

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
  }
}

// A repository whose `main` holds the base commit and whose `work` branch stands on it.
struct Repo {
  dir: TempDir,
}

impl Repo {
  fn new(base: &[(&str, &str)]) -> Repo {
    let dir = TempDir::new().unwrap();

    git(dir.path(), &["init", "-q", "-b", "main"]);
    write(dir.path(), base);
    write(dir.path(), &[("base.txt", "base")]);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "Base"]);
    git(dir.path(), &["checkout", "-q", "-b", "work"]);

    Repo { dir }
  }

  fn path(&self) -> &Path {
    self.dir.path()
  }

  fn on_main(&self, files: &[(&str, &str)], message: &str) {
    git(self.path(), &["checkout", "-q", "main"]);
    write(self.path(), files);
    git(self.path(), &["add", "-A"]);
    git(self.path(), &["commit", "-q", "--allow-empty", "-m", message]);
    git(self.path(), &["checkout", "-q", "work"]);
  }

  fn on_work(&self, files: &[(&str, &str)], message: &str) {
    write(self.path(), files);
    git(self.path(), &["add", "-A"]);
    git(self.path(), &["commit", "-q", "--allow-empty", "-m", message]);
  }

  fn commit(&self) -> String {
    git(self.path(), &["rev-parse", "work"])
  }

  fn main(&self) -> String {
    git(self.path(), &["rev-parse", "main"])
  }

  fn passes(&self, name: &str) -> bool {
    self.passes_with(name, &[], None)
  }

  fn passes_with(&self, name: &str, env: &[(&str, &str)], path: Option<&Path>) -> bool {
    let search = match path {
      Some(extra) => format!("{}:{}", extra.display(), std::env::var("PATH").unwrap()),
      None => std::env::var("PATH").unwrap(),
    };
    // The suite moves a test's HOME and names the toolchain's own homes beside it.
    let toolchain = ["RUSTUP_HOME", "CARGO_HOME"]
      .into_iter()
      .filter_map(|name| Some((name, std::env::var_os(name)?)));
    let status = Command::new("sh")
      .args(["-c", command_of(name)])
      .current_dir(self.path())
      .env_clear()
      .envs(toolchain)
      .env("PATH", search)
      .env("HOME", std::env::var("HOME").unwrap())
      .env("BMO_CHECK_REPOSITORY", "tested")
      .env("BMO_CHECK_COMMIT", self.commit())
      .env("BMO_CHECK_MAIN", self.main())
      .envs(env.iter().copied())
      .output()
      .unwrap()
      .status;

    status.success()
  }
}

#[test]
fn the_rules_read_and_every_seed_is_one_of_the_six() {
  assert!(Regex::new(&WORK_CHECKS.name_pattern).is_ok());

  let names: Vec<&str> = WORK_CHECKS.seed.iter().map(|seed| seed.name.as_str()).collect();

  assert_eq!(
    names,
    [
      "passing-record",
      "new-commit",
      "migration-numbers",
      "version-numbers",
      "lock-files",
      "commit-language"
    ]
  );

  let marks = Regex::new(r"\{([a-z_]+)\}").unwrap();

  for seed in &WORK_CHECKS.seed {
    assert!(Regex::new(&WORK_CHECKS.name_pattern).unwrap().is_match(&seed.name));
    assert!(
      seed.name.len() <= WORK_CHECKS.name_most && seed.label.chars().count() <= WORK_CHECKS.label_most
    );
    assert!(seed.command.chars().count() <= WORK_CHECKS.command_most);
    assert!(seed.words.chars().count() <= WORK_CHECKS.words_most);
    assert!(seed.timeout_seconds > 0 && seed.timeout_seconds <= WORK_CHECKS.timeout_most);
    assert!(
      seed.repositories.is_empty() && seed.enabled,
      "{} is for every repository and on",
      seed.name
    );
    assert_eq!(seed.once, seed.name == "new-commit", "{}", seed.name);

    for mark in marks.captures_iter(&seed.words) {
      assert!(
        ["repository", "path", "commit", "output"].contains(&&mark[1]),
        "{} names {}",
        seed.name,
        &mark[1]
      );
    }
  }
}

fn fake_testbed(recorded: Option<&str>) -> TempDir {
  let dir = TempDir::new().unwrap();
  let script = dir.path().join("bmo-testbed");

  std::fs::write(&script, "#!/bin/sh\nfor last; do :; done\n[ -f \"$(dirname \"$0\")/record-$last\" ]\n")
    .unwrap();
  Command::new("chmod").arg("755").arg(&script).status().unwrap();

  if let Some(commit) = recorded {
    std::fs::write(dir.path().join(format!("record-{commit}")), "").unwrap();
  }

  dir
}

#[test]
fn passing_record_passes_without_a_testbed_file_and_fails_without_a_record() {
  let bare = Repo::new(&[]);
  let none = fake_testbed(None);

  assert!(bare.passes_with("passing-record", &[], Some(none.path())));

  let held = Repo::new(&[("testbed.toml", "")]);

  assert!(!held.passes_with("passing-record", &[], Some(none.path())));

  let recorded = fake_testbed(Some(&held.commit()));

  assert!(held.passes_with("passing-record", &[], Some(recorded.path())));
}

#[test]
fn new_commit_fails_only_where_a_judged_job_has_no_new_commit() {
  let repo = Repo::new(&[]);
  let first = r#"[{"repository":"a","commit":"c1","changed":true,"judged":null}]"#;
  let same = r#"[{"repository":"a","commit":"c1","changed":true,"judged":"c1"},{"repository":"b","commit":"c2","changed":false,"judged":"c2"}]"#;
  let moved = r#"[{"repository":"a","commit":"c3","changed":true,"judged":"c1"}]"#;
  let other_moved = r#"[{"repository":"a","commit":"c1","changed":true,"judged":"c1"},{"repository":"b","commit":"c4","changed":true,"judged":"c2"}]"#;

  assert!(repo.passes_with("new-commit", &[("BMO_CHECK_REPOSITORIES", first)], None));
  assert!(!repo.passes_with("new-commit", &[("BMO_CHECK_REPOSITORIES", same)], None));
  assert!(repo.passes_with("new-commit", &[("BMO_CHECK_REPOSITORIES", moved)], None));
  assert!(repo.passes_with("new-commit", &[("BMO_CHECK_REPOSITORIES", other_moved)], None));

  let earlier = repo.main();
  repo.on_main(&[], "Main moves on");
  repo.on_work(&[], "Work never merged");
  let main = repo.main();
  let unmerged = repo.commit();
  let path = repo.path().to_str().unwrap();
  let told = |changed: bool, commit: &str, judged: &str| {
    format!(
      r#"{{"repository":"a","path":"{path}","commit":"{commit}","main":"{main}","changed":{changed},"judged":"{judged}"}}"#
    )
  };
  let passes = |told: &[String]| {
    repo.passes_with("new-commit", &[("BMO_CHECK_REPOSITORIES", &format!("[{}]", told.join(",")))], None)
  };

  assert!(passes(&[told(false, &main, &main)]), "no change since the verdict");
  assert!(passes(&[told(false, &main, &earlier)]), "main moved on past the judged commit");
  assert!(!passes(&[told(false, &main, &unmerged)]), "the judged work was dropped");
  assert!(
    !passes(&[told(true, &unmerged, &unmerged), told(false, &main, &main)]),
    "a changed repository still at its judged commit"
  );
}

#[test]
fn migration_numbers_fail_where_main_holds_the_number_under_another_name() {
  let repo = Repo::new(&[]);

  repo.on_main(&[("db/migrations/m20280112_000001_a.rs", "")], "Main migration");
  repo.on_work(&[("db/migrations/m20280112_000001_b.rs", "")], "Same number");
  assert!(!repo.passes("migration-numbers"));

  let free = Repo::new(&[]);

  free.on_main(&[("db/migrations/m20280112_000001_a.rs", "")], "Main migration");
  free.on_work(&[("db/migrations/m20280113_000001_b.rs", "")], "Next number");
  assert!(free.passes("migration-numbers"));
}

#[test]
fn version_numbers_fail_where_main_already_took_the_raised_version() {
  let manifest = |version: &str| format!("[package]\nname = \"a\"\nversion = \"{version}\"\n");
  let repo = Repo::new(&[("Cargo.toml", &manifest("1.0.0"))]);

  repo.on_main(&[("Cargo.toml", &manifest("1.1.0"))], "Main raises");
  repo.on_work(&[("Cargo.toml", &manifest("1.1.0"))], "Work raises the same");
  assert!(!repo.passes("version-numbers"));

  let free = Repo::new(&[("Cargo.toml", &manifest("1.0.0"))]);

  free.on_main(&[("Cargo.toml", &manifest("1.1.0"))], "Main raises");
  free.on_work(&[("Cargo.toml", &manifest("1.2.0"))], "Work raises past it");
  assert!(free.passes("version-numbers"));
}

#[test]
fn lock_files_fail_where_a_lock_does_not_match_its_manifest() {
  let manifest =
    |version: &str| format!("[package]\nname = \"a\"\nversion = \"{version}\"\nedition = \"2021\"\n");
  let repo = Repo::new(&[("src/lib.rs", ""), ("Cargo.toml", &manifest("0.1.0"))]);
  let lock = |version: &str| {
    format!(
      "# This file is automatically @generated by Cargo.\n# It is not intended for manual editing.\nversion = 4\n\n[[package]]\nname = \"a\"\nversion = \"{version}\"\n"
    )
  };

  repo.on_work(&[("Cargo.toml", &manifest("0.2.0")), ("Cargo.lock", &lock("0.1.0"))], "Lock behind");
  assert!(!repo.passes("lock-files"));

  repo.on_work(&[("Cargo.lock", &lock("0.2.0"))], "Lock caught up");
  assert!(repo.passes("lock-files"));

  let untouched = Repo::new(&[]);

  untouched.on_work(&[("note.txt", "x")], "No manifest");
  assert!(untouched.passes("lock-files"));
}

// A repository whose main holds `written` messages with Hangul among its last 50 commits.
fn spoken(written: usize) -> Repo {
  let repo = Repo::new(&[]);

  for number in 0..49 {
    let message = if number < written {
      format!("{} {number}", hangul())
    } else {
      format!("English {number}")
    };

    repo.on_main(&[], &message);
  }

  repo
}

#[test]
fn commit_language_fails_on_hangul_where_main_is_not_written_in_it() {
  for written in [0, 2] {
    let repo = spoken(written);

    repo.on_work(&[], "An English message");
    assert!(repo.passes("commit-language"), "{written} of main: English passes");

    repo.on_work(&[], &format!("{} message", hangul()));
    assert!(!repo.passes("commit-language"), "{written} of main: Hangul fails");
  }
}

#[test]
fn commit_language_passes_hangul_where_a_fifth_of_mains_commits_hold_it() {
  let repo = spoken(10);

  repo.on_work(&[], &format!("{} message", hangul()));
  assert!(repo.passes("commit-language"));

  let short = spoken(9);

  short.on_work(&[], &format!("{} message", hangul()));
  assert!(!short.passes("commit-language"));
}
