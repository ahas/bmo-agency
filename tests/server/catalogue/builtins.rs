//! The platform's own services listed and switched.

use super::*;

// One built-in extension as the tool host's record of a service gives it.
fn built(name: &str, service: &str, contributes: Value) -> String {
  json!({
    "name": name,
    "publisher": "bmo",
    "title": name,
    "description": format!("{name} does its one thing for the platform."),
    "language": "en",
    "titles": { "ko": name },
    "descriptions": {},
    "iconSvg": Value::Null,
    "iconName": "i-lucide-notebook",
    "categories": [name],
    "repository": format!("https://github.com/ahas/{service}"),
    "version": "1.0.0",
    "engines": { "bmo": ">=1" },
    "dependencies": [],
    "contributes": contributes,
    "service": service,
  })
  .to_string()
}

// "the store lists the platform's own services as built-in extensions, never installed and never deleted, and a
// person switches one off for themselves, which is the app's own setting on the chain"
#[tokio::test]
async fn the_store_lists_the_platform_s_own_services_and_a_person_switches_one_off() {
  let stood = stood().await;
  let ground = &stood.ground;
  let kept = ground.roots.data.join("tool-host/built-in");

  std::fs::create_dir_all(&kept).unwrap();
  // What each thing it contributes is, and the lesson it leaves, as the tool host told them off its files.
  let mut note_record: Value = serde_json::from_str(&built(
    "note",
    "note",
    json!({ "apps": ["note"], "tools": ["note"], "memory_packs": ["note.when"] }),
  ))
  .unwrap();

  note_record["registeredAt"] = json!(7);
  note_record["about"] = json!({
    "apps": { "note": "Keeping and finding one's notes." },
    "memory_packs": { "note.when": "Keep and find notes with bmo/note_*." },
  });
  note_record["memories"] = json!([{
    "key": "note.when",
    "type": "tip",
    "text": "Keep and find notes with bmo/note_*.",
    "situations": ["a note to keep or find"],
  }]);
  std::fs::write(kept.join("note.json"), note_record.to_string()).unwrap();
  std::fs::write(kept.join("stage.json"), built("stage", "theater", json!({ "personas": ["stage"] })))
    .unwrap();

  let teammate = reader(&stood, TEAMMATE).await;
  let listed = catalogue::list(ground, &teammate).await.unwrap();
  let note = listed
    .apps
    .iter()
    .find(|one| one.name == "note")
    .expect("the store lists its own services");

  assert!(note.built_in);
  assert_eq!(held_parts(note), [("app", "note"), ("memory-pack", "note.when")]);
  assert_eq!(note.shared_at, 7);
  assert_eq!(note.kind, "app");
  assert_eq!(note.key, "note");
  assert_eq!(note.maker, "note", "the service that declares it stands as its maker");
  assert_eq!(note.on, Some(true), "a built-in stands until it is switched off");
  assert_eq!(note.extension.as_ref().unwrap().publisher.as_deref(), Some("bmo"));
  assert_eq!(
    note
      .extension
      .as_ref()
      .unwrap()
      .about
      .get("apps")
      .and_then(|one| one.get("note"))
      .map(String::as_str),
    Some("Keeping and finding one's notes."),
    "what each contributed thing is travels with the extension"
  );
  assert_eq!(
    note
      .memories
      .iter()
      .map(|one| (one.key.as_str(), one.situations.join(", ")))
      .collect::<Vec<_>>(),
    vec![("note.when", "a note to keep or find".to_owned())],
    "the lessons a built-in leaves stand as its memories"
  );
  assert!(
    note.versions.is_empty() && note.installed.is_none(),
    "a built-in is never installed nor versioned"
  );
  assert!(
    !note.may.install && !note.may.uninstall && !note.may.withdraw,
    "a built-in is never installed nor deleted"
  );
  assert!(note.may.turn_on_own, "only its switch is the reader's");

  let stage = listed.apps.iter().find(|one| one.name == "stage").unwrap();

  assert_eq!(stage.kind, "persona", "a service is listed under the point it contributes to");
  assert_eq!(stage.on, Some(true));

  // Switched off, the link stands on the chain for the reader alone, and the listing reads it back.
  let off = catalogue::switch_builtin(ground, &teammate, "note", None, false).await.unwrap();

  assert_eq!(off.on, Some(false));
  assert_eq!(
    stood
      .chain
      .links
      .lock()
      .unwrap()
      .get(&("app.note.on".to_owned(), format!("person:{TEAMMATE}")))
      .cloned(),
    Some(json!(false))
  );

  let again = catalogue::list(ground, &teammate).await.unwrap();

  assert_eq!(again.apps.iter().find(|one| one.name == "note").unwrap().on, Some(false));
  assert_eq!(
    again.apps.iter().find(|one| one.name == "stage").unwrap().on,
    Some(true),
    "another service's switch is untouched"
  );

  // One the reader has never heard of is no built-in, and no service of a company's store.
  assert!(matches!(
    catalogue::builtin(ground, &teammate, "nothere").await,
    Err(Fault::NotFound(_))
  ));
}

// A chain that does not answer switches nothing on: the platform's own service a person has never switched stands
// off for them while the account service is silent, its default allowing nothing (docs/account-isolation.md, 「The
// platform mode」).
#[tokio::test]
async fn a_chain_that_does_not_answer_switches_no_built_in_on() {
  let stood = stood().await;
  let kept = stood.ground.roots.data.join("tool-host/built-in");

  std::fs::create_dir_all(&kept).unwrap();
  std::fs::write(kept.join("note.json"), built("note", "note", json!({ "apps": ["note"] }))).unwrap();

  let teammate = reader(&stood, TEAMMATE).await;
  let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
  let silent = ground_with(
    stood.ground.db.clone(),
    stood.home.path(),
    &BTreeMap::from([
      (
        personal_apps::POCKET_VARIABLE.to_owned(),
        stood.ground.vars()[personal_apps::POCKET_VARIABLE].clone(),
      ),
      ("WEB_ADDRESS".to_owned(), format!("http://{gone}")),
      ("WEB_TOKEN".to_owned(), "chain-token".to_owned()),
    ]),
  );
  let listed = catalogue::list(&silent, &teammate).await.unwrap();

  assert_eq!(listed.apps.iter().find(|one| one.name == "note").unwrap().on, Some(false));
}

// A supervisor's brain newly made is the one a memory pack could not stand in before, so its owner's copies are kept
// again; a brain kept, undeployed or failed, or one of no owner, sets nothing off.
#[test]
fn only_a_brain_newly_made_keeps_its_owners_copies_again() {
  use bmo_agency_client::BrainBirth;

  assert_eq!(catalogue::kept_on_birth(BrainBirth::Made, Some(17)), Some("17".to_owned()));
  assert_eq!(catalogue::kept_on_birth(BrainBirth::Made, None), None);

  for birth in [BrainBirth::Kept, BrainBirth::None, BrainBirth::Failed] {
    assert_eq!(catalogue::kept_on_birth(birth, Some(17)), None);
  }
}
