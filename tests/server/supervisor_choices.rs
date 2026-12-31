//! A persona and a voice chosen for a supervisor (docs/supervisors.md, 「A chosen persona and voice」): installing
//! changes nothing, a choice changes that supervisor alone, removal returns its own, and a choice holds while the
//! tool host does not answer.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use agency_server::installed_items::installed_voice_name;
use agency_server::lines::Trees;
use agency_server::lines::chat::composed_system;
use agency_server::peers::voices::NoVoices;
use axum::extract::State;
use axum::http::{Method as Verb, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use reqwest::Method;
use serde_json::{Value, json};

use crate::support::access::{TOKEN, call, front, send};
use crate::support::rows;
use crate::support::speech::{NEIGHBOUR, TEAMMATE, Voiced, voiced};

const PERSONA: &str = "You are a patient guide.";
const PLUGIN: &str = "shared-3-21-guide";
const GUIDE: &str = "shared-3-21-guide/persona/guide";
const NARRATOR: &str = "shared-3-21-guide/voice/narrator";

/// What the tool host's stand-in says of the installed persona, none where it does not answer.
#[derive(Clone, Default)]
struct ToolHost {
  icon: Arc<Mutex<Option<Value>>>,
  down: Arc<Mutex<bool>>,
}

async fn answered(State(host): State<ToolHost>, method: Verb, uri: Uri) -> Response {
  if *host.down.lock().unwrap() {
    return StatusCode::SERVICE_UNAVAILABLE.into_response();
  }

  match (method.as_str(), uri.path()) {
    ("GET", "/catalogue/21/installed") => {
      let item = |kind: &str, item: &str, title: &str| {
        json!({ "kind": kind, "item": item, "titles": { "en": title }, "app": "a-guide",
                "icon": *host.icon.lock().unwrap() })
      };
      let items = [item("persona", GUIDE, "Guide"), item("voice", NARRATOR, "A narrator")];

      axum::Json(json!({ "items": items })).into_response()
    }
    ("GET", "/catalogue/21/apps/a-guide/pictures/abc") => {
      ([(header::CONTENT_TYPE, "image/png")], "raster").into_response()
    }
    _ => StatusCode::NOT_FOUND.into_response(),
  }
}

struct Chosen {
  voiced: Voiced,
  host: ToolHost,
  port: u16,
  _socket: tempfile::TempDir,
}

// Two supervisors of the teammate's, one composed in pieces and one in a window, and one of a neighbour's.
async fn chosen() -> Chosen {
  let host = ToolHost::default();
  let socket = tempfile::tempdir().unwrap();
  let path = socket.path().join("mcp-host.sock");
  let listener = tokio::net::UnixListener::bind(&path).unwrap();
  let app = axum::Router::new().fallback(answered).with_state(host.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let voiced = voiced(BTreeMap::from([
    ("BMO_MCP_HOST_SOCKET".to_owned(), path.to_string_lossy().into_owned()),
    ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
  ]))
  .await;

  for (name, shape, owner) in [
    ("alpha", "pieces", TEAMMATE),
    ("beta", "window", TEAMMATE),
    ("gamma", "pieces", NEIGHBOUR),
  ] {
    rows::supervisor(
      &voiced.ground.db,
      name,
      &[
        ("prompt_shape", shape.into()),
        ("owner_account", owner.into()),
        ("voice", "own-voice".into()),
      ],
    )
    .await;
  }

  let port = front(voiced.ground.clone()).await;

  Chosen {
    voiced,
    host,
    port,
    _socket: socket,
  }
}

fn part(kind: &str, name: &str, path: &str) -> Value {
  json!({ "kind": kind, "name": name, "path": path, "titles": {}, "descriptions": {},
          "permissions": { "network": [], "secrets": [] }, "tools": [], "hooks": [], "server": null })
}

fn parts() -> [Value; 2] {
  [part("persona", "guide", "personas/guide"), part("voice", "narrator", "voices/narrator")]
}

fn voice_toml() -> String {
  format!(
    r#"[voice]
name = "narrator"
title = "A narrator"
description = "Reads calmly."
speaks = "ko"
source = "Recorded by the team."
license = "CC BY 4.0"

[reading]
reference_words = "A short sentence."

[origin]
repository = "https://github.com/team/narrator"
commit = "{}"

[[file]]
name = "reference.wav"
path = "voices/narrator/reference.wav"
sha256 = "{}"
bytes = 614400
"#,
    "c".repeat(40),
    "a".repeat(64)
  )
}

fn own() -> (String, String) {
  ("own-voice".to_owned(), "own-voice".to_owned())
}

fn narrator() -> String {
  installed_voice_name(&TEAMMATE.to_string(), NARRATOR)
}

impl Chosen {
  async fn read_as(&self, account: i64, path: &str) -> (u16, Value) {
    call(self.port, Method::GET, path, Some(&account.to_string()), Some("member")).await
  }

  async fn read(&self, path: &str) -> Value {
    let (status, body) = self.read_as(TEAMMATE, path).await;

    assert_eq!(status, 200, "{path}: {body}");
    body
  }

  async fn write(&self, method: Method, account: i64, path: &str, body: Value) -> (u16, Value) {
    send(self.port, method, path, Some(&account.to_string()), Some("member"), body).await
  }

  async fn choose(&self, supervisor: &str, body: Value) -> Value {
    let path = format!("/supervisors/{supervisor}/choices");
    let (status, answer) = self.write(Method::PUT, TEAMMATE, &path, body).await;

    assert_eq!(status, 200, "{path}: {answer}");
    answer
  }

  async fn voice(&self, supervisor: &str) -> (String, String) {
    let view = self.read(&format!("/supervisors/{supervisor}")).await;
    let field = |name: &str| view[name].as_str().unwrap_or_default().to_owned();

    (field("voice"), field("ownVoice"))
  }

  // Whether the prompt each of the teammate's two supervisors is composed with holds the installed persona.
  async fn wears(&self) -> (bool, bool) {
    let settings = self.read("/supervisors/alpha/settings").await;
    let pieces = settings["system"]["text"].as_str().expect("the pieces prompt").contains(PERSONA);
    let trees: Trees = Trees::of(&self.voiced.ground);
    let window = composed_system(&self.voiced.ground, &trees, "beta", "beta", None, None)
      .await
      .unwrap_or_else(|why| panic!("{}", why.detail));

    (pieces, window.system.contains(PERSONA))
  }

  // A call of the tool host's on the teammate's copy, which names no person.
  async fn copy(&self, act: &str, body: Value) {
    let path = format!("/installed-items/{TEAMMATE}/guide/{act}");
    let answer = reqwest::Client::new()
      .post(format!("http://127.0.0.1:{}{path}", self.port))
      .bearer_auth(TOKEN)
      .json(&body)
      .send()
      .await
      .unwrap();
    let status = answer.status().as_u16();

    assert_eq!(status, 200, "{path}: {}", answer.text().await.unwrap_or_default());
  }

  async fn install(&self) {
    let persona = format!("---\nname: guide\ndescription: Leads the way.\n---\n{PERSONA}\n");

    self
      .copy(
        "place",
        json!({
          "key": PLUGIN, "version": "1", "hash": "unused-for-items-in-folders",
          "files": { "personas/guide/persona.md": persona, "voices/narrator/voice.toml": voice_toml() },
          "parts": parts(), "every": parts(), "lessons": [], "first": true,
        }),
      )
      .await;
    self.settle().await;
  }

  // What the tool host asks once a copy changed.
  async fn settle(&self) {
    self.copy("settle", json!({ "key": PLUGIN, "lessons": [] })).await;
  }

  async fn remove(&self) {
    self.copy("remove", json!({ "key": PLUGIN, "every": parts() })).await;
    self.settle().await;
  }
}

#[tokio::test]
async fn installing_changes_nothing_and_a_choice_changes_that_supervisor_alone() {
  let chosen = chosen().await;

  chosen.install().await;
  assert_eq!((chosen.voice("alpha").await, chosen.wears().await), (own(), (false, false)));

  let offered = chosen.read("/supervisors/alpha/choices").await;

  assert_eq!(
    offered,
    json!({
      "speech": "answering",
      "persona": { "original": null, "chosen": null, "installed": [{ "item": GUIDE, "title": { "en": "Guide" }, "picture": false }] },
      "voice": {
        "original": "own-voice",
        "chosen": null,
        "installed": [{
          "item": NARRATOR, "voiceName": narrator(), "title": { "en": "A narrator" },
          "state": "ready", "failure": null,
        }],
        "own": [],
      },
    })
  );

  let answer = chosen.choose("alpha", json!({ "persona": GUIDE, "voice": NARRATOR })).await;

  assert_eq!(
    (&answer["persona"]["chosen"], &answer["voice"]["chosen"]),
    (&json!(GUIDE), &json!(NARRATOR))
  );
  assert_eq!(chosen.voice("alpha").await, (narrator(), "own-voice".to_owned()));
  assert_eq!(chosen.voice("beta").await, own());
  assert_eq!(chosen.wears().await, (true, false));

  // Saving the supervisor or its settings writes neither choice over its own.
  for (path, change) in [
    ("/supervisors/alpha", json!({ "label": "Alpha" })),
    ("/supervisors/alpha/settings", json!({ "liveOn": true })),
  ] {
    let (status, answer) = chosen.write(Method::PATCH, TEAMMATE, path, change).await;

    assert_eq!(status, 200, "{path}: {answer}");
  }

  assert_eq!(chosen.voice("alpha").await, (narrator(), "own-voice".to_owned()));
  assert_eq!(chosen.read("/supervisors/alpha/settings").await["settings"]["persona"], Value::Null);

  chosen.choose("beta", json!({ "persona": GUIDE })).await;
  chosen.choose("alpha", json!({ "persona": null, "voice": null })).await;
  assert_eq!((chosen.voice("alpha").await, chosen.wears().await), (own(), (false, true)));
}

#[tokio::test]
async fn removal_returns_its_own_and_neither_a_reinstall_nor_a_former_owner_s_choice_brings_one_back() {
  let chosen = chosen().await;
  let both = json!({ "persona": GUIDE, "voice": NARRATOR });

  chosen.install().await;
  assert_eq!(chosen.voiced.speech.of(TEAMMATE), [narrator()]);
  chosen.choose("alpha", both.clone()).await;
  chosen.choose("beta", both.clone()).await;

  chosen.remove().await;
  assert_eq!((chosen.voice("alpha").await, chosen.wears().await), (own(), (false, false)));
  assert_eq!(chosen.voiced.speech.of(TEAMMATE), Vec::<String>::new());

  chosen.install().await;
  assert_eq!((chosen.voice("alpha").await, chosen.wears().await), (own(), (false, false)));
  assert_eq!(chosen.read("/supervisors/alpha/choices").await["voice"]["chosen"], Value::Null);

  chosen.choose("alpha", both).await;
  assert_eq!(chosen.voice("alpha").await.0, narrator());
  chosen
    .voiced
    .scratch
    .run(
      r#"UPDATE "supervisors" SET "owner_account" = $1 WHERE "name" = 'alpha'"#,
      vec![NEIGHBOUR.into()],
    )
    .await;

  let (status, view) = chosen.read_as(NEIGHBOUR, "/supervisors/alpha").await;

  assert_eq!((status, &view["voice"]), (200, &json!("own-voice")), "{view}");

  let (_, settings) = chosen.read_as(NEIGHBOUR, "/supervisors/alpha/settings").await;

  assert!(!settings["system"]["text"].as_str().unwrap().contains(PERSONA));
}

#[tokio::test]
async fn a_chosen_persona_and_voice_hold_while_the_tool_host_does_not_answer() {
  let chosen = chosen().await;

  chosen.install().await;
  chosen.choose("alpha", json!({ "persona": GUIDE, "voice": NARRATOR })).await;
  *chosen.host.down.lock().unwrap() = true;

  assert_eq!(chosen.wears().await, (true, false));
  assert_eq!(chosen.voice("alpha").await.0, narrator());

  let offered = chosen.read("/supervisors/alpha/choices").await;

  assert_eq!(
    offered["persona"],
    json!({ "original": null, "chosen": GUIDE,
            "installed": [{ "item": GUIDE, "title": { "en": "guide" }, "picture": false }] })
  );
  assert_eq!(offered["voice"]["chosen"], json!(NARRATOR));
  chosen.choose("beta", json!({ "persona": GUIDE })).await;
  assert_eq!(chosen.wears().await, (true, true));

  let picture = format!("/supervisors/alpha/choices/persona-picture?item={GUIDE}");

  assert_eq!(chosen.read_as(TEAMMATE, &picture).await.0, 404);
}

#[tokio::test]
async fn another_s_supervisor_or_item_and_a_voice_that_cannot_be_spoken_in_are_refused() {
  let chosen = chosen().await;
  let alpha = "/supervisors/alpha/choices";

  chosen.install().await;
  assert_eq!(chosen.read_as(NEIGHBOUR, alpha).await.0, 404);

  for (account, path, body) in [
    (NEIGHBOUR, alpha, json!({ "persona": null })),
    (TEAMMATE, "/supervisors/gamma/choices", json!({ "persona": GUIDE })),
  ] {
    let (status, answer) = chosen.write(Method::PUT, account, path, body).await;

    assert_eq!(status, 403, "{path}: {answer}");
  }

  let refused = async |account: i64, path: &str, body: Value| {
    let (status, answer) = chosen.write(Method::PUT, account, path, body).await;

    (status, answer["code"].as_str().unwrap_or_default().to_owned())
  };
  let not_found = (404, "not-found".to_owned());

  // A neighbour's supervisor takes no item of the teammate's, and no kind takes the other's item.
  for body in [json!({ "persona": GUIDE }), json!({ "voice": NARRATOR })] {
    assert_eq!(refused(NEIGHBOUR, "/supervisors/gamma/choices", body).await, not_found);
  }

  for body in [
    json!({ "persona": NARRATOR }),
    json!({ "voice": GUIDE }),
    json!({ "voice": "o-00000000000000aa" }),
  ] {
    assert_eq!(refused(TEAMMATE, alpha, body).await, not_found);
  }

  let speech = &chosen.voiced.speech;

  speech.stands(TEAMMATE, &narrator(), "fetching");
  assert_eq!(
    refused(TEAMMATE, alpha, json!({ "persona": GUIDE, "voice": NARRATOR })).await,
    (409, "voice-not-ready".to_owned())
  );
  assert_eq!(chosen.wears().await, (false, false), "a refused change writes neither choice");

  speech.keep(TEAMMATE, "o-00000000000000aa");
  chosen.choose("alpha", json!({ "voice": "o-00000000000000aa" })).await;
  assert_eq!(chosen.voice("alpha").await.0, "o-00000000000000aa");

  speech.set_down(true);
  assert_eq!(chosen.read(alpha).await["speech"], json!("unanswered"));
  assert_eq!(
    refused(TEAMMATE, alpha, json!({ "voice": NARRATOR })).await,
    (502, "upstream-failed".to_owned())
  );
  chosen.choose("alpha", json!({ "voice": null })).await;
  assert_eq!(chosen.voice("alpha").await, own());
}

#[tokio::test]
async fn where_nothing_speaks_no_voice_is_chosen() {
  let mut voiced = voiced(BTreeMap::new()).await;

  Arc::get_mut(&mut voiced.ground).unwrap().peers.voices = Arc::new(NoVoices);
  rows::supervisor(&voiced.ground.db, "alpha", &[("owner_account", TEAMMATE.into())]).await;

  let port = front(voiced.ground.clone()).await;
  let (status, answer) = send(
    port,
    Method::PUT,
    "/supervisors/alpha/choices",
    Some(&TEAMMATE.to_string()),
    Some("member"),
    json!({ "voice": "o-00000000000000aa" }),
  )
  .await;

  assert_eq!((status, &answer["code"]), (409, &json!("no-speech")), "{answer}");
}

#[tokio::test]
async fn a_persona_s_picture_is_its_plugin_s_icon_read_by_its_owner_alone() {
  let chosen = chosen().await;
  let at =
    |supervisor: &str, item: &str| format!("/supervisors/{supervisor}/choices/persona-picture?item={item}");

  chosen.install().await;
  assert_eq!(chosen.read_as(TEAMMATE, &at("alpha", GUIDE)).await.0, 404, "no icon yet");

  for (icon, kind, bytes) in [
    (json!({ "svg": "<svg/>" }), "image/svg+xml", "<svg/>"),
    (json!({ "picture": { "sha256": "abc", "type": "image/png" } }), "image/png", "raster"),
  ] {
    *chosen.host.icon.lock().unwrap() = Some(icon);

    let offered = chosen.read("/supervisors/alpha/choices").await;
    let served = reqwest::Client::new()
      .get(format!("http://127.0.0.1:{}{}", chosen.port, at("alpha", GUIDE)))
      .bearer_auth(TOKEN)
      .header("Owner-Key", TEAMMATE.to_string())
      .header("Owner-Role", "member")
      .send()
      .await
      .unwrap();

    assert_eq!(offered["persona"]["installed"][0]["picture"], json!(true));
    assert_eq!(served.status(), 200, "{kind}");
    assert_eq!(served.headers()["content-type"].to_str().unwrap(), kind);
    assert_eq!(served.headers()["x-content-type-options"].to_str().unwrap(), "nosniff");
    assert_eq!(served.text().await.unwrap(), bytes);
  }

  // Another account, its own supervisor, and an item that is no held persona.
  for (account, path) in [
    (NEIGHBOUR, at("alpha", GUIDE)),
    (NEIGHBOUR, at("gamma", GUIDE)),
    (TEAMMATE, at("alpha", NARRATOR)),
    (TEAMMATE, at("alpha", "nothing")),
  ] {
    assert_eq!(chosen.read_as(account, &path).await.0, 404, "{account} {path}");
  }
}
