//! The persona and the voice chosen for a supervisor over its own (docs/supervisors.md, 「A chosen persona and
//! voice」). Its own stay as they are written; a choice is read over them while it holds, which is while its account
//! is the supervisor's owner and, for an installed item, while the item's piece stands.

use std::collections::BTreeMap;

use bmo_pocket_client::catalogue::CatalogueInstalled;

use axum::http::StatusCode;
use bmo_agency_client::{
  ChoiceSpeech, PersonaChoice, PersonaChoices, SupervisorChoices, VoiceChoice, VoiceChoices,
};
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde_json::json;
use store::{Fault, all, one, run};

use crate::control::Refused;
use crate::control::supervisor_settings::Settings;
use crate::installed_items::{PERSONA, VOICE, installed_voice_name};
use crate::peers::voices::HeldVoice;
use crate::places::Ground;
use crate::pocket_catalogue;
use crate::supervisors::Supervisor;

/// What the name of a voice a person added themselves opens with at the speech service; it is its item too.
pub const OWN_VOICE: &str = "o-";

struct Chosen {
  item: String,
  voice_name: Option<String>,
  text: Option<String>,
}

// The choice of a kind that holds for a supervisor of `owner`.
async fn chosen<C: ConnectionTrait>(
  db: &C,
  supervisor: &str,
  owner: Option<i64>,
  kind: &str,
) -> Result<Option<Chosen>, Fault> {
  let Some(owner) = owner else { return Ok(None) };
  let row = one(
    db,
    r#"SELECT "c"."item", "c"."voice_name", "p"."text" FROM "supervisor_choices" AS "c"
       LEFT JOIN "catalogue_pieces" AS "p"
         ON "p"."account" = "c"."account" AND "p"."item" = "c"."item" AND "p"."kind" = "c"."kind"
       WHERE "c"."supervisor" = $1 AND "c"."kind" = $2 AND "c"."account" = $3
         AND ("p"."item" IS NOT NULL OR starts_with("c"."voice_name", $4))"#,
    vec![supervisor.into(), kind.into(), owner.to_string().into(), OWN_VOICE.into()],
  )
  .await?;

  row
    .map(|row| {
      Ok::<_, Fault>(Chosen {
        item: row.try_get("", "item")?,
        voice_name: row.try_get("", "voice_name")?,
        text: row.try_get("", "text")?,
      })
    })
    .transpose()
}

/// The name of the voice chosen for the supervisor, none where it speaks in its own.
pub async fn voice<C: ConnectionTrait>(
  db: &C,
  supervisor: &str,
  owner: Option<i64>,
) -> Result<Option<String>, Fault> {
  Ok(chosen(db, supervisor, owner, VOICE).await?.and_then(|chosen| chosen.voice_name))
}

/// The text of the persona chosen for the supervisor, none where it wears its own.
pub async fn persona<C: ConnectionTrait>(
  db: &C,
  supervisor: &str,
  owner: Option<i64>,
) -> Result<Option<String>, Fault> {
  let text = chosen(db, supervisor, owner, PERSONA).await?.and_then(|chosen| chosen.text);

  Ok(text.filter(|text| !text.trim().is_empty()))
}

// What a change writes for one kind.
enum Write {
  Own,
  Installed {
    item: String,
    voice_name: Option<String>,
  },
  Added {
    voice_name: String,
  },
}

pub(crate) fn not_found(item: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, format!("The supervisor's owner holds no {item} to choose."))
    .with_code("not-found")
}

/// The text of a persona installed for `account`, refused where it holds none of that name.
pub async fn installed_persona<C: ConnectionTrait>(
  db: &C,
  account: i64,
  item: &str,
) -> Result<String, Refused> {
  let row = one(
    db,
    r#"SELECT "text" FROM "catalogue_pieces" WHERE "account" = $1 AND "kind" = $2 AND "item" = $3"#,
    vec![account.to_string().into(), PERSONA.into(), item.into()],
  )
  .await?;

  row
    .map(|row| row.try_get("", "text"))
    .transpose()
    .map_err(Fault::from)?
    .ok_or_else(|| not_found(item))
}

/// An installed persona of `account`'s chosen for a supervisor being registered, on the registration's own write.
pub(crate) async fn choose_persona<C: ConnectionTrait>(
  db: &C,
  supervisor: &str,
  account: i64,
  item: &str,
) -> Result<(), Refused> {
  let chosen = Write::Installed {
    item: item.to_owned(),
    voice_name: None,
  };

  write(db, supervisor, &account.to_string(), PERSONA, chosen).await
}

// The account's voices at the speech service, refused where there is none to speak with or it does not answer.
async fn held_voices(ground: &Ground, account: &str) -> Result<Vec<HeldVoice>, Refused> {
  match ground.peers.voices.list(account).await {
    Ok(Some(voices)) => Ok(voices),
    Ok(None) => Err(
      Refused::new(StatusCode::CONFLICT, "Nothing here speaks, so no voice can be chosen.")
        .with_code("no-speech"),
    ),
    Err(why) => Err(Refused::new(StatusCode::BAD_GATEWAY, why.to_string()).with_code("upstream-failed")),
  }
}

async fn installed<C: ConnectionTrait>(
  db: &C,
  account: &str,
  kind: &str,
  item: &str,
) -> Result<bool, Fault> {
  one(
    db,
    r#"SELECT 1 AS "held" FROM "catalogue_pieces" WHERE "account" = $1 AND "kind" = $2 AND "item" = $3"#,
    vec![account.into(), kind.into(), item.into()],
  )
  .await
  .map(|row| row.is_some())
}

// What choosing `item` for a kind writes, refused where the account holds none of it or it cannot be spoken in yet.
async fn asked(
  ground: &Ground,
  account: Option<&str>,
  kind: &str,
  item: Option<&str>,
) -> Result<Write, Refused> {
  let Some(item) = item else { return Ok(Write::Own) };
  let Some(account) = account else { return Err(not_found(item)) };
  let added = kind == VOICE && item.starts_with(OWN_VOICE);

  if !added && !installed(&ground.db, account, kind, item).await? {
    return Err(not_found(item));
  }

  if kind == PERSONA {
    return Ok(Write::Installed {
      item: item.to_owned(),
      voice_name: None,
    });
  }

  let name = if added { item.to_owned() } else { installed_voice_name(account, item) };
  let voices = held_voices(ground, account).await?;
  let held = voices.iter().find(|voice| voice.name == name);

  if added && held.is_none() {
    return Err(not_found(item));
  }

  if !held.is_some_and(HeldVoice::ready) {
    return Err(
      Refused::new(StatusCode::CONFLICT, format!("The voice {item} is not ready to be spoken in."))
        .with_code("voice-not-ready"),
    );
  }

  Ok(match added {
    true => Write::Added { voice_name: name },
    false => Write::Installed {
      item: item.to_owned(),
      voice_name: Some(name),
    },
  })
}

const OVER: &str = r#"ON CONFLICT ("supervisor", "kind") DO UPDATE SET "account" = EXCLUDED."account",
  "item" = EXCLUDED."item", "voice_name" = EXCLUDED."voice_name""#;

async fn write<C: ConnectionTrait>(
  db: &C,
  supervisor: &str,
  account: &str,
  kind: &str,
  write: Write,
) -> Result<(), Refused> {
  match write {
    Write::Own => {
      run(
        db,
        r#"DELETE FROM "supervisor_choices" WHERE "supervisor" = $1 AND "kind" = $2"#,
        vec![supervisor.into(), kind.into()],
      )
      .await?;
    }
    Write::Added { voice_name } => {
      run(
        db,
        &format!(
          r#"INSERT INTO "supervisor_choices" ("supervisor", "kind", "account", "item", "voice_name")
             VALUES ($1, $2, $3, $4, $4) {OVER}"#
        ),
        vec![supervisor.into(), kind.into(), account.into(), voice_name.into()],
      )
      .await?;
    }
    Write::Installed { item, voice_name } => {
      // Written off the piece itself, so a removal running beside it leaves no choice a later install revives.
      let written = run(
        db,
        &format!(
          r#"INSERT INTO "supervisor_choices" ("supervisor", "kind", "account", "item", "voice_name")
             SELECT $1, "kind", "account", "item", $5 FROM "catalogue_pieces"
             WHERE "account" = $3 AND "kind" = $2 AND "item" = $4 FOR SHARE {OVER}"#
        ),
        vec![supervisor.into(), kind.into(), account.into(), item.clone().into(), voice_name.into()],
      )
      .await?;

      if written == 0 {
        return Err(not_found(&item));
      }
    }
  }

  Ok(())
}

/// The choices of a supervisor changed: each kind named is set to the item of its owner's, or with none to its own.
/// Both are judged before either is written.
pub async fn change(
  ground: &Ground,
  supervisor: &Supervisor,
  persona: Option<Option<&str>>,
  voice: Option<Option<&str>>,
) -> Result<(), Refused> {
  let account = supervisor.owner_account.map(|owner| owner.to_string());
  // Held from the reading of an added voice to its writing, so a removal of the voice leaves no choice of it.
  let turn = voice
    .flatten()
    .filter(|item| item.starts_with(OWN_VOICE))
    .and(account.as_deref())
    .map(crate::personal_voices::hold);
  let _turn = match &turn {
    Some(turn) => Some(turn.lock().await),
    None => None,
  };
  let mut writes = Vec::new();

  for (kind, item) in [(PERSONA, persona), (VOICE, voice)] {
    if let Some(item) = item {
      writes.push((kind, asked(ground, account.as_deref(), kind, item).await?));
    }
  }

  let written = ground.db.begin().await?;

  for (kind, one) in writes {
    write(&written, &supervisor.name, account.as_deref().unwrap_or_default(), kind, one).await?;
  }

  written.commit().await?;
  Ok(())
}

fn voice_choice(
  item: &str,
  voice_name: String,
  title: serde_json::Value,
  held: Option<&HeldVoice>,
) -> VoiceChoice {
  let kept = held.and_then(|voice| voice.kept.as_ref());

  VoiceChoice {
    item: item.to_owned(),
    voice_name,
    title,
    state: kept.map(|kept| kept.state.clone()),
    failure: kept.and_then(|kept| kept.failure.clone()),
  }
}

// One persona or voice standing for an account.
struct Standing {
  kind: String,
  item: String,
  titles: BTreeMap<String, String>,
  picture: bool,
}

// The personas and voices standing for the account, each titled and pictured as the tool host's catalogue says; one
// it does not say, or does not answer for, is titled by its item's name.
async fn standing(ground: &Ground, account: &str) -> Result<Vec<Standing>, Fault> {
  let rows = all(
    &ground.db,
    r#"SELECT "item", "kind" FROM "catalogue_pieces" WHERE "account" = $1 AND "kind" IN ($2, $3)
       ORDER BY "item""#,
    vec![account.into(), PERSONA.into(), VOICE.into()],
  )
  .await?;

  if rows.is_empty() {
    return Ok(Vec::new());
  }

  let said: Vec<CatalogueInstalled> = match pocket_catalogue::installed(ground, account).await {
    Ok(said) => said,
    Err(why) => {
      eprintln!("agency: the titles of what {account} installed were not read: {why}");
      Vec::new()
    }
  };

  rows
    .iter()
    .map(|row| {
      let (item, kind): (String, String) = (row.try_get("", "item")?, row.try_get("", "kind")?);
      let held = said.iter().find(|one| one.item == item && one.kind == kind);
      let name = item.rsplit('/').next().unwrap_or(&item).to_owned();

      Ok(Standing {
        titles: held.map_or_else(|| BTreeMap::from([("en".to_owned(), name)]), |one| one.titles.clone()),
        picture: held
          .and_then(|one| one.icon.as_ref())
          .is_some_and(|icon| icon.svg.is_some() || icon.picture.is_some()),
        kind,
        item,
      })
    })
    .collect()
}

/// What can be chosen for a supervisor and what is: its owner's installed personas and voices and the voices they
/// added. A speech service that is unfilled or does not answer is said so, and the personas are answered either way.
pub async fn choices(ground: &Ground, supervisor: &Supervisor) -> Result<SupervisorChoices, Refused> {
  let (name, owner) = (supervisor.name.as_str(), supervisor.owner_account);
  let account = owner.map(|owner| owner.to_string());
  let installed = match &account {
    Some(account) => standing(ground, account).await?,
    None => Vec::new(),
  };
  let (speech, held) = match &account {
    Some(account) => match ground.peers.voices.list(account).await {
      Ok(Some(held)) => (ChoiceSpeech::Answering, held),
      Ok(None) => (ChoiceSpeech::Unfilled, Vec::new()),
      Err(why) => {
        eprintln!("agency: the voices of {account} were not read: {why}");
        (ChoiceSpeech::Unanswered, Vec::new())
      }
    },
    None => (ChoiceSpeech::Unfilled, Vec::new()),
  };
  let by_name: BTreeMap<&str, &HeldVoice> = held.iter().map(|voice| (voice.name.as_str(), voice)).collect();
  let mut personas = Vec::new();
  let mut voices = Vec::new();

  for one in installed {
    let title = json!(one.titles);

    if one.kind == PERSONA {
      personas.push(PersonaChoice {
        item: one.item,
        title,
        picture: one.picture,
      });
    } else {
      let voice_name = installed_voice_name(account.as_deref().unwrap_or_default(), &one.item);
      let held = by_name.get(voice_name.as_str()).copied();
      let mut choice = voice_choice(&one.item, voice_name, title, held);

      // One the service does not list yet is still to be written to it.
      if speech == ChoiceSpeech::Answering && held.is_none() {
        choice.state = Some("fetching".to_owned());
      }

      voices.push(choice);
    }
  }

  let added = held
    .iter()
    .filter(|voice| voice.name.starts_with(OWN_VOICE))
    .map(|voice| {
      let title = voice.kept.as_ref().map(|kept| kept.asked.title.clone()).unwrap_or_default();

      voice_choice(&voice.name, voice.name.clone(), title, Some(voice))
    })
    .collect();

  Ok(SupervisorChoices {
    speech,
    persona: PersonaChoices {
      original: Settings::of(&ground.db, name).await?.persona,
      chosen: chosen(&ground.db, name, owner, PERSONA).await?.map(|chosen| chosen.item),
      installed: personas,
    },
    voice: VoiceChoices {
      original: supervisor.voice.clone(),
      chosen: chosen(&ground.db, name, owner, VOICE).await?.map(|chosen| chosen.item),
      installed: voices,
      own: added,
    },
  })
}

/// The picture of a persona standing for the account, its plugin's icon: none where the account holds no such
/// persona, its plugin's icon is no file or the tool host does not answer.
pub async fn persona_picture(
  ground: &Ground,
  account: &str,
  item: &str,
) -> Result<Option<(String, Vec<u8>)>, Fault> {
  if !installed(&ground.db, account, PERSONA, item).await? {
    return Ok(None);
  }

  let read = async {
    let said = pocket_catalogue::installed(ground, account).await?;
    let Some(persona) = said.into_iter().find(|one| one.kind == PERSONA && one.item == item) else {
      return Ok(None);
    };
    let Some(icon) = persona.icon else {
      return Ok(None);
    };

    if let Some(svg) = icon.svg {
      return Ok(Some(("image/svg+xml".to_owned(), svg.into_bytes())));
    }

    match icon.picture {
      Some(picture) => pocket_catalogue::picture(ground, account, &persona.app, &picture.sha256)
        .await
        .map(Some),
      None => Ok(None),
    }
  };

  Ok(read.await.unwrap_or_else(|why: String| {
    eprintln!("agency: the picture of the persona {item} was not read: {why}");
    None
  }))
}
