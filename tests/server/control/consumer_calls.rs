//! The routes a consumer holding the rooms asks beside a send, asked of a running server in the shapes that
//! consumer sends: a supervisor's row stood up and taken out with its reset point, a save of its
//! settings naming a field none takes, agency's card and login settings kept and refused, why a rest that has just
//! passed silenced the deployment, words pushed into a session's working send, and a run of the ledger read
//! by its id and listed by its search beside its opening and closing, on a store the server settled itself.

use agency_server::overrun_settings::Limits;
use serde_json::{Value, json};

use crate::support::requests::{delete, get, patch, post};
use crate::support::rows::{repository, supervisor};
use crate::support::scratch::Scratch;
use crate::support::standing;

// The routes of the words pushed into a session, then of one file of its.
async fn words_and_files_of_a_session_are_asked(port: u16, token: &str) {
  // Words name the send they are pushed into, and a send the session carries none of is not there.
  assert_eq!(
    post(port, token, "/sessions/supervisor-a@-7/words", json!({ "words": "more" })).await,
    (409, json!({ "code": "no-run", "error": "no run is going in supervisor-a@-7" }))
  );
  assert_eq!(
    post(port, token, "/sessions/nobody@-7/words", json!({ "words": "more" })).await.1["code"],
    "unknown-session"
  );

  // What the program has not read is asked of the run the words would go into, and refused as they are.
  assert_eq!(
    get(port, token, "/sessions/supervisor-a@-7/words").await,
    (409, json!({ "code": "no-run", "error": "no run is going in supervisor-a@-7" }))
  );
  assert_eq!(get(port, token, "/sessions/nobody@-7/words").await.1["code"], "unknown-session");

  files_of_a_session_are_asked(port, token).await;
}

// The routes of one file of a session's.
async fn files_of_a_session_are_asked(port: u16, token: &str) {
  // A session on a node with no link standing is given no place for a file, with why.
  let asked = json!({ "path": "/data/note.md", "use": "read" });
  let (status, on_node) = post(port, token, "/sessions/supervisor-a@-7/files", asked.clone()).await;

  assert_eq!((status, &on_node["path"]), (200, &json!(null)), "{on_node}");
  assert!(on_node["why"].is_string(), "{on_node}");
  assert_eq!(post(port, token, "/sessions/nobody@-7/files", asked).await.1["code"], "unknown-session");

  let moved = json!({ "path": "/data/note.md", "use": "move" });
  let (status, refused) = post(port, token, "/sessions/supervisor-a@-7/files", moved).await;

  assert_eq!((status, refused["field"].as_str()), (400, Some("use")), "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_server_answers_the_calls_a_room_holder_makes_beside_its_sends() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  repository(scratch.db(), "helper", &home.path().join("helper").to_string_lossy(), &[]).await;
  supervisor(scratch.db(), "chat-agent", &[]).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;
  let added = json!({
    "name": "supervisor-a",
    "label": "Supervisor A",
    "provider": "claude-code",
    "model": "m",
    "repository": "helper",
    "ownerAccount": 7,
  });

  // A supervisor's row stood up from the fields the console's dialog gave, its order the provider and
  // model it names alone, and refused once its name is taken, its repository is none, or, on the deployment's
  // own call, which is no person's, it names no owner.
  let (status, registered) = post(port, token, "/supervisors", added.clone()).await;

  assert_eq!(
    (status, registered["supervisor"]["name"].as_str()),
    (201, Some("supervisor-a")),
    "{registered}"
  );
  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "supervisors" WHERE "name" = 'supervisor-a'
           AND "session_scope" = 'room' AND "prompt_shape" = 'pieces'
           AND "provider" = 'claude-code' AND "model" = 'm'
           AND "repository" = 'helper' AND "brain_folder" = 'agents/supervisor-a' AND "builtin" = 0
           AND "owner_account" = 7"#,
        vec![],
      )
      .await,
    1
  );

  let (status, taken) = post(port, token, "/supervisors", added.clone()).await;

  assert_eq!((status, taken["code"].as_str()), (409, Some("name-taken")), "{taken}");

  let mut workerless = added.clone();

  workerless["name"] = json!("supervisor-b");
  workerless["repository"] = json!("chat-agent");

  let (status, refused) = post(port, token, "/supervisors", workerless).await;

  assert_eq!((status, refused["field"].as_str()), (400, Some("repository")), "{refused}");

  let mut ownerless = added.clone();

  ownerless["name"] = json!("supervisor-c");
  ownerless.as_object_mut().unwrap().remove("ownerAccount");

  let (status, refused) = post(port, token, "/supervisors", ownerless).await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("owner-required")), "{refused}");

  // Its settings read whole, its room sessions none yet.
  let (status, settings) = get(port, token, "/supervisors/supervisor-a/settings").await;

  assert_eq!((status, settings["agent"].as_str()), (200, Some("supervisor-a")), "{settings}");
  assert_eq!(settings["promptShape"], "pieces");
  assert_eq!(get(port, token, "/supervisors/nobody/settings").await.0, 404);

  // Agency's own settings naming the DeepSeek top-up's card and login secrets: none at first, a secret's name
  // kept apart from the other's, a name reaching past the secrets' folder refused by its field, and null
  // letting it go.
  for (field, other, name) in [
    ("deepseekCardSecret", "deepseekLoginSecret", "saved-card"),
    ("deepseekLoginSecret", "deepseekCardSecret", "saved-login"),
  ] {
    let (status, switches) = get(port, token, "/settings").await;

    assert_eq!((status, &switches[field]), (200, &Value::Null), "{switches}");

    let (status, switches) = patch(port, token, "/settings", json!({ field: name })).await;

    assert_eq!((status, switches[field].as_str()), (200, Some(name)), "{switches}");
    assert_eq!(switches[other], Value::Null, "{switches}");

    for wrong in ["../agency.env", "folder/saved", "saved/", "..", ""] {
      let (status, refused) = patch(port, token, "/settings", json!({ field: wrong })).await;

      assert_eq!((status, refused["field"].as_str()), (400, Some(field)), "{wrong}: {refused}");
    }

    assert_eq!(get(port, token, "/settings").await.1[field], name);

    let (_, switches) = patch(port, token, "/settings", json!({ field: null })).await;

    assert_eq!(switches[field], Value::Null);
  }

  // The public plugin lists: the policy's one at first, the owner's once set, anything that does not hold refused,
  // and null returning to the policy's.
  let standing = get(port, token, "/settings").await.1["catalogueIndexes"].clone();

  assert_eq!(standing["lists"].as_array().map(Vec::len), Some(1), "{standing}");
  assert_eq!(
    (&standing["lists"][0]["on"], &standing["blocked"]),
    (&json!(true), &json!([])),
    "{standing}"
  );

  let lists = json!({
    "lists": [{ "address": "https://github.com/team/plugins", "on": false }],
    "blocked": ["someone", "team/bad"],
  });
  let (status, switches) = patch(port, token, "/settings", json!({ "catalogueIndexes": lists })).await;

  assert_eq!((status, &switches["catalogueIndexes"]), (200, &lists), "{switches}");

  let one = |address: &str| json!({ "lists": [{ "address": address, "on": true }], "blocked": [] });
  let twice = json!({ "blocked": [], "lists": [
    { "address": "https://github.com/team/plugins", "on": true },
    { "address": "https://team.github.io/Plugins/index.json", "on": false },
  ] });
  let many: Vec<Value> = (0..11)
    .map(|n| json!({ "address": format!("https://lists.test/{n}.json"), "on": true }))
    .collect();

  // A user is written apart, so the address does not read as a mail address in a tracked file.
  let user = "someone";

  for wrong in [
    one("http://lists.test/index.json"),
    one("https://lists.test/index"),
    one(&format!("https://{user}@lists.test/index.json")),
    one("https://lists.test:8443/index.json"),
    one("https://github.com/team"),
    one("team/plugins"),
    twice,
    json!({ "lists": many, "blocked": [] }),
    json!({ "lists": [], "blocked": ["a/b/c"] }),
    json!({ "lists": [] }),
  ] {
    let body = json!({ "catalogueIndexes": wrong });
    let (status, refused) = patch(port, token, "/settings", body).await;

    assert_eq!(
      (status, refused["field"].as_str()),
      (400, Some("catalogueIndexes")),
      "{wrong}: {refused}"
    );
  }

  assert_eq!(get(port, token, "/settings").await.1["catalogueIndexes"], lists);

  let (_, switches) = patch(port, token, "/settings", json!({ "catalogueIndexes": null })).await;

  assert_eq!(switches["catalogueIndexes"], standing);

  // The minutes between two flushes of the deploy queue: the policy's at first, the owner's once set, anything but
  // a positive whole number refused by its field, and null returning to the policy's.
  let policy = policy::job_notices::JOB_NOTICES.deploy_flush_minutes;

  assert_eq!(get(port, token, "/settings").await.1["deployFlushMinutes"], policy);

  let (status, switches) = patch(port, token, "/settings", json!({ "deployFlushMinutes": 15 })).await;

  assert_eq!((status, &switches["deployFlushMinutes"]), (200, &json!(15)), "{switches}");

  for wrong in [json!(0), json!(-5), json!(1.5), json!("15")] {
    let (status, refused) = patch(port, token, "/settings", json!({ "deployFlushMinutes": wrong })).await;

    assert_eq!(
      (status, refused["field"].as_str()),
      (400, Some("deployFlushMinutes")),
      "{wrong}: {refused}"
    );
  }

  let (_, switches) = patch(port, token, "/settings", json!({ "deployFlushMinutes": null })).await;

  assert_eq!(switches["deployFlushMinutes"], policy);

  // The subagent cap: three at first, the owner's once set, anything but a positive whole number refused by its
  // field, and null returning to the default.
  assert_eq!(get(port, token, "/settings").await.1["maxSubagents"], 3);

  let (status, switches) = patch(port, token, "/settings", json!({ "maxSubagents": 2 })).await;

  assert_eq!((status, &switches["maxSubagents"]), (200, &json!(2)), "{switches}");

  for wrong in [json!(0), json!(-1), json!(1.5), json!("2")] {
    let (status, refused) = patch(port, token, "/settings", json!({ "maxSubagents": wrong })).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some("maxSubagents")), "{wrong}: {refused}");
  }

  assert_eq!(get(port, token, "/settings").await.1["maxSubagents"], 2);

  let (_, switches) = patch(port, token, "/settings", json!({ "maxSubagents": null })).await;

  assert_eq!(switches["maxSubagents"], 3);

  // The background work's share: the policy's at first, the owner's once set, and null returning to it.
  let share = policy::background_processors::BACKGROUND_PROCESSORS.percent;

  assert_eq!(get(port, token, "/settings").await.1["backgroundProcessorPercent"], share);

  let (status, switches) =
    patch(port, token, "/settings", json!({ "backgroundProcessorPercent": 100 })).await;

  assert_eq!((status, &switches["backgroundProcessorPercent"]), (200, &json!(100)), "{switches}");

  for wrong in [json!(0), json!(-1), json!(1.5), json!("50")] {
    let body = json!({ "backgroundProcessorPercent": wrong });
    let (status, refused) = patch(port, token, "/settings", body).await;

    assert_eq!(
      (status, refused["field"].as_str()),
      (400, Some("backgroundProcessorPercent")),
      "{wrong}: {refused}"
    );
  }

  let (_, switches) = patch(port, token, "/settings", json!({ "backgroundProcessorPercent": null })).await;

  assert_eq!(switches["backgroundProcessorPercent"], share);

  // The background work's memory share, alike.
  let share = policy::background_memory::BACKGROUND_MEMORY.percent;

  assert_eq!(get(port, token, "/settings").await.1["backgroundMemoryPercent"], share);

  let (status, switches) = patch(port, token, "/settings", json!({ "backgroundMemoryPercent": 100 })).await;

  assert_eq!((status, &switches["backgroundMemoryPercent"]), (200, &json!(100)), "{switches}");

  for wrong in [json!(0), json!(-1), json!(1.5), json!("40")] {
    let body = json!({ "backgroundMemoryPercent": wrong });
    let (status, refused) = patch(port, token, "/settings", body).await;

    assert_eq!(
      (status, refused["field"].as_str()),
      (400, Some("backgroundMemoryPercent")),
      "{wrong}: {refused}"
    );
  }

  let (_, switches) = patch(port, token, "/settings", json!({ "backgroundMemoryPercent": null })).await;

  assert_eq!(switches["backgroundMemoryPercent"], share);

  // The temporary folders' period and large size, alike.
  let settings = &policy::session_temps::SESSION_TEMPS;

  for (field, default) in
    [("sessionTempKeepHours", settings.keep_hours), ("sessionTempLargeGb", settings.large_gb)]
  {
    assert_eq!(get(port, token, "/settings").await.1[field], default);

    let (status, switches) = patch(port, token, "/settings", json!({ field: 1 })).await;

    assert_eq!((status, &switches[field]), (200, &json!(1)), "{switches}");

    let (status, refused) = patch(port, token, "/settings", json!({ field: 0 })).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some(field)), "{refused}");

    let (_, switches) = patch(port, token, "/settings", json!({ field: null })).await;

    assert_eq!(switches[field], default);
  }

  // The spared units: none at first, a list of name patterns once set, anything else refused, null for none.
  assert_eq!(get(port, token, "/settings").await.1["backgroundSparedUnits"], json!([]));

  let patterns = json!(["database-*.service"]);
  let (status, switches) =
    patch(port, token, "/settings", json!({ "backgroundSparedUnits": patterns })).await;

  assert_eq!((status, &switches["backgroundSparedUnits"]), (200, &patterns), "{switches}");

  for wrong in [json!("a.service"), json!([1]), json!([""]), json!(["a["])] {
    let (status, refused) =
      patch(port, token, "/settings", json!({ "backgroundSparedUnits": wrong })).await;

    assert_eq!(
      (status, refused["field"].as_str()),
      (400, Some("backgroundSparedUnits")),
      "{wrong}: {refused}"
    );
  }

  assert_eq!(get(port, token, "/settings").await.1["backgroundSparedUnits"], patterns);

  let (_, switches) = patch(port, token, "/settings", json!({ "backgroundSparedUnits": null })).await;

  assert_eq!(switches["backgroundSparedUnits"], json!([]));

  // The unswapped units, alike, in a row of their own.
  assert_eq!(get(port, token, "/settings").await.1["unswappedUnits"], json!([]));

  let patterns = json!(["cache-*.service"]);
  let (status, switches) = patch(port, token, "/settings", json!({ "unswappedUnits": patterns })).await;

  assert_eq!((status, &switches["unswappedUnits"]), (200, &patterns), "{switches}");
  assert_eq!(switches["backgroundSparedUnits"], json!([]));

  for wrong in [json!("a.service"), json!(["a["])] {
    let (status, refused) = patch(port, token, "/settings", json!({ "unswappedUnits": wrong })).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some("unswappedUnits")), "{wrong}: {refused}");
  }

  let (_, switches) = patch(port, token, "/settings", json!({ "unswappedUnits": null })).await;

  assert_eq!(switches["unswappedUnits"], json!([]));

  // The overrun watch: off at first, and only a boolean turns it.
  assert_eq!(get(port, token, "/settings").await.1["overrunWatch"], false);

  let (status, switches) = patch(port, token, "/settings", json!({ "overrunWatch": true })).await;

  assert_eq!((status, &switches["overrunWatch"]), (200, &json!(true)), "{switches}");

  for wrong in [json!("true"), json!(1), json!(null)] {
    let (status, refused) = patch(port, token, "/settings", json!({ "overrunWatch": wrong })).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some("overrunWatch")), "{wrong}: {refused}");
  }

  // The live talk review: off at first, and only a boolean turns it.
  assert_eq!(get(port, token, "/settings").await.1["liveReview"], false);

  let (status, switches) = patch(port, token, "/settings", json!({ "liveReview": true })).await;

  assert_eq!((status, &switches["liveReview"]), (200, &json!(true)), "{switches}");

  for wrong in [json!("true"), json!(1), json!(null)] {
    let (status, refused) = patch(port, token, "/settings", json!({ "liveReview": wrong })).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some("liveReview")), "{wrong}: {refused}");
  }

  // The overrun limits: every kind with its default; a repository's minutes stand before the kind's, and the
  // kind's before the default.
  let kinds = &policy::overruns::OVERRUNS.kinds;
  let (_, switches) = get(port, token, "/settings").await;
  let listed = switches["overrunLimits"].as_array().unwrap();

  assert_eq!(listed.len(), kinds.len(), "{switches}");
  for (answered, kind) in listed.iter().zip(kinds) {
    assert_eq!(
      answered,
      &json!({ "kind": kind.name, "defaultMinutes": kind.minutes, "minutes": null, "repositories": {} })
    );
  }

  let limits = json!([{ "kind": "test", "minutes": 20, "repositories": { "bmo-agency": 45 } }]);
  let (status, switches) = patch(port, token, "/settings", json!({ "overrunLimits": limits })).await;

  assert_eq!(status, 200, "{switches}");

  let read_back = switches["overrunLimits"].clone();
  let in_force = Limits::read_from(&read_back).unwrap();
  let default = |name: &str| policy::overruns::OVERRUNS.kind(name).unwrap().minutes;

  assert_eq!(in_force.minutes("test", Some("agency")), Some(45));
  assert_eq!(in_force.minutes("test", Some("web")), Some(20));
  assert_eq!(in_force.minutes("test", None), Some(20));
  assert_eq!(in_force.minutes("build", Some("agency")), Some(default("build")));
  assert_eq!(in_force.minutes("lunch", None), None);

  // A stored kind the policy no longer names leaves the other limits standing.
  let stored = r#"[{ "kind": "lunch", "minutes": 5 }, { "kind": "test", "minutes": 25 }]"#;

  assert_eq!(Limits::stored(stored).minutes("test", None), Some(25));

  for wrong in [
    json!([{ "kind": "lunch", "minutes": 5 }]),
    json!([{ "kind": "test", "minutes": 0 }]),
    json!([{ "kind": "test", "minutes": 1.5 }]),
    json!([{ "kind": "test", "repositories": { "web": 0 } }]),
    json!([{ "kind": "test", "repositories": { "web": 5, "bmo-web": 6 } }]),
    json!([{ "kind": "test" }, { "kind": "test" }]),
    json!([{ "kind": "test", "minute": 5 }]),
    json!({ "test": 5 }),
  ] {
    let (status, refused) = patch(port, token, "/settings", json!({ "overrunLimits": wrong })).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some("overrunLimits")), "{wrong}: {refused}");
  }

  // A read list is handed back as it is, and null returns to the policy's.
  let (status, switches) = patch(port, token, "/settings", json!({ "overrunLimits": read_back })).await;

  assert_eq!((status, &switches["overrunLimits"]), (200, &read_back), "{switches}");

  let (_, switches) =
    patch(port, token, "/settings", json!({ "overrunLimits": null, "overrunWatch": false })).await;

  assert_eq!(switches["overrunLimits"][2]["minutes"], json!(null), "{switches}");

  // The queue notices' spans and sizes: each its default at first; the owner's once set,
  // anything but a whole number at least its least refused by its field, and null returning to its default.
  let notices = &policy::job_notices::JOB_NOTICES;
  let (_, switches) = get(port, token, "/settings").await;

  assert_eq!(switches["noticeRetellSeconds"], notices.retell_seconds, "{switches}");
  assert!(
    switches.get("standingMostItems").is_none(),
    "no notice carries the standing: {switches}"
  );
  assert!(switches.get("deployJournalLines").is_none(), "no notice carries a journal: {switches}");

  let (status, switches) = patch(port, token, "/settings", json!({ "waitRaiseSeconds": 600 })).await;

  assert_eq!((status, &switches["waitRaiseSeconds"]), (200, &json!(600)), "{switches}");

  let too_soon = notices.send_seconds - 1;

  for (field, wrong) in [
    ("waitRaiseSeconds", json!(0)),
    ("waitRaiseSeconds", json!("3")),
    ("waitRaiseSeconds", json!(-5)),
    ("noticeRetellSeconds", json!(too_soon)),
  ] {
    let (status, refused) = patch(port, token, "/settings", json!({ field: wrong })).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some(field)), "{wrong}: {refused}");
  }

  let (_, switches) = patch(port, token, "/settings", json!({ "waitRaiseSeconds": null })).await;

  assert_eq!(switches["waitRaiseSeconds"], notices.wait_raise_seconds);

  // A reset point is kept for it, which its removal takes with it.
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('reset_point:supervisor-a', '2000')"#,
      vec![],
    )
    .await;

  // A save naming a field no save takes — the recollectors' model among them — is refused by that field,
  // and nothing is written.
  let (status, refused) = patch(
    port,
    token,
    "/supervisors/supervisor-a/settings",
    json!({ "recollectorModel": "local-model" }),
  )
  .await;

  assert_eq!((status, refused["field"].as_str()), (400, Some("recollectorModel")), "{refused}");

  for retired in ["pieces", "ownPieces"] {
    let (status, refused) =
      patch(port, token, "/supervisors/supervisor-a/settings", json!({ retired: [] })).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some(retired)), "{refused}");
  }

  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "supervisor_settings" WHERE "agent" = 'supervisor-a'"#, vec![])
      .await,
    0
  );

  words_and_files_of_a_session_are_asked(port, token).await;

  // The room messages the words carry are read as a list of numbers, and a body that names a different thing
  // is refused by that field.
  assert_eq!(
    post(
      port,
      token,
      "/sessions/supervisor-a@-7/words",
      json!({ "words": "more", "answers": [41, 42] })
    )
    .await,
    (409, json!({ "code": "no-run", "error": "no run is going in supervisor-a@-7" }))
  );

  let (status, refused) = post(
    port,
    token,
    "/sessions/supervisor-a@-7/words",
    json!({ "words": "more", "answers": "41" }),
  )
  .await;

  assert_eq!((status, refused["field"].as_str()), (400, Some("answers")), "{refused}");

  crate::support::rows::room_settings(scratch.db(), "supervisor-a", -7, &[("effort", "high".into())]).await;

  // Taken out again with everything of its own; one the deployment seeds, or no supervisor, is refused.
  let (status, _) = delete(port, token, "/supervisors/supervisor-a").await;

  assert_eq!(status, 204);
  assert_eq!(
    scratch
      .count(
        r#"SELECT (SELECT count(*) FROM "supervisors" WHERE "name" = 'supervisor-a')
           + (SELECT count(*) FROM "settings" WHERE "key" = 'reset_point:supervisor-a')
           + (SELECT count(*) FROM "room_session_settings" WHERE "agent" = 'supervisor-a')"#,
        vec![],
      )
      .await,
    0
  );

  let (status, _) = delete(port, token, "/supervisors/helper").await;

  assert_eq!(status, 404);

  // The service's outage rest past its end: cleared as it is read, and told once.
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('rest_until', '1000'), ('rest_kind', 'outage')"#,
      vec![],
    )
    .await;
  assert_eq!(
    patch(port, token, "/rest", json!({ "clearPassed": true })).await,
    (200, json!({ "resting": false, "until": null, "kind": "outage", "accountId": null }))
  );
  assert_eq!(
    patch(port, token, "/rest", json!({ "clearPassed": true })).await,
    (200, json!({ "resting": false, "until": null, "kind": null, "accountId": null }))
  );
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "settings" WHERE "key" LIKE 'rest\_%'"#, vec![])
      .await,
    0
  );

  // An outage written with its end in milliseconds is kept and answered in seconds, as what stands; a second
  // one while it goes on writes nothing and answers the first.
  let soon =
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 + 3600;
  let written = patch(port, token, "/rest", json!({ "until": soon * 1000, "kind": "outage" })).await;

  assert_eq!(
    written,
    (
      200,
      json!({
        "resting": true, "until": soon, "kind": "outage", "accountId": null, "written": true, "silenced": true,
      })
    )
  );
  assert_eq!(
    patch(port, token, "/rest", json!({ "until": soon + 60, "kind": "outage" })).await.1,
    json!({ "resting": true, "until": soon, "kind": "outage", "accountId": null, "written": false, "silenced": false })
  );
  assert_eq!(
    get(port, token, "/rest").await,
    (200, json!({ "resting": true, "until": soon, "kind": "outage" }))
  );

  // Ended by hand: nothing rests after it, and the end of the silence it told is answered once.
  assert_eq!(
    delete(port, token, "/rest").await,
    (200, json!({ "resting": false, "until": null, "kind": null, "ended": true }))
  );
  assert_eq!(patch(port, token, "/rest", json!({ "clearPassed": true })).await.1["kind"], "outage");
  assert_eq!(patch(port, token, "/rest", json!({ "clearPassed": true })).await.1["kind"], Value::Null);
  assert_eq!(
    delete(port, token, "/rest").await,
    (200, json!({ "resting": false, "until": null, "kind": null, "ended": false }))
  );
  assert_eq!(get(port, token, "/rest/passed").await.0, 404);

  // A run of the ledger, opened and closed in the shapes the job unit sends and read as the room holder reads
  // it; a run with no row is nothing held, and a static path beside the id's is still its own route.
  let (status, opened) = post(
    port,
    token,
    "/runs",
    json!({
      "agent": "helper",
      "chat_id": null,
      "unit": "unit-1",
      "depth": 2,
      "cap_ms": 60_000,
      "started_at": 4_000,
      "started_by": "chat:-7",
      "search_id": "12",
    }),
  )
  .await;

  assert_eq!(status, 201, "{opened}");

  let id = opened["id"].as_i64().unwrap();
  let read = format!("/runs/{id}");

  let (status, read_run) = get(port, token, &read).await;

  assert_eq!(status, 200);
  assert_eq!(read_run["id"], json!(id));
  assert_eq!(read_run["agentName"], json!("helper"));
  assert_eq!(read_run["unitName"], json!("unit-1"));
  assert_eq!(read_run["state"], json!("open"));
  assert_eq!(read_run["startedAt"], json!(4_000));

  let closing = json!({ "finishedAt": 9_000, "outcome": "done", "contextTokens": 30_000 });

  assert_eq!(patch(port, token, &read, closing.clone()).await.0, 200);
  assert_eq!(patch(port, token, &read, json!({ "finishedAt": 9_500, "outcome": "cut" })).await.0, 409);

  let (_, closed) = get(port, token, &read).await;

  assert_eq!(
    (&closed["outcome"], &closed["contextTokens"], &closed["state"]),
    (&json!("done"), &json!(30_000), &json!("closed")),
    "the first closing is kept"
  );

  let (status, numbered) = post(
    port,
    token,
    "/runs",
    json!({ "agent": "helper", "unit": "unit-2", "depth": 0, "started_at": 5_000, "search_id": 12 }),
  )
  .await;

  assert_eq!(status, 201, "{numbered}");
  assert_eq!(
    scratch.count(r#"SELECT count(*) FROM "runs" WHERE "search_id" = '12'"#, vec![]).await,
    2,
    "a search named by its number or its text is kept the same"
  );
  let (_, searched) = get(port, token, "/runs?search=12").await;
  let ids: Vec<i64> = searched["items"]
    .as_array()
    .unwrap()
    .iter()
    .filter_map(|run| run["id"].as_i64())
    .collect();

  assert_eq!(
    ids,
    vec![numbered["id"].as_i64().unwrap(), id],
    "the runs that carried a search, newest first"
  );
  assert_eq!(get(port, token, "/runs?search=13").await.1["items"], json!([]));
  assert_eq!(get(port, token, "/runs").await.0, 200);

  let missing = id + 1_000;

  assert_eq!(
    get(port, token, &format!("/runs/{missing}")).await,
    (
      404,
      json!({ "code": "not-found", "error": format!("the ledger holds no run {missing}") })
    )
  );
  assert_eq!(patch(port, token, &format!("/runs/{missing}"), closing).await.1["code"], "not-found");
  assert_eq!(post(port, token, "/runs", json!({ "agent": "helper" })).await.0, 400);
  assert_eq!(get(port, token, &read).await.0, 200);
}
