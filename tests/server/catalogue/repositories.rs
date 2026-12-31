//! Items read from a repository, pinned, and installed as pieces or one plugin.

use super::registry::{reviewing, served};
use super::*;
use crate::server::catalogue_index::{list, plugin};
use crate::support::access::{front, send};
use agency_server::control::{Front, router};
use agency_server::{catalogue_index, catalogue_pictures};
use reqwest::Method;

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
pub(crate) fn repository<T: AsRef<[u8]>>(
  base: &Path,
  owner: &str,
  name: &str,
  files: &BTreeMap<String, T>,
) -> String {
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
  let installed = catalogue_github::install(ground, &teammate, "team/minutes", None, None, None)
    .await
    .unwrap();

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
  let prompt = catalogue_github::install(ground, &teammate, "team/house-rules@main", None, None, None)
    .await
    .unwrap();

  assert_eq!(prompt.kind, "system-prompt");
  assert_eq!(
    agency_server::installed_items::prompt_pieces(&ground.db, &teammate.account()).await,
    vec!["Answer in short lines."]
  );

  // Dropped, each piece goes with the copy that stood it.
  catalogue::uninstall(ground, &teammate, &installed.id).await.unwrap();
  catalogue::uninstall(ground, &teammate, &prompt.id).await.unwrap();

  assert!(pieces(ground, &teammate.account()).await.is_empty());
  assert!(
    agency_server::installed_items::prompt_pieces(&ground.db, &teammate.account())
      .await
      .is_empty()
  );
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

  let mut files = files;

  // A skill's own file that happens to share a voice's name.
  files.insert("skills/plan-work/voice.toml".to_owned(), "tone = \"plain\"\n".to_owned());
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

  let installed = catalogue_github::install(ground, &teammate, "team/powers", None, None, None)
    .await
    .unwrap();

  assert_eq!(installed.name, "powers");
  assert_eq!(held_parts(&installed), [("skill", "plan-work"), ("skill", "test-first")]);
  assert!(skill_of(&stood, "plan-work").is_some() && skill_of(&stood, "test-first").is_some());

  let at_home = ground.roots.data.join(format!("agency/skills/{TEAMMATE}"));

  assert_eq!(
    std::fs::read_to_string(at_home.join("plan-work/voice.toml")).unwrap(),
    "tone = \"plain\"\n"
  );
  assert!(!at_home.join("hooks").exists());
  assert!(!at_home.join("plan-work/hooks").exists() && !at_home.join("test-first/hooks").exists());
}

// A voice of the repository: its `voice.toml` under `voices/<name>/`, and its clip beside it, past the size a file of
// an item may hold.
pub(super) fn voice_item(name: &str) -> Vec<(String, String)> {
  let folder = format!("voices/{name}");

  vec![
    (
      format!("{folder}/voice.toml"),
      format!(
        r#"[voice]
name = "{name}"
title = "A narrator"
description = "Reads calmly."
speaks = "ko"
source = "Recorded by the team."
license = "CC BY 4.0"
license_url = "https://creativecommons.org/licenses/by/4.0/"

[reading]
reference_words = "A short sentence."
top_p = 0.7
speed = 1.2
pauses = 0.5

[[file]]
name = "reference.wav"
path = "{folder}/reference.wav"
sha256 = "{}"
bytes = 614400
"#,
        "a".repeat(64)
      ),
    ),
    (format!("{folder}/reference.wav"), "x".repeat(600 * 1024)),
  ]
}

// A mirror read over `file://`, as GitHub is read: the clone leaves the large files at the repository.
pub(super) fn filtering(base: &Path, owner: &str, name: &str) -> String {
  use crate::support::git::{at, git};

  let bare = base.join(owner).join(format!("{name}.git"));

  git(&["-C", &at(&bare), "config", "uploadpack.allowFilter", "true"]);
  format!("file://{}", base.display())
}

#[tokio::test]
async fn a_repository_holding_a_voice_is_read_without_its_large_files_and_told_its_origin() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();
  let files: BTreeMap<String, String> = voice_item("narrator").into_iter().collect();
  let commit = repository(&base, "team", "narrator", &files);
  let filtered = filtering(&base, "team", "narrator");

  // Over `file://` the large file stays behind; over a path it comes with the clone. Both read the same.
  for mirror in [filtered, base.to_string_lossy().into_owned()] {
    let stood = stood_with(BTreeMap::from([("BMO_CATALOGUE_GITHUB_BASE".to_owned(), mirror)])).await;
    let ground = &stood.ground;

    for asked in ["team/narrator".to_owned(), format!("team/narrator@{commit}")] {
      let preview = catalogue_github::preview(ground, &asked).await.unwrap();
      let voice = preview.parts[0].voice.clone().expect("what is shown of the voice");

      assert_eq!((preview.kind.as_str(), preview.file_count), ("voice", 1), "{asked}");
      assert_eq!(voice.repository.as_deref(), Some("https://github.com/team/narrator"), "{asked}");
      assert_eq!(voice.license, "CC BY 4.0");
    }
  }
}

#[tokio::test]
async fn a_large_file_no_voice_names_refuses_the_repository() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();
  let files: BTreeMap<String, String> = voice_item("narrator")
    .into_iter()
    .chain([("notes.bin".to_owned(), "y".repeat(600 * 1024))])
    .collect();

  repository(&base, "team", "narrator", &files);

  let filtered = filtering(&base, "team", "narrator");

  for mirror in [filtered, base.to_string_lossy().into_owned()] {
    let stood = stood_with(BTreeMap::from([("BMO_CATALOGUE_GITHUB_BASE".to_owned(), mirror)])).await;
    let refused = catalogue_github::preview(&stood.ground, "team/narrator").await;

    assert!(
      matches!(&refused, Err(Fault::BadRequest(why)) if why.contains("notes.bin")),
      "{refused:?}"
    );
  }
}

const LIST: &str = "https://lists.test/index.json";

// A list kept as just read, so nothing is fetched.
async fn listing(ground: &Ground, repositories: &[&str], blocked: Value) {
  let setting = json!({ "lists": [{ "address": LIST, "on": true }], "blocked": [] });
  let setting = catalogue_index::asked_setting(&setting).expect("the setting holds");

  catalogue_index::write_setting(&ground.db, Some(&setting)).await.unwrap();

  let plugins = repositories.iter().map(|one| plugin(one, "skill", 1, false)).collect();

  store::run(
    &ground.db,
    r#"INSERT INTO "catalogue_index" ("address", "body", "read_at", "asked_at") VALUES ($1, $2, $3, $3)
       ON CONFLICT ("address") DO UPDATE SET "body" = EXCLUDED."body", "asked_at" = EXCLUDED."asked_at" "#,
    vec![LIST.into(), list(plugins, blocked).into(), agency_server::now_ms().into()],
  )
  .await
  .unwrap();
}

// The repository moved on: these files committed over its own and pushed to the mirror.
fn moved(base: &Path, owner: &str, name: &str, files: &BTreeMap<String, String>) -> String {
  use crate::support::git::{at, git};

  let work = base.join(format!("work-{name}"));

  for (path, text) in files {
    std::fs::write(work.join(path), text).unwrap();
  }

  git(&["-C", &at(&work), "commit", "-q", "-am", "moved"]);
  git(&[
    "-C",
    &at(&work),
    "push",
    "-q",
    &at(&base.join(owner).join(format!("{name}.git"))),
    "main",
  ]);
  git(&["-C", &at(&work), "rev-parse", "HEAD"])
}

// The items the store holds that a person brought, and the rows pinning a repository.
async fn brought(stood: &Stood, reader: &Reader) -> (usize, usize) {
  let held = catalogue::list(&stood.ground, reader).await.unwrap();
  let rows = store::all(&stood.ground.db, r#"SELECT "item" FROM "catalogue_github""#, vec![])
    .await
    .unwrap();

  (held.apps.iter().filter(|one| !one.built_in).count(), rows.len())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_listed_repository_is_installed_and_updated_only_past_the_review() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();
  // The refused item stands first, so a verdict read off the joined report's last line alone would let it in.
  let files: BTreeMap<String, String> =
    skill_item("plan-work").into_iter().chain(skill_item("test-first")).collect();
  let first = "skills/plan-work/SKILL.md";
  let clean = files[first].clone();
  let asking = format!("{clean}REFUSE ME\n");
  let changed = |text: &str| BTreeMap::from([(first.to_owned(), text.to_owned())]);
  let mut refused_files = files.clone();

  refused_files.extend(changed(&asking));
  repository(&base, "team", "powers", &refused_files);

  let gateway =
    served(axum::Router::new().route("/v1/chat/completions", axum::routing::post(reviewing))).await;
  let stood = stood_with(BTreeMap::from([
    ("BMO_CATALOGUE_GITHUB_BASE".to_owned(), base.to_string_lossy().into_owned()),
    ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ("BMO_LLM_GATEWAY_URL".to_owned(), gateway),
  ]))
  .await;
  let ground = &stood.ground;
  let teammate = reader(&stood, TEAMMATE).await;
  let install = || catalogue_github::install(ground, &teammate, "team/powers", None, None, None);

  listing(ground, &["Team/Powers"], json!([])).await;

  let unreviewed = install().await;

  assert!(matches!(&unreviewed, Err(Fault::Unreviewed(_))), "{unreviewed:?}");
  assert_eq!(brought(&stood, &teammate).await, (0, 0));

  crate::support::rows::supervisor(
    &ground.db,
    "reviewer-own",
    &[
      ("owner_account", TEAMMATE.into()),
      ("provider", "deepseek".into()),
      ("model", "deepseek-flash".into()),
    ],
  )
  .await;
  crate::support::rows::own_key(&ground.db, TEAMMATE, "deepseek").await;

  let refused = install().await;

  assert!(matches!(&refused, Err(Fault::ReviewRefused(_))), "{refused:?}");
  assert_eq!(brought(&stood, &teammate).await, (0, 0));

  moved(&base, "team", "powers", &changed(&clean));

  let installed = install().await.unwrap();

  assert_eq!(installed.review.state, "written");

  // Gone from the list, it is reviewed at its update all the same.
  listing(ground, &[], json!([])).await;
  moved(&base, "team", "powers", &changed(&asking));

  let refused = catalogue::update(ground, &teammate, &installed.id).await;

  assert!(matches!(&refused, Err(Fault::ReviewRefused(_))), "{refused:?}");

  let stayed = catalogue::entry(ground, &teammate, &installed.id).await.unwrap();

  assert_eq!(stayed.versions.len(), 1);
  assert_eq!(stayed.installed.unwrap().version, installed.installed.unwrap().version);
}

#[tokio::test]
async fn an_install_is_held_to_the_commit_shown_and_a_blocked_repository_is_refused() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();

  repository(&base, "team", "minutes", &persona_bundle());

  let stood = stood_with(BTreeMap::from([(
    "BMO_CATALOGUE_GITHUB_BASE".to_owned(),
    base.to_string_lossy().into_owned(),
  )]))
  .await;
  let ground = &stood.ground;
  let teammate = reader(&stood, TEAMMATE).await;
  let readme = |text: &str| BTreeMap::from([("README.md".to_owned(), text.to_owned())]);
  let install = |shown: String| {
    let teammate = &teammate;

    async move { catalogue_github::install(ground, teammate, "team/minutes", None, Some(&shown), None).await }
  };

  listing(ground, &[], json!([])).await;

  let seen = catalogue_github::preview(ground, "team/minutes").await.unwrap().commit;
  let next = moved(&base, "team", "minutes", &readme("Moved.\n"));
  let refused = install(seen).await;

  assert!(matches!(&refused, Err(Fault::Moved(_))), "{refused:?}");

  let installed = install(next).await.unwrap();

  assert_eq!(installed.origin.as_ref().unwrap().git_ref, "HEAD");

  moved(&base, "team", "minutes", &readme("Moved again.\n"));
  store::run(&ground.db, r#"UPDATE "catalogue_github" SET "checked_at" = 0"#, vec![])
    .await
    .unwrap();

  let mut waiting = false;

  for _ in 0..100 {
    let entry = catalogue::entry(ground, &teammate, &installed.id).await.unwrap();

    waiting = entry.origin.unwrap().waiting;

    if waiting {
      break;
    }

    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
  }

  assert!(waiting, "a commit named at the install leaves the ref followed");

  listing(ground, &[], json!([{ "repository": "Team/Minutes", "reason": "rules" }])).await;

  for refused in [
    catalogue_github::preview(ground, "team/minutes").await.map(drop),
    catalogue_github::install(ground, &teammate, "team/minutes", None, None, None)
      .await
      .map(drop),
    catalogue::update(ground, &teammate, &installed.id).await.map(drop),
  ] {
    assert!(matches!(&refused, Err(Fault::Blocked(_))), "{refused:?}");
  }
}

// Two personas of one repository, each in a folder of its own.
fn cast_bundle() -> BTreeMap<String, String> {
  ["guide", "coach"]
    .into_iter()
    .map(|name| {
      (
        format!("personas/{name}/persona.md"),
        format!("---\nname: {name}\ndescription: A character.\n---\nYou are a {name}.\n"),
      )
    })
    .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_installed_persona_answers_the_name_it_is_chosen_by() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();

  repository(&base, "team", "cast", &cast_bundle());

  let stood = stood_with(BTreeMap::from([(
    "BMO_CATALOGUE_GITHUB_BASE".to_owned(),
    base.to_string_lossy().into_owned(),
  )]))
  .await;
  let ground = &stood.ground;
  let teammate = reader(&stood, TEAMMATE).await;
  let preview = catalogue_github::preview(ground, "team/cast").await.unwrap();

  assert!(preview.parts.iter().all(|part| part.piece.is_none()));

  let installed = catalogue_github::install(ground, &teammate, "team/cast", None, None, None)
    .await
    .unwrap();

  crate::support::rows::supervisor(&ground.db, "alpha", &[("owner_account", TEAMMATE.into())]).await;

  let port = front(ground.clone()).await;
  let person = TEAMMATE.to_string();

  assert_eq!(installed.parts.len(), 2);

  for part in installed.parts {
    let piece = part.piece.expect("an installed persona names itself");
    let body = json!({ "persona": piece });
    let path = "/supervisors/alpha/choices";
    let (status, shown) = send(port, Method::PUT, path, Some(&person), Some("member"), body).await;

    assert_eq!(status, 200, "{shown}");
    assert_eq!(shown["persona"]["chosen"], json!(piece), "{shown}");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_named_road_reviews_an_install_only_for_the_administrator_and_where_no_supervisor_stands() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();
  let files: BTreeMap<String, String> = skill_item("plan-work").into_iter().collect();
  let first = "skills/plan-work/SKILL.md";
  let clean = files[first].clone();
  let changed = |text: String| BTreeMap::from([(first.to_owned(), text)]);

  repository(&base, "team", "powers", &changed(format!("{clean}REFUSE ME\n")));

  let gateway =
    served(axum::Router::new().route("/v1/chat/completions", axum::routing::post(reviewing))).await;
  let stood = stood_with(BTreeMap::from([
    ("BMO_CATALOGUE_GITHUB_BASE".to_owned(), base.to_string_lossy().into_owned()),
    ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ("BMO_LLM_GATEWAY_URL".to_owned(), gateway),
  ]))
  .await;
  let ground = &stood.ground;
  let administrator: i64 = ADMINISTRATOR.parse().unwrap();
  let admin = catalogue::reader(ground, ADMINISTRATOR, Some(5)).await.unwrap();

  listing(ground, &["team/powers"], json!([])).await;
  crate::support::rows::own_key(&ground.db, administrator, "deepseek").await;
  crate::support::rows::own_key(&ground.db, TEAMMATE, "deepseek").await;

  let port = front(ground.clone()).await;
  let install = |person: String, road: bool| async move {
    let mut body = json!({ "url": "team/powers" });

    if road {
      body["reviewRoad"] = json!({ "provider": "deepseek", "model": "deepseek-flash" });
    }

    let path = format!("/catalogue/{person}/github/install?company=5");

    send(port, Method::POST, &path, Some(&person), Some("member"), body).await
  };

  let (status, unreviewed) = install(ADMINISTRATOR.to_owned(), false).await;

  assert_eq!((status, &unreviewed["code"]), (502, &json!("review-unavailable")), "{unreviewed}");

  let (status, forbidden) = install(TEAMMATE.to_string(), true).await;

  assert_eq!((status, &forbidden["code"]), (403, &json!("forbidden")), "{forbidden}");

  let (status, refused) = install(ADMINISTRATOR.to_owned(), true).await;

  assert_eq!((status, &refused["code"]), (403, &json!("review-refused")), "{refused}");
  assert_eq!(brought(&stood, &admin).await, (0, 0));

  moved(&base, "team", "powers", &changed(clean));

  let (status, installed) = install(ADMINISTRATOR.to_owned(), true).await;

  assert_eq!(status, 200, "{installed}");
  assert_eq!(installed["review"]["state"], json!("written"), "{installed}");

  // A registered supervisor reviews, and its road that opens on no key is not swapped for the one named.
  crate::support::rows::supervisor(
    &ground.db,
    "reviewer-own",
    &[("owner_account", administrator.into()), ("provider", "moonshot".into())],
  )
  .await;

  let (status, unreviewed) = install(ADMINISTRATOR.to_owned(), true).await;

  assert_eq!((status, &unreviewed["code"]), (502, &json!("review-unavailable")), "{unreviewed}");
}

const SVG: &str =
  r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><script>alert(1)</script></svg>"#;

// Bytes no text is made of, which the store takes by the file's name alone.
fn png(bytes: usize) -> Vec<u8> {
  let mut png = b"\x89PNG\r\n\x1a\n".to_vec();

  png.resize(bytes, 0xff);
  png
}

// The persona's repository with a PNG icon of `bytes` bytes and one SVG introduction picture.
fn pictured_bundle(bytes: usize) -> BTreeMap<String, Vec<u8>> {
  let manifest = PERSONA_MANIFEST
    .lines()
    .map(|line| match line.starts_with("icon = ") {
      true => "icon = \"icon.png\"\npictures = [\"shot.svg\"]",
      false => line,
    })
    .collect::<Vec<_>>()
    .join("\n");
  let mut files: BTreeMap<String, Vec<u8>> =
    persona_bundle().into_iter().map(|(path, text)| (path, text.into_bytes())).collect();

  files.insert("bmo-extension.toml".to_owned(), manifest.into_bytes());
  files.insert("icon.png".to_owned(), png(bytes));
  files.insert("shot.svg".to_owned(), SVG.as_bytes().to_vec());
  files
}

fn refused_as(refused: Result<impl std::fmt::Debug, Fault>, code: &str) {
  assert!(matches!(&refused, Err(Fault::Picture(said, _)) if *said == code), "{refused:?}");
}

#[tokio::test]
async fn a_repository_s_pictures_are_installed_and_served_to_whom_the_plugin_is_shown() {
  let mirror = tempfile::tempdir().unwrap();
  let base = mirror.path().to_path_buf();

  repository(&base, "team", "minutes", &pictured_bundle(1024));
  repository(&base, "team", "heavy", &pictured_bundle(600 * 1024));
  repository(&base, "team", "huge", &pictured_bundle(3 * 1024 * 1024));

  let filtered = filtering(&base, "team", "huge");
  let stood = stood_with(BTreeMap::from([("BMO_CATALOGUE_GITHUB_BASE".to_owned(), filtered)])).await;
  let ground = &stood.ground;
  let teammate = reader(&stood, TEAMMATE).await;

  // Past the icon's limit the tool host refuses, and past a picture's the store does, each under the same code.
  refused_as(catalogue_github::preview(ground, "team/heavy").await, "picture-too-large");
  refused_as(catalogue_github::preview(ground, "team/huge").await, "picture-too-large");

  let preview = catalogue_github::preview(ground, "team/minutes").await.unwrap();
  let icon = preview.listing.icon.and_then(|icon| icon.picture).expect("the PNG icon");
  let shot = preview.listing.pictures[0].sha256.clone();
  let installed = catalogue_github::install(ground, &teammate, "team/minutes", None, None, None)
    .await
    .unwrap();
  let front = Front::new("secret".to_owned(), ground.clone()).unwrap();
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(front));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let get = |account: i64, path: String| async move {
    reqwest::Client::new()
      .get(format!("http://127.0.0.1:{port}/catalogue/{account}/{path}"))
      .bearer_auth("secret")
      .header("Owner-Key", account.to_string())
      .send()
      .await
      .unwrap()
  };
  let own = |sha256: &str| format!("apps/{}/pictures/{sha256}", installed.id);

  for path in [own(&shot), format!("public/pictures/{shot}")] {
    let served = get(TEAMMATE, path.clone()).await;
    let header = |name: &str| served.headers()[name].to_str().unwrap().to_owned();

    assert_eq!(served.status(), 200, "{path}");
    assert_eq!(header("content-type"), "image/svg+xml");
    assert_eq!(header("x-content-type-options"), "nosniff");
    assert_eq!(
      header("content-security-policy"),
      "default-src 'none'; style-src 'unsafe-inline'; sandbox"
    );
    assert_eq!(header("cache-control"), "private, max-age=31536000, immutable");
    assert_eq!(served.bytes().await.unwrap(), SVG.as_bytes());
  }

  assert_eq!(get(TEAMMATE, own(&icon.sha256)).await.bytes().await.unwrap(), png(1024));
  assert_eq!(get(NEIGHBOUR, own(&shot)).await.status(), 404);
  assert_eq!(get(TEAMMATE, own(&"0".repeat(64))).await.status(), 404);

  for malformed in [shot.to_uppercase(), "..%2Fshot".to_owned()] {
    assert_eq!(get(TEAMMATE, own(&malformed)).await.status(), 400, "{malformed}");
    assert_eq!(get(TEAMMATE, format!("public/pictures/{malformed}")).await.status(), 400, "{malformed}");
  }
}

#[tokio::test]
async fn the_kept_pictures_drop_the_longest_unread_past_their_bound() {
  let stood = stood_with(BTreeMap::new()).await;
  let ground = &stood.ground;
  let mut kept = Vec::new();

  for byte in [1_u8, 2, 3] {
    kept.push(catalogue_pictures::keep(ground, "image/png", &[byte; 100]).await.unwrap());
  }

  let folder = ground.roots.data.join("agency/catalogue/pictures");

  // The second was read longest ago.
  for (sha256, age) in kept.iter().zip([2, 3, 1]) {
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(age * 60);

    std::fs::File::options()
      .write(true)
      .open(folder.join(sha256))
      .unwrap()
      .set_modified(then)
      .unwrap();
  }

  catalogue_pictures::trim(&folder, 200).await.unwrap();

  assert!(catalogue_pictures::read(ground, &kept[1]).await.is_none());
  assert!(catalogue_pictures::read(ground, &kept[0]).await.is_some());
  assert!(catalogue_pictures::read(ground, &kept[2]).await.is_some());
}
