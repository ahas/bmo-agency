//! A person's own roles and their changes over the platform's, asked of the front (docs/api.md, 「own-roles」): the
//! reading, a role of their own made with its agent, what they lay over a role and take back, and each refusal.

use std::collections::BTreeMap;
use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::organisation::declared;
use agency_server::role_agents;
use bmo_agency_client::{OwnMadeRole, OwnRoleList, OwnRoleShown};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use super::own_agent_add::template;
use crate::support::grounds::ground_with;
use crate::support::relations::Stub;
use crate::support::rows;
use crate::support::scratch::Scratch;

const TOKEN: &str = "secret";

// The account service standing in: every person under unit 4; person 9 may change no role of their own.
fn chain_routes() -> axum::Router {
  axum::Router::new().route(
    "/chain/kinds/{key}/resolve",
    axum::routing::get(
      |axum::extract::Path(key): axum::extract::Path<String>,
       axum::extract::RawQuery(asked): axum::extract::RawQuery| async move {
        axum::Json(match key.as_str() {
          "supply.organisation" => json!({ "layers": [], "path": ["platform", "unit:4", "person:7"] }),
          "agency.own-roles" if asked.unwrap_or_default().contains('9') => {
            json!({ "value": false, "from": "unit:4", "layers": [{ "link": "unit:4", "value": false }] })
          }
          _ => json!({ "layers": [] }),
        })
      },
    ),
  )
}

struct Stood {
  scratch: Scratch,
  port: u16,
  _home: tempfile::TempDir,
}

impl Stood {
  async fn new() -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    // The role agents' routes judge the person's relation to the row first, which the stand-in answers beside it.
    let account = Stub::serving(scratch.db(), "chain", chain_routes()).await;
    let vars = account.variables().into_iter().collect::<BTreeMap<_, _>>();
    let ground = ground_with(scratch.db().clone(), home.path(), &vars);

    for name in ["making", "worker"] {
      scratch
        .run(
          r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at",
               "updated_at", "line", "provider_order", "fold_ratio", "prompt", "description")
             VALUES ($1, $1, '["web.read"]', 0, 0, 1, 1, 'worker', '[]', 0.5, 'Make.', 'Makes.')"#,
          vec![name.into()],
        )
        .await;
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = router(Arc::new(Front::new(TOKEN.to_owned(), Arc::new(ground)).unwrap()));

    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    Self {
      scratch,
      port,
      _home: home,
    }
  }

  // A call of the person named, or of the deployment itself where none is.
  async fn ask(&self, person: Option<i64>, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let mut request = reqwest::Client::new()
      .request(method.parse().unwrap(), format!("http://127.0.0.1:{}{path}", self.port))
      .bearer_auth(TOKEN);

    if let Some(person) = person {
      request = request.header("Owner-Key", person.to_string()).header("Owner-Role", "member");
    }

    if let Some(body) = body {
      request = request.json(&body);
    }

    let answer = request.send().await.unwrap();

    (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
  }

  async fn refused(&self, person: i64, method: &str, path: &str, body: Value) -> (u16, String) {
    let (status, answer) = self.ask(Some(person), method, path, Some(body)).await;

    (status, answer["code"].as_str().unwrap_or_default().to_owned())
  }

  // The role of this name as a person's reading lists it, among the platform's or their own.
  async fn listed(&self, person: i64, list: &str, name: &str) -> Option<Value> {
    let (status, read) = self.ask(Some(person), "GET", &format!("/own-roles/{person}"), None).await;

    assert_eq!(status, 200, "{read}");
    serde_json::from_value::<OwnRoleList>(read.clone()).expect("the reading holds the stated shape");
    read[list].as_array().unwrap().iter().find(|role| role["name"] == name).cloned()
  }
}

fn writer() -> Value {
  json!({ "name": "writer", "label": "Writer", "line": "worker", "bundles": ["web.read"], "prompt": "Write." })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_s_own_role_comes_with_an_agent_and_is_theirs_alone() {
  let stood = Stood::new().await;
  let (status, made) = stood.ask(Some(7), "POST", "/own-roles/7", Some(writer())).await;

  assert_eq!(status, 201, "{made}");
  serde_json::from_value::<OwnMadeRole>(made.clone()).expect("the role made holds the stated shape");
  assert_eq!((&made["name"], &made["followsAsker"]), (&json!("writer-u7"), &json!(true)), "{made}");

  let agent = role_agents::named(stood.scratch.db(), "writer-u7-u7").await.unwrap().unwrap();

  assert_eq!((agent.role.as_str(), agent.owner_account, agent.provider), ("writer-u7", Some(7), None));
  assert!(stood.listed(7, "own", "writer-u7").await.is_some());
  assert!(
    stood.listed(8, "own", "writer-u7").await.is_none(),
    "another person's role is not theirs"
  );

  // The same name is another role for another person, and taken for its owner.
  let (status, other) = stood.ask(Some(8), "POST", "/own-roles/8", Some(writer())).await;

  assert_eq!((status, &other["name"]), (201, &json!("writer-u8")), "{other}");
  assert_eq!(stood.refused(7, "POST", "/own-roles/7", writer()).await.0, 422);

  for field in ["providerPrompts", "declaredBy", "promptFollowsRelease"] {
    let mut body = writer();

    body["name"] = json!("other");
    body[field] = json!(null);
    assert_eq!(stood.refused(7, "POST", "/own-roles/7", body).await.0, 422, "{field}");
  }

  assert_eq!(
    stood.refused(9, "POST", "/own-roles/9", writer()).await,
    (403, "own-roles-withheld".to_owned())
  );

  let (status, changed) = stood
    .ask(Some(7), "PATCH", "/own-roles/7/writer-u7", Some(json!({ "label": "Author" })))
    .await;

  assert_eq!(
    (status, &changed["label"], &changed["prompt"]),
    (200, &json!("Author"), &json!("Write."))
  );
  assert_eq!(stood.ask(Some(8), "PATCH", "/own-roles/8/writer-u7", Some(json!({}))).await.0, 404);
  assert_eq!(stood.ask(Some(8), "DELETE", "/own-roles/8/writer-u7", None).await.0, 404);

  // A run of it that waits keeps it.
  stood
    .scratch
    .run(
      r#"INSERT INTO "role_slot_requests" ("token", "request_key", "owner", "source", "role", "provider", "model",
           "effort", "capacity", "state", "enqueued_at", "account")
         VALUES ('t', 't', 'someone', 'job', 'writer-u7', '', '', '', 1, 'waiting', 1, '7')"#,
      vec![],
    )
    .await;
  assert_eq!(stood.ask(Some(7), "DELETE", "/own-roles/7/writer-u7", None).await.0, 409);
  stood.scratch.run(r#"DELETE FROM "role_slot_requests""#, vec![]).await;
  assert_eq!(stood.ask(Some(7), "DELETE", "/own-roles/7/writer-u7", None).await.0, 204);
  assert!(role_agents::named(stood.scratch.db(), "writer-u7-u7").await.unwrap().is_none());
  assert!(stood.listed(7, "own", "writer-u7").await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_holds_no_more_roles_than_the_policy_says() {
  let stood = Stood::new().await;

  for number in 0..policy::organisation::ORGANISATION.own_roles.most_roles {
    stood
      .scratch
      .run(
        r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at",
             "updated_at", "line", "provider_order", "fold_ratio", "owner_account")
           VALUES ($1, $1, '[]', 0, 0, 1, 1, 'worker', '[]', 0.5, 7)"#,
        vec![format!("r{number}-u7").into()],
      )
      .await;
  }

  assert_eq!(
    stood.refused(7, "POST", "/own-roles/7", writer()).await,
    (409, "too-many-roles".to_owned())
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_person_lays_over_a_role_is_theirs_until_they_take_it_back() {
  let stood = Stood::new().await;
  let patch = |body: Value| stood.ask(Some(7), "PATCH", "/own-roles/7/making", Some(body));
  let (status, laid) = patch(json!({ "prompt": "Mine.", "description": "Mine too." })).await;

  assert_eq!(status, 200, "{laid}");
  assert!(
    matches!(serde_json::from_value(laid.clone()), Ok(OwnRoleShown::Platform(_))),
    "the change answers the stated shape: {laid}"
  );
  assert_eq!(
    (&laid["prompt"], &laid["layer"]["prompt"]),
    (&json!("Make."), &json!("Mine.")),
    "{laid}"
  );
  assert_eq!(laid["layer"]["bundles"], Value::Null, "{laid}");
  assert_eq!(stood.listed(8, "roles", "making").await.unwrap()["layer"], Value::Null);

  // A field given null follows the role again, one left out stands.
  let (_, back) = patch(json!({ "prompt": null })).await;

  assert_eq!(
    (&back["layer"]["prompt"], &back["layer"]["description"]),
    (&Value::Null, &json!("Mine too."))
  );

  let (_, off) = patch(json!({ "off": true })).await;

  assert_eq!((&off["off"], &off["offFrom"]), (&json!(true), &json!("person:7")), "{off}");

  let (status, own) = stood.ask(Some(7), "GET", "/own-agents/7", None).await;

  assert_eq!(status, 200, "{own}");

  let making = own["roles"].as_array().unwrap().iter().find(|role| role["role"] == "making").unwrap();

  assert_eq!(
    (&making["off"], &making["description"]),
    (&json!(true), &json!("Mine too.")),
    "{making}"
  );
  assert_eq!(
    stood.refused(7, "POST", "/own-agents/7", json!({ "role": "making" })).await,
    (403, "role-off".to_owned())
  );
  assert_eq!(
    stood.refused(7, "POST", "/role-agents", json!({ "role": "making" })).await,
    (403, "role-off".to_owned())
  );

  assert_eq!(stood.ask(Some(7), "DELETE", "/own-roles/7/making", None).await.0, 204);

  let restored = stood.listed(7, "roles", "making").await.unwrap();

  assert_eq!((&restored["off"], &restored["layer"]), (&json!(false), &Value::Null), "{restored}");

  assert_eq!(patch(json!({ "line": "worker" })).await.0, 422);
  assert_eq!(
    stood.refused(7, "PATCH", "/own-roles/7/worker", json!({ "off": true })).await,
    (409, "role-needed".to_owned())
  );
  assert_eq!(stood.listed(7, "roles", "worker").await.unwrap()["needed"], json!(true));
  assert_eq!(
    stood.refused(9, "PATCH", "/own-roles/9/making", json!({ "off": true })).await,
    (403, "own-roles-withheld".to_owned())
  );
}

// A seat the organisation supplies stays supplied while its person has the role switched off, so redoing the
// declarations withdraws nothing; a declaration's fixed group and a lock keep the person from changing the role.
#[tokio::test(flavor = "multi_thread")]
async fn a_declaration_s_hold_keeps_a_person_from_changing_the_role() {
  let stood = Stood::new().await;
  let mut declaration = role_agents::RoleAgent {
    name: "making-declared".to_owned(),
    ..template()
  };

  declaration.set_fixed(&[role_agents::Group::Instructions]);
  role_agents::write(stood.scratch.db(), &declaration).await.unwrap();

  assert_eq!(
    stood.refused(7, "PATCH", "/own-roles/7/making", json!({ "prompt": "Mine." })).await,
    (403, "declared-fixed".to_owned())
  );
  assert_eq!(
    stood.listed(7, "roles", "making").await.unwrap()["fixed"],
    json!([role_agents::Group::Instructions.word()])
  );
  assert_eq!(
    stood
      .ask(Some(7), "PATCH", "/own-roles/7/making", Some(json!({ "bundles": [] })))
      .await
      .0,
    200
  );

  // An agent the person added of the role is held as the role is, on both routes and as it is added.
  let (status, added) =
    stood.ask(Some(7), "POST", "/own-agents/7", Some(json!({ "role": "making" }))).await;

  assert_eq!(status, 201, "{added}");
  assert_eq!(added["fixed"], json!(["instructions"]), "{added}");

  let name = added["name"].as_str().unwrap();

  for (method, path, body) in [
    ("PATCH", format!("/own-agents/7/{name}"), json!({ "prompt": "Mine." })),
    (
      "PATCH",
      format!("/role-agents/{name}"),
      json!({ "providerPrompts": { "codex": "Mine." } }),
    ),
    ("POST", "/role-agents".to_owned(), json!({ "role": "making", "prompt": "Mine." })),
  ] {
    assert_eq!(
      stood.refused(7, method, &path, body).await,
      (403, "declared-fixed".to_owned()),
      "{method} {path}"
    );
  }

  declaration.locked = true;
  role_agents::write(stood.scratch.db(), &declaration).await.unwrap();

  assert_eq!(
    stood.refused(7, "PATCH", "/own-roles/7/making", json!({ "off": true })).await,
    (403, "declaration-locked".to_owned())
  );
  assert_eq!(declared::locked_above(&[declaration], "making", &[4]), Some("platform".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_platform_s_routes_leave_a_person_s_role_to_its_owner() {
  let stood = Stood::new().await;

  rows::supervisor(stood.scratch.db(), "seven-bmo", &[("owner_account", 7i64.into())]).await;
  assert_eq!(stood.ask(Some(7), "POST", "/own-roles/7", Some(writer())).await.0, 201);

  let (_, listing) = stood.ask(None, "GET", "/roles", None).await;

  assert!(
    listing["roles"].as_array().unwrap().iter().all(|role| role["name"] != "writer-u7"),
    "{listing}"
  );
  assert_eq!(stood.ask(None, "GET", "/roles/writer-u7", None).await.0, 200);
  assert_eq!(stood.ask(Some(7), "GET", "/roles/writer-u7", None).await.0, 200);
  assert_eq!(stood.ask(Some(8), "GET", "/roles/writer-u7", None).await.0, 404);
  assert_eq!(stood.ask(None, "PATCH", "/roles/writer-u7", Some(json!({ "label": "X" }))).await.0, 404);
  assert_eq!(stood.ask(None, "DELETE", "/roles/writer-u7", None).await.0, 404);
  assert_eq!(stood.ask(None, "POST", "/roles/writer-u7/move", Some(json!({ "to": 0 }))).await.0, 404);

  let named = json!({ "name": "making-u3", "label": "X", "bundles": [], "line": "worker" });

  assert_eq!(stood.ask(None, "POST", "/roles", Some(named)).await.0, 422);

  for (person, path, body) in [
    (Some(8), "/role-agents", json!({ "role": "writer-u7" })),
    (None, "/role-agents", json!({ "role": "writer-u7" })),
    (None, "/declarations", json!({ "role": "writer-u7" })),
  ] {
    let (status, refused) = stood.ask(person, "POST", path, Some(body)).await;

    assert_eq!((status, refused["code"].as_str()), (422, Some("unknown-role")), "{path}: {refused}");
  }
}
