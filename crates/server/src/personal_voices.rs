//! A person's own voices (docs/person-nodes.md, 「Own voices and personas」): added by the addresses of their files in
//! a public GitHub repository, which the speech service fetches them from, and kept there under the person's account.
//! Agency stores none of them; a voice's name stands in the `item` of what it asked the service.

use std::sync::Arc;

use axum::http::StatusCode;
use bmo_agency_client::{ChoiceSpeech, PersonalVoice, PersonalVoiceSave, PersonalVoices};
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use store::run;
use url::Url;

use crate::catalogue_github;
use crate::control::Refused;
use crate::installed_items::{VOICE, own_voice_name};
use crate::peers::PeerFault;
use crate::peers::voices::HeldVoice;
use crate::places::Ground;

const CLIP: (&str, &str) = ("reference.wav", ".wav");
const ADAPTER: (&str, &str) = ("adapter.safetensors", ".safetensors");

/// The turn an account's own voices are removed and chosen in, so no choice of a removed voice is left behind.
pub fn hold(account: &str) -> Arc<tokio::sync::Mutex<()>> {
  // No tool's name holds a colon, so this hold is no tool's.
  crate::personal_apps::hold(account, "voices:own")
}

fn unfilled() -> Refused {
  Refused::new(StatusCode::CONFLICT, "Nothing here speaks, so no voice can be kept.").with_code("no-speech")
}

// The service's own word on what it refused stands; anything else is its failure.
fn refused(why: PeerFault) -> Refused {
  match why {
    PeerFault::Failed {
      status: 400, error, ..
    } => Refused::new(StatusCode::BAD_REQUEST, error),
    why => Refused::new(StatusCode::BAD_GATEWAY, why.to_string()).with_code("upstream-failed"),
  }
}

async fn held(ground: &Ground, account: &str) -> Result<Vec<HeldVoice>, Refused> {
  ground.peers.voices.list(account).await.map_err(refused)?.ok_or_else(unfilled)
}

// One of the account's own voices as a person reads it; none for a voice they did not add.
fn shown(account: &str, voice: &HeldVoice) -> Option<PersonalVoice> {
  let kept = voice.kept.as_ref()?;
  let asked = &kept.asked;
  let name = asked.item.clone().filter(|name| own_voice_name(account, name) == voice.name)?;
  let words = asked.reading.get("referenceWords").and_then(Value::as_str).unwrap_or_default();

  Some(PersonalVoice {
    name,
    voice_name: voice.name.clone(),
    title: asked.title.clone(),
    speaks: asked.speaks.clone(),
    source: asked.source.clone(),
    license: asked.license.clone(),
    license_url: asked.license_url.clone(),
    repository: asked.repository.clone(),
    commit: asked.commit.clone(),
    reference_words: words.to_owned(),
    state: kept.state.clone(),
    failure: kept.failure.clone(),
  })
}

/// The account's own voices; a speech service that is unfilled or does not answer is said so.
pub async fn list(ground: &Ground, account: &str) -> PersonalVoices {
  let (speech, held) = match ground.peers.voices.list(account).await {
    Ok(Some(held)) => (ChoiceSpeech::Answering, held),
    Ok(None) => (ChoiceSpeech::Unfilled, Vec::new()),
    Err(why) => {
      eprintln!("agency: the voices of {account} were not read: {why}");
      (ChoiceSpeech::Unanswered, Vec::new())
    }
  };

  PersonalVoices {
    speech,
    voices: held.iter().filter_map(|voice| shown(account, voice)).collect(),
  }
}

// One file of a voice as its address on github.com names it.
struct Blob {
  owner: String,
  name: String,
  git_ref: String,
  path: String,
}

fn blob(field: &'static str, address: &str, suffix: &str) -> Result<Blob, Refused> {
  let refused = || {
    Refused::new(
      StatusCode::BAD_REQUEST,
      format!("The address is https://github.com/<owner>/<name>/blob/<ref>/<path> of a {suffix} file."),
    )
    .with_field(field)
  };
  let url = Url::parse(address.trim()).map_err(|_| refused())?;

  if url.scheme() != "https"
    || url.host_str() != Some("github.com")
    || url.port().is_some()
    || !url.username().is_empty()
    || url.password().is_some()
    || url.query().is_some()
    || url.fragment().is_some()
  {
    return Err(refused());
  }

  let parts: Vec<String> = url
    .path_segments()
    .ok_or_else(refused)?
    .map(|part| {
      let part = percent_decode_str(part).decode_utf8().map_err(|_| refused())?;

      match &*part {
        "" | "." | ".." => Err(refused()),
        part if part.contains('/') => Err(refused()),
        part => Ok(part.to_owned()),
      }
    })
    .collect::<Result<_, _>>()?;

  match parts.as_slice() {
    [owner, name, marker, git_ref, path @ ..]
      if marker == "blob"
        && catalogue_github::word(owner)
        && catalogue_github::word(name)
        && catalogue_github::git_ref_ok(git_ref)
        && path.last().is_some_and(|file| file.ends_with(suffix)) =>
    {
      Ok(Blob {
        owner: owner.clone(),
        name: name.clone(),
        git_ref: git_ref.clone(),
        path: path.join("/"),
      })
    }
    _ => Err(refused()),
  }
}

// The commit a ref stands on now; a whole commit is its own.
async fn pinned(ground: &Ground, file: &Blob) -> Result<String, Refused> {
  if file.git_ref.len() == 40 && file.git_ref.bytes().all(|one| one.is_ascii_hexdigit()) {
    return Ok(file.git_ref.to_ascii_lowercase());
  }

  let repository = format!("{}/{}", file.owner, file.name);

  Ok(
    catalogue_github::looked(&repository, &file.git_ref, catalogue_github::mirror(ground).as_deref())
      .await?,
  )
}

/// The voice of that name added or changed, its files pinned to the commit their ref stands on.
pub async fn save(
  ground: &Ground,
  account: &str,
  name: &str,
  asked: &PersonalVoiceSave,
) -> Result<PersonalVoice, Refused> {
  if !crate::skills::skill_name(name) {
    return Err(
      Refused::new(StatusCode::BAD_REQUEST, format!("{name:?} is no voice's name.")).with_field("name"),
    );
  }

  crate::personal_apps::may_make(ground, account).await?;
  held(ground, account).await?;

  let clip = blob("address", &asked.address, CLIP.1)?;
  let commit = pinned(ground, &clip).await?;
  let mut files = vec![json!({ "name": CLIP.0, "path": clip.path })];

  if let Some(address) = &asked.adapter {
    let adapter = blob("adapter", address, ADAPTER.1)?;
    let apart =
      adapter.owner != clip.owner || adapter.name != clip.name || pinned(ground, &adapter).await? != commit;

    if apart {
      return Err(
        Refused::new(StatusCode::BAD_REQUEST, "The adapter stands in the clip's repository and commit.")
          .with_field("adapter"),
      );
    }

    files.push(json!({ "name": ADAPTER.0, "path": adapter.path }));
  }

  let mut voice = json!({
    "item": name,
    "title": asked.title,
    "speaks": asked.speaks,
    "source": asked.source,
    "license": asked.license,
    "repository": format!("https://github.com/{}/{}", clip.owner, clip.name),
    "commit": commit,
    "reading": { "referenceWords": asked.reference_words },
    "files": files,
  });

  if let Some(url) = &asked.license_url {
    voice["licenseUrl"] = json!(url);
  }

  let voice_name = own_voice_name(account, name);

  ground.peers.voices.put(account, &voice_name, &voice).await.map_err(refused)?;

  held(ground, account)
    .await?
    .iter()
    .find(|one| one.name == voice_name)
    .and_then(|one| shown(account, one))
    .ok_or_else(|| {
      Refused::new(StatusCode::BAD_GATEWAY, "The speech service does not list the voice it took.")
        .with_code("upstream-failed")
    })
}

/// The voice of that name removed, with every choice of it.
pub async fn remove(ground: &Ground, account: &str, name: &str) -> Result<(), Refused> {
  let voice_name = own_voice_name(account, name);
  let turn = hold(account);
  let _turn = turn.lock().await;

  if !held(ground, account).await?.iter().any(|voice| voice.name == voice_name) {
    return Err(
      Refused::new(StatusCode::NOT_FOUND, format!("The account holds no voice {name} of its own."))
        .with_code("not-found"),
    );
  }

  // The choices go first: a removal that fails after them is asked again, while a voice gone first would leave a
  // choice no later removal reaches.
  run(
    &ground.db,
    r#"DELETE FROM "supervisor_choices" WHERE "account" = $1 AND "kind" = $2 AND "item" = $3"#,
    vec![account.into(), VOICE.into(), voice_name.as_str().into()],
  )
  .await?;
  ground.peers.voices.delete(account, &voice_name).await.map_err(refused)
}
