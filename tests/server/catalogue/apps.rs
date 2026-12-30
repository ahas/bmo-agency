//! An app shared, seen, installed, updated, recalled, dropped and adopted, its dependencies and its listing.
//!
//! A maker's app is shared with their team and heads, its source read off their PC's real runner; a target outside
//! the maker's ceiling and one of another company are refused; a colleague of the same unit sees and installs it,
//! their PC receiving the source, building it and putting it home standing for the shared app, their own switch
//! turned on; a colleague of another unit and a person of another company never meet it; a new version reaches the
//! copy as the copies are kept; a head's recall takes the copy away; and a copy is dropped and adopted.

use super::*;

// The maker's app in their PC's 'my apps', what it does `said`.
fn app(pc: &Path, name: &str, said: &str) {
  let dir = pc.join(node_link::runner::MY_APPS).join(name);

  std::fs::create_dir_all(&dir).unwrap();
  std::fs::write(
    dir.join("tool.toml"),
    format!(
      "[tool]\nname = \"{name}\"\nprotocol = 1\nrun = [\"python3\", \"main.py\"]\n\n[[entry]]\nnamespace = \"my\"\nname = \"{name}\"\ndescription = \"{said}\"\ninput = \"input.json\"\ncapabilities = [\"my.own\"]\n"
    ),
  )
  .unwrap();
  std::fs::write(dir.join("input.json"), r#"{ "type": "object" }"#).unwrap();
  std::fs::write(dir.join("main.py"), "print('{}')").unwrap();
}

const STRANGER: i64 = 51;

// The same app with a `bmo-extension.toml` at its root, so the manifest's publisher and dependencies reach the
// version as the bundle is read on the share.
fn app_with(pc: &Path, name: &str, said: &str, extension: &str) {
  app(pc, name, said);

  std::fs::write(pc.join(node_link::runner::MY_APPS).join(name).join("bmo-extension.toml"), extension)
    .unwrap();
}

#[test]
fn a_review_is_handed_what_the_manifest_asks_and_every_file_under_its_path() {
  let input = catalogue::review_input(
    "app",
    &Asks {
      network: vec!["rates.example.org".to_owned()],
      secrets: Vec::new(),
    },
    2,
    &json!({ "main.py": "print('{}')", "tool.toml": "[tool]", "memory.toml": "[[memory]]" }),
  );

  assert!(input.contains("the network at: rates.example.org."));
  assert!(input.contains("the secrets: none."));
  assert!(
    input.contains("leaves 2 lessons in the brain of every agent a receiver owns."),
    "{input}"
  );
  assert!(input.contains("=== memory.toml ==="));
  assert!(
    catalogue::review_input("app", &Asks::default(), 0, &json!({})).contains("It carries no memory pack.")
  );

  // A content kind is described to the reviewer as itself, never as a tool run on a receiver's PC.
  for (kind, word) in [
    ("persona", "persona"),
    ("system-prompt", "system prompt"),
    ("memory-pack", "memory pack"),
  ] {
    let said = catalogue::review_input(kind, &Asks::default(), 0, &json!({}));

    assert!(said.to_lowercase().contains(word), "a {kind} is named as one: {said}");
    assert!(
      !said.contains("built and run on each receiver's PC"),
      "a {kind} places nothing on a PC: {said}"
    );
  }
  assert!(input.contains("=== main.py ===\nprint('{}')"));
  assert!(input.find("=== main.py ===") < input.find("=== tool.toml ==="));
  assert!(
    Asks {
      network: vec!["a".to_owned()],
      secrets: Vec::new()
    }
    .grows_over(&Asks::default())
  );
  assert!(!Asks::default().grows_over(&Asks {
    network: vec!["a".to_owned()],
    secrets: Vec::new()
  }));
}

#[tokio::test]
async fn an_app_is_shared_seen_installed_updated_and_recalled_within_the_company_alone() {
  let stood = stood().await;
  let ground = &stood.ground;
  let maker_pc = stood.pc(MAKER).await;
  let teammate_pc = stood.pc(TEAMMATE).await;

  app(&maker_pc, "weekly", "Sums up the week.");

  // The maker's app is placed and pointed at on their PC first, as their BMO's put does.
  personal_apps::put(ground, &MAKER.to_string(), "weekly").await.unwrap();

  let maker = reader(&stood, MAKER).await;

  // A target beyond the maker's ceiling, and one of another company, are refused.
  assert!(matches!(
    share(ground, &maker, "weekly", &[json!({ "company": true })], (None, None)).await,
    Err(Fault::ScopeWithheld(scope)) if scope == "company"
  ));
  assert!(matches!(
    share(ground, &maker, "weekly", &[json!({ "person": STRANGER })], (None, None)).await,
    Err(Fault::OtherCompany(_))
  ));

  let shared = share(ground, &maker, "weekly", &[], (None, None)).await.unwrap();

  // It is offered to the maker's company alone, by the platform's rule naming it.
  assert_eq!(
    stood.chain.rules.lock().unwrap().get("app.shared-3-17-weekly.offered"),
    Some(&json!([{ "who": "unit:3", "value": true }]))
  );
  assert_eq!(shared.id, "17-weekly");
  let first = shared.version.clone();

  assert_eq!(shared.targets, vec![json!({ "team": true }), json!({ "heads": true })]);
  assert!(!shared.may.install, "a maker installs no copy of their own app");

  // A teammate sees it and installs it; a colleague of another unit and a stranger never meet it.
  let teammate = reader(&stood, TEAMMATE).await;
  let listed = catalogue::list(ground, &teammate).await.unwrap();

  assert_eq!(listed.apps.len(), 1);
  assert!(listed.apps[0].may.install);
  assert_eq!(listed.notices[0].kind, "shared");
  assert!(catalogue::list(ground, &reader(&stood, NEIGHBOUR).await).await.unwrap().apps.is_empty());
  assert!(catalogue::list(ground, &reader(&stood, STRANGER).await).await.unwrap().apps.is_empty());
  assert!(matches!(
    catalogue::install(ground, &reader(&stood, NEIGHBOUR).await, "17-weekly").await,
    Err(Fault::NotFound(_))
  ));

  let installed = catalogue::install(ground, &teammate, "17-weekly").await.unwrap();

  assert_eq!(installed.installed.as_ref().unwrap().version, first);
  assert_eq!(installed.installed.as_ref().unwrap().how, "self");
  assert!(
    teammate_pc.join("my-apps/weekly/main.py").exists(),
    "the source reaches the teammate's PC"
  );
  assert_eq!(home_pointer(&stood, TEAMMATE, "weekly").unwrap()["app"], "shared-3-17-weekly");
  assert_eq!(stood.chain.said("app.shared-3-17-weekly.on", "person:21"), Some(json!(true)));
  // The installed copy is not the teammate's to share on.
  assert!(matches!(
    share(ground, &teammate, "weekly", &[], (None, None)).await,
    Err(Fault::Forbidden(_))
  ));

  // A new version asking for nothing more reaches the copy as the copies are kept.
  tokio::time::sleep(std::time::Duration::from_millis(3)).await;
  app(&maker_pc, "weekly", "Sums up the week, shorter.");

  personal_apps::put(ground, &MAKER.to_string(), "weekly").await.unwrap();

  let second = share(ground, &maker, "weekly", &[], (None, None)).await.unwrap().version;
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();

  let moved = catalogue::entry(ground, &teammate, "17-weekly").await.unwrap();

  assert_eq!(moved.installed.unwrap().version, second);

  // The head of the unit recalls it there: the copy is taken away as the teammate's copies are kept.
  let head = reader(&stood, HEAD).await;
  let headed = catalogue::entry(ground, &head, "17-weekly").await.unwrap();

  assert_eq!(headed.may.recall, vec!["unit:40".to_owned()]);
  assert!(matches!(
    catalogue::recall(ground, &teammate, "17-weekly", Some(40)).await,
    Err(Fault::Forbidden(_))
  ));
  catalogue::recall(ground, &head, "17-weekly", Some(40)).await.unwrap();
  assert_eq!(stood.chain.said("app.shared-3-17-weekly.offered", "unit:40"), Some(json!(false)));
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert!(home_pointer(&stood, TEAMMATE, "weekly").is_none(), "the recalled copy is taken away");
  assert!(catalogue::entry(ground, &maker, "17-weekly").await.unwrap().installs == 0);
}

#[tokio::test]
async fn a_head_turns_an_app_on_for_their_unit_and_a_copy_is_dropped_or_adopted() {
  let stood = stood().await;
  let ground = &stood.ground;
  let maker_pc = stood.pc(MAKER).await;
  let teammate_pc = stood.pc(TEAMMATE).await;

  app(&maker_pc, "tally", "Counts the days.");
  personal_apps::put(ground, &MAKER.to_string(), "tally").await.unwrap();

  let maker = reader(&stood, MAKER).await;

  share(ground, &maker, "tally", &[], (None, None)).await.unwrap();

  // The head turns it on for unit 40, locked: the teammate's copy is installed as their copies are kept, and they may
  // neither drop it nor adopt it.
  let head = reader(&stood, HEAD).await;

  catalogue::switch_unit(ground, &head, "17-tally", 40, true, true).await.unwrap();
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();

  let teammate = reader(&stood, TEAMMATE).await;
  let copy = catalogue::entry(ground, &teammate, "17-tally").await.unwrap();

  assert_eq!(copy.installed.as_ref().unwrap().how, "unit");
  assert!(matches!(
    catalogue::uninstall(ground, &teammate, "17-tally").await,
    Err(Fault::Locked(_))
  ));

  // Unlocked, the teammate adopts the copy as their own: it no longer stands for the shared app.
  catalogue::switch_unit(ground, &head, "17-tally", 40, true, false).await.unwrap();

  let adopted = catalogue::adopt(ground, &teammate, "17-tally").await.unwrap();

  assert!(adopted.installed.is_none());
  assert!(home_pointer(&stood, TEAMMATE, "tally").unwrap().get("app").is_none());
  assert!(!teammate_pc.join("my-apps/tally").join(node_link::keeping::RECEIVED_MARK).exists());
  assert_eq!(stood.chain.said("app.shared-3-17-tally.on", "person:21"), Some(json!(false)));

  // Kept again, the adopted app is the teammate's own and nothing is installed over it.
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert!(catalogue::entry(ground, &teammate, "17-tally").await.unwrap().installed.is_none());

  // A withdrawn app is installed by nobody new.
  assert!(matches!(
    catalogue::withdraw(ground, &teammate, "17-tally").await,
    Err(Fault::Forbidden(_))
  ));
  catalogue::withdraw(ground, &maker, "17-tally").await.unwrap();
  assert!(matches!(
    catalogue::install(ground, &teammate, "17-tally").await,
    Err(Fault::Withdrawn(_))
  ));
}

// "the administrator is a member of their own company's catalogue: they install a copy there on the runner their
// records name, as any member does, and keep recalling at the platform; in another company they install nothing"
#[tokio::test]
async fn the_administrator_installs_in_their_own_company_alone() {
  let stood = stood().await;
  let ground = &stood.ground;
  let own_pc = stood.pc(STRANGER).await;
  let other_pc = stood.pc(MAKER).await;
  // The administrator's runner is their own PC's, as any member's is.
  let administrator_pc = stood.pc(ADMINISTRATOR.parse().unwrap()).await;

  // An app of the administrator's own company, and one of another.
  app(&own_pc, "daily", "Says the day.");
  personal_apps::put(ground, &STRANGER.to_string(), "daily").await.unwrap();
  share(ground, &reader(&stood, STRANGER).await, "daily", &[], (None, None))
    .await
    .unwrap();
  app(&other_pc, "weekly", "Sums up the week.");
  personal_apps::put(ground, &MAKER.to_string(), "weekly").await.unwrap();
  share(ground, &reader(&stood, MAKER).await, "weekly", &[], (None, None)).await.unwrap();

  let own = catalogue::reader(ground, ADMINISTRATOR, Some(5)).await.unwrap();
  let other = catalogue::reader(ground, ADMINISTRATOR, Some(3)).await.unwrap();

  assert!(own.member().is_some(), "their home unit stands in company 5");
  assert!(other.member().is_none());

  // In another company: every app seen and recalled at the platform, none installed.
  let weekly = catalogue::entry(ground, &other, "17-weekly").await.unwrap();

  assert!(!weekly.may.install);
  assert_eq!(weekly.may.recall, vec!["platform".to_owned()]);
  assert!(matches!(
    catalogue::install(ground, &other, "17-weekly").await,
    Err(Fault::Forbidden(_))
  ));

  // In their own company: installed as a member, received into their own 'my apps' and put home for them.
  let daily = catalogue::entry(ground, &own, "51-daily").await.unwrap();

  assert!(daily.may.install);
  assert_eq!(daily.may.recall, vec!["platform".to_owned()]);

  let installed = catalogue::install(ground, &own, "51-daily").await.unwrap();

  assert_eq!(installed.installed.as_ref().unwrap().how, "self");
  assert!(installed.may.uninstall && installed.may.clone);
  assert!(
    administrator_pc.join("my-apps/daily/main.py").exists(),
    "the source reaches the administrator's runner"
  );
  assert_eq!(home_pointer(&stood, 1, "daily").unwrap()["app"], "shared-5-51-daily");
}

#[tokio::test]
async fn an_app_installs_its_dependencies_and_refuses_a_missing_member_and_a_cycle() {
  let set = stood().await;
  let ground = &set.ground;
  let maker_pc = set.pc(MAKER).await;
  let _teammate_pc = set.pc(TEAMMATE).await;
  let maker = reader(&set, MAKER).await;
  let teammate = reader(&set, TEAMMATE).await;

  // The dependency, published as `team-tools.calendar`, is placed and shared before the app that needs it.
  app_with(
    &maker_pc,
    "calendar",
    "A month of days.",
    "name = \"calendar\"\npublisher = \"team-tools\"\n",
  );
  personal_apps::put(ground, &MAKER.to_string(), "calendar").await.unwrap();
  share(ground, &maker, "calendar", &[], (None, None)).await.unwrap();

  // The app needing it, `team-tools.weekly`, naming that one dependency.
  app_with(
    &maker_pc,
    "weekly",
    "Sums up the week.",
    "name = \"weekly\"\npublisher = \"team-tools\"\ndependencies = [\"team-tools.calendar\"]\n",
  );
  personal_apps::put(ground, &MAKER.to_string(), "weekly").await.unwrap();
  share(ground, &maker, "weekly", &[], (None, None)).await.unwrap();

  // Installing the one app pulls its dependency in with it, and its own copy stands for the reader.
  let installed = catalogue::install(ground, &teammate, "17-weekly").await.unwrap();

  assert!(installed.installed.is_some(), "the app itself is installed");
  assert!(
    catalogue::entry(ground, &teammate, "17-calendar").await.unwrap().installed.is_some(),
    "the dependency is installed with the app that needs it"
  );

  // A dependency no copy of which is shared with the reader refuses the whole, naming it, and places nothing.
  let lonely = stood().await;
  let lonely_pc = lonely.pc(MAKER).await;
  app_with(
    &lonely_pc,
    "orphan",
    "Needs a friend.",
    "name = \"orphan\"\npublisher = \"team-tools\"\ndependencies = [\"team-tools.missing\"]\n",
  );
  personal_apps::put(&lonely.ground, &MAKER.to_string(), "orphan").await.unwrap();
  share(&lonely.ground, &reader(&lonely, MAKER).await, "orphan", &[], (None, None))
    .await
    .unwrap();
  let refused = catalogue::install(&lonely.ground, &reader(&lonely, TEAMMATE).await, "17-orphan").await;

  assert!(
    matches!(&refused, Err(Fault::DependencyMissing(why)) if why.contains("team-tools.missing")),
    "the member that is no item shared with the reader is named: {refused:?}"
  );

  // Two apps naming one another are a ring, refused as a cycle rather than walked forever.
  let ring = stood().await;
  let ring_pc = ring.pc(MAKER).await;
  app_with(
    &ring_pc,
    "aa",
    "Needs bb.",
    "name = \"aa\"\npublisher = \"team-tools\"\ndependencies = [\"team-tools.bb\"]\n",
  );
  app_with(
    &ring_pc,
    "bb",
    "Needs aa.",
    "name = \"bb\"\npublisher = \"team-tools\"\ndependencies = [\"team-tools.aa\"]\n",
  );
  personal_apps::put(&ring.ground, &MAKER.to_string(), "aa").await.unwrap();
  personal_apps::put(&ring.ground, &MAKER.to_string(), "bb").await.unwrap();
  let ring_maker = reader(&ring, MAKER).await;

  share(&ring.ground, &ring_maker, "aa", &[], (None, None)).await.unwrap();
  share(&ring.ground, &ring_maker, "bb", &[], (None, None)).await.unwrap();

  assert!(matches!(
    catalogue::install(&ring.ground, &reader(&ring, TEAMMATE).await, "17-aa").await,
    Err(Fault::DependencyCycle(_))
  ));
}

#[tokio::test]
async fn a_listing_is_set_by_the_owner_alone_with_no_new_version() {
  let stood = stood().await;
  let ground = &stood.ground;
  let maker = reader(&stood, MAKER).await;
  let teammate = reader(&stood, TEAMMATE).await;
  let edit: CatalogueListingEdit = serde_json::from_value(json!({
    "language": "en", "category": "utilities", "details": "Keeps notes in order.", "developer": null,
  }))
  .unwrap();

  skills_at_home(&stood, MAKER, &["tidy-notes"]).await;

  let shared = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();
  let owner = |person: i64| {
    Tuple::new(Subject::User(person), Relation::Owner, Kind::Plugin.object(format!("3-{}", shared.id)))
  };

  assert!(shared.may.text && stood.relations.written().contains(&owner(MAKER)));
  assert!(!catalogue::entry(ground, &teammate, &shared.id).await.unwrap().may.text);
  assert!(matches!(
    catalogue::set_listing(ground, &teammate, &shared.id, &edit).await,
    Err(Fault::Forbidden(_))
  ));

  let listed = catalogue::set_listing(ground, &maker, &shared.id, &edit).await.unwrap();

  assert_eq!(listed.listing.category.as_deref(), Some("utilities"));
  assert_eq!(listed.versions.len(), 1);

  let filled = catalogue::fill_languages(ground, &maker, &shared.id, |language, text| async move {
    Ok(format!("{language}: {text}"))
  })
  .await
  .unwrap();

  assert_eq!(
    filled.listing.details.get("ja").map(String::as_str),
    Some("Japanese: Keeps notes in order.")
  );

  // While the account service does not answer, the catalogue is listed and nothing of it is set.
  stood.relations.answering(false);

  let silent = catalogue::list(ground, &maker).await.unwrap();

  assert!(silent.apps.iter().any(|app| app.id == shared.id && !app.may.text));
  assert!(matches!(
    catalogue::set_listing(ground, &maker, &shared.id, &edit).await,
    Err(Fault::Unchecked)
  ));

  stood.relations.answering(true);

  // Passed on, the plugin is the new owner's to set and the old one's no more.
  personal_apps::pocket(ground, &["catalogue", "pass", "--company", "3", "--from", "17", "--to", "21"])
    .await
    .unwrap();
  catalogue::list(ground, &teammate).await.unwrap();

  let written = stood.relations.written();

  assert!(written.contains(&owner(TEAMMATE)) && !written.contains(&owner(MAKER)));
  assert!(catalogue::set_listing(ground, &teammate, &shared.id, &edit).await.is_ok());
  assert!(matches!(
    catalogue::set_listing(ground, &maker, &shared.id, &edit).await,
    Err(Fault::Forbidden(_))
  ));
}

#[tokio::test]
async fn an_app_recalled_at_the_platform_is_offered_again_by_no_share_of_its_maker() {
  let stood = stood().await;
  let ground = &stood.ground;
  let maker = reader(&stood, MAKER).await;
  let key = "app.shared-3-17-tidy-notes.offered";

  skills_at_home(&stood, MAKER, &["tidy-notes"]).await;

  let shared = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();
  let administrator = catalogue::reader(ground, ADMINISTRATOR, Some(3)).await.unwrap();

  // The account service's refusal of the administrator's own write is said as one.
  *stood.chain.rules_answer.lock().unwrap() = Some(StatusCode::FORBIDDEN);
  assert!(matches!(
    catalogue::recall(ground, &administrator, &shared.id, None).await,
    Err(Fault::Forbidden(_))
  ));
  *stood.chain.rules_answer.lock().unwrap() = None;
  catalogue::recall(ground, &administrator, &shared.id, None).await.unwrap();

  assert!(matches!(
    share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await,
    Err(Fault::Recalled(_))
  ));
  assert_eq!(stood.chain.rules.lock().unwrap().get(key), Some(&json!([])));
  assert_eq!(stood.chain.said(key, "platform"), Some(json!(false)));
}

#[tokio::test]
async fn a_refused_offer_is_told_apart_from_one_that_could_not_be_made() {
  let stood = stood().await;
  let ground = &stood.ground;
  let maker = reader(&stood, MAKER).await;

  skills_at_home(&stood, MAKER, &["tidy-notes"]).await;

  *stood.chain.rules_answer.lock().unwrap() = Some(StatusCode::FORBIDDEN);
  assert!(matches!(
    share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await,
    Err(Fault::Forbidden(_))
  ));

  *stood.chain.rules_answer.lock().unwrap() = Some(StatusCode::SERVICE_UNAVAILABLE);
  assert!(matches!(
    share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await,
    Err(Fault::Unchecked)
  ));
}
