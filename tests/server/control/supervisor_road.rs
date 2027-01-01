//! A supervisor's one road and its call names, asked of a running server over its control routes (docs/api.md,
//! 「supervisors」): the road route names the road and whether a send would go out on it now, never on a Claude
//! login that was never signed in, no stand-in route stands, a body naming an order or a forced provider is
//! refused, call names are written whole and read back as one line or refused out of their bounds, and a session
//! is started at no scope the contract does not name — on a store the server settled itself.

use serde_json::{Value, json};

use crate::support::requests::{call, get};
use crate::support::scratch::Scratch;
use crate::support::standing;

async fn send(method: reqwest::Method, port: u16, token: &str, path: &str, body: Value) -> (u16, Value) {
  call(method, port, token, path, Some(body)).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_server_answers_a_supervisor_s_road_and_call_names_and_refuses_an_order_or_a_stand_in() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  // A supervisor serving the platform, whose runs go out on the platform's own supply.
  crate::support::rows::supervisor(scratch.db(), "chat-agent", &[("serves_platform", 1i64.into())]).await;

  // The machine's own login is the supervisor's owner's.
  crate::support::grounds::owned_machine_login(scratch.db(), home.path()).await;

  crate::support::grounds::standalone(&data);
  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  the_road_answers_only_signed_in_and_switched_on(&scratch, home.path(), port, token).await;

  no_order_or_stand_in_is_taken(port, token).await;

  an_advisor_is_kept_or_refused(port, token).await;

  a_thinking_budget_is_kept_or_refused(port, token).await;

  call_names_are_written_whole(port, token).await;

  let untagged = a_name_tag_is_kept_and_taken_back(port, token).await;

  output_languages_and_live_talk_are_kept(port, token, &untagged).await;

  chat_accounts_are_kept_and_removed(port, token).await;

  a_session_at_no_scope_is_refused(port, token).await;

  its_own_words_are_written_or_refused_by_field(&scratch, port, token).await;

  its_settings_page_reads_its_road_rooms_and_prompt(&scratch, port, token).await;
}

async fn the_road_answers_only_signed_in_and_switched_on(
  scratch: &Scratch,
  home: &std::path::Path,
  port: u16,
  token: &str,
) {
  // Its road is Claude Code's, on the machine's own login, never signed in on this machine: the road is named
  // and cannot take a send, the reason naming the sign-in command with that login's directory in front of it.
  let login = home.join(".claude");

  std::fs::remove_file(login.join(".credentials.json")).unwrap();

  let (status, unsigned) = get(port, token, "/supervisors/chat-agent/road").await;

  assert_eq!(status, 200, "{unsigned}");
  assert_eq!(
    (&unsigned["supervisor"], &unsigned["provider"], &unsigned["model"]),
    (&json!("chat-agent"), &json!("claude-code"), &json!("claude-opus-5"))
  );
  assert_eq!(unsigned["answers"], json!(false), "{unsigned}");
  assert!(
    unsigned["reason"].as_str().is_some_and(
      |reason| reason.contains(&format!("CLAUDE_CONFIG_DIR={} claude /login", login.display()))
    ),
    "{unsigned}"
  );

  assert_eq!(unsigned["closed"], json!({ "why": "own-closed", "until": null }), "{unsigned}");

  // Signed in, its credentials file standing, the road answers.
  std::fs::write(login.join(".credentials.json"), "test-token").unwrap();

  let (_, road) = get(port, token, "/supervisors/chat-agent/road").await;

  assert_eq!((&road["answers"], &road["reason"]), (&json!(true), &Value::Null), "{road}");
  assert_eq!(road["closed"], Value::Null, "{road}");

  // The login resting at its limit, the road says so and when it opens; resting for a refusal, it waits for a
  // person.
  let until = agency_server::now_ms() / 1000 + 3600;

  for (kind, closed) in [
    ("limit", json!({ "why": "limit", "until": until })),
    ("refused", json!({ "why": "own-closed", "until": null })),
  ] {
    scratch
      .run(
        r#"INSERT INTO "settings" ("key", "value") VALUES ($1, $2)"#,
        vec![
          format!("rest_until:{}", agency_server::control::claude_accounts::SEED_ACCOUNT).into(),
          format!("{until} {kind} {}", until - 3600).into(),
        ],
      )
      .await;

    let (_, rested) = get(port, token, "/supervisors/chat-agent/road").await;

    assert_eq!(rested["closed"], closed, "{kind}: {rested}");
    scratch.run(r#"DELETE FROM "settings" WHERE "key" LIKE 'rest_until:%'"#, vec![]).await;
  }

  // Claude Code switched off, the road cannot take a send: the reason says why, with no other road offered in its
  // place though every other provider stays on.
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('provider_switch:claude-code', 'off')
         ON CONFLICT ("key") DO UPDATE SET "value" = EXCLUDED."value""#,
      vec![],
    )
    .await;

  let (_, closed) = get(port, token, "/supervisors/chat-agent/road").await;

  assert_eq!(
    (&closed["provider"], &closed["answers"]),
    (&json!("claude-code"), &json!(false)),
    "{closed}"
  );
  assert!(closed["reason"].as_str().is_some_and(|reason| !reason.is_empty()), "{closed}");
  assert_eq!(get(port, token, "/supervisors/nobody/road").await.0, 404);

  // The supervisor's read names the same road and nothing of an order.
  let (_, held) = get(port, token, "/supervisors/chat-agent").await;

  assert_eq!((&held["provider"], &held["model"]), (&json!("claude-code"), &json!("claude-opus-5")));

  for gone in ["order", "quotaShare", "active", "waitingFor"] {
    assert!(held.get(gone).is_none(), "{gone}: {held}");
  }
}

async fn no_order_or_stand_in_is_taken(port: u16, token: &str) {
  // No stand-in route stands, and a change naming an order or a forced provider is refused by its field.
  assert_eq!(get(port, token, "/stand-in?agent=chat-agent").await.0, 404);

  for (field, value) in [
    ("order", json!([{ "provider": "codex", "model": "gpt-5.6-sol" }])),
    ("quotaShare", json!(0.5)),
    ("active", json!({ "provider": "codex", "model": "gpt-5.6-sol" })),
  ] {
    let (status, refused) =
      send(reqwest::Method::PATCH, port, token, "/supervisors/chat-agent", json!({ field: value })).await;

    assert_eq!((status, &refused["field"]), (400, &json!(field)), "{refused}");
  }
}

async fn an_advisor_is_kept_or_refused(port: u16, token: &str) {
  // Its road names an advisor its model is paired with, read back with the road; one ranking below its model is
  // refused by its own field and leaves the advisor standing (docs/provider-order.md, 「The advisor」).
  let (status, advised) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent",
    json!({ "advisor": "fable" }),
  )
  .await;

  assert_eq!((status, &advised["advisor"]), (200, &json!("fable")), "{advised}");

  let (status, refused) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent",
    json!({ "advisor": "claude-sonnet-5" }),
  )
  .await;

  assert_eq!((status, &refused["field"]), (400, &json!("advisor")), "{refused}");
  assert_eq!(get(port, token, "/supervisors/chat-agent").await.1["advisor"], json!("fable"));
}

async fn a_thinking_budget_is_kept_or_refused(port: u16, token: &str) {
  // Its road's thinking budget is kept and read back; a budget of zero is refused by its own field and leaves
  // the road as it stood, and thinking off keeps the budget while the switch stands over it
  // (docs/provider-order.md, 「Effort and thinking」).
  let (status, budgeted) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent",
    json!({ "thinkingBudget": 32_000 }),
  )
  .await;

  assert_eq!((status, &budgeted["thinkingBudget"]), (200, &json!(32_000)), "{budgeted}");
  assert_eq!(get(port, token, "/supervisors/chat-agent").await.1["thinkingBudget"], json!(32_000));

  let (status, refused) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent",
    json!({ "thinkingBudget": 0 }),
  )
  .await;

  assert_eq!((status, &refused["field"]), (400, &json!("thinkingBudget")), "{refused}");
  assert_eq!(get(port, token, "/supervisors/chat-agent").await.1["thinkingBudget"], json!(32_000));

  let (status, off) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent",
    json!({ "thinking": "off" }),
  )
  .await;

  assert_eq!(
    (status, &off["thinking"], &off["thinkingBudget"]),
    (200, &json!("off"), &json!(32_000)),
    "{off}"
  );
}

async fn call_names_are_written_whole(port: u16, token: &str) {
  // Call names are written as a whole list and read back on both reads as the one line the receiver wakes it on;
  // a list out of the policy's bounds is refused by its field and leaves the names standing.
  let (status, named) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent",
    json!({ "aliases": ["Dear", " dear ", "\u{B514}\u{C5B4}"] }),
  )
  .await;
  let line = json!("Dear, dear, \u{B514}\u{C5B4}");

  assert_eq!((status, &named["aliases"]), (200, &line), "{named}");
  assert_eq!(get(port, token, "/supervisors/chat-agent").await.1["aliases"], line);
  let (_, every) = get(port, token, "/supervisors").await;
  let listed = every["items"]
    .as_array()
    .unwrap()
    .iter()
    .find(|one| one["name"] == "chat-agent")
    .unwrap();

  assert_eq!(listed["aliases"], line);

  for names in [
    json!(["a,b"]),
    json!([" "]),
    json!(["x".repeat(41)]),
    json!(vec!["n"; 11]),
    json!("Dear"),
  ] {
    let (status, refused) = send(
      reqwest::Method::PATCH,
      port,
      token,
      "/supervisors/chat-agent",
      json!({ "aliases": names }),
    )
    .await;

    assert_eq!((status, &refused["field"]), (400, &json!("aliases")), "{names}: {refused}");
  }

  assert_eq!(get(port, token, "/supervisors/chat-agent").await.1["aliases"], line);

  let (_, cleared) =
    send(reqwest::Method::PATCH, port, token, "/supervisors/chat-agent", json!({ "aliases": [] })).await;

  assert_eq!(cleared["aliases"], Value::Null, "{cleared}");
}

async fn a_name_tag_is_kept_and_taken_back(port: u16, token: &str) -> Value {
  // Its name tag is kept as written, an emoji in it; one out of shape is refused by its field, and null takes it
  // back to the default (docs/supervisors.md, 「Its name tag」).
  let tag = "\u{1F916} Agent B";
  let (status, tagged) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent",
    json!({ "nameTag": format!(" {tag} ") }),
  )
  .await;

  assert_eq!((status, &tagged["nameTag"]), (200, &json!(tag)), "{tagged}");
  assert_eq!(get(port, token, "/supervisors/chat-agent").await.1["nameTag"], json!(tag));

  for bad in [json!("x".repeat(41)), json!("two\nlines"), json!(7)] {
    let (status, refused) = send(
      reqwest::Method::PATCH,
      port,
      token,
      "/supervisors/chat-agent",
      json!({ "nameTag": bad }),
    )
    .await;

    assert_eq!((status, &refused["field"]), (400, &json!("nameTag")), "{bad}: {refused}");
  }

  let (_, untagged) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent",
    json!({ "nameTag": null }),
  )
  .await;

  assert_eq!(untagged["nameTag"], Value::Null, "{untagged}");

  untagged
}

async fn output_languages_and_live_talk_are_kept(port: u16, token: &str, untagged: &Value) {
  let languages = ["messageLanguage", "voiceLanguage", "briefingLanguage"];

  for field in languages {
    assert_eq!(untagged[field], Value::Null, "no output language until one is saved: {untagged}");
  }

  let (status, saved) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent/settings",
    json!({ "messageLanguage": "ja", "voiceLanguage": "en", "briefingLanguage": "ko" }),
  )
  .await;

  assert_eq!(status, 200, "{saved}");
  assert_eq!(saved["outputLanguages"]["voiceLanguage"], json!(["ko", "en"]), "{saved}");

  let (_, spoken) = get(port, token, "/supervisors/chat-agent").await;

  assert_eq!(
    languages.map(|field| spoken[field].clone()),
    [json!("ja"), json!("en"), json!("ko")],
    "{spoken}"
  );
  assert_eq!(untagged["liveOn"], false, "the live talk is off until it is switched on: {untagged}");
  assert_eq!(untagged["liveForwardness"], "asked", "{untagged}");
  assert_eq!(
    (&untagged["liveHearing"], &untagged["liveVoice"]),
    (&Value::Null, &Value::Null),
    "{untagged}"
  );
  assert_eq!(
    (&untagged["liveSilenceMs"], &untagged["livePatienceMs"]),
    (&json!(300), &json!(1200)),
    "{untagged}"
  );

  let (status, page) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent/settings",
    json!({ "liveVoice": 7 }),
  )
  .await;

  assert_eq!(status, 200, "{page}");
  assert_eq!(page["settings"]["liveVoice"], 7, "{page}");
  assert_eq!(page["settings"]["livePatienceMs"], Value::Null, "{page}");
  assert_eq!(
    page["liveWaits"],
    json!({
      "liveSilenceMs": { "min": 300, "max": 3000, "default": 300 },
      "livePatienceMs": { "min": 600, "max": 10000, "default": 1200 },
    })
  );
}

async fn chat_accounts_are_kept_and_removed(port: u16, token: &str) {
  // Its accounts on chat services: stood, listed, changed, refused out of shape and removed.
  let (status, stood) = send(
    reqwest::Method::PUT,
    port,
    token,
    "/supervisors/chat-agent/accounts/telegram",
    json!({ "number": "1234567", "secret": "telegram-agent-bot" }),
  )
  .await;

  assert_eq!(status, 200, "{stood}");
  assert_eq!(
    stood,
    json!({ "service": "telegram", "number": "1234567", "secret": "telegram-agent-bot" })
  );
  assert_eq!(
    get(port, token, "/supervisors/chat-agent/accounts").await.1["items"],
    json!([stood.clone()])
  );

  let (_, changed) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/chat-agent/accounts/telegram",
    json!({ "secret": "telegram-agent-bot-2" }),
  )
  .await;

  assert_eq!(
    (&changed["number"], &changed["secret"]),
    (&json!("1234567"), &json!("telegram-agent-bot-2"))
  );

  let (status, refused) = send(
    reqwest::Method::PUT,
    port,
    token,
    "/supervisors/chat-agent/accounts/discord",
    json!({ "number": "1" }),
  )
  .await;

  assert_eq!((status, &refused["field"]), (400, &json!("secret")), "{refused}");

  let (status, _) = send(
    reqwest::Method::DELETE,
    port,
    token,
    "/supervisors/chat-agent/accounts/telegram",
    json!({}),
  )
  .await;

  assert_eq!(status, 200);
  assert_eq!(get(port, token, "/supervisors/chat-agent/accounts").await.1["items"], json!([]));

  let (status, _) = send(
    reqwest::Method::DELETE,
    port,
    token,
    "/supervisors/chat-agent/accounts/telegram",
    json!({}),
  )
  .await;

  assert_eq!(status, 404);
  assert_eq!(get(port, token, "/supervisors/nobody/accounts").await.0, 404);
}

async fn a_session_at_no_scope_is_refused(port: u16, token: &str) {
  let (status, refused) = send(
    reqwest::Method::POST,
    port,
    token,
    "/sessions",
    json!({ "agentName": "digest", "scope": "editor" }),
  )
  .await;

  assert_eq!(status, 400, "{refused}");
  assert!(refused["error"].as_str().unwrap().contains("not editor"), "{refused}");
  assert_ne!(get(port, token, "/sessions/digest@editor").await.0, 200);
}

async fn send_as(port: u16, token: &str, account: &str, path: &str, body: Value) -> (u16, Value) {
  let answer = reqwest::Client::new()
    .patch(format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(token)
    .header("owner-key", account)
    .json(&body)
    .send()
    .await
    .unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

// "Whether a supervisor serves the platform is the platform's own word" (docs/supervisors.md, 「Serving the
// platform」): the administrator marks one and takes the mark off, both reads naming it; a member is refused on a
// supervisor of their own, which stays unmarked, and a mark out of shape is refused by its field.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_administrator_marks_a_supervisor_as_serving_the_platform() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  crate::support::rows::supervisor(scratch.db(), "ops", &[("owner_account", 9i64.into())]).await;
  crate::support::rows::supervisor(scratch.db(), "own", &[("owner_account", 8i64.into())]).await;
  crate::support::relations::Stub::on(scratch.db(), &home.path().join("data"))
    .await
    .admin(9);

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;

  assert_eq!(get(port, token, "/supervisors/ops").await.1["servesPlatform"], json!(false));

  let (status, marked) =
    send_as(port, token, "9", "/supervisors/ops", json!({ "servesPlatform": true })).await;

  assert_eq!((status, &marked["servesPlatform"]), (200, &json!(true)), "{marked}");
  assert_eq!(get(port, token, "/supervisors/ops").await.1["servesPlatform"], json!(true));

  let (status, unmarked) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/ops",
    json!({ "servesPlatform": false }),
  )
  .await;

  assert_eq!((status, &unmarked["servesPlatform"]), (200, &json!(false)), "{unmarked}");

  let (status, refused) =
    send_as(port, token, "8", "/supervisors/own", json!({ "servesPlatform": true })).await;

  assert_eq!((status, &refused["code"]), (403, &json!("forbidden")), "{refused}");
  assert_eq!(get(port, token, "/supervisors/own").await.1["servesPlatform"], json!(false));

  let (status, refused) = send(
    reqwest::Method::PATCH,
    port,
    token,
    "/supervisors/ops",
    json!({ "servesPlatform": "yes" }),
  )
  .await;

  assert_eq!((status, &refused["field"]), (400, &json!("servesPlatform")), "{refused}");
}

// The road a supervisor runs on now is a mark apart from the rank (docs/provider-order.md, 「A row's roads, in
// their order」): a send goes out on it first and, where it cannot answer, on the others from the top, and every
// road write keeps the mark on the same road.
#[tokio::test(flavor = "multi_thread")]
async fn the_road_in_use_goes_first_without_changing_the_rank_and_follows_every_road_write() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";
  let fallbacks =
    r#"[{"provider":"codex","model":"gpt-5.6-sol"},{"provider":"claude-code","model":"claude-sonnet-5"}]"#;

  std::fs::create_dir_all(&data).unwrap();
  crate::support::rows::supervisor(
    scratch.db(),
    "chat-agent",
    &[("serves_platform", 1i64.into()), ("fallbacks", fallbacks.into())],
  )
  .await;
  crate::support::grounds::owned_machine_login(scratch.db(), home.path()).await;
  crate::support::grounds::standalone(&data);
  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('provider_switch:codex', 'off')"#,
      vec![],
    )
    .await;

  let choose = async |position: usize| {
    let path = format!("/supervisors/chat-agent/roads/{position}/use");
    let (status, answer) = send(reqwest::Method::POST, port, token, &path, json!({})).await;

    assert_eq!((status, &answer["roadInUse"]), (200, &json!(position)), "{answer}");

    answer
  };
  let going = async || get(port, token, "/supervisors/chat-agent/road").await.1["model"].clone();
  let kept = async || {
    let held = agency_server::supervisors::named(scratch.db(), "chat-agent").await.unwrap().unwrap();

    held.road_in_use.map(|road| road.model)
  };
  let ranked = |answer: &Value| -> Vec<String> {
    answer["roads"]
      .as_array()
      .unwrap()
      .iter()
      .map(|road| {
        for key in ["account", "subagentModel"] {
          assert!(road.as_object().unwrap().contains_key(key), "{key} is answered even when empty: {road}");
        }

        road["model"].as_str().unwrap().to_owned()
      })
      .collect()
  };
  let written = async |method: reqwest::Method, path: &str, body: Value| {
    let (status, answer) =
      send(method, port, token, &format!("/supervisors/chat-agent/roads{path}"), body).await;

    assert_eq!(status, 200, "{answer}");

    ranked(&answer)
  };

  let chosen = choose(2).await;

  assert_eq!(ranked(&chosen), ["claude-opus-5", "gpt-5.6-sol", "claude-sonnet-5"]);
  assert_eq!(chosen["model"], json!("claude-opus-5"), "the row's own fields stay the first road's");
  assert_eq!(going().await, json!("claude-sonnet-5"));

  // The road in use cannot answer, so the walk goes to the top of the list, not to the road ranked after it.
  choose(1).await;
  assert_eq!(going().await, json!("claude-opus-5"));

  choose(2).await;
  assert_eq!(
    written(reqwest::Method::POST, "/2/move", json!({ "to": 1 })).await,
    ["claude-opus-5", "claude-sonnet-5", "gpt-5.6-sol"]
  );
  assert_eq!(
    (kept().await, going().await),
    (Some("claude-sonnet-5".into()), json!("claude-sonnet-5"))
  );
  assert_eq!(get(port, token, "/supervisors/chat-agent").await.1["roadInUse"], json!(1));
  assert_eq!(
    send(reqwest::Method::POST, port, token, "/supervisors/chat-agent/roads/3/use", json!({}))
      .await
      .0,
    404
  );

  // A change to the road in use keeps it in use under its new model.
  written(reqwest::Method::PATCH, "/1", json!({ "model": "fable" })).await;
  assert_eq!((kept().await, going().await), (Some("fable".into()), json!("fable")));

  // A road above it removed leaves it in use; the road in use removed leaves the first of the list.
  written(reqwest::Method::DELETE, "/2", json!({})).await;
  written(
    reqwest::Method::POST,
    "",
    json!({ "provider": "claude-code", "model": "claude-sonnet-5" }),
  )
  .await;
  assert_eq!((kept().await, going().await), (Some("fable".into()), json!("fable")));
  written(reqwest::Method::DELETE, "/1", json!({})).await;
  assert_eq!((kept().await, going().await), (None, json!("claude-opus-5")));

  // The first road chosen clears the mark.
  choose(1).await;
  choose(0).await;
  assert_eq!((kept().await, going().await), (None, json!("claude-opus-5")));

  // The road in use moved to the top is the plain order again.
  choose(1).await;
  written(reqwest::Method::POST, "/1/move", json!({ "to": 0 })).await;
  assert_eq!((kept().await, going().await), (None, json!("claude-sonnet-5")));
}

async fn its_own_words_are_written_or_refused_by_field(scratch: &Scratch, port: u16, token: &str) {
  let path = "/supervisors/chat-agent";
  let (status, _) =
    send(reqwest::Method::PATCH, port, token, "/supervisors/nobody", json!({ "label": "Nobody" })).await;

  assert_eq!(status, 404);

  // A switch is written for the key the body names; this deployment declares no gate a screen would list.
  let gate = "a-gate".to_owned();
  let (status, written) = send(
    reqwest::Method::PATCH,
    port,
    token,
    path,
    json!({
      "label": " Agent C ", "icon": "i-lucide-star", "voice": "a-voice", "cardRank": 3, "foldRatio": 0.4,
      "warming": { "claude-code": false }, "gates": { gate.clone(): false }, "sampling": { "temperature": 0.5 },
      "effort": "low", "answerTokens": 4096, "repository": null,
    }),
  )
  .await;

  assert_eq!(status, 200, "{written}");

  let held = get(port, token, path).await.1;

  for (field, value) in [
    ("label", json!("Agent C")),
    ("icon", json!("i-lucide-star")),
    ("ownVoice", json!("a-voice")),
    ("cardRank", json!(3)),
    ("foldRatio", json!(0.4)),
    ("warming", json!({ "claude-code": false })),
    ("effort", json!("low")),
    ("answerTokens", json!(4096)),
    ("repository", Value::Null),
  ] {
    assert_eq!(held[field], value, "{field}: {held}");
  }

  assert_eq!(held["sampling"]["temperature"], json!(0.5), "{held}");
  let off =
    r#"SELECT count(*) FROM "settings" WHERE "key" = 'agent_gate:chat-agent:a-gate' AND "value" = 'off'"#;

  assert_eq!(scratch.count(off, vec![]).await, 1);

  for (field, value) in [
    ("label", json!(" ")),
    ("icon", json!("two words")),
    ("voice", json!(7)),
    ("cardRank", json!(-1)),
    ("foldRatio", json!(1.5)),
    ("warming", json!({ "claude-code": "on" })),
    ("repository", json!("no-such-repository")),
  ] {
    let (status, refused) =
      send(reqwest::Method::PATCH, port, token, path, json!({ field: value.clone() })).await;

    assert_eq!((status, &refused["field"]), (400, &json!(field)), "{value}: {refused}");
  }

  let (status, refused) =
    send(reqwest::Method::PATCH, port, token, path, json!({ "gates": { gate.clone(): "yes" } })).await;

  assert_eq!((status, &refused["field"]), (400, &json!("gates")), "{refused}");
  assert_eq!(get(port, token, path).await.1["label"], json!("Agent C"));
}

async fn its_settings_page_reads_its_road_rooms_and_prompt(scratch: &Scratch, port: u16, token: &str) {
  scratch
    .run(
      r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at", "rowid") VALUES ('chat-agent', -7, 2, 0, 1)"#,
      vec![],
    )
    .await;

  scratch
    .run(
      r#"UPDATE "supervisors" SET "prompt_shape" = 'pieces' WHERE "name" = 'chat-agent'"#,
      vec![],
    )
    .await;

  let (status, page) = get(port, token, "/supervisors/chat-agent/settings").await;

  assert_eq!(status, 200, "{page}");
  assert_eq!(
    (&page["agent"], &page["method"], &page["provider"], &page["model"]),
    (&json!("chat-agent"), &json!("route"), &json!("claude-code"), &json!("claude-opus-5")),
    "{page}"
  );
  assert_eq!(
    (&page["registration"], &page["serving"], &page["modelUse"]),
    (&Value::Null, &Value::Null, &Value::Null)
  );
  assert_eq!((&page["entries"], &page["builtin"]), (&json!([]), &json!(false)), "{page}");
  assert_eq!(page["promptShape"], json!("pieces"), "{page}");

  let system = &page["system"];
  let text = system["text"].as_str().expect("a supervisor of pieces reads its prompt");

  assert_eq!(system["characters"].as_u64(), Some(text.chars().count() as u64), "{system}");
  assert_eq!(system["hash"].as_str().map(str::len), Some(64), "{system}");
  assert_eq!(
    (
      &page["sessions"][0]["chatId"],
      &page["sessions"][0]["generation"],
      &page["sessions"][0]["resetWaiting"]
    ),
    (&json!(-7), &json!(2), &json!(false)),
    "{page}"
  );
}
