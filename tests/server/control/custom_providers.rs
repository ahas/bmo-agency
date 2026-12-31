//! Providers in one form (docs/providers.md): a custom provider added, changed and removed through `/providers`, its
//! addresses laid on the models it lists, its headers kept as its own, and what the form refuses — a built-in
//! provider's removal and reshaping, a name or a label another provider holds, headers that are no headers, and a
//! field the form does not hold.

use std::path::Path;

use serde_json::{Value, json};

use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";

async fn ask(port: u16, method: reqwest::Method, path: &str, body: Option<Value>) -> (u16, Value) {
  let request = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(TOKEN);
  let request = match body {
    Some(body) => request.json(&body),
    None => request,
  };
  let answer = request.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

// A registration of the registry, with its own address where one is named.
async fn registered(scratch: &Scratch, name: &str, card_service: Option<&str>, own: Option<&str>) {
  let service = card_service.map_or("NULL".to_owned(), |service| format!("'{service}'"));

  scratch
    .run(
      &format!(
        r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens", "thinking",
             "walked", "added_at", "keeps_research", "card_service")
           VALUES ('{name}', '{name}', 'served-{name}', 100000, 4000, 1, 0, 1, 0, {service})"#
      ),
      vec![],
    )
    .await;

  if let Some(url) = own {
    scratch
      .run(
        &format!(
          r#"INSERT INTO "registered_model_addresses" ("registration", "node", "position", "url")
             VALUES ('{name}', 'lab', 1, '{url}')"#
        ),
        vec![],
      )
      .await;
  }
}

// Each address a model holds now: its node, its provider and its most.
async fn laid(scratch: &Scratch, model: &str) -> Vec<(String, Option<String>, Option<i64>)> {
  store::all(
    scratch.db(),
    r#"SELECT "node", "provider", "most_runs" FROM "registered_model_addresses" WHERE "registration" = $1
       ORDER BY "position", "node""#,
    vec![model.into()],
  )
  .await
  .unwrap()
  .iter()
  .map(|row| {
    (
      row.try_get::<String>("", "node").unwrap(),
      row.try_get::<Option<String>>("", "provider").unwrap(),
      row.try_get::<Option<i64>>("", "most_runs").unwrap(),
    )
  })
  .collect()
}

// The form a second provider is added by, with the fields a case changes.
fn form(changes: Value) -> Value {
  let mut body = json!({
    "name": "lab-two",
    "protocol": "openai",
    "addresses": [{ "node": "main", "url": "https://engine.test/v1/chat/completions" }],
    "models": ["plain"],
    "account": 7,
  });

  for (field, value) in changes.as_object().unwrap() {
    body[field] = value.clone();
  }

  body
}

#[tokio::test(flavor = "multi_thread")]
async fn a_custom_provider_is_added_changed_and_removed_its_addresses_laid_on_its_models() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  registered(&scratch, "dq8", None, Some("https://engine.test/v1/chat/completions")).await;
  // The model's own address holds a key file agency wrote, which the provider that takes the address in names.
  let key = data.join("env").join("registered").join("dq8-lab.key");

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "a key\n").unwrap();
  scratch
    .run(
      r#"UPDATE "registered_model_addresses" SET "key_file" = 'registered/dq8-lab.key', "key_owned" = 1
         WHERE "registration" = 'dq8'"#,
      vec![],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;

  a_provider_is_added_from_its_whole_form(&scratch, port, &key).await;

  the_list_holds_built_in_then_custom(port).await;

  a_change_names_the_fields_it_changes(&scratch, port).await;

  switched_off_it_lays_no_address(&scratch, port).await;

  its_address_is_its_own_and_goes_with_it(&scratch, port, &key).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_form_refuses_a_built_in_change_a_taken_name_and_what_it_does_not_hold() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  // The relations the account service answers, which hold no administrator.
  crate::support::relations::Stub::on(scratch.db(), &data).await;
  registered(&scratch, "plain", None, None).await;
  registered(&scratch, "carded", Some("arena"), None).await;
  scratch
    .run(
      r#"INSERT INTO "model_catalogue" ("name", "label", "file", "bytes", "sha256", "registration", "added_at")
         VALUES ('plain-file', 'Plain file', 'plain.gguf', 1, 'x', 'plain', 1)"#,
      vec![],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;

  built_in_changes_and_taken_names_are_refused(port).await;

  fields_the_form_does_not_hold_are_refused(port).await;

  removals_and_members_are_held_to_their_bounds(port).await;
}

async fn a_provider_is_added_from_its_whole_form(scratch: &Scratch, port: u16, key: &Path) {
  // A form naming no owner, from the deployment's own call that acts for no person, is refused: every provider is
  // someone's.
  let (status, refused) = ask(
    port,
    reqwest::Method::POST,
    "/providers",
    Some(json!({
      "name": "lab-one",
      "label": "Lab One",
      "protocol": "openai",
      "keyFile": "registered/dq8-lab.key",
      "addresses": [{ "node": "main", "url": "https://engine.test/v1/chat/completions", "mostRuns": 2 }],
      "models": ["dq8"],
    })),
  )
  .await;

  assert_eq!((status, refused["field"].as_str()), (400, Some("account")), "{refused}");

  // Added from its whole form, owned by the account it names: the model's own address at the provider's address is
  // taken in by it.
  let (status, added) = ask(
    port,
    reqwest::Method::POST,
    "/providers",
    Some(json!({
      "name": "lab-one",
      "label": "Lab One",
      "protocol": "openai",
      "keyFile": "registered/dq8-lab.key",
      "addresses": [{ "node": "main", "url": "https://engine.test/v1/chat/completions", "mostRuns": 2 }],
      "models": ["dq8"],
      "account": 7,
    })),
  )
  .await;

  assert_eq!(status, 201, "{added}");
  assert_eq!((added["account"].clone(), added["unit"].clone()), (json!(7), Value::Null), "{added}");
  assert!(
    agency_server::relations::owned(scratch.db())
      .await
      .unwrap()
      .iter()
      .any(|tuple| tuple.object == "agency/provider:lab-one"),
    "its owner is mirrored into the account service's relations"
  );
  assert_eq!(added["builtIn"], json!(false));
  assert_eq!(added["road"], json!("registered"));
  assert_eq!(added["keyFile"], json!("registered/dq8-lab.key"));
  assert!(key.exists(), "the key file of the address taken in stays");
  assert_eq!(
    added["addresses"],
    json!([{ "node": "main", "url": "https://engine.test/v1/chat/completions", "mostRuns": 2 }])
  );
  assert_eq!(added["models"][0]["key"], json!("dq8"));
  assert_eq!(added["models"][0]["answerTokens"], json!(4000));
  assert_eq!(added["headers"], json!({}), "a form naming no headers keeps none");
  assert_eq!(laid(scratch, "dq8").await, [("lab-one-main".into(), Some("lab-one".into()), Some(2))]);
}

async fn the_list_holds_built_in_then_custom(port: u16) {
  // The list holds the built-in providers first, each answering its place in the form, then the custom one.
  let (_, page) = ask(port, reqwest::Method::GET, "/providers", None).await;
  let items = page["items"].as_array().unwrap();
  let claude = items.iter().find(|one| one["name"] == json!("claude-code")).unwrap();

  assert_eq!(claude["builtIn"], json!(true));
  assert_eq!(claude["road"], json!("claude-code"));
  assert_eq!(claude["addresses"], Value::Null);
  assert_eq!(items.last().unwrap()["name"], json!("lab-one"), "{page}");
  assert_eq!(
    ask(port, reqwest::Method::GET, "/providers/lab-one", None).await.1["label"],
    json!("Lab One")
  );
}

async fn a_change_names_the_fields_it_changes(scratch: &Scratch, port: u16) {
  // A change names the fields it changes; a list replaces the one standing, and a model's settings are the model's.
  let (status, changed) = ask(
    port,
    reqwest::Method::PATCH,
    "/providers/lab-one",
    Some(json!({
      "label": "Lab",
      "addresses": [
        { "node": "main", "url": "https://engine.test/v1/chat/completions", "mostRuns": 1 },
        { "node": "two", "url": "https://second.test/v1/chat/completions" },
      ],
      "models": [{ "key": "dq8", "answerTokens": 8000 }],
      "headers": { "x-engine-mode": "steady" },
    })),
  )
  .await;

  assert_eq!(status, 200, "{changed}");
  assert_eq!(changed["label"], json!("Lab"));
  assert_eq!(changed["headers"], json!({ "x-engine-mode": "steady" }));
  assert_eq!(changed["models"][0]["answerTokens"], json!(8000));
  assert_eq!(
    laid(scratch, "dq8").await,
    [
      ("lab-one-main".into(), Some("lab-one".into()), Some(1)),
      ("lab-one-two".into(), Some("lab-one".into()), None)
    ]
  );
}

async fn switched_off_it_lays_no_address(scratch: &Scratch, port: u16) {
  // Switched off it lays no address; on again, it lays them back.
  assert_eq!(
    ask(port, reqwest::Method::PATCH, "/providers/lab-one", Some(json!({ "enabled": false })))
      .await
      .0,
    200
  );
  assert!(laid(scratch, "dq8").await.is_empty());
  assert_eq!(
    ask(port, reqwest::Method::PATCH, "/providers/lab-one", Some(json!({ "enabled": true })))
      .await
      .0,
    200
  );
  assert_eq!(laid(scratch, "dq8").await.len(), 2);
  // Its headers are the provider's own, so laying its addresses again keeps them.
  assert_eq!(
    ask(port, reqwest::Method::GET, "/providers/lab-one", None).await.1["headers"],
    json!({ "x-engine-mode": "steady" })
  );
}

async fn its_address_is_its_own_and_goes_with_it(scratch: &Scratch, port: u16, key: &Path) {
  // The address belongs to the provider: the model's own route leaves it alone, and the model stays while listed.
  let (status, refused) = ask(
    port,
    reqwest::Method::PUT,
    "/models/registered::dq8/addresses/lab-one-main",
    Some(json!({ "url": "https://elsewhere.test/v1/chat/completions" })),
  )
  .await;

  assert_eq!(status, 400, "{refused}");
  assert!(refused["error"].as_str().unwrap().contains("lab-one"), "{refused}");
  assert_eq!(ask(port, reqwest::Method::DELETE, "/models/registered::dq8", None).await.0, 400);

  // Removed, it takes its addresses with it.
  assert_eq!(ask(port, reqwest::Method::DELETE, "/providers/lab-one", None).await.0, 204);
  assert!(laid(scratch, "dq8").await.is_empty());
  assert!(key.exists(), "a provider removes no key file");
  assert_eq!(ask(port, reqwest::Method::DELETE, "/providers/lab-one", None).await.0, 404);
}

async fn built_in_changes_and_taken_names_are_refused(port: u16) {
  // A built-in provider is switched, never removed or reshaped.
  let (status, built_in) = ask(port, reqwest::Method::DELETE, "/providers/claude-code", None).await;

  assert_eq!((status, built_in["code"].clone()), (409, json!("built-in")), "{built_in}");
  assert_eq!(
    ask(port, reqwest::Method::PATCH, "/providers/openrouter", Some(json!({ "label": "Mine" })))
      .await
      .0,
    409
  );
  assert_eq!(
    ask(
      port,
      reqwest::Method::PATCH,
      "/providers/openrouter",
      Some(json!({ "headers": { "x-engine-mode": "steady" } }))
    )
    .await
    .0,
    409
  );

  // A name or a label another provider holds.
  let (status, taken) =
    ask(port, reqwest::Method::POST, "/providers", Some(form(json!({ "name": "deepseek" })))).await;

  assert_eq!((status, taken["code"].clone()), (409, json!("provider-name-taken")), "{taken}");
}

async fn fields_the_form_does_not_hold_are_refused(port: u16) {
  // Each field the form does not hold is refused naming it.
  for (changes, field) in [
    (json!({ "label": "claude code" }), "label"),
    (json!({ "protocol": "grpc" }), "protocol"),
    (json!({ "protocol": "anthropic" }), "url"),
    (
      json!({ "addresses": [
        { "node": "main", "url": "https://a.test/v1/chat/completions" },
        { "node": "main", "url": "https://b.test/v1/chat/completions" },
      ] }),
      "addresses",
    ),
    (
      json!({ "addresses": [{ "node": "main", "url": "https://a.test/v1/chat/completions", "mostRuns": 0 }] }),
      "mostRuns",
    ),
    (json!({ "models": ["nobody"] }), "models"),
    (json!({ "models": ["carded"] }), "models"),
    (json!({ "keyFile": "../bot.env" }), "keyFile"),
    (json!({ "headers": { "x engine": "steady" } }), "headers"),
    (json!({ "headers": { "x-engine-mode": "one\ntwo" } }), "headers"),
    (json!({ "headers": { "x-engine-mode": 1 } }), "headers"),
    (json!({ "headers": ["x-engine-mode"] }), "headers"),
  ] {
    let (status, refused) =
      ask(port, reqwest::Method::POST, "/providers", Some(form(changes.clone()))).await;

    assert_eq!((status, refused["field"].clone()), (400, json!(field)), "{changes}: {refused}");
  }

  assert_eq!(
    ask(
      port,
      reqwest::Method::POST,
      "/providers",
      Some(form(json!({ "protocol": "anthropic", "addresses": [{ "node": "main", "url": "https://a.test/v1/messages" }] })))
    )
    .await
    .0,
    201
  );
}

async fn removals_and_members_are_held_to_their_bounds(port: u16) {
  // A field no provider holds, and a removal that would leave a named model with no address.
  assert_eq!(
    ask(port, reqwest::Method::PATCH, "/providers/lab-two", Some(json!({ "colour": "red" })))
      .await
      .1["field"],
    json!("colour")
  );

  let (status, bare) = ask(port, reqwest::Method::DELETE, "/providers/lab-two", None).await;

  assert_eq!(status, 400, "{bare}");
  assert!(bare["error"].as_str().unwrap().contains("plain-file"), "{bare}");

  // Two providers whose joined node labels meet on one model are refused, never a fault of the store.
  let (status, clash) = ask(
    port,
    reqwest::Method::POST,
    "/providers",
    Some(form(json!({
      "name": "lab",
      "addresses": [{ "node": "two-main", "url": "https://c.test/v1/chat/completions" }],
    }))),
  )
  .await;

  assert_eq!((status, clash["field"].clone()), (400, json!("addresses")), "{clash}");

  // Switched off it lays nothing, so its removal leaves no model barer than it stands.
  assert_eq!(
    ask(port, reqwest::Method::PATCH, "/providers/lab-two", Some(json!({ "enabled": false })))
      .await
      .0,
    200
  );
  assert_eq!(ask(port, reqwest::Method::DELETE, "/providers/lab-two", None).await.0, 204);

  // A member adds, changes and removes no provider: through its models it would write any owner's registrations.
  let member = reqwest::Client::new()
    .post(format!("http://127.0.0.1:{port}/providers"))
    .bearer_auth(TOKEN)
    .header("owner-key", "8")
    .json(&form(json!({ "name": "theirs" })))
    .send()
    .await
    .unwrap();
  let status = member.status().as_u16();
  let refused: Value = member.json().await.unwrap();

  assert_eq!((status, refused["code"].clone()), (403, json!("forbidden")), "{refused}");
}
