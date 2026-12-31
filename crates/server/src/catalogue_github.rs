//! The store's road to a GitHub repository (docs/person-nodes.md, 「Installing from a repository」): what a person
//! names by its address is read at a ref, shown whole before anything is kept — its manifest, its icon, its
//! publisher and what it contributes — and then shared into the company's catalogue as the installer's own item,
//! aimed at the installer alone, and installed for them. What it came from is kept pinned to its commit, so the
//! store can tell the person the repository has moved on and move the copy onto the new version when they say so.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Stdio;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bmo_agency_client::{CatalogueApp, CatalogueOrigin, CataloguePreview};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use crate::catalogue::{self, Asks, Fault, Part, Reader};
use crate::catalogue_index::{self, Standing};
use crate::catalogue_pictures;
use crate::installed_items;
use crate::order::Entry;
use crate::personal_apps;
use crate::places::Ground;

/// The only host the store reads a repository from.
const GITHUB: &str = "github.com";

// The bounds of what one repository may bring.
const WORD_MOST: usize = 100;
pub(crate) const FILE_MOST: usize = 512 * 1024;
pub(crate) const FILES_MOST: usize = 500;
// A PNG or JPEG, an introduction picture at its largest.
const PICTURE_MOST: usize = 2 * 1024 * 1024;

// How long a row's look upstream stands before the store looks again.
const LOOK_AFTER: i64 = 6 * 60 * 60 * 1000;

// The most bytes one bundle may hold, which is what the tool host keeps of a shared item's source.
pub(crate) const BUNDLE_MOST: usize = 8 * 1024 * 1024;

// What a row names the ref of an install that followed the repository's own default branch.
const DEFAULT_REF: &str = "HEAD";

/// The setting naming a mirror of GitHub the store clones from, where one stands on the machine.
const BASE: &str = "BMO_CATALOGUE_GITHUB_BASE";

// The mirror this deployment reads, where it names one.
pub(crate) fn mirror(ground: &Ground) -> Option<String> {
  ground.vars().get(BASE).cloned()
}

/// A repository the store is asked for: `owner/name` and the ref it names, where the address gives one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
  pub owner: String,
  pub name: String,
  pub git_ref: Option<String>,
}

impl Source {
  /// Where the repository is cloned from. A deployment that mirrors GitHub — air-gapped, or behind its own
  /// proxy — names the folder the mirrors stand in with `BMO_CATALOGUE_GITHUB_BASE`, and each repository is cloned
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

  /// What the store names an installed version by: the commit it stands on. The ref it followed stands beside
  /// the row, so an update reads as a version of its own even where the ref never changed its name.
  fn version(&self, commit: &str) -> String {
    commit.chars().take(12).collect()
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
pub fn parse(text: &str) -> Result<Source, String> {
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
    git_ref: git_ref.map(str::to_owned),
  })
}

// One git word of the store's own, run where it stages a repository. A partial clone fetches a missing blob the
// moment a word reads it, so no word may.
async fn git_bytes(folder: Option<&Path>, words: &[&str], input: Vec<u8>) -> Result<Vec<u8>, Fault> {
  let failed = |why: std::io::Error| Fault::BadRequest(format!("git: {why}"));
  let mut run = tokio::process::Command::new("git");

  if let Some(folder) = folder {
    run.current_dir(folder);
  }

  let mut child = run
    .args(words)
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("GIT_NO_LAZY_FETCH", "1")
    .env("GIT_LFS_SKIP_SMUDGE", "1")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(failed)?;
  let stdin = child.stdin.take();
  // Fed while the output is read, so neither pipe fills with no one at its other end.
  let fed = async {
    match stdin {
      Some(mut stdin) => stdin.write_all(&input).await,
      None => Ok(()),
    }
  };
  let (fed, ran) = tokio::join!(fed, child.wait_with_output());
  let ran = ran.map_err(failed)?;

  if !ran.status.success() {
    return Err(Fault::BadRequest(format!(
      "git {}: {}",
      words.first().copied().unwrap_or_default(),
      String::from_utf8_lossy(&ran.stderr).trim()
    )));
  }

  fed.map_err(failed)?;
  Ok(ran.stdout)
}

async fn git(folder: Option<&Path>, words: &[&str]) -> Result<String, Fault> {
  let said = git_bytes(folder, words, Vec::new()).await?;

  Ok(String::from_utf8_lossy(&said).trim().to_owned())
}

// The files of the staged commit written into the folder, those the clone left out aside; answers the paths left
// out.
async fn unpack(folder: &Path) -> Result<BTreeSet<String>, Fault> {
  let listed = git(Some(folder), &["rev-list", "--objects", "--missing=print", "HEAD"]).await?;
  let missing: BTreeSet<&str> = listed.lines().filter_map(|line| line.strip_prefix('?')).collect();

  git(Some(folder), &["read-tree", "HEAD"]).await?;

  let entries =
    git_bytes(Some(folder), &["ls-tree", "-r", "-z", "--full-tree", "HEAD"], Vec::new()).await?;
  let mut present = Vec::new();
  let mut left = BTreeSet::new();

  // Each entry is `<mode> <type> <object>\t<path>`. A link and a submodule are nothing of an item.
  for entry in entries.split(|byte| *byte == 0).filter(|entry| !entry.is_empty()) {
    let Some(tab) = entry.iter().position(|byte| *byte == b'\t') else {
      continue;
    };
    let (said, path) = (String::from_utf8_lossy(&entry[..tab]), &entry[tab + 1..]);
    let mut words = said.split(' ');
    let (Some(mode), Some("blob"), Some(object)) = (words.next(), words.next(), words.next()) else {
      continue;
    };

    if mode == "120000" {
      continue;
    }

    if missing.contains(object) {
      left.insert(String::from_utf8_lossy(path).into_owned());
    } else {
      present.extend_from_slice(path);
      present.push(0);
    }
  }

  git_bytes(Some(folder), &["checkout-index", "-z", "--stdin"], present).await?;
  Ok(left)
}

/// A repository's source bundle: its text files by path and its PNG and JPEG files in base64.
#[derive(Default)]
struct Sources {
  files: BTreeMap<String, String>,
  pictures: BTreeMap<String, String>,
}

fn raster_path(path: &str) -> bool {
  path.rsplit_once('.').is_some_and(|(_, extension)| {
    ["png", "jpg", "jpeg"].iter().any(|one| extension.eq_ignore_ascii_case(one))
  })
}

// The repository's files, as the source bundle the catalogue keeps: every text file of the working tree by its path
// and every PNG or JPEG among its pictures, its `.git` and other binaries left out, the whole held to the bundle's
// bounds. The paths of the files past the size one may hold are answered beside it, none of them taken in.
fn tree(folder: &Path) -> Result<(Sources, BTreeSet<String>), Fault> {
  let mut sources = Sources::default();
  let mut large = BTreeSet::new();
  let mut next = vec![folder.to_path_buf()];
  let mut bytes = 0;

  while let Some(dir) = next.pop() {
    for entry in
      std::fs::read_dir(&dir).map_err(|why| Fault::BadRequest(format!("{}: {why}", dir.display())))?
    {
      let entry = entry.map_err(|why| Fault::BadRequest(why.to_string()))?;
      let path = entry.path();
      let name = entry.file_name().to_string_lossy().into_owned();

      if name == ".git" {
        continue;
      }

      // A repository may hold a link, and a link is nothing of the item: followed, it reads a file of the
      // machine into a bundle shared with a company, or walks the store round a circle of its own making.
      let kind = entry
        .file_type()
        .map_err(|why| Fault::BadRequest(format!("{}: {why}", path.display())))?;

      if kind.is_symlink() {
        continue;
      }

      if kind.is_dir() {
        next.push(path);
        continue;
      }

      let inside = path
        .strip_prefix(folder)
        .map_err(|_| Fault::BadRequest("a file stands outside the repository".to_owned()))?
        .to_string_lossy()
        .replace('\\', "/");

      if inside.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
        return Err(Fault::BadRequest(format!("{inside} is no path of a bundle")));
      }

      // What a repository holds is bounded before any of it is taken in, kept file or not: a binary the bundle
      // leaves out still stands in the clone.
      let held =
        std::fs::metadata(&path).map_err(|why| Fault::BadRequest(format!("{}: {why}", path.display())))?;

      if !held.is_file() {
        return Err(Fault::BadRequest(format!("{} is no file of an item", path.display())));
      }

      let raster = raster_path(&inside);

      if held.len() as usize > if raster { PICTURE_MOST } else { FILE_MOST } {
        large.insert(inside);
        continue;
      }

      let text =
        std::fs::read(&path).map_err(|why| Fault::BadRequest(format!("{}: {why}", path.display())))?;

      bytes += text.len();

      if bytes > BUNDLE_MOST {
        return Err(Fault::BadRequest(format!("the repository holds more than {BUNDLE_MOST} bytes")));
      }

      if raster {
        sources.pictures.insert(inside, STANDARD.encode(text));
        continue;
      }

      let Ok(text) = String::from_utf8(text) else {
        // An item's files are text; a binary the catalogue could not keep is left out rather than mangled.
        continue;
      };

      if sources.files.len() >= FILES_MOST {
        return Err(Fault::BadRequest(format!("the repository holds more than {FILES_MOST} files")));
      }

      sources.files.insert(inside, text);
    }
  }

  Ok((sources, large))
}

// The paths a `voice.toml` names its files by (the tool host's `docs/catalogue.md`, 「Kinds」).
fn voice_paths(files: &BTreeMap<String, String>) -> BTreeSet<String> {
  voice_files(files)
    .filter_map(|(_, text)| text.parse::<toml::Table>().ok())
    .flat_map(|table| table.get("file").and_then(toml::Value::as_array).cloned().unwrap_or_default())
    .filter_map(|file| file.get("path")?.as_str().map(str::to_owned))
    .collect()
}

// The `voice.toml` of each voice item: the bundle's own, or one in a folder of `voices/`. A file of that name
// anywhere else is some other item's and is left alone.
fn voice_files(files: &BTreeMap<String, String>) -> impl Iterator<Item = (&String, &String)> {
  files.iter().filter(|(path, _)| {
    matches!(
      path.split('/').collect::<Vec<_>>().as_slice(),
      [installed_items::VOICE_FILE] | ["voices", _, installed_items::VOICE_FILE]
    )
  })
}

// A file past the size an item's may hold stands only where a voice names it: its receiver fetches it from the
// repository itself, so the bundle never carries it.
fn only_voices_large(files: &BTreeMap<String, String>, large: &BTreeSet<String>) -> Result<(), Fault> {
  let named = voice_paths(files);

  match large.iter().find(|path| !named.contains(*path)) {
    Some(path) if raster_path(path) => Err(Fault::Picture(
      "picture-too-large",
      format!("picture-too-large: {path} holds more than {PICTURE_MOST} bytes"),
    )),
    Some(path) => Err(Fault::BadRequest(format!(
      "{path} is past the {FILE_MOST} bytes one file of an item may hold"
    ))),
    None => Ok(()),
  }
}

// Each `voice.toml` naming no origin told that its files are those of the commit read. One that does not read is left
// as it is for the tool host to refuse.
fn say_origin(files: &mut BTreeMap<String, String>, source: &Source, commit: &str) {
  let silent: Vec<String> = voice_files(files)
    .filter(|(_, text)| text.parse::<toml::Table>().is_ok_and(|table| !table.contains_key("origin")))
    .map(|(path, _)| path.clone())
    .collect();

  for path in silent {
    if let Some(text) = files.get_mut(&path) {
      text.push_str(&format!(
        "\n[origin]\nrepository = \"https://{GITHUB}/{}/{}\"\ncommit = \"{commit}\"\n",
        source.owner, source.name
      ));
    }
  }
}

// A staged repository, taken away again however the read ended.
struct Staged(std::path::PathBuf);

impl Drop for Staged {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

// Whether a ref names a commit rather than a tag or a branch.
fn is_commit(one: &str) -> bool {
  (7..=40).contains(&one.len()) && one.chars().all(|c| c.is_ascii_hexdigit())
}

// A read of a repository is named for the moment, the process and the count of the reads it is in, so two
// installs of one repository never share a folder or take away one another's staged bundle.
static READING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn reading(word: &str) -> String {
  let said = READING.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

  format!("{word}-{}-{said}.json", crate::now_ms())
}

// The repository brought to a folder of the store's own, shallow and at the ref it names: its files as a bundle, and
// the commit they stand on.
async fn checkout(ground: &Ground, source: &Source) -> Result<(Sources, String), Fault> {
  let base = mirror(ground);
  let root = ground.roots.data.join(catalogue::STAGING).join("github");
  let said = READING.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
  let folder = root.join(format!("{}-{said}", crate::now_ms()));

  std::fs::create_dir_all(&root).map_err(|why| Fault::BadRequest(format!("{}: {why}", root.display())))?;

  if let Err(why) = std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)) {
    eprintln!("catalogue: the store's staging folder is not held private: {why}");
  }

  // A clone needs its folder to stand, and the road that fetches one commit needs an empty one to init in.
  std::fs::create_dir(&folder).map_err(|why| Fault::BadRequest(format!("{}: {why}", folder.display())))?;

  let staged = Staged(folder.clone());
  let address = source.address(base.as_deref());
  // Only the small files come with the clone: what is larger is a voice's, which its receiver fetches itself, or
  // nothing an item may hold.
  let filter = format!("--filter=blob:limit={}", PICTURE_MOST + 1);
  let into = folder.to_string_lossy();
  let shallow = ["clone", "-q", "--depth", "1", "--no-tags", "--single-branch", "--no-checkout", &filter];

  match source.git_ref.as_deref() {
    None => {
      git(None, &[&shallow[..], &[&address, &into]].concat()).await?;
    }
    Some(git_ref) if is_commit(git_ref) => {
      git(Some(&folder), &["init", "-q"]).await?;
      git(Some(&folder), &["remote", "add", "origin", &address]).await?;
      git(Some(&folder), &["fetch", "-q", "--depth", "1", &filter, "origin", git_ref]).await?;
      git(Some(&folder), &["update-ref", "--no-deref", "HEAD", "FETCH_HEAD^{commit}"]).await?;
    }
    Some(git_ref) => {
      git(None, &[&shallow[..], &["--branch", git_ref, &address, &into]].concat()).await?;
    }
  }

  let commit = git(Some(&folder), &["rev-parse", "HEAD"]).await?;
  let left = unpack(&folder).await?;
  let (mut sources, mut large) = tree(&folder)?;

  large.extend(left);
  only_voices_large(&sources.files, &large)?;
  say_origin(&mut sources.files, source, &commit);
  drop(staged);
  Ok((sources, commit))
}

// A source bundle as the tool host reads it; `pictures` stands only where the source was read with its binaries.
fn bundle_of(files: &BTreeMap<String, String>, pictures: Option<&BTreeMap<String, String>>) -> String {
  let mut bundle = json!({ "files": files });

  if let Some(pictures) = pictures {
    bundle["pictures"] = json!(pictures);
  }

  bundle.to_string()
}

// The bytes a preview's listing names by hash, kept so that a screen can show them.
async fn keep_previewed(
  ground: &Ground,
  files: &BTreeMap<String, String>,
  pictures: Option<&BTreeMap<String, String>>,
  read: &Value,
) -> Result<(), Fault> {
  let listing = &read["listing"];
  let typed: BTreeMap<&str, &str> = listing["pictures"]
    .as_array()
    .into_iter()
    .flatten()
    .chain([&listing["icon"]["picture"]])
    .filter_map(|picture| Some((picture["sha256"].as_str()?, picture["type"].as_str()?)))
    .collect();

  for (sha256, path) in read["pictureFiles"].as_object().into_iter().flatten() {
    let Some(path) = path.as_str() else { continue };
    let bytes = match pictures.and_then(|pictures| pictures.get(path)) {
      Some(base64) => STANDARD.decode(base64).map_err(|why| Fault::BadRequest(format!("{path}: {why}")))?,
      None => match files.get(path) {
        Some(text) => text.clone().into_bytes(),
        None => continue,
      },
    };
    // An SVG icon stands inline in the listing, so no picture of it names its type.
    let kind = typed.get(sha256.as_str()).copied().unwrap_or(catalogue_pictures::SVG);

    catalogue_pictures::keep(ground, kind, &bytes)
      .await
      .map_err(|why| Fault::BadRequest(format!("{path} could not be kept: {why}")))?;
  }

  Ok(())
}

// The bundle handed to the tool host to read as an item, which keeps nothing of it (the tool host's
// `docs/catalogue.md`, 「A source bundle」).
pub(crate) async fn previewed(
  ground: &Ground,
  files: &BTreeMap<String, String>,
  pictures: Option<&BTreeMap<String, String>>,
  name: Option<&str>,
) -> Result<Value, Fault> {
  let root = ground.roots.data.join(catalogue::STAGING);
  let file = root.join(reading("preview"));

  std::fs::create_dir_all(&root).map_err(|why| Fault::BadRequest(format!("{}: {why}", root.display())))?;
  std::fs::write(&file, bundle_of(files, pictures))
    .map_err(|why| Fault::BadRequest(format!("{}: {why}", file.display())))?;

  let bundle = file.to_string_lossy();
  let mut words = vec!["catalogue", "preview", "--bundle", &bundle];

  if let Some(name) = name {
    words.extend(["--name", name]);
  }

  let read = personal_apps::pocket(ground, &words).await;

  std::fs::remove_file(&file).ok();

  let said = read?;

  serde_json::from_str(&said).map_err(|why| Fault::BadRequest(format!("the preview does not read: {why}")))
}

// The repository read whole: its files, the commit they stand on and what the tool host says the item is.
async fn read_of(ground: &Ground, source: &Source) -> Result<(Sources, String, Value), Fault> {
  let (sources, commit) = checkout(ground, source).await?;
  let read = previewed(ground, &sources.files, Some(&sources.pictures), Some(&source.name)).await?;

  Ok((sources, commit, read))
}

// How the repository stands with the public lists; one they or the installation leave out is read no further.
async fn admitted(ground: &Ground, source: &Source) -> Result<Standing, Fault> {
  let repository = format!("{}/{}", source.owner, source.name);
  let standing = catalogue_index::standing(ground, &repository).await.map_err(Fault::BadRequest)?;

  if standing.blocked {
    return Err(Fault::Blocked(format!("{repository} is blocked here, so nothing of it is installed")));
  }

  Ok(standing)
}

// The review a listed repository passes before anything of it is kept: each item on its own, every one ending on
// install. Answers the report.
async fn judged(
  ground: &Ground,
  reader: &Reader,
  source: &Source,
  files: &BTreeMap<String, String>,
  read: &Value,
  road: Option<&Entry>,
) -> Result<String, Fault> {
  let named = format!("{}/{}", source.owner, source.name);
  let unread = |why: serde_json::Error| Fault::BadRequest(format!("the preview does not read: {why}"));
  let parts: Vec<Part> = serde_json::from_value(read["parts"].clone()).map_err(unread)?;
  let asks: Asks = serde_json::from_value(read["permissions"].clone()).map_err(unread)?;
  let lessons = read["memories"].as_array().map_or(0, Vec::len);
  let unreviewed =
    |why: String| Fault::Unreviewed(format!("{named} was not reviewed, so it is not installed: {why}"));

  // With no item named, the review would be handed none of the files.
  if parts.is_empty() {
    return Err(unreviewed("its preview names no item".to_owned()));
  }

  let inputs = catalogue::review_inputs(&parts, &asks, lessons, files);
  let reports = catalogue::reviews(ground, Some(reader.person()), road, inputs)
    .await
    .map_err(&unreviewed)?;
  let every = reports
    .iter()
    .all(|(_, report)| report.as_ref().is_ok_and(|report| catalogue::review_installs(report)));
  let report = catalogue::joined(reports).map_err(unreviewed)?;

  if !every {
    return Err(Fault::ReviewRefused(format!("the review refused {named}:\n{report}")));
  }

  Ok(report)
}

/// What the store shows before it installs anything: the item as its own manifest gives it, what it contributes and
/// asks for, the publisher and icon, the commit it is pinned to, and its README where the repository carries one
/// (docs/api.md, 「catalogue」).
pub async fn preview(ground: &Ground, asked: &str) -> Result<CataloguePreview, Fault> {
  let source = parse(asked).map_err(Fault::BadRequest)?;

  admitted(ground, &source).await?;

  let (Sources { files, pictures }, commit, read) = read_of(ground, &source).await?;

  keep_previewed(ground, &files, Some(&pictures), &read).await?;

  let one = json!({
    "repository": format!("https://{GITHUB}/{}/{}", source.owner, source.name),
    "gitRef": source.git_ref,
    "commit": commit,
    "fileCount": files.len(),
    "readme": files.get("README.md").cloned(),
    "kind": read["kind"],
    "name": read["name"],
    "title": read["title"],
    "description": read["description"],
    "language": read["language"],
    "permissions": read["permissions"],
    "memories": read["memories"],
    "extension": read["extension"],
    "parts": read.get("parts").cloned().unwrap_or_else(|| json!([])),
    "leftOut": read.get("leftOut").cloned().unwrap_or_else(|| json!([])),
    "listing": read.get("listing").filter(|one| !one.is_null()).cloned().unwrap_or_else(|| json!({})),
  });

  serde_json::from_value(one).map_err(|why| Fault::BadRequest(format!("the preview does not hold: {why}")))
}

// The bundle shared into the company's catalogue as the installer's own item, aimed at them alone, under the
// version its road pinned it to.
pub(crate) async fn shared(
  ground: &Ground,
  reader: &Reader,
  files: &BTreeMap<String, String>,
  pictures: Option<&BTreeMap<String, String>>,
  version: &str,
  language: &str,
  name: Option<&str>,
) -> Result<(String, String), Fault> {
  let place = reader
    .member()
    .ok_or_else(|| Fault::Forbidden("the administrator installs no item of a company".to_owned()))?;
  let root = ground.roots.data.join(catalogue::STAGING);
  let file = root.join(reading("share"));

  std::fs::create_dir_all(&root).map_err(|why| Fault::BadRequest(format!("{}: {why}", root.display())))?;
  std::fs::write(&file, bundle_of(files, pictures))
    .map_err(|why| Fault::BadRequest(format!("{}: {why}", file.display())))?;

  let account = reader.account();
  let company = reader.company().to_string();
  let unit = place.home().to_string();
  let targets = json!([{ "person": place.person }]).to_string();
  let bundle = file.to_string_lossy().into_owned();
  // The organisation's own word on whether a head must approve what its people share is asked here too: an item
  // read off a repository is no road past it (docs/person-nodes.md, 「Shared apps」).
  let reviewed = catalogue::share_reviewed(ground, place.person).await;
  let mut words = vec![
    "catalogue",
    "share",
    "--company",
    &company,
    "--maker",
    &account,
    "--unit",
    &unit,
    "--version",
    version,
    "--targets",
    &targets,
    "--bundle",
    &bundle,
    "--language",
    language,
  ];

  if reviewed {
    words.push("--review-required");
  }

  if let Some(name) = name {
    words.extend(["--name", name]);
  }

  let said = personal_apps::pocket(ground, &words).await;

  std::fs::remove_file(&file).ok();

  let out = said?;
  let kept: Value = serde_json::from_str(&out)
    .map_err(|why| Fault::BadRequest(format!("the share does not read: {why}")))?;
  let id = kept["id"].as_str().unwrap_or_default();
  let key = kept["key"].as_str().unwrap_or_default();

  if id.is_empty() {
    return Err(Fault::BadRequest("the share answered no item".to_owned()));
  }

  catalogue::file_owner(ground, reader.company(), id, kept["owner"].as_str().unwrap_or(&account)).await;

  Ok((id.to_owned(), key.to_owned()))
}

/// The item of a repository installed for the reader: read, shared into their company's catalogue aimed at them
/// alone and offered to that company by the platform's own rule as every share is, then installed, with what it came
/// from pinned to its commit (docs/person-nodes.md, 「Installing from a repository」). `shown` is the commit the
/// reader was shown, refused where the ref stands elsewhere now. A repository a public list names is installed only
/// past the review; any other is reviewed once installed. `road` reviews it where no registered supervisor can.
pub async fn install(
  ground: &std::sync::Arc<Ground>,
  reader: &Reader,
  asked: &str,
  language: Option<&str>,
  shown: Option<&str>,
  road: Option<Entry>,
) -> Result<CatalogueApp, Fault> {
  let source = parse(asked).map_err(Fault::BadRequest)?;
  let language = language
    .map(str::trim)
    .filter(|one| !one.is_empty())
    .unwrap_or(catalogue::DEFAULT_LANGUAGE);

  if !catalogue::LOCALES.iter().any(|(locale, _)| *locale == language) {
    return Err(Fault::BadRequest(format!(
      "{language} is no language: {}",
      catalogue::LOCALES.map(|(locale, _)| locale).join(", ")
    )));
  }

  if reader.member().is_none() {
    return Err(Fault::Forbidden("the administrator installs no item of a company".to_owned()));
  }

  let standing = admitted(ground, &source).await?;
  let (Sources { files, pictures }, commit, read) = read_of(ground, &source).await?;

  if shown.is_some_and(|shown| !shown.trim().eq_ignore_ascii_case(&commit)) {
    return Err(Fault::Moved(format!(
      "{}/{} has moved since it was shown: preview it again",
      source.owner, source.name
    )));
  }

  let version = source.version(&commit);
  let (report, held) = if standing.listed {
    let id = format!("{}-{}", reader.account(), read["name"].as_str().unwrap_or_default());
    let held = catalogue::newest_of(ground, reader.company(), &id).await;

    // A stranger's plugin of the same name would otherwise stand as a new version of the reader's own item.
    if held.is_some() && !came_from(&ground.db, reader.company(), &id, &source).await? {
      return Err(Fault::NameTaken(format!(
        "you already have an item of this name, which {}/{} would overwrite",
        source.owner, source.name
      )));
    }

    let report = judged(ground, reader, &source, &files, &read, road.as_ref()).await?;
    let hash = node_link::keeping::source_hash(&files);
    let same = held
      .filter(|held| !held.withdrawn && held.version == version && held.source_hash == hash)
      .map(|held| (id, held.key));

    (Some(report), same)
  } else {
    (None, None)
  };
  let (id, key) = match held {
    Some(held) => held,
    None => shared(ground, reader, &files, Some(&pictures), &version, language, Some(&source.name)).await?,
  };

  stand(&ground.db, reader.company(), &id, &source, &commit, &reader.account(), standing.listed).await?;
  catalogue::offer_to_company(ground, &key, reader.company(), reader.person()).await?;

  if let Some(report) = &report {
    let company = reader.company().to_string();

    catalogue::write_review(ground, &company, &id, &version, "written", report).await;
  }

  let installed = catalogue::install(ground, reader, &id).await;

  if installed.is_ok() {
    if report.is_none() {
      catalogue::spawn_review(ground, reader.company(), Some(reader.person()), &id, &version, road);
    }

    catalogue::spawn_keep(ground, vec![reader.account()]);
  }

  installed
}

/// The repository a copy came from has moved on: its ref is read again, and where it stands past the pinned commit
/// its newest files are shared as a new version of the same item, aimed at the installer as ever. Whether a new
/// version came is what the caller acts on — the copy then moves onto it as any copy does (docs/api.md,
/// 「catalogue」).
pub async fn share_newest(ground: &Ground, reader: &Reader, id: &str) -> Result<bool, Fault> {
  let Some(held) = row(&ground.db, reader.company(), id).await? else {
    return Ok(false);
  };

  let source = parse(&held.repository).map_err(Fault::BadRequest)?;
  let source = Source {
    git_ref: (held.git_ref != DEFAULT_REF).then(|| held.git_ref.clone()),
    ..source
  };
  let standing = admitted(ground, &source).await?;
  let (Sources { files, pictures }, commit) = checkout(ground, &source).await?;
  let newest = looked(&held.repository, &held.git_ref, mirror(ground).as_deref())
    .await
    .unwrap_or_else(|_| commit.clone());

  settle(&ground.db, reader.company(), id, &held.git_ref, &newest, newest != held.commit).await?;

  if commit == held.commit {
    return Ok(false);
  }

  if held.installed_by != reader.account() {
    return Err(Fault::Forbidden(
      "only the account an item was installed for asks for its update".to_owned(),
    ));
  }

  let read = previewed(ground, &files, Some(&pictures), Some(&source.name)).await?;
  let now_named = format!("{}-{}", reader.account(), read["name"].as_str().unwrap_or_default());

  // A repository that renamed its plugin would share another item and leave this one's copy behind.
  if now_named != id {
    return Err(Fault::BadRequest(format!("the repository now holds {now_named}, which is not {id}")));
  }

  // What was once found in a public list is reviewed at every update, listed still or not.
  let listed = held.listed || standing.listed;
  let report = match listed {
    true => Some(judged(ground, reader, &source, &files, &read, None).await?),
    false => None,
  };
  let language = catalogue::language_of(ground, reader.company(), id).await?;
  let version = source.version(&commit);

  shared(ground, reader, &files, Some(&pictures), &version, &language, Some(&source.name)).await?;

  if let Some(report) = &report {
    catalogue::write_review(ground, &reader.company().to_string(), id, &version, "written", report).await;
  }

  // The copy now stands on what was just shared, so the store stops telling of an update it has already made.
  stand(&ground.db, reader.company(), id, &source, &commit, &held.installed_by, listed).await?;
  Ok(true)
}

/// What the store pinned of an item to which repository, or none for an item a person shared. The row is answered as
/// it last stood, and a look upstream that has fallen behind is read again in the background, so no read of the
/// store waits on a repository.
pub async fn origin_of(ground: &Ground, company: i64, id: &str) -> Option<CatalogueOrigin> {
  let held = row(&ground.db, company, id).await.ok()??;

  // A copy pinned to a commit is pinned: no ref of the repository is what its owner asked to follow.
  if crate::now_ms() - held.checked_at > LOOK_AFTER && !is_commit(&held.git_ref) {
    let db = ground.db.clone();
    let (item, repository, git_ref, pinned, waiting) = (
      held.item.clone(),
      held.repository.clone(),
      held.git_ref.clone(),
      held.commit.clone(),
      held.waiting,
    );
    let base = mirror(ground);

    tokio::spawn(async move {
      let looked = looked(&repository, &git_ref, base.as_deref()).await;
      let (db, company) = (&db, held.company);

      match looked {
        Ok(upstream) => {
          let waiting = upstream != pinned;

          if let Err(why) = settle(db, company, &item, &git_ref, &upstream, waiting).await {
            eprintln!("catalogue: the upstream of {item} was not kept: {why:?}");
          }
        }
        Err(why) => {
          // The look happened and answered nothing: the row's own word stands and its moment is taken, so the
          // next read is not asked to make the same call again before the span has passed.
          if let Err(why) = settle(db, company, &item, &git_ref, &pinned, waiting).await {
            eprintln!("catalogue: the look of {item} was not rested: {why:?}");
          }

          eprintln!("catalogue: the upstream of {item} was not read: {why:?}");
        }
      }
    });
  }

  Some(CatalogueOrigin {
    waiting: held.waiting,
    repository: held.repository,
    git_ref: held.git_ref,
    commit: held.commit,
    upstream: (!held.upstream.is_empty()).then_some(held.upstream),
  })
}

// What the repository's ref stands on now, without its files.
pub(crate) async fn looked(repository: &str, git_ref: &str, base: Option<&str>) -> Result<String, Fault> {
  let source = parse(repository).map_err(Fault::BadRequest)?;
  let address = source.address(base);
  let wanted = if git_ref == DEFAULT_REF { "HEAD" } else { git_ref };
  // git matches a pattern against the end of a ref's name, so the ref asked is picked out by its whole name: a
  // branch, else a tag, an annotated one by the commit it stands on, which is what files are read at.
  let peeled = format!("{wanted}^{{}}");
  let said = git(None, &["ls-remote", &address, wanted, &peeled]).await?;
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
    .ok_or_else(|| Fault::BadRequest(format!("{repository} answers no commit of {git_ref}")))
}

// One row of the store's pinned installs.
struct Held {
  company: i64,
  item: String,
  repository: String,
  git_ref: String,
  commit: String,
  checked_at: i64,
  upstream: String,
  waiting: bool,
  installed_by: String,
  listed: bool,
}

// The row of one item of one company, where the store installed it from a repository.
async fn row(db: &sea_orm::DatabaseConnection, company: i64, item: &str) -> Result<Option<Held>, Fault> {
  let rows = store::all(
    db,
    r#"SELECT "company", "item", "repository", "git_ref", "commit", "checked_at", "upstream", "waiting", "account", "listed"
       FROM "catalogue_github" WHERE "company" = $1 AND "item" = $2"#,
    vec![company.into(), item.into()],
  )
  .await
  .map_err(|why| Fault::BadRequest(why.detail))?;

  Ok(rows.first().map(|one| Held {
    company: one.try_get::<i64>("", "company").unwrap_or(company),
    item: one.try_get::<String>("", "item").unwrap_or_default(),
    repository: one.try_get::<String>("", "repository").unwrap_or_default(),
    git_ref: one.try_get::<String>("", "git_ref").unwrap_or_default(),
    commit: one.try_get::<String>("", "commit").unwrap_or_default(),
    checked_at: one.try_get::<i64>("", "checked_at").unwrap_or(0),
    upstream: one.try_get::<String>("", "upstream").unwrap_or_default(),
    waiting: one.try_get::<i64>("", "waiting").unwrap_or(0) != 0,
    installed_by: one.try_get::<String>("", "account").unwrap_or_default(),
    // Doubt reviews.
    listed: one.try_get::<i64>("", "listed").unwrap_or(1) != 0,
  }))
}

// The install pinned: where it came from, what it is pinned to, and the account that asked for it.
async fn stand(
  db: &sea_orm::DatabaseConnection,
  company: i64,
  item: &str,
  source: &Source,
  commit: &str,
  account: &str,
  listed: bool,
) -> Result<(), Fault> {
  store::run(
    db,
    r#"INSERT INTO "catalogue_github"
         ("company", "item", "repository", "git_ref", "commit", "account", "checked_at", "upstream", "waiting",
          "listed")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
       ON CONFLICT ("company", "item")
       DO UPDATE SET "repository" = EXCLUDED."repository", "git_ref" = EXCLUDED."git_ref",
                     "commit" = EXCLUDED."commit", "account" = EXCLUDED."account",
                     "checked_at" = EXCLUDED."checked_at", "upstream" = EXCLUDED."upstream",
                     "waiting" = EXCLUDED."waiting",
                     "listed" = GREATEST("catalogue_github"."listed", EXCLUDED."listed") "#,
    vec![
      company.into(),
      item.into(),
      format!("https://{GITHUB}/{}/{}", source.owner, source.name).into(),
      source.git_ref.clone().unwrap_or_else(|| DEFAULT_REF.to_owned()).into(),
      commit.into(),
      account.into(),
      crate::now_ms().into(),
      commit.into(),
      0_i64.into(),
      i64::from(listed).into(),
    ],
  )
  .await
  .map_err(|why| Fault::BadRequest(why.detail))?;

  Ok(())
}

// Whether the item of the store was installed from this repository.
async fn came_from(
  db: &sea_orm::DatabaseConnection,
  company: i64,
  item: &str,
  source: &Source,
) -> Result<bool, Fault> {
  let repository = format!("https://{GITHUB}/{}/{}", source.owner, source.name);

  Ok(
    row(db, company, item)
      .await?
      .is_some_and(|held| held.repository.eq_ignore_ascii_case(&repository)),
  )
}

// What the store last saw upstream of one install, and whether that makes an update wait.
async fn settle(
  db: &sea_orm::DatabaseConnection,
  company: i64,
  item: &str,
  git_ref: &str,
  upstream: &str,
  waiting: bool,
) -> Result<(), Fault> {
  store::run(
    db,
    r#"UPDATE "catalogue_github" SET "git_ref" = $3, "checked_at" = $4, "upstream" = $5, "waiting" = $6
       WHERE "company" = $1 AND "item" = $2"#,
    vec![
      company.into(),
      item.into(),
      git_ref.into(),
      crate::now_ms().into(),
      upstream.into(),
      i64::from(waiting).into(),
    ],
  )
  .await
  .map_err(|why| Fault::BadRequest(why.detail))?;

  Ok(())
}
