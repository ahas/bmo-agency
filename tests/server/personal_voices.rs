//! A person's own voices and personas (docs/person-nodes.md, 「Own voices and personas」): a voice added by its
//! address on github.com alone, on the person's own account alone, and removed with every choice of it.

use std::collections::BTreeMap;

use reqwest::Method;
use serde_json::{Value, json};

use crate::support::access::{call, front, send};
use crate::support::rows;
use crate::support::speech::{NEIGHBOUR, TEAMMATE, Voiced, repository, voiced};

struct Own {
  voiced: Voiced,
  port: u16,
  commit: String,
}

async fn own() -> Own {
  let voiced = voiced(BTreeMap::new()).await;
  let files = BTreeMap::from([("me/reference.wav".to_owned(), "sound".to_owned())]);
  let commit = repository(voiced.mirror.path(), "team", "mine", &files);
  let port = front(voiced.ground.clone()).await;

  Own {
    voiced,
    port,
    commit,
  }
}

fn asked(address: &str) -> Value {
  json!({
    "address": address, "title": "My voice", "speaks": "ko", "referenceWords": "A short sentence.",
    "source": "Recorded at home.", "license": "CC BY 4.0",
  })
}

const ADDRESS: &str = "https://github.com/team/mine/blob/main/me/reference.wav";

impl Own {
  async fn get(&self, account: i64, path: &str) -> (u16, Value) {
    call(self.port, Method::GET, path, Some(&account.to_string()), Some("member")).await
  }

  async fn write(&self, method: Method, account: i64, path: &str, body: Value) -> (u16, Value) {
    send(self.port, method, path, Some(&account.to_string()), Some("member"), body).await
  }
}

fn voice_path(name: &str) -> String {
  format!("/personal-voices/{TEAMMATE}/{name}")
}

#[tokio::test]
async fn a_voice_is_added_at_the_commit_its_address_names_and_removed_with_its_choices() {
  let own = own().await;
  let (status, added) = own.write(Method::PUT, TEAMMATE, &voice_path("mine"), asked(ADDRESS)).await;

  assert_eq!(status, 200, "{added}");
  assert_eq!(
    (&added["name"], &added["commit"], &added["repository"], &added["state"]),
    (
      &json!("mine"),
      &json!(own.commit),
      &json!("https://github.com/team/mine"),
      &json!("ready")
    )
  );

  let (_, listed) = own.get(TEAMMATE, &format!("/personal-voices/{TEAMMATE}")).await;

  assert_eq!(listed["voices"], json!([added]));

  rows::supervisor(
    &own.voiced.ground.db,
    "alpha",
    &[("owner_account", TEAMMATE.into()), ("voice", "own-voice".into())],
  )
  .await;

  let choices = "/supervisors/alpha/choices";
  let (status, answer) =
    own.write(Method::PUT, TEAMMATE, choices, json!({ "voice": added["voiceName"] })).await;

  assert_eq!(status, 200, "{answer}");

  let path = voice_path("mine");
  let remove = || own.write(Method::DELETE, TEAMMATE, &path, Value::Null);

  assert_eq!(remove().await.0, 200);
  assert_eq!(own.voiced.speech.of(TEAMMATE), Vec::<String>::new());
  assert_eq!(own.get(TEAMMATE, "/supervisors/alpha").await.1["voice"], json!("own-voice"));
  assert_eq!(remove().await.0, 404);

  // The same name added again is chosen by nothing.
  own.write(Method::PUT, TEAMMATE, &voice_path("mine"), asked(ADDRESS)).await;
  assert_eq!(own.get(TEAMMATE, "/supervisors/alpha").await.1["voice"], json!("own-voice"));
}

#[tokio::test]
async fn another_host_another_repository_s_adapter_and_another_account_are_refused() {
  let own = own().await;

  for address in [
    "https://example.com/team/mine/blob/main/me/reference.wav",
    "http://github.com/team/mine/blob/main/me/reference.wav",
    "https://github.com/team/mine/raw/main/me/reference.wav",
    "https://github.com/team/mine/blob/main/me/reference.wav?raw=true",
    "https://github.com/team/mine/blob/main/me/model.pth",
  ] {
    let (status, answer) = own.write(Method::PUT, TEAMMATE, &voice_path("mine"), asked(address)).await;

    assert_eq!(status, 400, "{address}: {answer}");
  }

  let mut apart = asked(ADDRESS);

  apart["adapter"] = json!("https://github.com/team/other/blob/main/adapter.safetensors");
  assert_eq!(own.write(Method::PUT, TEAMMATE, &voice_path("mine"), apart).await.0, 400);
  assert_eq!(own.voiced.speech.of(TEAMMATE), Vec::<String>::new());

  let path = voice_path("mine");

  assert_eq!(own.write(Method::PUT, NEIGHBOUR, &path, asked(ADDRESS)).await.0, 403);
  assert_eq!(own.write(Method::DELETE, NEIGHBOUR, &path, Value::Null).await.0, 403);

  for root in ["personal-voices", "personal-personas"] {
    assert_eq!(own.get(NEIGHBOUR, &format!("/{root}/{TEAMMATE}")).await.0, 403, "{root}");
  }
}

#[tokio::test]
async fn the_personas_listed_are_the_account_s_supervisors_own_and_never_an_installed_one() {
  let own = own().await;
  let db = &own.voiced.ground.db;

  for (name, owner) in [("alpha", TEAMMATE), ("gamma", NEIGHBOUR)] {
    rows::supervisor(db, name, &[("prompt_shape", "pieces".into()), ("owner_account", owner.into())]).await;

    let path = format!("/supervisors/{name}/settings");
    let change = json!({ "persona": format!("The persona of {name}.") });
    let (status, answer) = own.write(Method::PATCH, owner, &path, change).await;

    assert_eq!(status, 200, "{answer}");
  }

  own
    .voiced
    .scratch
    .run(
      r#"INSERT INTO "catalogue_pieces" ("account", "item", "kind", "text", "version", "at")
         VALUES ($1, 'shared-3-21-guide/persona/guide', 'persona', 'You are a guide.', '1', 1)"#,
      vec![TEAMMATE.to_string().into()],
    )
    .await;

  let chosen = json!({ "persona": "shared-3-21-guide/persona/guide" });
  let (status, answer) = own.write(Method::PUT, TEAMMATE, "/supervisors/alpha/choices", chosen).await;

  assert_eq!(status, 200, "{answer}");
  assert_eq!(
    own.get(TEAMMATE, &format!("/personal-personas/{TEAMMATE}")).await.1,
    json!({ "personas": [{ "supervisor": "alpha", "label": null, "text": "The persona of alpha." }] })
  );
}

#[tokio::test]
async fn a_ref_is_pinned_by_its_whole_name() {
  use crate::support::git::{at, git};

  let own = own().await;
  let mirror = own.voiced.mirror.path();
  let (work, bare) = (mirror.join("work-mine"), mirror.join("team/mine.git"));
  let next = |branch: &str| {
    git(&["-C", &at(&work), "checkout", "-q", "-b", branch, "main"]);
    git(&["-C", &at(&work), "commit", "-q", "--allow-empty", "-m", branch]);
    git(&["-C", &at(&work), "push", "-q", &at(&bare), branch]);
    git(&["-C", &at(&work), "rev-parse", "HEAD"])
  };

  next("feature/main");

  let tagged = next("release");

  git(&["-C", &at(&work), "tag", "-a", "-m", "one", "v1"]);
  git(&["-C", &at(&work), "tag", "-a", "-m", "old", "old/main"]);
  git(&["-C", &at(&work), "push", "-q", &at(&bare), "v1", "old/main"]);

  for (git_ref, commit) in [("main", &own.commit), ("v1", &tagged)] {
    let address = format!("https://github.com/team/mine/blob/{git_ref}/me/reference.wav");
    let (status, added) = own.write(Method::PUT, TEAMMATE, &voice_path("mine"), asked(&address)).await;

    assert_eq!((status, &added["commit"]), (200, &json!(commit)), "{git_ref}: {added}");
  }
}
