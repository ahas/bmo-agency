//! The text of the repository holds no Hangul outside the prompts, the README's translations and the console's
//! own documents, and no personal literal anywhere. The prompts are where Korean stands for the agents, since it
//! is what they are told and answer in, and the store's tests keep copies of released prompts that hold it too; the README at the root comes in English, Korean, Japanese and Chinese;
//! and the console's wording guide and the account service's and console's documents hold the Korean a person
//! reads on the console. A personal literal is passed where it stands only as a public git dependency's address
//! or as part of the default pipeline's name.
//!
//! A personal literal is read off the machine the test runs on rather than written here, since a list of
//! them would itself be one: the account's name where its home is a person's, the machine's host name and
//! the e-mail address git commits under. A runner GitHub lends for one job is nobody's, so nothing is read
//! off it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What is built, fetched or kept by tools rather than written: directories, and a worktree's `.git`
/// pointer file at the root, which is no file of the repository.
const NOT_WRITTEN: &[&str] = &[".git", "target", "node_modules"];

/// The folders of code, tests and documents, which hold no Hangul.
const ENGLISH: &[&str] = &["crates", "tools", "packages", "tests", "policy", "deploy", "docs"];

/// The README's language line and its translations at the root, which name and hold the other languages.
fn readme(path: &Path) -> bool {
  path.parent() == Some(root().as_path())
    && path
      .file_name()
      .and_then(|name| name.to_str())
      .is_some_and(|name| name.starts_with("README") && name.ends_with(".md"))
}

/// The folder of prompts, read for personal literals alone.
const PROMPTS: &str = "prompts";

/// The copies of prompts as a release gave them, which the store's tests keep and which hold Korean as the prompts
/// do.
const RELEASED_PROMPTS: &str = "tests/store/released/";

/// The documents that state the words a person reads on the console, which stand in Korean: the console's
/// wording guide and the account service's and console's documents. Like the prompts, they hold Korean on
/// purpose, for the console answers a person in it; every other document is English.
const KOREAN_DOCUMENTS: &[&str] = &[
  "WORDING.md",
  "docs/accounts.md",
  "docs/boundary.md",
  "docs/checks.md",
  "docs/inventory.md",
  "docs/language-pack.md",
  "docs/web.md",
];

fn relative(path: &Path) -> String {
  path.strip_prefix(root()).unwrap_or(path).display().to_string()
}

/// Whether the owner's account name stands in a line only as a public git dependency's address on GitHub,
/// published under it — a dependency's address the repository names to fetch it, not a personal detail.
fn dependency_address(line: &str, literal: &str) -> bool {
  let lowered = line.to_lowercase();

  lowered.contains(&format!("github.com/{literal}/"))
    && lowered.match_indices(literal).all(|(at, _)| lowered[..at].ends_with("github.com/"))
}

fn root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every text file under `dir`, a file that is not UTF-8 passed over.
fn texts(dir: &Path, found: &mut Vec<(PathBuf, String)>) {
  let Ok(entries) = std::fs::read_dir(dir) else {
    return;
  };

  for entry in entries.flatten() {
    let path = entry.path();

    if path.is_dir() {
      if !NOT_WRITTEN.iter().any(|skip| entry.file_name() == *skip) {
        texts(&path, found);
      }
    } else if let Ok(text) = std::fs::read_to_string(&path) {
      found.push((path, text));
    }
  }
}

/// The files at the root, and those of the folders named.
fn files(folders: &[&str]) -> Vec<(PathBuf, String)> {
  let mut found = Vec::new();

  for entry in std::fs::read_dir(root()).expect("the root reads").flatten() {
    let path = entry.path();

    if path.is_file()
      && !NOT_WRITTEN.iter().any(|skip| entry.file_name() == *skip)
      && let Ok(text) = std::fs::read_to_string(&path)
    {
      found.push((path, text));
    }
  }

  for folder in folders {
    texts(&root().join(folder), &mut found);
  }

  found
}

fn hangul(one: char) -> bool {
  matches!(one, '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{A960}'..='\u{A97F}' | '\u{AC00}'..='\u{D7FF}')
}

fn shown(path: &Path, line: usize) -> String {
  format!("{}:{line}", path.strip_prefix(root()).unwrap_or(path).display())
}

/// The account's name, where its home stands under `/home`: a person's account rather than a service's.
fn account() -> Option<String> {
  // SAFETY: getpwuid reads the password database for this process's own user; the record it returns is
  // copied out before any other call could overwrite it.
  let record = unsafe { libc::getpwuid(libc::getuid()) };

  if record.is_null() {
    return None;
  }

  // SAFETY: a non-null record carries NUL-terminated name and home strings.
  let (name, home) = unsafe {
    (
      std::ffi::CStr::from_ptr((*record).pw_name).to_string_lossy().into_owned(),
      std::ffi::CStr::from_ptr((*record).pw_dir).to_string_lossy().into_owned(),
    )
  };

  Path::new(&home).starts_with("/home").then_some(name)
}

fn host() -> Option<String> {
  let name = std::fs::read_to_string("/proc/sys/kernel/hostname").ok()?.trim().to_owned();

  (name != "localhost").then_some(name)
}

fn committer() -> Option<String> {
  let output = Command::new("git")
    .args(["config", "user.email"])
    .current_dir(root())
    .stdin(Stdio::null())
    .output()
    .ok()?;
  let address = String::from_utf8_lossy(&output.stdout).trim().to_owned();

  (output.status.success() && !address.is_empty()).then_some(address)
}

/// The personal literals of this machine, each long enough to be told from a word by itself. None where
/// `runner_environment`, the value of `RUNNER_ENVIRONMENT`, says GitHub hosts it.
fn personal(runner_environment: Option<&str>) -> Vec<String> {
  if runner_environment == Some("github-hosted") {
    return Vec::new();
  }

  [account(), host(), committer()]
    .into_iter()
    .flatten()
    .map(|literal| literal.to_lowercase())
    .filter(|literal| literal.chars().count() >= 4)
    .collect()
}

/// Whether `literal` stands in `line` as a word of its own, not inside a longer one.
fn holds(line: &str, literal: &str) -> bool {
  let line = line.to_lowercase();
  let word = |at: Option<char>| at.is_some_and(|one| one.is_alphanumeric() || one == '_' || one == '-');

  line.match_indices(literal).any(|(at, _)| {
    !word(line[..at].chars().next_back()) && !word(line[at + literal.len()..].chars().next())
  })
}

#[test]
fn no_code_test_or_document_holds_hangul() {
  let mut found = Vec::new();

  for (path, text) in files(ENGLISH) {
    let at = relative(&path);

    if readme(&path) || KOREAN_DOCUMENTS.contains(&at.as_str()) || at.starts_with(RELEASED_PROMPTS) {
      continue;
    }

    for (index, line) in text.lines().enumerate() {
      if line.chars().any(hangul) {
        found.push(shown(&path, index + 1));
      }
    }
  }

  assert!(found.is_empty(), "Hangul outside the prompts and the console's documents: {found:#?}");
}

/// The license's copyright line, which names its holder by the owner's public handle, the one place a
/// personal literal is written on purpose.
fn holder_line(path: &Path, line: &str) -> bool {
  path == root().join("LICENSE") && line.starts_with("Copyright (c) ")
}

/// A line without the default pipeline's name: a product name the policy ships, which holds the account name of
/// the machine of whoever chose it.
fn without_pipeline_name(line: &str) -> String {
  line.replace(&policy::job_review::JOB_REVIEW.pipeline.name, "")
}

#[test]
fn no_file_holds_a_personal_literal() {
  let runner_environment = std::env::var("RUNNER_ENVIRONMENT").ok();
  let literals = personal(runner_environment.as_deref());
  let mut folders = ENGLISH.to_vec();
  folders.push(PROMPTS);
  let mut found = Vec::new();

  for (path, text) in files(&folders) {
    for (index, line) in text.lines().enumerate().filter(|(_, line)| !holder_line(&path, line)) {
      for literal in &literals {
        if !dependency_address(line, literal) && holds(&without_pipeline_name(line), literal) {
          found.push(format!("{}: {literal}", shown(&path, index + 1)));
        }
      }
    }
  }

  assert!(found.is_empty(), "personal literals: {found:#?}");
}

#[test]
fn a_github_hosted_runner_alone_is_nobodys() {
  assert!(personal(Some("github-hosted")).is_empty());
  assert!(personal(Some("self-hosted")) == personal(None));
}

#[test]
fn a_literal_is_found_as_a_word_alone() {
  assert!(holds("the path /home/someone/.local", "someone"));
  assert!(holds("Someone wrote it", "someone"));
  assert!(!holds("everyone", "someone"));
  assert!(!holds("someones_file", "someone"));
  assert!(hangul('\u{D55C}'));
  assert!(!hangul('「'));
}
