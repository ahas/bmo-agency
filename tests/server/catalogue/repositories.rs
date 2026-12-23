//! Items read from a repository, pinned, and installed as pieces or one plugin.

use super::*;

// ── An item of a repository, and the platform's own services as built-in extensions ─────────────────────

// One manifest, written as an extension's own: its publisher, its mark, the point it contributes to.
const PERSONA_MANIFEST: &str = r#"name = "minutes"
display_name = "Minutes"
description = "Turns a recording into a note."
publisher = "team"
version = "1.2.0"
icon = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"></svg>'
categories = ["persona"]
repository = "https://github.com/team/minutes"

[contributes]
personas = ["persona.md"]
"#;

const PROMPT_MANIFEST: &str = r#"name = "house-rules"
display_name = "House rules"
description = "How the person is addressed."
publisher = "team"
version = "0.3.1"
icon_name = "i-lucide-scale"
categories = ["system-prompt"]
repository = "https://github.com/team/house-rules"

[contributes]
system_prompts = ["prompt.md"]
"#;

fn persona_bundle() -> BTreeMap<String, String> {
  BTreeMap::from([
    ("bmo-extension.toml".to_owned(), PERSONA_MANIFEST.to_owned()),
    (
      "persona.md".to_owned(),
      "---\nname: minutes\ndescription: A recorder's persona.\ntitle: Minutes\n---\nYou are a careful recorder.\n"
        .to_owned(),
    ),
    ("README.md".to_owned(), "# Minutes\n\nTurns a recording into a note.\n".to_owned()),
  ])
}

fn prompt_bundle() -> BTreeMap<String, String> {
  BTreeMap::from([
    ("bmo-extension.toml".to_owned(), PROMPT_MANIFEST.to_owned()),
    (
      "prompt.md".to_owned(),
      "---\nname: house-rules\ndescription: How the person is addressed.\n---\nAnswer in short lines.\n"
        .to_owned(),
    ),
  ])
}

// A repository of the mirror: the files committed on `main`, and a bare clone of them standing where the store looks
// for `<owner>/<name>.git`. The commit it stands on is what a caller pins to.
fn repository(base: &Path, owner: &str, name: &str, files: &BTreeMap<String, String>) -> String {
  use crate::support::git::{at, git};

  let work = base.join(format!("work-{name}"));

  std::fs::create_dir_all(&work).unwrap();

  for (path, text) in files {
    let file = work.join(path);

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
  }

  let bare = base.join(owner).join(format!("{name}.git"));

  git(&["-C", &at(&work), "init", "-q", "-b", "main"]);
  git(&["-C", &at(&work), "add", "-A"]);
  git(&["-C", &at(&work), "commit", "-q", "-m", name]);

  let commit = git(&["-C", &at(&work), "rev-parse", "HEAD"]);

  std::fs::create_dir_all(base.join(owner)).unwrap();
  git(&["clone", "-q", "--bare", &at(&work), &at(&bare)]);

  // A bare clone answers its default branch as HEAD, which is what a mirror of GitHub does too.
  git(&["-C", &at(&bare), "symbolic-ref", "HEAD", "refs/heads/main"]);

  commit
}

// A repository's address is read as github.com's alone, in each of the forms a person copies out of the site.
#[test]
fn a_repository_address_names_a_github_repository_and_no_other_host() {
  for (asked, owner, name, git_ref) in [
    ("https://github.com/team/minutes", "team", "minutes", None),
    ("github.com/team/minutes.git", "team", "minutes", None),
    ("team/minutes", "team", "minutes", None),
    ("team/minutes@v1.2.0", "team", "minutes", Some("v1.2.0")),
    ("https://github.com/team/minutes/tree/main", "team", "minutes", Some("main")),
  ] {
    let source = catalogue_github::parse(asked).unwrap_or_else(|why| panic!("{asked}: {why}"));

    assert_eq!((source.owner.as_str(), source.name.as_str()), (owner, name), "{asked}");
    assert_eq!(source.git_ref.as_deref(), git_ref, "{asked}");
  }

  // Who an address names itself with is written apart, so none of these reads as a mail address in a tracked
  // file; each stands for the shape the parser is asked about.
  let ssh_user = "git";
  let bearer = "team:secret";

  for refused in [
    "https://gitlab.com/team/minutes".to_owned(),
    format!("https://{bearer}@github.com/team/minutes"),
    format!("{ssh_user}@github.com:team/minutes"),
    "minutes".to_owned(),
    "github.com/team".to_owned(),
    "github.com/team/minutes/tree/main/src".to_owned(),
    "team/minutes@two words".to_owned(),
  ] {
    assert!(catalogue_github::parse(&refused).is_err(), "{refused} is no repository address");
  }
}

// "an item of a repository is read whole before it is installed, pinned to its commit, its piece stands while the
// copy does and goes with it, and an address of another host is refused"
#[tokio::test]
async fn an_item_of_a_repository_is_read_pinned_and_its_piece_stands_while_the_copy_does() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();
  let minutes = repository(&base, "team", "minutes", &persona_bundle());
  repository(&base, "team", "house-rules", &prompt_bundle());

  let stood = stood_with(BTreeMap::from([(
    "BMO_CATALOGUE_GITHUB_BASE".to_owned(),
    base.to_string_lossy().into_owned(),
  )]))
  .await;
  let ground = &stood.ground;
  let teammate = reader(&stood, TEAMMATE).await;

  // Read first: the item as its own manifest gives it, with the guide its repository carries.
  let preview = catalogue_github::preview(ground, "github.com/team/minutes").await.unwrap();

  assert_eq!(preview.kind, "persona");
  assert_eq!(preview.name, "minutes");
  assert_eq!(preview.commit, minutes);
  assert_eq!(preview.file_count, 3);
  assert_eq!(preview.git_ref.as_deref(), None);
  assert!(preview.readme.as_deref().is_some_and(|one| one.contains("recording")));

  let manifest = preview.extension.as_ref().expect("the item's own manifest");

  assert_eq!(manifest.publisher.as_deref(), Some("team"));
  assert_eq!(manifest.version.as_deref(), Some("1.2.0"));
  assert!(manifest.icon_svg.as_deref().is_some_and(|one| one.starts_with("<svg")));
  assert_eq!(manifest.categories, vec!["persona".to_owned()]);
  assert_eq!(manifest.contributes.get("personas"), Some(&vec!["persona.md".to_owned()]));

  // A repository of another host is refused before anything is read, and nothing of it is kept.
  // Who an address names itself with is written apart, as in the address test above.
  let bearer = "team:secret";

  for elsewhere in [
    "https://gitlab.com/team/minutes".to_owned(),
    format!("https://{bearer}@github.com/team/minutes"),
  ] {
    assert!(catalogue_github::preview(ground, &elsewhere).await.is_err(), "{elsewhere} is no source");
  }

  // Installed for the reader alone, pinned to the commit it was read at, and shown with what it came from.
  let installed = catalogue_github::install(ground, &teammate, "team/minutes", None).await.unwrap();

  assert_eq!(installed.kind, "persona");
  assert!(!installed.built_in);
  assert_eq!(installed.installed.as_ref().unwrap().how, "self");
  assert_eq!(installed.targets, vec![json!({ "person": TEAMMATE })]);

  let origin = installed.origin.clone().expect("the copy came from a repository");

  assert_eq!(origin.repository, "https://github.com/team/minutes");
  assert_eq!(origin.git_ref, "HEAD");
  assert_eq!(origin.commit, minutes);
  assert!(!origin.waiting);

  // Its text stands as the account's piece, without the front matter its file opens on.
  assert_eq!(
    pieces(ground, &teammate.account()).await,
    vec![(installed.key.clone(), "persona".to_owned(), "You are a careful recorder.".to_owned())]
  );

  // A system prompt's piece composes into the account's instruction layer while its copy stands.
  let prompt = catalogue_github::install(ground, &teammate, "team/house-rules@main", None)
    .await
    .unwrap();

  assert_eq!(prompt.kind, "system-prompt");
  assert_eq!(
    catalogue::prompt_pieces(&ground.db, &teammate.account()).await,
    vec!["Answer in short lines."]
  );

  // Dropped, each piece goes with the copy that stood it.
  catalogue::uninstall(ground, &teammate, &installed.id).await.unwrap();
  catalogue::uninstall(ground, &teammate, &prompt.id).await.unwrap();

  assert!(pieces(ground, &teammate.account()).await.is_empty());
  assert!(catalogue::prompt_pieces(&ground.db, &teammate.account()).await.is_empty());
}

#[tokio::test]
async fn a_repository_of_several_skills_installs_as_one_plugin_and_its_hook_is_left_out() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();
  let files: BTreeMap<String, String> = skill_item("plan-work")
    .into_iter()
    .chain(skill_item("test-first"))
    .chain([("hooks/hooks.json".to_owned(), r#"{ "hooks": { "SessionStart": [] } }"#.to_owned())])
    .collect();

  repository(&base, "team", "powers", &files);

  let stood = stood_with(BTreeMap::from([(
    "BMO_CATALOGUE_GITHUB_BASE".to_owned(),
    base.to_string_lossy().into_owned(),
  )]))
  .await;
  let ground = &stood.ground;
  let teammate = reader(&stood, TEAMMATE).await;
  let preview = catalogue_github::preview(ground, "team/powers").await.unwrap();
  let left: Vec<&str> = preview.left_out.iter().map(|one| one.name.as_str()).collect();

  assert_eq!((preview.name.as_str(), preview.parts.len()), ("powers", 2));
  assert_eq!(left, ["SessionStart"]);

  let installed = catalogue_github::install(ground, &teammate, "team/powers", None).await.unwrap();

  assert_eq!(installed.name, "powers");
  assert_eq!(held_parts(&installed), [("skill", "plan-work"), ("skill", "test-first")]);
  assert!(skill_of(&stood, "plan-work").is_some() && skill_of(&stood, "test-first").is_some());

  let at_home = ground.roots.data.join(format!("agency/skills/{TEAMMATE}"));

  assert!(!at_home.join("hooks").exists());
  assert!(!at_home.join("plan-work/hooks").exists() && !at_home.join("test-first/hooks").exists());
}
