//! The apps a person reaches (docs/tools.md, 「The apps a person reaches」): each app's two settings resolved on a
//! stand-in account service for the person a record acts for, the apps not both offered and on written into the
//! record's withheld-apps file before the record is issued, the file resolved again as a send begins and a change
//! owed to the session, and none withheld for the deployment's own callers.
//!
//! The stand-in answers each resolution as the account service's delegation chain resolves it for the settings the
//! tool host's `put` declares: the company app `ledger` is offered by the platform's rule to one company alone, and
//! the `almanac` app's on setting is locked off by another company over what its person said.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use agency_server::apps;
use agency_server::apps::{AppsOf, Changed, Personal, Withheld};
use agency_server::control::supervisor_settings::saved;
use agency_server::lines::token;
use agency_server::person_nodes::Caller;
use axum::extract::{Path, Query, State};
use serde_json::{Value, json};
use tool_call::account_service::AccountService;

use crate::support::grounds::{ground_with, seeded_with};
use crate::support::relations::Stub as Relations;
use crate::support::rows;
use crate::support::scratch::Scratch;

// What the stand-in resolves each setting to for each person, by the setting's key and the person; `true` where
// the table says nothing.
type Table = Arc<Mutex<HashMap<(String, String), bool>>>;

/// The people of the stand-in: one of the company the platform offers its company app to, and one of a company
/// that locked the almanac off though its person had it on.
const COMPANY_PERSON: &str = "7";
const OTHER_PERSON: &str = "8";

/// The company every unit of the stand-in stands in.
const UNIT_COMPANY: i64 = 3;

fn table() -> Table {
  let held = HashMap::from([
    (("app.ledger.offered".to_owned(), COMPANY_PERSON.to_owned()), true),
    (("app.ledger.offered".to_owned(), OTHER_PERSON.to_owned()), false),
    (("app.almanac.on".to_owned(), OTHER_PERSON.to_owned()), false),
  ]);

  Arc::new(Mutex::new(held))
}

/// The account service's routes the tests read, behind the token `chain-token`: the kinds it lists are the two apps'
/// settings and a setting that is no app's.
fn routes(table: Table) -> axum::Router {
  let kinds = json!({ "kinds": [
    { "key": "app.almanac.offered" }, { "key": "app.almanac.on" },
    { "key": "app.ledger.offered" }, { "key": "app.ledger.on" },
    { "key": "supply.own" },
  ]});
  axum::Router::new()
    .route(
      "/chain/kinds",
      axum::routing::get(move |headers: axum::http::HeaderMap| {
        let kinds = kinds.clone();

        async move {
          match headers.get("authorization").and_then(|value| value.to_str().ok()) {
            Some("Bearer chain-token") => (axum::http::StatusCode::OK, axum::Json(kinds)),
            Some("Bearer keyed-token")
              if headers.get("caller-key").is_some_and(|key| key == "agency-key") =>
            {
              (axum::http::StatusCode::OK, axum::Json(kinds))
            }
            _ => (axum::http::StatusCode::UNAUTHORIZED, axum::Json(json!({ "code": "unauthorized" }))),
          }
        }
      }),
    )
    .route(
      "/chain/kinds/{key}/resolve",
      axum::routing::get(
        |State(table): State<Table>,
         Path(key): Path<String>,
         Query(asked): Query<HashMap<String, String>>| async move {
          let person = asked.get("person").cloned().unwrap_or_default();
          let value = table.lock().unwrap().get(&(key.clone(), person.clone())).copied().unwrap_or(true);

          axum::Json(json!({ "kind": key, "subject": { "person": person }, "value": value, "layers": [] }))
        },
      ),
    )
    .route(
      "/units/{unit}",
      axum::routing::get(|Path(unit): Path<i64>| async move {
        axum::Json(
          json!({ "id": unit, "name": "a unit", "company": { "id": UNIT_COMPANY, "name": "a company" } }),
        )
      }),
    )
    .with_state(table)
}

/// The account service standing in on a loopback port of its own.
async fn account_service(table: Table) -> String {
  let app = routes(table);
  let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  address
}

fn reached(address: &str) -> AccountService {
  AccountService {
    address: address.to_owned(),
    token: "chain-token".to_owned(),
    ..AccountService::default()
  }
}

fn keys(apps: &[&str]) -> BTreeSet<String> {
  apps.iter().map(|app| (*app).to_owned()).collect()
}

// "A company app visible to that company's person only" and "a lock at the company keeps a person's on from
// applying", as agency reads what the chain resolved: an app reaches a person where both its settings resolve
// true, and only the settings of an app's kinds are asked.
#[tokio::test]
async fn an_app_not_both_offered_and_on_for_the_person_is_withheld() {
  let address = account_service(table()).await;
  let service = reached(&address);

  assert_eq!(apps::resolve(&service, COMPANY_PERSON).await.unwrap(), keys(&[]));
  assert_eq!(apps::resolve(&service, OTHER_PERSON).await.unwrap(), keys(&["almanac", "ledger"]));

  let keyed = AccountService {
    token: "keyed-token".to_owned(),
    key: Some("agency-key".to_owned()),
    ..service.clone()
  };

  assert_eq!(
    apps::resolve(&keyed, COMPANY_PERSON).await.unwrap(),
    keys(&[]),
    "agency's key goes beside"
  );

  let refused = apps::resolve(
    &AccountService {
      token: "wrong".to_owned(),
      ..service.clone()
    },
    COMPANY_PERSON,
  )
  .await
  .unwrap_err();

  assert!(refused.contains("401"), "{refused}");
  assert!(
    apps::resolve(&AccountService::default(), COMPANY_PERSON)
      .await
      .unwrap_err()
      .contains("WEB_ADDRESS")
  );
}

// "Turning off takes effect from the next send": the place's file resolved again as a send begins names the apps
// turned off and on, and a send that finds nothing changed changes nothing; where the account service cannot be
// asked, the file stands as it was.
#[tokio::test]
async fn a_send_resolves_its_place_s_apps_again_and_says_what_changed() {
  let table = table();
  let address = account_service(table.clone()).await;
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let more = BTreeMap::from([
    ("WEB_ADDRESS".to_owned(), address.clone()),
    ("WEB_TOKEN".to_owned(), "chain-token".to_owned()),
    (agency_server::personal_apps::POCKET_VARIABLE.to_owned(), empty_registry(home.path())),
  ]);
  let ground = ground_with(scratch.db().clone(), home.path(), &more);
  let place = home.path().join("place");
  let file = apps::place_file(&place);

  apps::write_for(&ground, &file, COMPANY_PERSON, &Default::default()).await;
  assert_eq!(
    apps::read(&file),
    Some(Withheld {
      apps: Some(keys(&[])),
      account: COMPANY_PERSON.to_owned(),
      personal: Personal {
        network: true,
        secrets: true,
      },
      ..Withheld::default()
    })
  );
  assert_eq!(apps::refresh(&ground, &place).await, None, "nothing changed");

  // The company takes the network from its person's personal apps: the file says so from the next send, and no app
  // changed, so nothing is told.
  table
    .lock()
    .unwrap()
    .insert(("personal-apps.network".to_owned(), COMPANY_PERSON.to_owned()), false);
  assert_eq!(apps::refresh(&ground, &place).await, None);
  assert_eq!(
    apps::read(&file).unwrap().personal,
    Personal {
      network: false,
      secrets: true,
    }
  );

  // The company turns the almanac off for its person between two sends.
  table
    .lock()
    .unwrap()
    .insert(("app.almanac.on".to_owned(), COMPANY_PERSON.to_owned()), false);

  let changed = apps::refresh(&ground, &place).await.unwrap();

  assert_eq!(
    changed,
    Changed {
      off: vec!["almanac".to_owned()],
      on: vec![],
    }
  );
  assert_eq!(apps::read(&file).unwrap().apps, Some(keys(&["almanac"])));
  assert!(apps::changed_fact(&changed).contains("apps changed: off almanac; on none"));

  let instruction = apps::changed_instruction("u7", 42, &changed);

  assert_eq!(instruction["agentName"], "u7");
  assert_eq!(instruction["room"], 42);
  assert_eq!(instruction["sort"], "notice");
  assert!(instruction["said"]["fact"].as_str().unwrap().contains("almanac"));

  // Back on.
  table
    .lock()
    .unwrap()
    .insert(("app.almanac.on".to_owned(), COMPANY_PERSON.to_owned()), true);
  assert_eq!(apps::refresh(&ground, &place).await.unwrap().on, ["almanac"]);

  // An account service that cannot be asked leaves the file as it stood.
  let gone = ground_with(
    sea_orm::DatabaseConnection::Disconnected,
    home.path(),
    &BTreeMap::from([("WEB_ADDRESS".to_owned(), "http://127.0.0.1:1".to_owned())]),
  );

  table
    .lock()
    .unwrap()
    .insert(("app.almanac.on".to_owned(), COMPANY_PERSON.to_owned()), false);
  assert_eq!(apps::refresh(&gone, &place).await, None);
  assert_eq!(apps::read(&file).unwrap().apps, Some(keys(&[])));

  // A place no record of a person's named has no file, and nothing is resolved for it.
  assert_eq!(apps::refresh(&ground, &home.path().join("elsewhere")).await, None);
}

// A run's file of its own is named by when its record lapses, and the files of lapsed records go as another is
// named.
#[test]
fn a_run_s_own_file_goes_once_its_record_has_lapsed() {
  let data = tempfile::tempdir().unwrap();
  let lapsed = apps::run_file(data.path(), 1_000, 500);

  std::fs::create_dir_all(lapsed.parent().unwrap()).unwrap();
  std::fs::write(&lapsed, "{}").unwrap();

  let standing = apps::run_file(data.path(), 9_000, 2_000);

  std::fs::write(&standing, "{}").unwrap();
  assert!(!lapsed.exists(), "a lapsed record's file is taken away");
  assert_ne!(standing, apps::run_file(data.path(), 9_000, 2_000));
  assert!(standing.exists(), "a standing record's file stays");
}

// A tool host keeping the record each token is issued for, answering it as issued.
fn issuing_host(socket: &std::path::Path) -> Arc<Mutex<Vec<Value>>> {
  let issued = Arc::new(Mutex::new(Vec::new()));
  let kept = issued.clone();
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let app = axum::Router::new().route(
    "/tool-sessions",
    axum::routing::post(move |axum::Json(mut record): axum::Json<Value>| {
      let kept = kept.clone();

      async move {
        kept.lock().unwrap().push(record.clone());
        record["token"] = json!("a-token");
        record["createdAt"] = json!(1);
        record["expiresAt"] = Value::Null;

        (axum::http::StatusCode::CREATED, axum::Json(record))
      }
    }),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  issued
}

// "A person not offered an app does not see its tools": the record of a person's supervisor names the file its
// withheld apps were written into before it was issued, a supervisor of an administrator's account the same way,
// its apps resolved through the chain for its account; a supervisor serving the platform has the platform's apps,
// which withhold its unattached MCP servers alone and keep the network and secrets (docs/tools.md, 「The apps a
// person reaches」).
#[tokio::test]
async fn a_person_s_record_names_its_withheld_apps_and_the_deployment_s_own_none() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let issued = issuing_host(&socket);
  // The relations answer account 9 `admin` on the platform, beside the account service's own routes.
  let relations = Relations::serving(db, "chain-token", routes(table())).await;
  let mut more = BTreeMap::from([
    ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
    (agency_server::personal_apps::POCKET_VARIABLE.to_owned(), empty_registry(home.path())),
  ]);

  more.extend(relations.variables());
  relations.admin(9);

  let ground = seeded_with(db, home.path(), &more).await;
  rows::supervisor(db, "u8", &[("owner_account", 8i64.into())]).await;
  rows::supervisor(db, "u9", &[("owner_account", 9i64.into())]).await;
  rows::supervisor(db, "keeper", &[("serves_platform", 1i64.into()), ("owner_account", 9i64.into())]).await;

  let person = |agent: &'static str| {
    let ground = &ground;

    async move {
      apps::apps_of(
        ground,
        Caller {
          agent,
          role: None,
          checkout: None,
        },
      )
      .await
      .unwrap()
    }
  };

  assert_eq!(person("u8").await, Some(AppsOf::Person(OTHER_PERSON.to_owned())));
  // An administrator's account resolves its apps through the chain as every account does.
  assert_eq!(person("u9").await, Some(AppsOf::Person("9".to_owned())), "an administrator's account");
  assert_eq!(
    person("keeper").await,
    Some(AppsOf::Platform("9".to_owned())),
    "a supervisor serving the platform has the platform's apps, filed under its owner's account"
  );

  let place = home.path().join("places").join("u8");
  let issue = |agent: &'static str| {
    let (ground, place) = (&ground, place.clone());

    async move {
      let env = BTreeMap::from([
        ("BMO_RUN_AGENT".to_owned(), agent.to_owned()),
        ("BMO_AGENT_PLACE".to_owned(), place.to_string_lossy().into_owned()),
      ]);

      agency_server::lines::token::issue_for_run(ground, "chat", agent, "/tmp", &env, None, u64::MAX)
        .await
        .unwrap();
    }
  };

  issue("u8").await;

  let record = issued.lock().unwrap().pop().expect("a record was issued");
  let file = apps::place_file(&place);

  // A run's record names no variables file, where a resident program's names its place's session key.
  assert_eq!(record["variablesFile"], Value::Null);

  let resident = agency_server::lines::token::issue(&ground, "chat", "u8", &place, "/tmp".as_ref(), None)
    .await
    .unwrap();

  assert!(resident.is_some());
  assert_eq!(
    issued.lock().unwrap().pop().expect("a record was issued")["variablesFile"],
    json!(agency_server::verbs::session_key::variables_file(&place))
  );

  assert_eq!(record["withheldAppsFile"], json!(file));
  assert_eq!(apps::read(&file).unwrap().apps, Some(keys(&["almanac", "ledger"])));
  assert_eq!(apps::read(&file).unwrap().account, OTHER_PERSON);

  for agent in ["u9", "keeper"] {
    issue(agent).await;

    let record = issued.lock().unwrap().pop().expect("a record was issued");
    let written = apps::read(&file).unwrap();

    assert_eq!(record["withheldAppsFile"], json!(file), "{agent}: {record}");
    assert_eq!(written.apps, Some(keys(&[])), "{agent}: no MCP server stands");
    assert_eq!(written.account, "9");
    assert!(written.personal.network && written.personal.secrets, "{agent}");
  }
}

// A tool host's registry holding no personal tool of anybody's.
fn empty_registry(home: &std::path::Path) -> String {
  use std::os::unix::fs::PermissionsExt;

  let pocket = home.join("empty-pocket");

  std::fs::write(&pocket, "#!/bin/sh\necho '[]'\n").unwrap();
  std::fs::set_permissions(&pocket, std::fs::Permissions::from_mode(0o755)).unwrap();
  pocket.to_string_lossy().into_owned()
}

// "A record names the account it acts for and the runner its personal tools run on" (docs/tools.md, 「The owner and
// the runner a record names」): a person's on the runner socket of the PC whose link runs that person's personal tools,
// an administrator's, as the relations answer `admin` on the platform, on this machine's node link until a PC of
// theirs runs them, whatever supervisor acts for the account, and a caller of no account none; and the secret space
// 「Whose secret space」 names, every account's its own, an administrator's as well.
#[tokio::test]
async fn a_record_names_the_account_it_acts_for_and_the_runner_its_personal_tools_run_on() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let issued = issuing_host(&socket);
  // The relations answer account 9 `admin` on the platform, beside the account service's own routes.
  let relations = Relations::serving(db, "chain-token", routes(table())).await;
  let mut more = BTreeMap::from([
    ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
    (agency_server::personal_apps::POCKET_VARIABLE.to_owned(), empty_registry(home.path())),
  ]);

  more.extend(relations.variables());
  relations.admin(9);

  let ground = seeded_with(db, home.path(), &more).await;
  rows::supervisor(db, "u8", &[("owner_account", 8i64.into())]).await;
  rows::supervisor(db, "u9", &[("owner_account", 9i64.into())]).await;
  rows::supervisor(db, "keeper", &[("serves_platform", 1i64.into()), ("owner_account", 9i64.into())]).await;
  scratch
    .run(
      r#"INSERT INTO "person_nodes" ("owner_account", "node", "co_owned", "set_at") VALUES ('8', 'u8pc', false, 1)"#,
      vec![],
    )
    .await;

  let spec_path = ground.roots.spec_path("u8pc");
  let runner_socket = ground.roots.runner_socket("u8pc");
  let spec = |owner: Option<&str>| {
    json!({
      "node": "u8pc", "ssh": [], "root": "/pc", "binary": "/pc/deploy/bin/node-link",
      "herdr": { "local": "/h.sock", "remote": "/rh.sock" }, "bridge": "/b.sock", "deploy": "/d",
      "control": "/c.sock", "proc": "/proc-here", "state": "/state.json",
      "runner": runner_socket, "runner_owner": owner,
    })
    .to_string()
  };

  std::fs::create_dir_all(spec_path.parent().unwrap()).unwrap();
  std::fs::write(&spec_path, spec(Some("8"))).unwrap();

  let issue = |agent: &'static str| {
    let (ground, issued) = (&ground, issued.clone());

    async move {
      let env = BTreeMap::from([("BMO_RUN_AGENT".to_owned(), agent.to_owned())]);

      agency_server::lines::token::issue_for_run(ground, "chat", agent, "/tmp", &env, None, u64::MAX)
        .await
        .unwrap();

      issued.lock().unwrap().pop().expect("a record was issued")
    }
  };

  let person = issue("u8").await;

  assert_eq!(person["ownerAccount"], "8", "{person}");
  assert_eq!(person["runner"], json!({ "socket": runner_socket }), "{person}");
  // Its secrets are read from the person's own space of the secret store.
  assert_eq!(
    person["secretSpace"],
    json!(ground.roots.data.join("env").join("users").join("8")),
    "{person}"
  );
  assert_eq!(person["labels"]["secrets"], "users/8", "{person}");

  let administrators = json!({ "command": [
    ground.roots.deploy.join("bin").join("node-link"),
    "runner",
    "--root",
    ground.roots.data.join("personal-tools"),
    "--owner",
    "9",
    "--kit",
    ground.roots.deploy.join("screen-kit"),
  ] });

  for agent in ["u9", "keeper"] {
    let record = issue(agent).await;

    assert_eq!(record["ownerAccount"], "9", "{agent}: {record}");
    assert_eq!(record["runner"], administrators, "{agent}: {record}");
    // A platform administrator's record names the space the console's secret store keeps their secrets in, the
    // platform's (docs/tools.md, 「Whose secret space」).
    assert_eq!(record["secretSpace"], json!(ground.roots.data.join("env")), "{agent}: {record}");
    assert_eq!(record["labels"]["secrets"], "platform", "{agent}: {record}");
  }

  let stray = issue("stray").await;

  assert!(
    stray.get("ownerAccount").is_none()
      && stray.get("runner").is_none()
      && stray.get("secretSpace").is_none(),
    "{stray}"
  );

  // A PC whose link runs no single account's personal tools names its person no runner.
  std::fs::write(&spec_path, spec(None)).unwrap();

  let shared = issue("u8").await;

  assert_eq!(shared["ownerAccount"], "8", "{shared}");
  assert!(shared.get("runner").is_none(), "{shared}");
}

// "A caller whose agent row stands filed under an organisation unit is handed that unit's space": its record names
// the unit and its company under its labels, which the secret request answers the unit's place by, and the unit's
// space as its secret space; an account's agent names neither label (docs/tools.md, 「A tool's folder」).
#[tokio::test]
async fn a_unit_s_record_names_the_unit_and_its_company_and_its_space() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let issued = issuing_host(&socket);
  let address = account_service(table()).await;
  let more = BTreeMap::from([
    ("WEB_ADDRESS".to_owned(), address),
    ("WEB_TOKEN".to_owned(), "chain-token".to_owned()),
    ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
  ]);
  let ground = seeded_with(db, home.path(), &more).await;

  // A seat of the unit's, since a supervisor is always an account's.
  store::run(
    db,
    r#"INSERT INTO "role_agents" ("name", "role", "owner_unit") VALUES ('unit12', 'coder', 12)"#,
    vec![],
  )
  .await
  .unwrap();
  rows::supervisor(db, "u8", &[("owner_account", 8i64.into())]).await;

  let issue = |agent: &'static str| {
    let (ground, issued) = (&ground, issued.clone());

    async move {
      let env = BTreeMap::from([("BMO_RUN_AGENT".to_owned(), agent.to_owned())]);

      agency_server::lines::token::issue_for_run(ground, "chat", agent, "/tmp", &env, None, u64::MAX)
        .await
        .unwrap();

      issued.lock().unwrap().pop().expect("a record was issued")
    }
  };

  let unit = issue("unit12").await;

  assert_eq!(unit["labels"]["unit"], json!(12), "{unit}");
  assert_eq!(unit["labels"]["company"], json!(UNIT_COMPANY), "{unit}");
  assert_eq!(
    unit["secretSpace"],
    json!(ground.roots.data.join("env").join("units").join("12")),
    "{unit}"
  );
  assert_eq!(unit["labels"]["secrets"], "units/12", "{unit}");

  let person = issue("u8").await;

  assert!(
    person["labels"].get("unit").is_none() && person["labels"].get("company").is_none(),
    "{person}"
  );
}

// "A company may choose not to read the platform's base": a record issued for a person whose chain resolves
// `brain.global` false names `BMO_BRAIN_BASE` `off` for the brain's tool (docs/tools.md, 「A tool's folder」); one whose
// chain reads it, and the deployment's own, name none.
#[tokio::test]
async fn a_person_whose_chain_turns_the_base_off_has_their_record_say_so() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let issued = issuing_host(&socket);
  let held = table();

  held.lock().unwrap().insert(("brain.global".to_owned(), OTHER_PERSON.to_owned()), false);

  let address = account_service(held).await;
  let more = BTreeMap::from([
    ("WEB_ADDRESS".to_owned(), address),
    ("WEB_TOKEN".to_owned(), "chain-token".to_owned()),
    ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
  ]);
  let ground = seeded_with(db, home.path(), &more).await;

  rows::supervisor(db, "u7", &[("owner_account", 7i64.into())]).await;
  rows::supervisor(db, "u8", &[("owner_account", 8i64.into())]).await;
  rows::supervisor(db, "keeper", &[]).await;

  for (agent, said) in [("u8", Some("off")), ("u7", None), ("keeper", None)] {
    let env = BTreeMap::from([("BMO_RUN_AGENT".to_owned(), agent.to_owned())]);

    agency_server::lines::token::issue_for_run(&ground, "chat", agent, "/tmp", &env, None, u64::MAX)
      .await
      .unwrap();

    let record = issued.lock().unwrap().pop().expect("a record was issued");

    assert_eq!(record["variables"]["BMO_BRAIN_BASE"].as_str(), said, "{agent}: {record}");
  }
}

// A record names `BMO_BRAIN_LOOP_RECALL` `off` where the supervisor whose brain its tools read has the step recall
// switch off, whether that is the send's agent or the one `BMO_BRAIN_AGENT` names, and names none otherwise
// (docs/supervisors.md, 「Its settings」).
#[tokio::test]
async fn a_supervisor_with_step_recall_off_has_the_records_working_for_its_brain_say_so() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let issued = issuing_host(&socket);
  let more = BTreeMap::from([
    ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
  ]);
  let ground = seeded_with(db, home.path(), &more).await;
  let said = || {
    let record = issued.lock().unwrap().pop().expect("a record was issued");

    record["variables"]["BMO_BRAIN_LOOP_RECALL"].as_str().map(str::to_owned)
  };

  rows::supervisor(db, "quiet", &[]).await;
  rows::supervisor(db, "loud", &[]).await;
  saved(
    db,
    std::path::Path::new("/nonexistent"),
    &json!({ "agent": "quiet", "loopRecallOn": false }),
    "tester",
  )
  .await
  .unwrap();

  for (agent, expected) in [("quiet", Some("off")), ("loud", None)] {
    let env = BTreeMap::from([("BMO_RUN_AGENT".to_owned(), agent.to_owned())]);

    token::issue_for_run(&ground, "chat", agent, "/tmp", &env, None, u64::MAX)
      .await
      .unwrap();
    assert_eq!(said().as_deref(), expected, "{agent}'s send");

    token::issue(&ground, "chat", agent, home.path(), home.path(), None).await.unwrap();
    assert_eq!(said().as_deref(), expected, "{agent}'s resident program");
  }

  agency_server::queue::settings::set(db, token::RESEARCH_SUPERVISOR, "quiet")
    .await
    .unwrap();

  let env = BTreeMap::from([("BMO_RUN_ROLE".to_owned(), "coder".to_owned())]);

  token::issue_for_run(&ground, "worker", "some-checkout", "/tmp", &env, None, u64::MAX)
    .await
    .unwrap();
  assert_eq!(said().as_deref(), Some("off"), "a run working for that brain");
}
