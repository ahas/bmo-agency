//! The platform's apps, tools and skills as the route answers them (docs/api.md, 「platform items」): every entry the
//! tool host serves and every skill agency knows, each with the holders the caller reaches that use it; a person's
//! own items beside them and no other's; and an error, never a short list, where the tool host does not answer. The
//! tool host stands in on a socket and on files the test writes.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::personal_apps::POCKET_VARIABLE;
use agency_server::role_agents;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::routing::get;
use serde_json::{Value, json};
use tokio::net::{TcpListener, UnixListener};

use crate::support::access::call;
use crate::support::grounds::seeded_with;
use crate::support::relations::Stub as Relations;
use crate::support::rows;
use crate::support::scratch::Scratch;

const POCKET: &str = r#"#!/usr/bin/env python3
import sys
if "extension" in sys.argv:
    print('[{"name":"drive","publisher":"bmo","title":"Drive","repository":"https://example.com/drive","contributes":{"skills":["bmo-drive"],"mcp_servers":["files"]},"about":{"skills":{"bmo-drive":"Files."}}}]')
else:
    print("[]")
"#;

fn entry(namespace: &str, name: &str, capability: &str, more: Value) -> Value {
  let mut entry = json!({
    "namespace": namespace, "name": name, "title": null, "description": "Does it.", "input": {}, "output": null,
    "icon": null, "capabilities": [capability], "grant": null,
    "hints": { "readOnly": true, "destructive": false, "idempotent": true, "openWorld": false },
    "listing": null, "system": false, "manual": null, "reachedBy": "call", "service": "job", "app": null,
    "bundles": [],
  });

  entry.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
  entry
}

// With `lines`, the host also says what each line takes from the placed tools, and serves a `web` namespace.
fn tool_host(socket: &std::path::Path, lines: bool) {
  let listener = UnixListener::bind(socket).unwrap();
  let app = axum::Router::new()
    .route(
      "/namespaces",
      get(move || async move {
        let namespace = |name: &str| json!({ "name": name, "facts": {}, "toolCount": 2 });
        let served = ["agency", "bmo", "worker", "web"];
        let items: Vec<Value> =
          served[..if lines { 4 } else { 3 }].iter().map(|name| namespace(name)).collect();

        axum::Json(json!({ "items": items, "more": false }))
      }),
    )
    .route(
      "/namespaces/{namespace}/tools",
      get(|Path(namespace): Path<String>| async move {
        let items = match namespace.as_str() {
          "agency" => vec![entry("agency", "publish", "deploy", json!({}))],
          "bmo" => vec![
            entry("bmo", "drive_list", "room.tools", json!({ "app": "drive" })),
            entry("bmo", "todo_show", "room.tools", json!({ "bundles": ["web.read"] })),
          ],
          "web" => vec![entry("web", "web_fetch", "node.exec", json!({}))],
          _ => vec![
            entry("worker", "site_read", "web.sites", json!({})),
            entry("worker", "todo_show", "queue.read", json!({})),
          ],
        };

        axum::Json(json!({ "items": items, "more": false }))
      }),
    );

  let app = if lines { app.merge(crate::support::plugged::routes()) } else { app };

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
}

struct Stood {
  _scratch: Scratch,
  home: tempfile::TempDir,
  data: std::path::PathBuf,
  port: u16,
}

async fn stood(with_host: bool, with_kinds: bool) -> Stood {
  stood_with(with_host, with_kinds, false).await
}

async fn stood_with(with_host: bool, with_kinds: bool, with_lines: bool) -> Stood {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let socket = home.path().join("mcp-host.sock");
  let pocket = home.path().join("fake-pocket");

  std::fs::write(&pocket, POCKET).unwrap();
  std::fs::set_permissions(&pocket, std::fs::Permissions::from_mode(0o755)).unwrap();

  if with_host {
    tool_host(&socket, with_lines);
  }

  let chain = axum::Router::new()
    .route(
      "/chain/kinds",
      get(move || async move {
        let status = if with_kinds { StatusCode::OK } else { StatusCode::INTERNAL_SERVER_ERROR };

        (status, axum::Json(json!({ "kinds": [] })))
      }),
    )
    .route("/chain/kinds/{key}/resolve", get(|| async { axum::Json(json!({ "layers": [] })) }));
  let relations = Relations::serving(db, "chain-token", chain).await;
  let mut variables = BTreeMap::from([
    ("BMO_MCP_HOST_SOCKET".to_owned(), socket.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
    (POCKET_VARIABLE.to_owned(), pocket.to_string_lossy().into_owned()),
    ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
  ]);

  variables.extend(relations.variables());

  let ground = seeded_with(db, home.path(), &variables).await;

  rows::supervisor(db, "mine", &[("owner_account", 40i64.into()), ("mcp_off", r#"["drive"]"#.into())])
    .await;
  rows::supervisor(db, "theirs", &[("owner_account", 41i64.into())]).await;
  rows::supervisor(db, "boss", &[("owner_account", 42i64.into())]).await;
  relations.admin(42);

  let mut agent = role_agents::of_role(db, "coder").await.unwrap().remove(0);

  agent.name = "coder-u40".to_owned();
  agent.owner_account = Some(40);
  agent.bundles = Some(vec!["web.sites".to_owned()]);
  role_agents::write(db, &agent).await.unwrap();

  // A seat filed under unit 4, and one of the deployment's own.
  for (name, unit) in [("coder-unit", Some(4)), ("coder-own", None)] {
    agent.name = name.to_owned();
    agent.owner_account = None;
    agent.owner_unit = unit;
    role_agents::write(db, &agent).await.unwrap();
  }

  scratch
    .run(
      r#"INSERT INTO "agent_attachments" ("account", "holder_kind", "holder", "item_kind", "item", "attached_at")
         VALUES ('40', 'agent', 'coder-u40', 'skill', 'tidy', 1)"#,
      vec![],
    )
    .await;

  for (account, name) in [("40", "tidy"), ("41", "hidden")] {
    let folder = agency_server::skills::folder_of(&ground.roots.data, account).join(name);

    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("SKILL.md"), format!("---\nname: {name}\ndescription: Does it.\n---\n"))
      .unwrap();
  }

  let data = ground.roots.data.clone();
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new("secret".to_owned(), Arc::new(ground)).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  Stood {
    _scratch: scratch,
    home,
    data,
    port,
  }
}

async fn listed(stood: &Stood) -> (u16, Value) {
  call(stood.port, reqwest::Method::GET, "/platform-items", Some("40"), Some("member")).await
}

fn users(answer: &Value, name: &str) -> Vec<String> {
  let item = answer["items"].as_array().unwrap().iter().find(|item| item["name"] == name);
  let item = item.unwrap_or_else(|| panic!("{name} is not listed: {answer}"));

  item["users"]
    .as_array()
    .unwrap()
    .iter()
    .map(|user| format!("{}:{}", user["kind"].as_str().unwrap(), user["name"].as_str().unwrap()))
    .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn each_item_says_who_uses_it_among_those_the_caller_reaches() {
  let stood = stood(true, true).await;
  let (status, answer) = listed(&stood).await;

  assert_eq!(status, 200, "{answer}");

  // Held whole by the chat line's capability; an app held off is not used.
  assert!(users(&answer, "bmo/todo_show").contains(&"supervisor:mine".to_owned()));
  assert!(!users(&answer, "bmo/drive_list").contains(&"supervisor:mine".to_owned()));
  // A bundle's form reaches a role that holds the bundle and none of the entry's own capabilities.
  assert!(users(&answer, "bmo/todo_show").contains(&"role:coder".to_owned()));
  // An agent stands only where its own bundles give what its role's do not.
  assert_eq!(
    users(&answer, "worker/site_read")
      .iter()
      .filter(|user| user.ends_with("coder-u40"))
      .count(),
    1
  );
  assert!(!users(&answer, "worker/site_read").contains(&"role:coder".to_owned()));
  assert!(!users(&answer, "worker/todo_show").contains(&"agent:coder-u40".to_owned()));
  // The person's own skills stand beside the platform's, and nothing of another account's.
  assert_eq!(users(&answer, "tidy"), ["agent:coder-u40"]);
  assert!(users(&answer, "bmo-drive").is_empty());

  let text = answer.to_string();

  assert!(!text.contains("theirs") && !text.contains("hidden"), "{text}");
}

fn item<'a>(answer: &'a Value, name: &str) -> &'a Value {
  let found = answer["items"].as_array().unwrap().iter().find(|item| item["name"] == name);

  found.unwrap_or_else(|| panic!("{name} is not listed: {answer}"))
}

// The name the built-in extension declares too, so one entry stands for both under the service offering it.
#[tokio::test(flavor = "multi_thread")]
async fn a_skill_a_service_offers_stands_once_under_that_service() {
  let stood = stood(true, true).await;
  let offered = stood.home.path().join("service-skills");
  let file = stood.data.join("env/harness-skills/service.toml");

  std::fs::create_dir_all(offered.join("bmo-drive")).unwrap();
  std::fs::write(offered.join("bmo-drive/SKILL.md"), "---\nname: bmo-drive\ndescription: Dives.\n---\n")
    .unwrap();
  std::fs::create_dir_all(file.parent().unwrap()).unwrap();
  std::fs::write(&file, format!("folder = {offered:?}\nbundles = [\"worker\"]\n")).unwrap();

  let (status, answer) = listed(&stood).await;

  assert_eq!(status, 200, "{answer}");

  let named = answer["items"].as_array().unwrap().iter().filter(|item| item["name"] == "bmo-drive");

  assert_eq!(named.count(), 1, "{answer}");
  assert_eq!(item(&answer, "bmo-drive")["maker"], "service");
  assert!(users(&answer, "bmo-drive").contains(&"role:worker".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn who_of_the_supervisors_has_an_item_is_said_without_naming_the_unreached() {
  let stood = stood(true, true).await;
  let (status, answer) = listed(&stood).await;

  assert_eq!(status, 200, "{answer}");
  assert_eq!(item(&answer, "agency/publish")["supervisors"], "administrator", "{answer}");
  assert_eq!(item(&answer, "bmo/todo_show")["supervisors"], "all", "{answer}");
  assert!(users(&answer, "agency/publish").is_empty());
  assert!(!answer.to_string().contains("boss"), "{answer}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_an_account_owns_is_no_user_even_to_its_owner() {
  let stood = stood(true, true).await;

  stood
    ._scratch
    .run(r#"UPDATE "roles" SET "owner_account" = 40 WHERE "name" = 'coder'"#, vec![])
    .await;

  let (status, answer) = listed(&stood).await;

  assert_eq!(status, 200, "{answer}");
  assert!(!users(&answer, "bmo/todo_show").contains(&"role:coder".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_and_an_agent_holding_a_plugged_in_tool_are_its_users() {
  let stood = stood_with(true, true, true).await;
  let (status, answer) = listed(&stood).await;

  assert_eq!(status, 200, "{answer}");
  assert!(users(&answer, "web/web_fetch").contains(&"role:worker".to_owned()), "{answer}");

  stood
    ._scratch
    .run(r#"UPDATE "roles" SET "owner_account" = 40 WHERE "name" = 'coder'"#, vec![])
    .await;

  let (_, answer) = listed(&stood).await;

  assert!(users(&answer, "web/web_fetch").contains(&"agent:coder-u40".to_owned()), "{answer}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_built_in_app_is_listed_with_what_it_holds() {
  let stood = stood(true, true).await;
  let (_, answer) = listed(&stood).await;
  let app = item(&answer, "drive");

  assert_eq!(
    (&app["kind"], &app["plugin"], &app["maker"], &app["repository"]),
    (&json!("app"), &json!("bmo-drive"), &json!("bmo"), &json!("https://example.com/drive")),
  );
  assert_eq!(
    app["holds"],
    json!([{ "kind": "skill", "name": "bmo-drive" }, { "kind": "mcp", "name": "files" }])
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_host_that_does_not_answer_is_said_and_no_short_list_given() {
  let stood = stood(false, true).await;
  let (status, answer) = listed(&stood).await;

  assert_eq!((status, &answer["code"]), (503, &json!("tool-host-unread")), "{answer}");
}

#[tokio::test(flavor = "multi_thread")]
async fn apps_that_cannot_be_asked_are_said_and_no_app_told_as_used() {
  let stood = stood(true, false).await;
  let (status, answer) = listed(&stood).await;

  assert_eq!((status, &answer["code"]), (503, &json!("apps-unread")), "{answer}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_narrowed_to_a_unit_or_the_platform_tells_the_holders_filed_there() {
  let stood = stood(true, true).await;

  for (query, told, left) in [
    ("unit=4", "agent:coder-unit", "agent:coder-own"),
    ("platform=true", "agent:coder-own", "agent:coder-unit"),
  ] {
    let path = format!("/platform-items?{query}");
    let (status, answer) = call(stood.port, reqwest::Method::GET, &path, None, None).await;

    assert_eq!(status, 200, "{answer}");

    let users = users(&answer, "worker/site_read");

    assert!(
      users.contains(&told.to_owned()) && !users.contains(&left.to_owned()),
      "{query}: {users:?}"
    );
    assert!(
      !users.iter().any(|user| user.starts_with("supervisor:") || user.ends_with("u40")),
      "{users:?}"
    );
  }
}

#[test]
fn a_description_yaml_refuses_is_shown_and_still_not_saved() {
  let text = "---\nname: notes\ndescription: Notes: kept.\n---\n";

  assert_eq!(agency_server::skills::shown_description(text).as_deref(), Some("Notes: kept."));
  assert!(agency_server::skills::front_matter(text).is_err());
}
