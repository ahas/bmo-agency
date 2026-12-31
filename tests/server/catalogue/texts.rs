//! An item's languages, review line, memory pack and manifest.

use super::*;

// "the maker asks for the other languages: each locale holding no text is filled and marked machine; the maker sets
// one locale, which takes its mark away, or clears it; a reader who is neither maker, owner nor head may do neither"
#[tokio::test]
async fn filled_languages_are_marked_machine_and_a_correction_takes_the_mark_away() {
  let stood = stood().await;
  let ground = &stood.ground;

  agency_server::skills::save(
    ground,
    &MAKER.to_string(),
    "tidy-notes",
    &skill_files("tidy-notes", "Tidies."),
  )
  .await
  .unwrap();

  let maker = reader(&stood, MAKER).await;

  share(ground, &maker, "tidy-notes", &[], (Some("skill"), Some("ko"))).await.unwrap();

  let translated = |language: &'static str, text: String| async move {
    Ok::<String, String>(format!("[{language}] {text}"))
  };
  let teammate = reader(&stood, TEAMMATE).await;

  assert!(matches!(
    catalogue::fill_languages(ground, &teammate, "17-tidy-notes", translated).await,
    Err(Fault::Forbidden(_))
  ));

  let filled = catalogue::fill_languages(ground, &maker, "17-tidy-notes", translated).await.unwrap();

  assert_eq!(filled.titles.get("en").map(String::as_str), Some("[English] Tidy notes"));
  assert_eq!(filled.descriptions.get("ja").map(String::as_str), Some("[Japanese] Tidies."));
  assert_eq!(filled.titles.get("ko").map(String::as_str), Some("Tidy notes"), "the maker's own stays");
  assert_eq!(filled.machine, ["en", "ja", "zh-CN"]);

  // The head of the maker's unit may fill them too; a teammate may set none.
  assert!(
    catalogue::entry(ground, &reader(&stood, HEAD).await, "17-tidy-notes")
      .await
      .unwrap()
      .may
      .translate
  );
  assert!(matches!(
    catalogue::text(ground, &teammate, "17-tidy-notes", "en", Some("Mine"), None).await,
    Err(Fault::Forbidden(_))
  ));

  let corrected =
    catalogue::text(ground, &maker, "17-tidy-notes", "en", Some("Tidy notes"), Some("Tidies the notes."))
      .await
      .unwrap();

  assert_eq!(corrected.titles.get("en").map(String::as_str), Some("Tidy notes"));
  assert_eq!(corrected.machine, ["ja", "zh-CN"]);

  let cleared = catalogue::text(ground, &maker, "17-tidy-notes", "ja", None, None).await.unwrap();

  assert!(!cleared.titles.contains_key("ja"));
  assert_eq!(cleared.machine, ["zh-CN"]);
  assert!(matches!(
    catalogue::text(ground, &maker, "17-tidy-notes", "fr", Some("x"), None).await,
    Err(Fault::BadRequest(_))
  ));
}

#[test]
fn a_review_names_the_item_s_kind_on_its_first_line() {
  let files = json!({ "SKILL.md": "---\nname: a\ndescription: b\n---\n", "mcp.toml": "[server]" });

  for (kind, first) in [
    ("skill", "The item is a skill"),
    ("mcp", "The item is an MCP server"),
    ("app", "The item is an app"),
  ] {
    let input = catalogue::review_input(kind, &Asks::default(), 0, &files);

    assert!(input.lines().next().unwrap().starts_with(first), "{input}");
    assert!(input.contains("=== SKILL.md ===") && input.contains("=== mcp.toml ==="), "{input}");
  }
}

#[test]
fn a_versions_memory_pack_becomes_lessons_keyed_under_the_item_and_only_whole_tips_and_checks_stand() {
  let pack = vec![
    serde_json::json!({ "key": "notes-first", "type": "tip", "text": "Read the notes first.", "recallCondition": "the week is asked about", "importance": 6 }),
    serde_json::json!({ "key": "verify", "type": "check", "text": "Check the date.", "recallCondition": "a date is written" }),
    serde_json::json!({ "key": "long", "type": "tip", "text": "Keep it short.", "recallCondition": "é".repeat(301) }),
    serde_json::json!({ "key": "a-fact", "type": "fact", "text": "Not a lesson.", "recallCondition": "never" }),
    serde_json::json!({ "key": "no-condition", "type": "tip", "text": "Missing its situation." }),
  ];
  let lessons =
    agency_server::installed_items::pack_lessons("shared-3-17-week", "app-shared-3-17-week-21", &pack);

  assert_eq!(
    lessons
      .iter()
      .map(|lesson| (lesson.key.as_str(), lesson.kind.as_str(), lesson.importance))
      .collect::<Vec<_>>(),
    [
      ("shared-3-17-week.notes-first", "tip", Some(6)),
      ("shared-3-17-week.verify", "check", None),
      ("shared-3-17-week.long", "tip", None)
    ]
  );
  // A recall condition alone becomes the situation, unless it is longer than one may be.
  assert_eq!(
    lessons
      .iter()
      .map(|lesson| (lesson.situations.clone(), lesson.always))
      .collect::<Vec<_>>(),
    [
      (Some(vec!["the week is asked about".to_owned()]), Some(true)),
      (Some(vec!["a date is written".to_owned()]), Some(true)),
      (None, Some(true))
    ]
  );
  assert!(
    lessons
      .iter()
      .all(|lesson| lesson.actor_name.as_deref() == Some("app-shared-3-17-week-21"))
  );
  assert!(lessons.iter().all(|lesson| lesson.subjects.is_empty()));
  assert!(agency_server::installed_items::pack_lessons("x", "y", &[]).is_empty());
}

#[tokio::test]
async fn an_entry_carries_its_newest_version_s_extension_manifest() {
  let stood = stood().await;
  let ground = &stood.ground;
  let mut files = skill_files("tidy-notes", "Tidies.");

  files.insert(
    "bmo-extension.toml".to_owned(),
    "name = \"tidy-notes\"\npublisher = \"team-tools\"\ncategories = [\"skill\"]\n\n[contributes]\nskills = [\"SKILL.md\"]\n"
      .to_owned(),
  );
  agency_server::skills::save(ground, &MAKER.to_string(), "tidy-notes", &files)
    .await
    .unwrap();

  let maker = reader(&stood, MAKER).await;
  let shared = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();
  let extension = shared.extension.expect("the entry carries the manifest");

  assert_eq!(extension.publisher.as_deref(), Some("team-tools"));
  assert_eq!(extension.categories, vec!["skill".to_owned()]);
  assert_eq!(extension.contributes.get("skills"), Some(&vec!["SKILL.md".to_owned()]));
}

// A version's memory pack is what a receiver and a head read before installing: the entry carries the newest
// version's lessons, and every version its own.
#[tokio::test]
async fn an_entry_carries_its_versions_memory_pack_as_shared() {
  let stood = stood().await;
  let ground = &stood.ground;
  let mut files = skill_files("tidy-notes", "Tidies.");

  files.insert(
    "memory.toml".to_owned(),
    "[[memory]]\nkey = \"when\"\ntype = \"tip\"\ntext = \"Tidy a note with the tidy-notes skill.\"\nsituations = [\"a messy note\"]\nimportance = 4\n"
      .to_owned(),
  );
  agency_server::skills::save(ground, &MAKER.to_string(), "tidy-notes", &files)
    .await
    .unwrap();

  let maker = reader(&stood, MAKER).await;
  let shared = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();
  let lesson = shared.memories.first().expect("the entry carries the pack");

  assert_eq!(shared.memories.len(), 1);
  assert_eq!((lesson.key.as_str(), lesson.kind.as_str()), ("when", "tip"));
  assert_eq!(lesson.text, "Tidy a note with the tidy-notes skill.");
  assert_eq!(
    (lesson.situations.as_slice(), lesson.importance),
    (&["a messy note".to_owned()][..], Some(4))
  );
  assert_eq!(shared.versions.last().map(|one| &one.memories), Some(&shared.memories));
}
