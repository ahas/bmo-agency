//! The Claude accounts a person owns (docs/api.md, 「Who a caller acts for」; docs/supply.md, 「What a person
//! brings」, 「Who owns a login」), through the agency's own client: a member's call reads and changes
//! their own accounts alone, pins what it adds to them and is refused the platform's order and choice; the
//! administrator's and the deployment's calls read every account and each person's roads; no account is lent, so
//! another person's runs carry their own logins alone; and a person's sign-in waits for their node's link.

use std::sync::Arc;

use agency_server::control::claude_accounts::{Judging, carried_for_user};
use agency_server::control::{Front, router};
use agency_server::relations::{Relation, Subject, Tuple};
use bmo_agency_client::{AgencyClient, ClientFailure, FallbackChange, GetFallbackQuery, ListAccountsQuery};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::ground_on;
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

pub(super) const TOKEN: &str = "secret";

// The front on a port of its own, over the ground given.
pub(super) async fn front(ground: agency_server::places::Ground) -> u16 {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), Arc::new(ground)).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  port
}

// The agency's client sending the console's headers naming a person, or none for the deployment's own call.
pub(super) fn client(port: u16, person: Option<(&str, &str)>) -> AgencyClient {
  let mut headers = reqwest::header::HeaderMap::new();

  if let Some((key, role)) = person {
    headers.insert("Owner-Key", key.parse().unwrap());
    headers.insert("Owner-Role", role.parse().unwrap());
  }

  AgencyClient::new(&format!("http://127.0.0.1:{port}"), TOKEN)
    .unwrap()
    .with_http(reqwest::Client::builder().default_headers(headers).build().unwrap())
}

// The code a refusal came with, and its status.
pub(super) fn refused<T: std::fmt::Debug>(answer: Result<T, ClientFailure>) -> (u16, String) {
  match answer {
    Err(ClientFailure::Answered {
      status,
      answer: Some(answer),
    }) => (status, answer.code),
    other => panic!("a refusal was due: {other:?}"),
  }
}

fn change(body: Value) -> FallbackChange {
  serde_json::from_value(body).unwrap()
}

// An account `main` no one owns, as a fresh deployment seeds it, the platform administrator's own `owner`, and two
// people's, `seven` and `eight`; user 1 a platform administrator in the relations stand-in named in the data root, and person 8 holding a
// key for DeepSeek's road beside their login.
async fn accounts_of_four(scratch: &Scratch, home: &std::path::Path) -> Stub {
  let login = home.join("login");

  std::fs::create_dir_all(&login).unwrap();
  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account")
         VALUES ('main', 'main', 1, 1, 'directory', $1, 0, NULL),
                ('owner', 'owner', 2, 1, 'directory', $1, 0, 1),
                ('seven', 'seven', 3, 1, 'directory', $1, 0, 7),
                ('eight', 'eight', 4, 1, 'directory', $1, 0, 8)"#,
      vec![login.to_string_lossy().into_owned().into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "personal_supply" ("owner_account", "road", "secret", "place", "added_at")
         VALUES (8, 'deepseek', 'ds', 1, 0)"#,
      vec![],
    )
    .await;

  let stub = Stub::on(scratch.db(), &home.join("data")).await;

  stub.admin(1);
  stub
}

fn ids(accounts: &[bmo_agency_client::FallbackAccount]) -> Vec<&str> {
  accounts.iter().map(|account| account.id.as_str()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_reads_their_own_accounts_and_the_platform_reads_its_own_and_each_person_s_roads() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  accounts_of_four(&scratch, home.path()).await;

  let port = front(ground_on(scratch.db().clone(), home.path())).await;
  let member = client(port, Some(("7", "member")));
  // The administrator is account 1, whom the relations answer `admin` on the platform, whatever role the console
  // names.
  let administrator = client(port, Some(("1", "member")));
  let deployment = client(port, None);

  let own = member.get_fallback(&GetFallbackQuery::default()).await.unwrap();

  assert_eq!(ids(&own.accounts), ["seven"]);
  assert_eq!(own.accounts[0].user_id, Some(7));
  assert_eq!((own.active, own.personal_supply), (None, None));

  // A member's key claiming the administrator's role reads their own still: the role widens nothing.
  let claimed = client(port, Some(("7", "administrator")))
    .get_fallback(&GetFallbackQuery::default())
    .await
    .unwrap();

  assert_eq!(ids(&claimed.accounts), ["seven"]);
  assert_eq!(claimed.personal_supply, None);

  // The administrator reads every account, as the relations give a platform administrator every object.
  let platform = administrator.get_fallback(&GetFallbackQuery::default()).await.unwrap();
  let people: Vec<(i64, Vec<String>)> = platform
    .personal_supply
    .unwrap()
    .into_iter()
    .map(|person| (person.user, person.roads))
    .collect();

  assert_eq!(ids(&platform.accounts), ["main", "owner", "seven", "eight"]);
  assert_eq!(
    people,
    [
      (1, vec!["claude-code".to_owned()]),
      (7, vec!["claude-code".to_owned()]),
      (8, vec!["claude-code".to_owned(), "deepseek".to_owned()])
    ]
  );

  // The accounts list answers the same: the person's own, and to the deployment's own call every account, with each
  // person's roads.
  let listed = |page: &bmo_agency_client::AccountPage| -> Vec<String> {
    page.items.iter().map(|account| account.id.clone()).collect()
  };
  let own = member.list_accounts(&ListAccountsQuery::default()).await.unwrap();
  let platform = deployment.list_accounts(&ListAccountsQuery::default()).await.unwrap();

  assert_eq!((listed(&own), own.personal_supply), (vec!["seven".to_owned()], None));
  assert_eq!(listed(&platform), ["main", "owner", "seven", "eight"]);
  assert_eq!(platform.personal_supply.map(|people| people.len()), Some(3));
}

// A read of one's own accounts alone (`owned=true`) is the relations' `owner` and nothing else: the administrator
// reads their own login and not the platform's or another person's, a member of a unit reads their own and the
// unit's, and the deployment's own call, which names no person, owns none.
#[tokio::test(flavor = "multi_thread")]
async fn a_read_of_one_s_own_accounts_holds_only_what_the_relations_say_they_own() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let stub = accounts_of_four(&scratch, home.path()).await;

  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_unit")
         VALUES ('team', 'team', 5, 1, 'directory', '/nowhere', 0, 40)"#,
      vec![],
    )
    .await;
  stub.grant(Tuple::new(Subject::User(8), Relation::Member, "unit:40"));

  let port = front(ground_on(scratch.db().clone(), home.path())).await;
  let owned_fallback = GetFallbackQuery { owned: Some(true) };
  let owned_list = ListAccountsQuery {
    owned: Some(true),
    ..ListAccountsQuery::default()
  };
  let listed = |page: &bmo_agency_client::AccountPage| -> Vec<String> {
    page.items.iter().map(|account| account.id.clone()).collect()
  };

  let administrator = client(port, Some(("1", "member")));
  let own = administrator.get_fallback(&owned_fallback).await.unwrap();

  assert_eq!(ids(&own.accounts), ["owner"]);
  assert_eq!((own.active, own.personal_supply), (None, None));
  assert_eq!(listed(&administrator.list_accounts(&owned_list).await.unwrap()), ["owner"]);

  let member = client(port, Some(("8", "member")));

  assert_eq!(ids(&member.get_fallback(&owned_fallback).await.unwrap().accounts), ["eight", "team"]);
  assert_eq!(listed(&member.list_accounts(&owned_list).await.unwrap()), ["eight", "team"]);

  let deployment = client(port, None);
  let none = deployment.list_accounts(&owned_list).await.unwrap();

  assert!(deployment.get_fallback(&owned_fallback).await.unwrap().accounts.is_empty());
  assert_eq!((listed(&none), none.personal_supply), (Vec::<String>::new(), None));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_changes_their_own_accounts_alone_and_no_account_is_lent() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  accounts_of_four(&scratch, home.path()).await;

  let key = home.path().join("data/env/users/7/anthropic");

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "sk-ant-api-test\n").unwrap();

  let port = front(ground_on(scratch.db().clone(), home.path())).await;
  let member = client(port, Some(("7", "member")));
  let deployment = client(port, None);
  let login = home.path().join("login").to_string_lossy().into_owned();

  // An account a member adds is pinned to them, its secret named in their own space.
  let added = member
    .change_fallback(&change(json!({
      "action": "add-account", "name": "keyed", "kind": "api-key", "path": login, "keyFile": "anthropic"
    })))
    .await
    .unwrap();
  let keyed = added.accounts.iter().find(|account| account.name == "keyed").unwrap();

  assert_eq!(ids(&added.accounts), ["seven", keyed.id.as_str()]);
  assert_eq!((keyed.user_id, keyed.credential_kind.as_str()), (Some(7), "api-key"));
  assert_eq!(keyed.key_file.as_deref(), key.to_str());

  // The administrator's secret stands in their own space, as every person's does (docs/tools.md, 「Whose secret
  // space」).
  let own_key = home.path().join("data/env/users/1/anthropic");

  std::fs::create_dir_all(own_key.parent().unwrap()).unwrap();
  std::fs::write(&own_key, "sk-ant-api-test\n").unwrap();
  let administrator = client(port, Some(("1", "member")));
  let added = administrator
    .change_fallback(&change(json!({
      "action": "add-account", "name": "platform-keyed", "kind": "api-key", "path": login, "keyFile": "anthropic"
    })))
    .await
    .unwrap();
  let platform_keyed = added.accounts.iter().find(|account| account.name == "platform-keyed").unwrap();

  assert_eq!(
    platform_keyed.key_file.as_deref(),
    own_key.to_str(),
    "an administrator's secret is named in their own space"
  );

  // Another's account stands nowhere for them, and the platform's order and choice are not theirs.
  for asked in [
    json!({ "action": "update-account", "account": "eight", "name": "taken" }),
    json!({ "action": "set-account-enabled", "account": "main", "enabled": false }),
    json!({ "action": "remove-account", "account": "eight" }),
  ] {
    assert_eq!(
      refused(member.change_fallback(&change(asked)).await),
      (404, "unknown-account".to_owned())
    );
  }

  // No account is lent: a change naming a lending is passed over, and another person's runs carry their own logins
  // alone.
  deployment
    .change_fallback(&change(json!({ "action": "update-account", "account": "owner", "lendable": true })))
    .await
    .unwrap();

  let carried: Vec<String> =
    carried_for_user(Judging::of(&ground_on(scratch.db().clone(), home.path())), Some(8))
      .await
      .unwrap()
      .into_iter()
      .map(|account| account.id)
      .collect();

  assert_eq!(carried, ["eight"]);
}

// An API key a person adds by its secret alone is named after the secret and given a home of its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_adds_an_api_key_by_its_secret_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  accounts_of_four(&scratch, home.path()).await;

  let key = home.path().join("data/env/users/7/anthropic");

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "sk-ant-api-test\n").unwrap();

  let port = front(ground_on(scratch.db().clone(), home.path())).await;
  let member = client(port, Some(("7", "member")));
  let asked = json!({ "action": "add-account", "kind": "api-key", "keyFile": "anthropic" });

  member.change_fallback(&change(asked.clone())).await.unwrap();

  // The name taken, the next one is numbered, in a home apart.
  let added = member.change_fallback(&change(asked)).await.unwrap();
  let keyed: Vec<_> = added
    .accounts
    .iter()
    .filter(|account| account.credential_kind == "api-key")
    .map(|account| (account.name.as_str(), account.user_id, account.credential_path.as_str()))
    .collect();
  let homed = |name: &str| home.path().join("data/personal-homes").join(name).display().to_string();

  let (first, second) = (homed("u7-anthropic"), homed("u7-anthropic-2"));

  assert_eq!(
    keyed,
    [("anthropic", Some(7), first.as_str()), ("anthropic-2", Some(7), second.as_str())]
  );
}

// An account filed under a unit is changed by a platform administrator and stands nowhere for the unit's members.
#[tokio::test(flavor = "multi_thread")]
async fn the_administrator_changes_a_unit_s_account_and_its_member_does_not() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let stub = accounts_of_four(&scratch, home.path()).await;

  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_unit")
         VALUES ('team', 'team', 5, 1, 'directory', $1, 0, 40)"#,
      vec![home.path().join("login").to_string_lossy().into_owned().into()],
    )
    .await;
  stub.grant(Tuple::new(Subject::User(8), Relation::Member, "unit:40"));

  let port = front(ground_on(scratch.db().clone(), home.path())).await;
  let rename = json!({ "action": "update-account", "account": "team", "name": "shared" });

  assert_eq!(
    refused(client(port, Some(("8", "member"))).change_fallback(&change(rename.clone())).await),
    (404, "unknown-account".to_owned())
  );

  let administrator = client(port, Some(("1", "member")));
  let team = |view: bmo_agency_client::Fallback| {
    let team = view.accounts.into_iter().find(|account| account.id == "team").unwrap();

    (team.name, team.unit_id)
  };

  let renamed = administrator.change_fallback(&change(rename)).await.unwrap();

  assert_eq!(team(renamed), ("shared".to_owned(), Some(40)));

  // A null is set on the body itself: read from JSON, the client drops it.
  let mut back = change(json!({ "action": "update-account", "account": "team" }));

  back.unit_id = Some(None);

  let given_back = administrator.change_fallback(&back).await.unwrap();

  assert_eq!(team(given_back), ("shared".to_owned(), None));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_s_sign_in_says_each_refusal_and_signs_their_own_login_in_again_on_their_node() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  accounts_of_four(&scratch, home.path()).await;

  let port = front(ground_on(scratch.db().clone(), home.path())).await;
  let started = |body: Value| {
    reqwest::Client::new()
      .post(format!("http://127.0.0.1:{port}/claude-logins"))
      .bearer_auth(TOKEN)
      .header("Owner-Key", "7")
      .header("Owner-Role", "member")
      .json(&body)
      .send()
  };
  let refusal = |answer: reqwest::Response| async move {
    let status = answer.status().as_u16();
    let body: Value = answer.json().await.unwrap();

    (status, body["code"].as_str().unwrap_or_default().to_owned())
  };

  // A person names a login to sign in again or a new one's name, not both, and only their own login.
  assert_eq!(
    refusal(started(json!({ "account": "seven", "name": "mine" })).await.unwrap()).await,
    (400, "account-or-name".to_owned())
  );
  assert_eq!(
    refusal(started(json!({ "account": "eight" })).await.unwrap()).await,
    (404, "unknown-account".to_owned())
  );
  assert_eq!(
    refusal(started(json!({ "account": "main" })).await.unwrap()).await,
    (404, "unknown-account".to_owned())
  );

  // A name one of their own accounts holds is refused under its field; a name the platform's account holds, which
  // the person never sees, refuses nothing, and the start goes on to its node.
  let taken = started(json!({ "name": "seven" })).await.unwrap();
  assert_eq!(taken.status().as_u16(), 409);
  let taken: Value = taken.json().await.unwrap();
  assert_eq!((taken["code"].as_str(), taken["field"].as_str()), (Some("name-taken"), Some("name")));
  assert_eq!(
    refusal(started(json!({ "name": "main" })).await.unwrap()).await,
    (409, "node-not-ready".to_owned())
  );

  // A person just invited: their isolation node has no workplace yet, then one its setup left something missing on.
  // No link stands on either, and both are said as a node being set up, never as one that is not attached, whether
  // they name the login or agency names it.
  let fresh = [json!({ "name": "mine" }), json!({}), json!({ "account": "seven" })];

  for start in &fresh {
    assert_eq!(refusal(started(start.clone()).await.unwrap()).await, (409, "node-not-ready".to_owned()));
  }

  scratch
    .run(
      r#"INSERT INTO "node_workplaces" ("node", "root", "home", "state", "created_at", "updated_at")
         VALUES ('account-7', '~/node-root', '/home/tester', 'missing', 0, 0)"#,
      vec![],
    )
    .await;
  assert_eq!(refusal(started(json!({})).await.unwrap()).await, (409, "node-not-ready".to_owned()));

  // Ready, with its link not heard now, it is one that is not attached.
  scratch
    .run(r#"UPDATE "node_workplaces" SET "state" = 'ready' WHERE "node" = 'account-7'"#, vec![])
    .await;

  for start in &fresh {
    assert_eq!(
      refusal(started(start.clone()).await.unwrap()).await,
      (409, "node-not-attached".to_owned())
    );
  }

  let node_dir = home.path().join("data/nodes/account-7");

  std::fs::create_dir_all(&node_dir).unwrap();
  std::fs::write(
    node_dir.join("link-state.json"),
    json!({ "state": "connected", "heard": agency_server::now_ms(), "pid": std::process::id() })
      .to_string(),
  )
  .unwrap();

  // Its link heard, a login of theirs that stands elsewhere is not signed in again there.
  assert_eq!(
    refusal(started(json!({ "account": "seven" })).await.unwrap()).await,
    (409, "login-elsewhere".to_owned())
  );
  scratch
    .run(r#"UPDATE "claude_accounts" SET "node" = 'n9' WHERE "id" = 'seven'"#, vec![])
    .await;
  assert_eq!(
    refusal(started(json!({ "account": "seven" })).await.unwrap()).await,
    (409, "login-elsewhere".to_owned())
  );

  // One standing on their node now, whose workplace holds no Claude Code of its own, hears so and the node's
  // setup is started to lay it, so a start a few minutes later finds it.
  scratch
    .run(r#"UPDATE "claude_accounts" SET "node" = 'account-7' WHERE "id" = 'seven'"#, vec![])
    .await;
  assert_eq!(
    refusal(started(json!({ "account": "seven" })).await.unwrap()).await,
    (409, "no-cli".to_owned())
  );

  // That Claude Code laid, the sign-in goes past every refusal to the node's herdr, which no test stands.
  std::fs::write(
    node_dir.join("setup.json"),
    json!({ "claude": "~/.bmo/workplace/bin/bmo-claude" }).to_string(),
  )
  .unwrap();
  assert_eq!(started(json!({ "account": "seven" })).await.unwrap().status().as_u16(), 502);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_s_sign_in_says_each_refusal_by_its_own_code() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  accounts_of_four(&scratch, home.path()).await;

  let port = front(ground_on(scratch.db().clone(), home.path())).await;
  let started = |body: Value| {
    reqwest::Client::new()
      .post(format!("http://127.0.0.1:{port}/claude-logins"))
      .bearer_auth(TOKEN)
      .json(&body)
      .send()
  };
  let refusal = |answer: reqwest::Response| async move {
    let status = answer.status().as_u16();
    let body: Value = answer.json().await.unwrap();

    (status, body["code"].as_str().unwrap_or_default().to_owned())
  };

  assert_eq!(
    refusal(started(json!({ "account": "main", "name": "mine" })).await.unwrap()).await,
    (400, "account-or-name".to_owned())
  );
  assert_eq!(
    refusal(started(json!({ "account": "nine" })).await.unwrap()).await,
    (404, "unknown-account".to_owned())
  );
  // The platform's login is named among the platform's own accounts, and a name a person holds refuses nothing:
  // the start goes on to the sign-in program, which the test's ground does not hold on its PATH.
  assert_eq!(
    refusal(started(json!({ "name": "main" })).await.unwrap()).await,
    (409, "name-taken".to_owned())
  );

  let unheld = started(json!({ "name": "owner" })).await.unwrap();
  let status = unheld.status().as_u16();
  let body: Value = unheld.json().await.unwrap();

  assert_eq!(status, 400, "{body}");
  assert!(body["error"].as_str().unwrap_or_default().contains("on the PATH"), "{body}");
}
