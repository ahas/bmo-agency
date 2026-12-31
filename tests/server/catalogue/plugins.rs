//! A plugin of several items installed, updated, dropped, recalled and reshaped.

use super::*;

// A share of a plugin holding the skills named.
async fn share_skills(
  ground: &Arc<Ground>,
  reader: &Reader,
  name: &str,
  skills: &[&str],
) -> Result<CatalogueApp, Fault> {
  let asked = CatalogueShare {
    name: name.to_owned(),
    parts: skills
      .iter()
      .map(|skill| CataloguePartRef {
        kind: "skill".to_owned(),
        name: (*skill).to_owned(),
        ..CataloguePartRef::default()
      })
      .collect(),
    ..CatalogueShare::default()
  };

  catalogue::share(ground, reader, &asked).await
}

// A stand-in of a PC's runner that keeps what it receives and places it as it is: an MCP server's folder as the
// manifest the runner makes for one, an app's as its own.
fn serve_keeping_runner(socket: &Path) {
  use std::io::{BufRead, Write};

  let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();

  std::thread::spawn(move || {
    let mut received: BTreeMap<String, Value> = BTreeMap::new();

    for stream in listener.incoming().flatten() {
      let mut line = String::new();

      if std::io::BufReader::new(&stream).read_line(&mut line).is_err() {
        continue;
      }

      let asked: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
      let answer = if let Some(receive) = asked.get("receive") {
        received.insert(receive["tool"].as_str().unwrap().to_owned(), receive["files"].clone());
        json!({ "t": "received" })
      } else if let Some(place) = asked.get("place") {
        let name = place["tool"].as_str().unwrap();
        let files = &received[name];
        let placed = if files.get("mcp.toml").is_some() {
          let manifest = TRACKER_MANIFEST.split("\n[permissions]").next().unwrap().replace("tracker", name);

          json!({ "tool.toml": manifest, "schemas/list_issues.json": "{\"type\": \"object\"}" })
        } else {
          files.clone()
        };

        json!({ "t": "placed", "version": "v1", "files": placed })
      } else if asked.get("point").is_some() {
        json!({ "t": "pointed", "version": "v1", "kept": [] })
      } else if asked.get("adopt").is_some() {
        json!({ "t": "adopted" })
      } else {
        json!({ "t": "taken" })
      };

      let mut stream = stream;
      let _ = writeln!(stream, "{answer}");
    }
  });
}

impl Stood {
  async fn keeping_pc(&self, person: i64) {
    let node = format!("u{person}pc");
    let socket = self.ground.roots.runner_socket(&node);
    let spec_path = self.ground.roots.spec_path(&node);

    std::fs::create_dir_all(spec_path.parent().unwrap()).unwrap();
    sea_orm::ConnectionTrait::execute_unprepared(
      &self.ground.db,
      &format!(
        r#"INSERT INTO "person_nodes" ("owner_account", "node", "co_owned", "set_at") VALUES ('{person}', '{node}', false, 1)"#
      ),
    )
    .await
    .unwrap();
    std::fs::write(
      &spec_path,
      json!({
        "node": node, "ssh": [], "root": "/pc", "binary": "/pc/deploy/bin/node-link",
        "herdr": { "local": "/h.sock", "remote": "/rh.sock" }, "bridge": "/b.sock", "deploy": "/d",
        "control": "/c.sock", "proc": "/proc-here", "state": "/state.json",
        "runner": socket, "runner_owner": person.to_string(),
      })
      .to_string(),
    )
    .unwrap();
    serve_keeping_runner(&socket);
  }
}

fn app_item(name: &str) -> Vec<(String, String)> {
  let manifest = format!(
    "[tool]\nname = \"{name}\"\nprotocol = 1\nrun = [\"python3\", \"main.py\"]\n\n[[entry]]\nnamespace = \"my\"\nname = \"{name}\"\ndescription = \"Does it.\"\ninput = \"input.json\"\ncapabilities = [\"my.own\"]\n"
  );

  [
    ("tool.toml", manifest.as_str()),
    ("input.json", r#"{ "type": "object" }"#),
    ("main.py", "print('{}')"),
  ]
  .map(|(path, text)| (format!("apps/{name}/{path}"), text.to_owned()))
  .to_vec()
}

fn local_mcp(name: &str) -> String {
  format!(
    "[server]\nname = \"{name}\"\ntitle = \"Wire\"\ndescription = \"Carries it.\"\ntransport = \"local\"\ncommand = [\"serve\"]\n"
  )
}

fn mcp_item(name: &str) -> Vec<(String, String)> {
  vec![(format!("mcp/{name}/mcp.toml"), local_mcp(name))]
}

fn bundle_of(plugin: &str, items: &[Vec<(String, String)>]) -> BTreeMap<String, String> {
  items
    .iter()
    .flatten()
    .cloned()
    .chain([("bmo-extension.toml".to_owned(), format!("name = \"{plugin}\"\n"))])
    .collect()
}

// A version of the maker's plugin kept in their company's catalogue and offered to it, as a share leaves it.
async fn keep_plugin(stood: &Stood, name: &str, version: &str, files: &BTreeMap<String, String>) {
  let bundle = stood.home.path().join(format!("{name}-{version}.json"));

  std::fs::write(&bundle, json!({ "files": files }).to_string()).unwrap();
  personal_apps::pocket(
    &stood.ground,
    &[
      "catalogue",
      "share",
      "--company",
      "3",
      "--maker",
      "17",
      "--unit",
      "40",
      "--version",
      version,
      "--targets",
      r#"[{"team": true}]"#,
      "--bundle",
      bundle.to_str().unwrap(),
    ],
  )
  .await
  .unwrap();
  stood
    .chain
    .rules
    .lock()
    .unwrap()
    .insert(format!("app.shared-3-17-{name}.offered"), json!([{ "who": "unit:3", "value": true }]));
}

async fn installed_version(stood: &Stood, id: &str) -> Option<String> {
  let teammate = reader(stood, TEAMMATE).await;

  catalogue::entry(&stood.ground, &teammate, id)
    .await
    .unwrap()
    .installed
    .map(|copy| copy.version)
}

#[tokio::test]
async fn a_plugin_is_installed_updated_and_dropped_as_one() {
  let stood = stood().await;
  let ground = &stood.ground;
  let pc = stood.pc(TEAMMATE).await;
  let teammate = reader(&stood, TEAMMATE).await;
  let homed = |name: &str| home_pointer(&stood, TEAMMATE, name).is_some();

  keep_plugin(
    &stood,
    "desk",
    "v1",
    &bundle_of("desk", &[app_item("ledger"), skill_item("ledger-notes")]),
  )
  .await;

  // A name the person already holds places nothing at all.
  agency_server::skills::save(
    ground,
    &TEAMMATE.to_string(),
    "ledger-notes",
    &skill_files("ledger-notes", "Mine."),
  )
  .await
  .unwrap();
  assert!(matches!(
    catalogue::install(ground, &teammate, "17-desk").await,
    Err(Fault::NameTaken(_))
  ));
  assert!(!homed("ledger"), "nothing of the plugin was placed");
  agency_server::skills::remove(ground, &TEAMMATE.to_string(), "ledger-notes")
    .await
    .unwrap();

  catalogue::install(ground, &teammate, "17-desk").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "ledger").unwrap()["app"], "shared-3-17-desk");
  assert!(skill_of(&stood, "ledger-notes").unwrap().received.is_some());

  // A version holding something new waits for the person's word.
  keep_plugin(
    &stood,
    "desk",
    "v2",
    &bundle_of("desk", &[app_item("ledger"), skill_item("ledger-review")]),
  )
  .await;
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert_eq!(installed_version(&stood, "17-desk").await.as_deref(), Some("v1"));
  assert!(catalogue::entry(ground, &teammate, "17-desk").await.unwrap().permissions_grown);

  catalogue::update(ground, &teammate, "17-desk").await.unwrap();
  assert_eq!(installed_version(&stood, "17-desk").await.as_deref(), Some("v2"));
  assert!(skill_of(&stood, "ledger-review").is_some() && skill_of(&stood, "ledger-notes").is_none());

  // An update failing midway keeps the recorded version; what it placed goes with the next that holds it no more.
  let blocked = pc.join(node_link::runner::MY_APPS).join("zz_blocked");

  std::fs::create_dir_all(&blocked).unwrap();
  std::fs::write(blocked.join("main.py"), "mine").unwrap();
  keep_plugin(
    &stood,
    "desk",
    "v3",
    &bundle_of(
      "desk",
      &[app_item("ledger"), app_item("extra"), app_item("zz_blocked"), skill_item("desk-own")],
    ),
  )
  .await;
  assert!(catalogue::update(ground, &teammate, "17-desk").await.is_err());
  assert_eq!(installed_version(&stood, "17-desk").await.as_deref(), Some("v2"));
  assert!(homed("extra"));
  keep_plugin(
    &stood,
    "desk",
    "v4",
    &bundle_of("desk", &[app_item("ledger"), skill_item("ledger-review")]),
  )
  .await;
  catalogue::update(ground, &teammate, "17-desk").await.unwrap();
  assert!(!homed("extra") && homed("ledger"));

  // Dropped whole, the person's own skill of a name another version held left alone.
  agency_server::skills::save(ground, &TEAMMATE.to_string(), "desk-own", &skill_files("desk-own", "Mine."))
    .await
    .unwrap();
  catalogue::uninstall(ground, &teammate, "17-desk").await.unwrap();
  assert!(!homed("ledger") && skill_of(&stood, "ledger-review").is_none());
  assert!(skill_of(&stood, "desk-own").is_some());

  // A first install failing midway takes back what it placed.
  keep_plugin(&stood, "pair", "v1", &bundle_of("pair", &[app_item("extra"), app_item("zz_blocked")])).await;
  assert!(catalogue::install(ground, &teammate, "17-pair").await.is_err());
  assert!(!homed("extra"));
}

// The keys a session of the teammate's supervisor is withheld.
async fn withheld(stood: &Stood) -> std::collections::BTreeSet<String> {
  let file = stood.home.path().join("withheld.json");
  let issued = agency_server::apps::Issued {
    holder: Some(agency_server::attachments::Holder::supervisor("mate-bmo")),
    line: Some("chat".to_owned()),
    place: None,
  };

  agency_server::apps::write_for(&stood.ground, &file, &TEAMMATE.to_string(), &issued).await;
  agency_server::apps::read(&file).unwrap().apps.unwrap()
}

async fn attach(stood: &Stood, server: &str) {
  sea_orm::ConnectionTrait::execute_unprepared(
    &stood.ground.db,
    &format!(
      r#"INSERT INTO "agent_attachments" VALUES ('21', 'supervisor', 'mate-bmo', 'mcp', '{server}', 1)"#
    ),
  )
  .await
  .unwrap();
}

#[tokio::test]
async fn a_plugins_mcp_server_stands_under_its_own_key_and_goes_off_with_the_plugin() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.keeping_pc(TEAMMATE).await;

  let teammate = reader(&stood, TEAMMATE).await;

  keep_plugin(
    &stood,
    "switchboard",
    "v1",
    &bundle_of("switchboard", &[app_item("board"), mcp_item("wire")]),
  )
  .await;
  catalogue::install(ground, &teammate, "17-switchboard").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "board").unwrap()["app"], "shared-3-17-switchboard");
  assert_eq!(home_pointer(&stood, TEAMMATE, "wire").unwrap()["app"], "part-21-wire");

  // A server nobody attached is withheld by its own key, which leaves the plugin's app standing.
  assert_eq!(withheld(&stood).await, ["part-21-wire".to_owned()].into());
  attach(&stood, "wire").await;
  assert!(withheld(&stood).await.is_empty());

  // The plugin switched off takes the attached server with it.
  stood
    .chain
    .links
    .lock()
    .unwrap()
    .insert(("app.shared-3-17-switchboard.on".to_owned(), "person:21".to_owned()), json!(false));
  assert_eq!(
    withheld(&stood).await,
    ["part-21-wire".to_owned(), "shared-3-17-switchboard".to_owned()].into()
  );
}

#[tokio::test]
async fn an_mcp_server_shared_alone_keeps_its_connection_as_it_moves_into_a_plugin() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.keeping_pc(TEAMMATE).await;

  let teammate = reader(&stood, TEAMMATE).await;

  keep_plugin(&stood, "relay", "v1", &BTreeMap::from([("mcp.toml".to_owned(), local_mcp("relay"))])).await;
  catalogue::install(ground, &teammate, "17-relay").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "relay").unwrap()["app"], "shared-3-17-relay");
  attach(&stood, "relay").await;
  assert!(withheld(&stood).await.is_empty());

  keep_plugin(&stood, "relay", "v2", &bundle_of("relay", &[mcp_item("relay")])).await;
  catalogue::update(ground, &teammate, "17-relay").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "relay").unwrap()["app"], "part-21-relay");
  assert!(withheld(&stood).await.is_empty(), "the attachment reaches it under its new key");
  catalogue::uninstall(ground, &teammate, "17-relay").await.unwrap();
  assert!(home_pointer(&stood, TEAMMATE, "relay").is_none());
}

#[test]
fn each_item_of_a_plugin_is_reviewed_on_its_own_files_and_the_memory_pack_beside_them() {
  let part = |kind: &str, name: &str, path: &str| catalogue::Part {
    kind: kind.to_owned(),
    name: name.to_owned(),
    path: path.to_owned(),
    ..Default::default()
  };
  let files = BTreeMap::from([
    ("apps/board/main.py".to_owned(), "print('board')".to_owned()),
    ("skills/how/SKILL.md".to_owned(), "Do it.".to_owned()),
    ("memory.toml".to_owned(), "[[memory]]".to_owned()),
  ]);
  let parts = [part("app", "board", "apps/board"), part("skill", "how", "skills/how")];
  let inputs = catalogue::review_inputs(&parts, &Asks::default(), 1, &files);

  assert_eq!(inputs.len(), 3);
  assert!(inputs[0].1.contains("=== main.py ===") && !inputs[0].1.contains("SKILL.md"));
  assert!(inputs[1].1.contains("=== SKILL.md ===") && !inputs[1].1.contains("main.py"));
  assert!(inputs[2].1.contains("=== memory.toml ===") && inputs[2].1.contains("leaves 1 lesson "));
}

#[tokio::test]
async fn a_recalled_plugins_skill_goes_with_no_pc_and_an_adopted_one_is_the_persons_own() {
  let stood = stood().await;
  let ground = &stood.ground;

  stood.keeping_pc(TEAMMATE).await;

  let teammate = reader(&stood, TEAMMATE).await;
  let voice = vec![(
    "personas/voice/persona.md".to_owned(),
    "---\nname: voice\ndescription: Speaks.\n---\nSpeak plainly.\n".to_owned(),
  )];

  keep_plugin(
    &stood,
    "kit",
    "v1",
    &bundle_of("kit", &[app_item("kit_app"), skill_item("kit-skill"), voice]),
  )
  .await;
  catalogue::install(ground, &teammate, "17-kit").await.unwrap();
  assert_eq!(pieces(ground, "21").await[0].0, "shared-3-17-kit/persona/voice");

  catalogue::adopt(ground, &teammate, "17-kit").await.unwrap();
  assert_eq!(home_pointer(&stood, TEAMMATE, "kit_app").unwrap()["app"], Value::Null);
  assert_eq!(skill_of(&stood, "kit-skill").unwrap().origin(), "own");
  assert!(pieces(ground, "21").await.is_empty());
  assert!(installed_version(&stood, "17-kit").await.is_none());

  keep_plugin(&stood, "bag", "v1", &bundle_of("bag", &[app_item("bag_app"), skill_item("bag-skill")]))
    .await;
  catalogue::install(ground, &teammate, "17-bag").await.unwrap();
  stood
    .chain
    .links
    .lock()
    .unwrap()
    .insert(("app.shared-3-17-bag.offered".to_owned(), "unit:40".to_owned()), json!(false));
  sea_orm::ConnectionTrait::execute_unprepared(
    &ground.db,
    r#"DELETE FROM "person_nodes" WHERE "owner_account" = '21'"#,
  )
  .await
  .unwrap();
  catalogue::keep(ground, &TEAMMATE.to_string()).await.unwrap();
  assert!(skill_of(&stood, "bag-skill").is_none());
  assert!(home_pointer(&stood, TEAMMATE, "bag_app").is_none());
}

#[tokio::test]
async fn a_plugin_of_the_makers_items_gains_and_loses_them_under_one_record() {
  let stood = stood().await;
  let ground = &stood.ground;
  let maker = reader(&stood, MAKER).await;
  let teammate = reader(&stood, TEAMMATE).await;

  skills_at_home(&stood, MAKER, &["tidy-notes", "sort-mail"]).await;

  // The first form of the ask, and then the same plugin with a second item: one record.
  let alone = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();
  let both = share_skills(ground, &maker, "tidy-notes", &["tidy-notes", "sort-mail"]).await.unwrap();

  assert_eq!(both.id, alone.id);
  assert_eq!((&both.title, &both.description), (&alone.title, &alone.description));
  assert_eq!(both.kind, "plugin");
  assert_eq!(held_parts(&both), [("skill", "sort-mail"), ("skill", "tidy-notes")]);
  assert_eq!(both.versions.len(), 2);

  let fewer = share(ground, &maker, "tidy-notes", &[], (Some("skill"), None)).await.unwrap();

  assert_eq!(fewer.id, alone.id);
  assert_eq!(held_parts(&fewer), [("skill", "tidy-notes")]);
  assert_eq!(fewer.parts[0].path, "skills/tidy-notes", "a plugin filed in folders stays so");

  // A copy installed from somebody's plugin is not the holder's to share, alone or among their own.
  catalogue::install(ground, &teammate, &alone.id).await.unwrap();
  skills_at_home(&stood, TEAMMATE, &["sort-mail"]).await;

  for asked in [&["tidy-notes"][..], &["sort-mail", "tidy-notes"]] {
    assert!(matches!(share_skills(ground, &teammate, "mine", asked).await, Err(Fault::Forbidden(_))));
  }

  assert!(matches!(
    share_skills(ground, &maker, "twice", &["sort-mail", "sort-mail"]).await,
    Err(Fault::BadRequest(_))
  ));
}

// A share of a plugin holding the parts given.
async fn share_parts(
  ground: &Arc<Ground>,
  reader: &Reader,
  name: &str,
  parts: Vec<CataloguePartRef>,
) -> Result<CatalogueApp, Fault> {
  let asked = CatalogueShare {
    name: name.to_owned(),
    parts,
    targets: vec![json!({ "team": true })],
    ..CatalogueShare::default()
  };

  catalogue::share(ground, reader, &asked).await
}

fn persona_part(name: &str, text: &str) -> CataloguePartRef {
  CataloguePartRef {
    kind: "persona".to_owned(),
    name: name.to_owned(),
    text: Some(text.to_owned()),
    title: Some("A calm guide".to_owned()),
    ..CataloguePartRef::default()
  }
}

fn voice_part(name: &str) -> CataloguePartRef {
  CataloguePartRef {
    kind: "voice".to_owned(),
    name: name.to_owned(),
    ..CataloguePartRef::default()
  }
}

#[tokio::test]
async fn a_persona_and_a_voice_of_one_s_own_are_shared_alone_or_together() {
  let narrator = super::voices::narrator().await;
  let ground = &narrator.stood.ground;
  let teammate = reader(&narrator.stood, TEAMMATE).await;
  let name = agency_server::installed_items::own_voice_name(&teammate.account(), "mine");
  let commit = "c".repeat(40);

  narrator.speech.voices.lock().unwrap().insert(
    (teammate.account(), name),
    json!({
      "item": "mine", "title": "My voice", "speaks": "ko", "source": "Recorded at home.",
      "license": "CC BY 4.0", "licenseUrl": "https://creativecommons.org/licenses/by/4.0/",
      "repository": "https://github.com/team/mine", "commit": commit,
      "reading": { "referenceWords": "A short sentence.", "topP": 0.7 },
      "files": [{ "name": "reference.wav", "path": "me/reference.wav", "sha256": "d".repeat(64), "bytes": 2048 }],
    }),
  );

  let persona = persona_part("guide", "You are a calm guide.");

  for (plugin, parts, kinds) in [
    ("guide", vec![persona.clone()], vec![("persona", "guide")]),
    ("mine", vec![voice_part("mine")], vec![("voice", "mine")]),
    ("pair", vec![persona, voice_part("mine")], vec![("persona", "guide"), ("voice", "mine")]),
  ] {
    let shared = share_parts(ground, &teammate, plugin, parts)
      .await
      .unwrap_or_else(|why| panic!("{plugin}: {}", agency_server::control::Refused::from(why).error));

    assert_eq!(held_parts(&shared), kinds, "{plugin}");
  }

  // The shared voice installs as the same files at the same commit, written under the installed voice's name.
  let head = reader(&narrator.stood, HEAD).await;
  let id = format!("{}-pair", teammate.account());

  catalogue::install(ground, &head, &id).await.unwrap();

  let installed = narrator.speech.of(HEAD);
  let asked = narrator.speech.voices.lock().unwrap()[&(head.account(), installed[0].clone())].clone();

  assert!(installed[0].starts_with("i-"), "{installed:?}");
  assert_eq!(
    (&asked["repository"], &asked["commit"], &asked["reading"], &asked["files"][0]["sha256"]),
    (
      &json!("https://github.com/team/mine"),
      &json!(commit),
      &json!({ "referenceWords": "A short sentence.", "topP": 0.7 }),
      &json!("d".repeat(64)),
    )
  );
}

#[tokio::test]
async fn words_with_a_placeholder_an_installed_voice_and_one_not_ready_are_not_shared() {
  let narrator = super::voices::narrator().await;
  let ground = &narrator.stood.ground;
  let (teammate, _, _) = narrator.install().await;
  let refused = async |part: CataloguePartRef| {
    let name = part.name.clone();
    let why = share_parts(ground, &teammate, &name, vec![part]).await.expect_err("refused");

    agency_server::control::Refused::from(why)
  };

  let unfilled = refused(persona_part("guide", "Call {{owner.name}} by name.")).await;

  assert!(unfilled.error.contains("{{owner.name}}"), "{}", unfilled.error);
  assert_eq!(refused(voice_part("narrator")).await.status, 404);

  narrator.speech.stands(
    TEAMMATE,
    &agency_server::installed_items::own_voice_name(&teammate.account(), "mine"),
    "fetching",
  );
  assert_eq!(refused(voice_part("mine")).await.code.as_deref(), Some("voice-not-ready"));
}
