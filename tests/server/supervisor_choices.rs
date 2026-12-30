//! A persona and a voice chosen for a supervisor (docs/supervisors.md, 「A chosen persona and voice」): installing
//! changes nothing, a choice changes that supervisor alone, and removal returns its own.

use std::sync::Arc;

use agency_server::catalogue;
use agency_server::lines::Trees;
use agency_server::lines::chat::composed_system;
use agency_server::places::Ground;
use bmo_agency_client::{CatalogueApp, CatalogueIconEdit, CatalogueListingEdit, CataloguePictureEdit};
use reqwest::Method;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::server::catalogue::voices::{Narrator, narrator};
use crate::server::catalogue::{NEIGHBOUR, Stood, TEAMMATE};
use crate::support::access::{TOKEN, front, send};
use crate::support::rows;

const PERSONA: &str = "You are a patient guide.";

struct Chosen {
  narrator: Narrator,
  port: u16,
}

// Two supervisors of the teammate's, one composed in pieces and one in a window, and one of a neighbour's.
async fn chosen() -> Chosen {
  let narrator = narrator().await;
  let db = &narrator.stood.ground.db;

  for (name, shape, owner) in [
    ("alpha", "pieces", TEAMMATE),
    ("beta", "window", TEAMMATE),
    ("gamma", "pieces", NEIGHBOUR),
  ] {
    rows::supervisor(
      db,
      name,
      &[
        ("prompt_shape", shape.into()),
        ("owner_account", owner.into()),
        ("voice", "own-voice".into()),
      ],
    )
    .await;
  }

  let port = front(narrator.stood.ground.clone()).await;

  Chosen { narrator, port }
}

impl Chosen {
  fn stood(&self) -> &Stood {
    &self.narrator.stood
  }

  fn ground(&self) -> &Arc<Ground> {
    &self.narrator.stood.ground
  }

  async fn read_as(&self, account: i64, path: &str) -> (u16, Value) {
    let key = account.to_string();

    crate::support::access::call(self.port, Method::GET, path, Some(&key), Some("member")).await
  }

  async fn read(&self, path: &str) -> Value {
    let (status, body) = self.read_as(TEAMMATE, path).await;

    assert_eq!(status, 200, "{path}: {body}");
    body
  }

  async fn write(&self, method: Method, account: i64, path: &str, body: Value) -> (u16, Value) {
    let key = account.to_string();

    send(self.port, method, path, Some(&key), Some("member"), body).await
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
    let trees: Trees = Trees::of(self.ground());
    let window = composed_system(self.ground(), &trees, "beta", "beta", None, None)
      .await
      .unwrap_or_else(|why| panic!("{}", why.detail));

    (pieces, window.system.contains(PERSONA))
  }

  // The teammate's copy of the narrator, with its persona's and its voice's items and the voice's name.
  async fn install(&self) -> (CatalogueApp, String, String, String) {
    let (_, installed, voice_name) = self.narrator.install().await;
    let persona = format!("{}/persona/guide", installed.key);
    let voice = format!("{}/voice/narrator", installed.key);

    (installed, persona, voice, voice_name)
  }
}

fn own() -> (String, String) {
  ("own-voice".to_owned(), "own-voice".to_owned())
}

#[tokio::test]
async fn installing_changes_nothing_and_a_choice_changes_that_supervisor_alone() {
  let chosen = chosen().await;
  let (_, persona, voice, voice_name) = chosen.install().await;

  assert_eq!((chosen.voice("alpha").await, chosen.wears().await), (own(), (false, false)));

  let offered = chosen.read("/supervisors/alpha/choices").await;

  assert_eq!(
    offered,
    json!({
      "speech": "answering",
      "persona": { "original": null, "chosen": null, "installed": [{ "item": persona, "title": { "en": "Guide" }, "picture": false }] },
      "voice": {
        "original": "own-voice",
        "chosen": null,
        "installed": [{
          "item": voice, "voiceName": voice_name, "title": { "en": "A narrator" },
          "state": "ready", "failure": null,
        }],
        "own": [],
      },
    })
  );

  let answer = chosen.choose("alpha", json!({ "persona": persona, "voice": voice })).await;

  assert_eq!(
    (&answer["persona"]["chosen"], &answer["voice"]["chosen"]),
    (&json!(persona), &json!(voice))
  );
  assert_eq!(chosen.voice("alpha").await, (voice_name.clone(), "own-voice".to_owned()));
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

  assert_eq!(chosen.voice("alpha").await, (voice_name, "own-voice".to_owned()));
  assert_eq!(chosen.read("/supervisors/alpha/settings").await["settings"]["persona"], Value::Null);

  chosen.choose("beta", json!({ "persona": persona })).await;
  chosen.choose("alpha", json!({ "persona": null, "voice": null })).await;
  assert_eq!((chosen.voice("alpha").await, chosen.wears().await), (own(), (false, true)));
}

#[tokio::test]
async fn removal_returns_its_own_and_neither_a_reinstall_nor_a_former_owner_s_choice_brings_one_back() {
  let chosen = chosen().await;
  let ground = chosen.ground();
  let (installed, persona, voice, voice_name) = chosen.install().await;
  let both = json!({ "persona": persona, "voice": voice });

  chosen.choose("alpha", both.clone()).await;
  chosen.choose("beta", both.clone()).await;

  let teammate = crate::server::catalogue::reader(chosen.stood(), TEAMMATE).await;

  catalogue::uninstall(ground, &teammate, &installed.id).await.unwrap();
  assert_eq!((chosen.voice("alpha").await, chosen.wears().await), (own(), (false, false)));

  catalogue::install(ground, &teammate, &installed.id).await.unwrap();
  assert_eq!((chosen.voice("alpha").await, chosen.wears().await), (own(), (false, false)));
  assert_eq!(chosen.read("/supervisors/alpha/choices").await["voice"]["chosen"], Value::Null);

  chosen.choose("alpha", both).await;
  assert_eq!(chosen.voice("alpha").await.0, voice_name);
  chosen
    .stood()
    ._scratch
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
async fn another_s_supervisor_or_item_and_a_voice_that_cannot_be_spoken_in_are_refused() {
  let chosen = chosen().await;
  let (_, persona, voice, voice_name) = chosen.install().await;
  let alpha = "/supervisors/alpha/choices";

  assert_eq!(chosen.read_as(NEIGHBOUR, alpha).await.0, 404);

  for (account, path, body) in [
    (NEIGHBOUR, alpha, json!({ "persona": null })),
    (TEAMMATE, "/supervisors/gamma/choices", json!({ "persona": persona })),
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
  for body in [json!({ "persona": persona }), json!({ "voice": voice })] {
    assert_eq!(refused(NEIGHBOUR, "/supervisors/gamma/choices", body).await, not_found);
  }

  for body in [
    json!({ "persona": voice }),
    json!({ "voice": persona }),
    json!({ "voice": "o-00000000000000aa" }),
  ] {
    assert_eq!(refused(TEAMMATE, alpha, body).await, not_found);
  }

  let speech = &chosen.narrator.speech;

  speech.stands(TEAMMATE, &voice_name, "fetching");
  assert_eq!(
    refused(TEAMMATE, alpha, json!({ "persona": persona, "voice": voice })).await,
    (409, "voice-not-ready".to_owned())
  );
  assert_eq!(chosen.wears().await, (false, false), "a refused change writes neither choice");

  speech.keep(TEAMMATE, "o-00000000000000aa");
  chosen.choose("alpha", json!({ "voice": "o-00000000000000aa" })).await;
  assert_eq!(chosen.voice("alpha").await.0, "o-00000000000000aa");

  speech.set_down(true);
  assert_eq!(chosen.read(alpha).await["speech"], json!("unanswered"));
  assert_eq!(
    refused(TEAMMATE, alpha, json!({ "voice": voice })).await,
    (502, "upstream-failed".to_owned())
  );
  chosen.choose("alpha", json!({ "voice": null })).await;
  assert_eq!(chosen.voice("alpha").await, own());
}

#[tokio::test]
async fn where_nothing_speaks_no_voice_is_chosen() {
  let stood = crate::server::catalogue::stood_with(Default::default()).await;

  rows::supervisor(&stood.ground.db, "alpha", &[("owner_account", TEAMMATE.into())]).await;

  let port = front(stood.ground.clone()).await;
  let key = TEAMMATE.to_string();
  let (status, answer) = send(
    port,
    Method::PUT,
    "/supervisors/alpha/choices",
    Some(&key),
    Some("member"),
    json!({ "voice": "o-00000000000000aa" }),
  )
  .await;

  assert_eq!((status, &answer["code"]), (409, &json!("no-speech")), "{answer}");
}

#[tokio::test]
async fn a_persona_s_picture_is_its_plugin_s_icon_read_by_its_owner_alone() {
  let chosen = chosen().await;
  let (installed, persona, voice, _) = chosen.install().await;
  let ground = chosen.ground();
  let maker = crate::server::catalogue::reader(chosen.stood(), TEAMMATE).await;
  let at =
    |supervisor: &str, item: &str| format!("/supervisors/{supervisor}/choices/persona-picture?item={item}");

  assert_eq!(chosen.read_as(TEAMMATE, &at("alpha", &persona)).await.0, 404, "no icon yet");

  let source = catalogue::source(ground, &maker, &installed.id, None).await.unwrap();
  let text = source.files.values().next().expect("a file of the plugin").clone();
  let raster = CatalogueIconEdit {
    picture: Some(CataloguePictureEdit {
      data: None,
      sha256: Some(hex::encode(Sha256::digest(&text))),
    }),
    ..CatalogueIconEdit::default()
  };
  let svg = CatalogueIconEdit {
    svg: Some("<svg/>".to_owned()),
    ..CatalogueIconEdit::default()
  };

  for (icon, kind, bytes) in [(svg, "image/svg+xml", "<svg/>"), (raster, "image/png", text.as_str())] {
    let edit = CatalogueListingEdit {
      icon: Some(Some(icon)),
      ..CatalogueListingEdit::default()
    };

    catalogue::set_listing(ground, &maker, &installed.id, &edit).await.unwrap();

    let offered = chosen.read("/supervisors/alpha/choices").await;
    let served = reqwest::Client::new()
      .get(format!("http://127.0.0.1:{}{}", chosen.port, at("alpha", &persona)))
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
    (NEIGHBOUR, at("alpha", &persona)),
    (NEIGHBOUR, at("gamma", &persona)),
    (TEAMMATE, at("alpha", &voice)),
    (TEAMMATE, at("alpha", "nothing")),
  ] {
    assert_eq!(chosen.read_as(account, &path).await.0, 404, "{account} {path}");
  }
}
