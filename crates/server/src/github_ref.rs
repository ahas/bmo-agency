//! A GitHub repository asked what its ref stands on (docs/person-nodes.md, 「A person's own voices」): the address
//! a person names is read as a `github.com` one, and nothing of the repository is fetched.

use std::process::Stdio;

use axum::http::StatusCode;

use crate::control::Refused;
use crate::places::Ground;

/// The only host a repository is read from.
const GITHUB: &str = "github.com";

const WORD_MOST: usize = 100;

// What the ref of a repository's own default branch is named.
const DEFAULT_REF: &str = "HEAD";

/// The setting naming a mirror of GitHub that is read instead, where one stands on the machine.
const BASE: &str = "BMO_CATALOGUE_GITHUB_BASE";

// The mirror this deployment reads, where it names one.
pub(crate) fn mirror(ground: &Ground) -> Option<String> {
  ground.vars().get(BASE).cloned()
}

/// The repository an address names.
#[derive(Clone, Debug)]
struct Source {
  owner: String,
  name: String,
}

impl Source {
  /// Where the repository is read from. A deployment that mirrors GitHub — air-gapped, or behind its own
  /// proxy — names the folder the mirrors stand in with `BMO_CATALOGUE_GITHUB_BASE`, and each repository is read
  /// from `<base>/<owner>/<name>.git` there; the address a person names is still read as a `github.com` address, and
  /// what is shown of the item is unchanged.
  fn address(&self, base: Option<&str>) -> String {
    match base {
      Some(base) => {
        let base = base.strip_suffix('/').unwrap_or(base).trim();

        // A mirror base is a folder, never a word git would read as an option.
        if base.is_empty() || base.starts_with('-') {
          return String::new();
        }

        format!("{}/{}/{}.git", base, self.owner, self.name)
      }
      None => format!("https://{GITHUB}/{}/{}.git", self.owner, self.name),
    }
  }
}

// One path part of an address: letters, digits, `.`, `_` and `-`, never leading with the last.
pub(crate) fn word(one: &str) -> bool {
  !one.is_empty()
    && one.len() <= WORD_MOST
    && !one.starts_with('-')
    && !matches!(one, "." | "..")
    && one.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

// A ref: a tag, a branch or a commit. git allows almost any printable name; the store keeps to what reads as one
// path of a ref, so no address can carry an option or a credential.
pub(crate) fn git_ref_ok(one: &str) -> bool {
  !one.is_empty()
    && one.len() <= WORD_MOST
    && !one.starts_with(['-', '.', '/'])
    && !one.ends_with(['/', '.'])
    && !one.contains("..")
    && !one.contains("//")
    && one.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
}

/// The address read: `https://github.com/<owner>/<name>`, its `/tree/<ref>` part, the short `<owner>/<name>` and
/// its `<owner>/<name>@<ref>` form, each with or without `.git`. Anything of another host, or carrying a user, a
/// port, a query or a fragment, is refused.
fn parse(text: &str) -> Result<Source, String> {
  let said = text.trim();
  let (rest, named) = match said.split_once("@") {
    Some((rest, git_ref)) if !rest.contains("//") => (rest, Some(git_ref)),
    _ => (said, None),
  };

  let rest = rest
    .trim()
    .trim_start_matches("https://")
    .trim_start_matches("http://")
    .trim_start_matches(format!("{GITHUB}/").as_str())
    .trim_start_matches("github.com/");

  if rest.starts_with('@') || rest.contains('@') || rest.contains("://") || rest.contains('?') {
    return Err(format!("{said:?} is no GitHub repository address"));
  }

  // A copied address may end in a slash or in `.git`; each comes off once, so a repository named for its own
  // `.git` is never cut short. Nothing else stands between the two path parts but a `/tree/<ref>` part.
  let rest = rest.strip_suffix('/').unwrap_or(rest);
  let rest = rest.strip_suffix(".git").unwrap_or(rest);
  let (owner, name, tree) = match rest.split('/').collect::<Vec<_>>().as_slice() {
    [owner, name] => (*owner, *name, None),
    [owner, name, "tree", git_ref] => (*owner, *name, Some(*git_ref)),
    _ => return Err(format!("{said:?} names no <owner>/<name> repository of {GITHUB}")),
  };

  // A `/tree/<ref>` address keeps its ref; the `@<ref>` form already gave theirs up.
  let git_ref = match (tree.filter(|one| !one.is_empty()), named) {
    (tree, None) => tree,
    (_, git_ref) => git_ref,
  };

  if !word(owner) || !word(name) {
    return Err(format!("{said:?} names no repository of {GITHUB}"));
  }

  if let Some(git_ref) = git_ref.filter(|one| !git_ref_ok(one)) {
    return Err(format!("{git_ref:?} is no ref of {GITHUB}"));
  }

  Ok(Source {
    owner: owner.to_owned(),
    name: name.to_owned(),
  })
}

// One git word, asked of no repository on this machine.
async fn git(words: &[&str]) -> Result<String, Refused> {
  let ran = tokio::process::Command::new("git")
    .args(words)
    .env("GIT_TERMINAL_PROMPT", "0")
    .stdin(Stdio::null())
    .output()
    .await
    .map_err(|why| refused(format!("git: {why}")))?;

  if !ran.status.success() {
    return Err(refused(format!(
      "git {}: {}",
      words.first().copied().unwrap_or_default(),
      String::from_utf8_lossy(&ran.stderr).trim()
    )));
  }

  Ok(String::from_utf8_lossy(&ran.stdout).trim().to_owned())
}

fn refused(why: String) -> Refused {
  Refused::new(StatusCode::BAD_REQUEST, why)
}

// Whether a ref names a commit rather than a tag or a branch.
fn is_commit(one: &str) -> bool {
  (7..=40).contains(&one.len()) && one.chars().all(|c| c.is_ascii_hexdigit())
}

// What the repository's ref stands on now, without its files.
pub(crate) async fn looked(repository: &str, git_ref: &str, base: Option<&str>) -> Result<String, Refused> {
  let source = parse(repository).map_err(refused)?;
  let address = source.address(base);
  let wanted = if git_ref == DEFAULT_REF { "HEAD" } else { git_ref };
  // git matches a pattern against the end of a ref's name, so the ref asked is picked out by its whole name: a
  // branch, else a tag, an annotated one by the commit it stands on, which is what files are read at.
  let peeled = format!("{wanted}^{{}}");
  let said = git(&["ls-remote", &address, wanted, &peeled]).await?;
  let names = match wanted {
    "HEAD" => vec!["HEAD".to_owned()],
    wanted => vec![
      format!("refs/heads/{wanted}"),
      format!("refs/tags/{peeled}"),
      format!("refs/tags/{wanted}"),
      wanted.to_owned(),
    ],
  };
  let answered: Vec<(&str, &str)> = said.lines().filter_map(|line| line.split_once('\t')).collect();

  names
    .iter()
    .find_map(|name| answered.iter().find(|(_, held)| held == name))
    .map(|(commit, _)| *commit)
    .filter(|commit| is_commit(commit))
    .map(str::to_owned)
    .ok_or_else(|| refused(format!("{repository} answers no commit of {git_ref}")))
}
