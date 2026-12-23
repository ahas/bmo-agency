//! A skill shared and installed at home with no PC.

use super::*;

// "a skill is shared from the maker's skills at home, installed into the receiver's with no PC, kept on its newest
// version whether or not their PC is heard, dropped with its attachments, and adopted as their own"
#[tokio::test]
async fn a_skill_is_shared_installed_moved_dropped_and_adopted_at_home_with_no_pc() {
  let stood = stood().await;
  let ground = &stood.ground;
  let data = &ground.roots.data;

  agency_server::skills::save(
    ground,
    &MAKER.to_string(),
    "tidy-notes",
    &skill_files("tidy-notes", "Tidies."),
  )
  .await
  .unwrap();

  let maker = reader(&stood, MAKER).await;
  let shared = share(ground, &maker, "tidy-notes", &[], (Some("skill"), Some("ko"))).await.unwrap();

  assert_eq!(shared.kind, "skill");
  assert_eq!(shared.language.as_deref(), Some("ko"));
  assert_eq!(shared.titles.get("ko").map(String::as_str), Some("Tidy notes"));
  assert!(shared.permissions.network.is_empty() && shared.permissions.secrets.is_empty());
  assert!(shared.server.is_none());

  // The teammate holds no PC at all, and installs it into their skills at home.
  let teammate = reader(&stood, TEAMMATE).await;
  let installed = catalogue::install(ground, &teammate, "17-tidy-notes").await.unwrap();
  let copy = agency_server::skills::one(data, &TEAMMATE.to_string(), "tidy-notes").unwrap();

  assert_eq!(installed.installed.as_ref().unwrap().version, shared.version);
  assert_eq!(copy.received, Some(("17-tidy-notes".to_owned(), shared.version.clone())));
  assert_eq!(copy.origin(), "installed");
  assert!(
    data.join("agency/skills/21/tidy-notes/references/style.md").is_file(),
    "the reference file reaches the receiver's skills"
  );
  assert!(matches!(
    agency_server::skills::save(
      ground,
      &TEAMMATE.to_string(),
      "tidy-notes",
      &skill_files("tidy-notes", "Mine.")
    )
    .await,
    Err(agency_server::skills::Fault::NameTaken(_))
  ));

  // A new version asking for nothing more moves the copy as the copies are kept, with no PC heard.
  tokio::time::sleep(std::time::Duration::from_millis(3)).await;
  agency_server::skills::save(
    ground,
    &MAKER.to_string(),
    "tidy-notes",
    &skill_files("tidy-notes", "Tidier."),
  )
  .await
  .unwrap();

  let second = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap().version;

  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert_eq!(
    catalogue::entry(ground, &teammate, "17-tidy-notes")
      .await
      .unwrap()
      .installed
      .unwrap()
      .version,
    second
  );
  assert!(
    std::fs::read_to_string(data.join("agency/skills/21/tidy-notes/SKILL.md"))
      .unwrap()
      .contains("Tidier."),
    "the copy stands on the newest version"
  );

  // Dropped, the folder goes with its attachments; installed again and adopted, it is the teammate's own.
  sea_orm::ConnectionTrait::execute_unprepared(
    &ground.db,
    r#"INSERT INTO "agent_attachments" VALUES ('21', 'supervisor', 'mate-bmo', 'skill', 'tidy-notes', 1)"#,
  )
  .await
  .unwrap();
  catalogue::uninstall(ground, &teammate, "17-tidy-notes").await.unwrap();
  assert!(agency_server::skills::one(data, &TEAMMATE.to_string(), "tidy-notes").is_none());
  assert!(
    agency_server::attachments::holders_of(&ground.db, "21", "skill", "tidy-notes")
      .await
      .unwrap()
      .is_empty(),
    "a dropped copy's attachments go with it"
  );

  catalogue::install(ground, &teammate, "17-tidy-notes").await.unwrap();

  let adopted = catalogue::adopt(ground, &teammate, "17-tidy-notes").await.unwrap();

  assert!(adopted.installed.is_none());
  assert_eq!(
    agency_server::skills::one(data, &TEAMMATE.to_string(), "tidy-notes").unwrap().origin(),
    "own"
  );
}
