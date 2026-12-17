//! The base prompts an account names and the agents choose (docs/base-prompts.md, 「Saving」): a prompt
//! an account names is listed with the account, cannot be removed while it does, and an account names a
//! prompt that is kept or none. Saving the text of a base an account names asks no reset for the
//! account. A repository chooses under its checkout key alone, beside a supervisor's own choice of the
//! same name, and a save of the text reaches every checkout of the repository that chose.

use agency_server::control::claude_account_changes as changes;
use agency_server::control::claude_account_changes::{BasePromptGiven, CredentialGiven};
use agency_server::control::claude_accounts::accounts;
use serde_json::{Value, json};

use crate::support::rows::{repository, supervisor, supports};
use crate::support::scratch::Scratch;
use crate::support::standing;

async fn get(port: u16, token: &str, path: &str) -> (u16, Value) {
  let answer = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(token)
    .send()
    .await
    .unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

async fn patch(port: u16, token: &str, path: &str, body: Value) -> (u16, Value) {
  let answer = reqwest::Client::new()
    .patch(format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(token)
    .json(&body)
    .send()
    .await
    .unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

/// One chooser's change to a document, `prompt` named or null to clear the choice.
async fn choose(port: u16, token: &str, document: &str, agent: &str, prompt: Value) -> (u16, Value) {
  patch(
    port,
    token,
    &format!("/prompt-documents/{document}"),
    json!({ "action": "choose", "agent": agent, "prompt": prompt }),
  )
  .await
}

fn directory(home: &std::path::Path) -> CredentialGiven {
  CredentialGiven {
    path: Some(home.to_string_lossy().into_owned()),
    ..CredentialGiven::default()
  }
}

async fn create(port: u16, token: &str, name: &str) {
  let (status, answer) = patch(
    port,
    token,
    &format!("/prompt-documents/{name}"),
    json!({ "action": "create", "name": name, "label": "Harness based", "text": "You are {{model}}." }),
  )
  .await;

  assert_eq!(status, 200, "{answer}");
}

async fn held(port: u16, token: &str, name: &str) -> Value {
  get(port, token, &format!("/prompt-documents/{name}")).await.1
}

async fn base_of(scratch: &Scratch, id: &str) -> Option<String> {
  accounts(scratch.db())
    .await
    .unwrap()
    .into_iter()
    .find(|one| one.id == id)
    .and_then(|one| one.base_prompt)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_an_account_names_is_listed_with_it_and_cannot_be_removed() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let logins = tempfile::tempdir().unwrap();
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  create(port, token, "harness-base").await;
  changes::add_owned(
    scratch.db(),
    "deep",
    &directory(logins.path()),
    BasePromptGiven::Named("harness-base".into()),
    &agency_server::control::claude_account_changes::Owning {
      owner_account: Some(crate::support::grounds::SEED_OWNER),
      ..Default::default()
    },
  )
  .await
  .unwrap();

  // The listing reports the account beside the agents' choices.
  let (status, listing) = get(port, token, "/prompt-documents").await;
  assert_eq!(status, 200);

  let document = listing["items"]
    .as_array()
    .unwrap()
    .iter()
    .find(|item| item["name"] == "harness-base")
    .unwrap();

  assert_eq!(document["accounts"], json!([{ "id": "deep", "name": "deep" }]));
  assert_eq!(document["choosers"], json!([]));

  // An account naming it keeps it, and the refusal names the account.
  let (status, refused) =
    patch(port, token, "/prompt-documents/harness-base", json!({ "action": "remove" })).await;
  assert_eq!(status, 400);
  assert_eq!(refused["error"], "It cannot be removed while accounts name it: deep.");
  assert_eq!(held(port, token, "harness-base").await["text"], "You are {{model}}.");

  // An agent choosing it is named beside the account.
  scratch
    .run(
      r#"INSERT INTO "agent_base_prompts" ("agent", "prompt") VALUES ('w', 'harness-base')"#,
      vec![],
    )
    .await;

  let (status, refused) =
    patch(port, token, "/prompt-documents/harness-base", json!({ "action": "remove" })).await;
  assert_eq!(status, 400);
  assert_eq!(
    refused["error"],
    "It cannot be removed while agents choose it or accounts name it: agents w; accounts deep."
  );

  // With no agent choosing it, the account alone keeps it.
  scratch.run(r#"DELETE FROM "agent_base_prompts" WHERE "agent" = 'w'"#, vec![]).await;

  let (status, refused) =
    patch(port, token, "/prompt-documents/harness-base", json!({ "action": "remove" })).await;
  assert_eq!(status, 400);
  assert_eq!(refused["error"], "It cannot be removed while accounts name it: deep.");

  // Once the account names none, it goes.
  changes::update(scratch.db(), "deep", None, None, None, BasePromptGiven::None)
    .await
    .unwrap();
  assert_eq!(base_of(&scratch, "deep").await, None);

  let (status, _) =
    patch(port, token, "/prompt-documents/harness-base", json!({ "action": "remove" })).await;
  assert_eq!(status, 200);
  assert_eq!(get(port, token, "/prompt-documents/harness-base").await.0, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_names_a_kept_base_prompt_or_none() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let logins = tempfile::tempdir().unwrap();
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  // A prompt that is not kept cannot be named, and no account is written.
  let refused = changes::add_owned(
    scratch.db(),
    "deep",
    &directory(logins.path()),
    BasePromptGiven::Named("nowhere".into()),
    &agency_server::control::claude_account_changes::Owning {
      owner_account: Some(crate::support::grounds::SEED_OWNER),
      ..Default::default()
    },
  )
  .await
  .unwrap_err();

  assert_eq!(refused.error, "There is no base prompt nowhere for the account to name.");
  assert!(accounts(scratch.db()).await.unwrap().iter().all(|one| one.name != "deep"));

  create(port, token, "harness-base").await;
  changes::add_owned(
    scratch.db(),
    "deep",
    &directory(logins.path()),
    BasePromptGiven::Named(" harness-base ".into()),
    &agency_server::control::claude_account_changes::Owning {
      owner_account: Some(crate::support::grounds::SEED_OWNER),
      ..Default::default()
    },
  )
  .await
  .unwrap();
  assert_eq!(base_of(&scratch, "deep").await.as_deref(), Some("harness-base"));

  // A change to a prompt that is not kept is refused and the base the account holds stands.
  let refused =
    changes::update(scratch.db(), "deep", None, None, None, BasePromptGiven::Named("nowhere".into()))
      .await
      .unwrap_err();

  assert_eq!(refused.error, "There is no base prompt nowhere for the account to name.");
  assert_eq!(base_of(&scratch, "deep").await.as_deref(), Some("harness-base"));

  // A change that gives no base keeps the one it holds; none clears it.
  changes::update(scratch.db(), "deep", None, None, None, BasePromptGiven::Keep)
    .await
    .unwrap();
  assert_eq!(base_of(&scratch, "deep").await.as_deref(), Some("harness-base"));

  changes::update(scratch.db(), "deep", None, None, None, BasePromptGiven::None)
    .await
    .unwrap();
  assert_eq!(base_of(&scratch, "deep").await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn saving_the_text_of_a_base_an_account_names_asks_no_reset_for_the_account() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let logins = tempfile::tempdir().unwrap();
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  create(port, token, "harness-base").await;
  changes::add_owned(
    scratch.db(),
    "deep",
    &directory(logins.path()),
    BasePromptGiven::Named("harness-base".into()),
    &agency_server::control::claude_account_changes::Owning {
      owner_account: Some(crate::support::grounds::SEED_OWNER),
      ..Default::default()
    },
  )
  .await
  .unwrap();

  // A repository's checkout choosing it and keeping a session there, so a save reaches one agent.
  repository(scratch.db(), "w", &home.path().join("w").to_string_lossy(), &[]).await;
  scratch
    .run(
      r#"INSERT INTO "agent_base_prompts" ("agent", "prompt") VALUES ('w', 'harness-base')"#,
      vec![],
    )
    .await;
  agency_server::worker_session::records::record(
    scratch.db(),
    "w",
    "claude-opus-5-5",
    "",
    "session",
    None,
    None,
  )
  .await
  .unwrap();

  let (status, answer) = patch(
    port,
    token,
    "/prompt-documents/harness-base",
    json!({ "action": "save", "text": "You are {{model}}, revised." }),
  )
  .await;

  assert_eq!(status, 200, "{answer}");
  assert_eq!(held(port, token, "harness-base").await["text"], "You are {{model}}, revised.");

  // The agent's session is asked afresh; the account, which names the prompt, is asked nothing.
  let asked = scratch
    .count(r#"SELECT COUNT(*) FROM "session_resets" WHERE "agent" = 'w'"#, vec![])
    .await;
  let for_account = scratch
    .count(
      r#"SELECT COUNT(*) FROM "session_resets" WHERE "agent" IN ('deep', 'harness-base')"#,
      vec![],
    )
    .await;

  assert!(asked > 0);
  assert_eq!(for_account, 0);
}

// A repository chooses under its checkout key alone: the bare name of a repository no supervisor holds
// chooses nothing, a key no repository holds chooses nothing, and a pieces-shape supervisor of the same
// name keeps its own choice beside the repository's, each row under its own key.
#[tokio::test(flavor = "multi_thread")]
async fn a_repository_chooses_under_its_checkout_key_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  create(port, token, "harness-base").await;
  create(port, token, "other-base").await;
  repository(
    scratch.db(),
    "w",
    &home.path().join("w").to_string_lossy(),
    &[("label", "W repo".into())],
  )
  .await;

  // The repository's bare name is no chooser while it is no supervisor; its checkout key is.
  let (status, refused) = choose(port, token, "harness-base", "w", json!("harness-base")).await;

  assert_eq!(status, 400);
  assert_eq!(refused["error"], "This agent does not choose a base prompt: w");

  let (status, answer) = choose(port, token, "harness-base", "checkout_w", json!("harness-base")).await;

  assert_eq!(status, 200, "{answer}");
  assert_eq!(answer["choices"]["checkout_w"], "harness-base");

  let prompt = answer["prompts"]
    .as_array()
    .unwrap()
    .iter()
    .find(|item| item["name"] == "harness-base")
    .unwrap();

  assert_eq!(prompt["choosers"], json!([{ "agent": "checkout_w", "label": "W repo" }]));

  // A key no repository holds chooses nothing.
  let (status, refused) =
    choose(port, token, "harness-base", "checkout_nowhere", json!("harness-base")).await;

  assert_eq!(status, 400);
  assert_eq!(refused["error"], "This agent does not choose a base prompt: checkout_nowhere");

  // A pieces-shape supervisor of the one name chooses under its bare name, beside the repository's row.
  supervisor(
    scratch.db(),
    "w",
    &[("session_scope", "room".into()), ("prompt_shape", "pieces".into())],
  )
  .await;

  let (status, answer) = choose(port, token, "other-base", "w", json!("other-base")).await;

  assert_eq!(status, 200, "{answer}");
  assert_eq!(answer["choices"]["w"], "other-base");
  assert_eq!(
    answer["choices"]["checkout_w"], "harness-base",
    "the repository's choice stands untouched"
  );

  // While the repository chooses it, the prompt cannot be removed, and the refusal names the repository.
  let (status, refused) =
    patch(port, token, "/prompt-documents/harness-base", json!({ "action": "remove" })).await;

  assert_eq!(status, 400);
  assert_eq!(refused["error"], "It cannot be removed while agents choose it: w");

  // Clearing the choice by its key takes the row, and the freed prompt goes.
  let (status, answer) = choose(port, token, "harness-base", "checkout_w", Value::Null).await;

  assert_eq!(status, 200, "{answer}");
  assert!(answer["choices"].get("checkout_w").is_none());

  let (status, _) =
    patch(port, token, "/prompt-documents/harness-base", json!({ "action": "remove" })).await;

  assert_eq!(status, 200);
}

// A save of the text a repository chose asks afresh of its base checkout and of its support checkouts,
// which all run on the repository's choice.
#[tokio::test(flavor = "multi_thread")]
async fn saving_a_base_a_repository_chose_reaches_every_checkout_of_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  create(port, token, "harness-base").await;
  repository(scratch.db(), "w", &home.path().join("w").to_string_lossy(), &[]).await;
  supports(scratch.db(), "w", 3).await;

  let (status, answer) = patch(
    port,
    token,
    "/prompt-documents/harness-base",
    json!({ "action": "choose", "agent": "checkout_w", "prompt": "harness-base" }),
  )
  .await;

  assert_eq!(status, 200, "{answer}");

  // The base and one support checkout keep a session each; a node checkout of the same repository keeps none.
  agency_server::worker_session::records::record(
    scratch.db(),
    "w",
    "claude-opus-5-5",
    "",
    "session-base",
    None,
    None,
  )
  .await
  .unwrap();
  agency_server::worker_session::records::record(
    scratch.db(),
    "w-w2",
    "claude-opus-5-5",
    "",
    "session-support",
    None,
    None,
  )
  .await
  .unwrap();

  let (status, answer) = patch(
    port,
    token,
    "/prompt-documents/harness-base",
    json!({ "action": "save", "text": "You are {{model}}, revised." }),
  )
  .await;

  assert_eq!(status, 200, "{answer}");

  for agent in ["w", "w-w2"] {
    let asked = scratch
      .count(r#"SELECT COUNT(*) FROM "session_resets" WHERE "agent" = $1"#, vec![agent.into()])
      .await;

    assert!(asked > 0, "{agent} keeps a session on the chose base");
  }
}

// A base prompt follows the release: its text is its seed file's and its row says whose it is, a save makes it
// the writer's own and no start writes it again, and `follow` takes it back to the release's text at once
// (docs/base-prompts.md, 「The text follows the release」).
#[tokio::test(flavor = "multi_thread")]
async fn a_base_prompt_follows_the_release_and_is_put_back() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  let file = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/prompts/base/dsh.md")).unwrap();
  let mine = "My own harness.";

  // The prompt as the listing answers it: its text, whose it is, and whether it differs from the release's.
  async fn dsh(port: u16, token: &str) -> Value {
    let (_, listing) = get(port, token, "/prompt-documents").await;

    listing["items"]
      .as_array()
      .unwrap()
      .iter()
      .find(|item| item["name"] == "dsh")
      .unwrap_or(&Value::Null)
      .clone()
  }

  {
    let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
    let port = server.port;

    let seeded = dsh(port, token).await;

    assert_eq!(
      (&seeded["text"], &seeded["followsRelease"], &seeded["differsFromRelease"]),
      (&json!(file), &json!(true), &json!(false)),
      "{seeded}"
    );

    // A save is the writer's own, and it differs from what the release gives.
    let (status, saved) =
      patch(port, token, "/prompt-documents/dsh", json!({ "action": "save", "text": mine })).await;

    assert_eq!(status, 200, "{saved}");
    let held = dsh(port, token).await;
    assert_eq!(
      (&held["text"], &held["followsRelease"], &held["differsFromRelease"], &held["updatedBy"]),
      (&json!(mine), &json!(false), &json!(true), &json!("console"))
    );

    // A prompt the release gives no text for cannot be put back to one.
    create(port, token, "written-here").await;

    let (status, refused) =
      patch(port, token, "/prompt-documents/written-here", json!({ "action": "follow" })).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some("action")), "{refused}");
  }

  // A start settles the store again and writes no prompt a person saved.
  {
    let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
    let port = server.port;

    let held = dsh(port, token).await;
    assert_eq!((&held["text"], &held["followsRelease"]), (&json!(mine), &json!(false)));

    // Put back, the row holds the release's text and follows it from then on.
    let (status, _) = patch(port, token, "/prompt-documents/dsh", json!({ "action": "follow" })).await;
    let back = dsh(port, token).await;

    assert_eq!(status, 200);
    assert_eq!(
      (&back["text"], &back["followsRelease"], &back["differsFromRelease"]),
      (&json!(file), &json!(true), &json!(false))
    );
  }
}
