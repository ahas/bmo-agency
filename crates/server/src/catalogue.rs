//! A person's personal apps shared within their company (docs/person-nodes.md, 「Shared apps」): the company's
//! catalogue at home, kept by `bmo-pocket catalogue` (the tool host's `docs/catalogue.md`), read for each reader as the
//! delegation chain lets them see it; a share judged against the maker's ceiling and reviewed; a copy installed,
//! moved, dropped and adopted on the receiver's PC through its runner — a skill at home, with no PC
//! (docs/person-nodes.md, 「Skills at home」); an app turned on and recalled for a unit; an item's text set or filled
//! in other languages; and each person's copies kept to what the chain and the catalogue say as their PC is heard.

use std::collections::BTreeSet;

use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bmo_agency_client::{CatalogueApp, CatalogueSource};
use serde_json::{Value, json};

use crate::access::Acting;
use crate::chain;
use crate::control::Refused;
use crate::personal_apps::Fault as AppFault;
use crate::places::Ground;

mod builtins;
mod install;
mod keep;
mod kept;
mod owners;
mod parts;
mod publish;
mod review;
mod sharing;
mod texts;
mod view;

pub use builtins::*;
pub use install::*;
pub use keep::*;
pub use kept::*;
pub use review::*;
pub use sharing::*;
pub use texts::*;
pub use view::*;

pub use parts::{Part, review_inputs};
pub use publish::share;

/// Where a share stages the bundle it hands the catalogue, under the data root.
pub(crate) const STAGING: &str = "agency/catalogue";

/// The targets a share names where it names none.
const DEFAULT_TARGETS: [&str; 2] = ["team", "heads"];

/// The kinds of item the catalogue keeps.
pub const APP: &str = "app";
pub const SKILL: &str = "skill";
pub const MCP: &str = "mcp";
pub const PERSONA: &str = "persona";
pub const SYSTEM_PROMPT: &str = "system-prompt";
pub const MEMORY_PACK: &str = "memory-pack";
pub const VOICE: &str = "voice";

/// The file a voice item is read off.
pub(crate) const VOICE_FILE: &str = "voice.toml";

/// The kinds whose whole is a text: nothing of theirs is placed on a PC or written into a folder, and what stands of
/// them stands in a brain, in a prompt or in the voice service while the copy stands.
pub const CONTENT: [&str; 4] = [PERSONA, SYSTEM_PROMPT, MEMORY_PACK, VOICE];

/// The locales an item's text is written in, each with the language's name a translation is asked in.
pub const LOCALES: [(&str, &str); 4] =
  [("ko", "Korean"), ("en", "English"), ("ja", "Japanese"), ("zh-CN", "Simplified Chinese")];

/// The maker's language where a share names none.
pub(crate) const DEFAULT_LANGUAGE: &str = "en";

/// Why a catalogue's ask was not done.
#[derive(Debug)]
pub enum Fault {
  App(AppFault),
  ScopeWithheld(String),
  OtherCompany(String),
  InstallWithheld,
  NotFound(String),
  Withdrawn(String),
  AwaitingApproval(String),
  NotOffered(String),
  /// A dependency or pack member named by an item has no copy of its own shared with the reader.
  DependencyMissing(String),
  /// A dependency or pack member the reader sees cannot be installed for them, said whole.
  DependencyWithheld(String),
  /// Dependencies or pack members that name one another in a ring, so none could be placed first.
  DependencyCycle(String),
  NameTaken(String),
  /// A repository's ref no longer stands on the commit its reader was shown.
  Moved(String),
  /// A repository the installation or a public list leaves out.
  Blocked(String),
  /// The review of a listed repository answered against installing it.
  ReviewRefused(String),
  /// No review of a listed repository came back, so nothing of it is installed.
  Unreviewed(String),
  Skill(crate::skills::Fault),
  Locked(String),
  /// Nothing fills the speech slot, so no voice can be read to be shared.
  NoSpeech,
  VoiceNotReady(String),
  SpeechFailed(String),
  Forbidden(String),
  /// The platform took the app back from the maker's company, so no share offers it again.
  Recalled(String),
  BadRequest(String),
  /// An outside registry refused the call for now, said with its `Retry-After`.
  RateLimited(String),
  /// A picture refused, by its code (`picture-unreadable`, `-too-large`, `-too-many` or `-missing`).
  Picture(&'static str, String),
  Unchecked,
}

const PICTURE_CODES: [&str; 4] =
  ["picture-unreadable", "picture-too-large", "picture-too-many", "picture-missing"];

impl From<AppFault> for Fault {
  fn from(fault: AppFault) -> Self {
    match fault {
      AppFault::Refused(why) if why.contains("that is no copy of") => Self::NameTaken(why),
      AppFault::Refused(why) => {
        let code = why
          .split_once(": ")
          .and_then(|(said, _)| PICTURE_CODES.iter().find(|one| **one == said));

        match code {
          Some(code) => Self::Picture(code, why),
          None => Self::App(AppFault::Refused(why)),
        }
      }
      other => Self::App(other),
    }
  }
}

impl From<crate::skills::Fault> for Fault {
  fn from(fault: crate::skills::Fault) -> Self {
    match fault {
      crate::skills::Fault::NameTaken(why) => Self::NameTaken(why),
      crate::skills::Fault::App(fault) => Self::App(fault),
      other => Self::Skill(other),
    }
  }
}

impl From<Fault> for Refused {
  fn from(fault: Fault) -> Self {
    match fault {
      Fault::App(fault) => fault.into(),
      Fault::ScopeWithheld(scope) => Refused::new(
        StatusCode::FORBIDDEN,
        format!("The person's organisation does not let them share with {scope}"),
      )
      .with_code("scope-withheld"),
      Fault::OtherCompany(what) => {
        Refused::new(StatusCode::FORBIDDEN, format!("{what} stands outside the person's company"))
          .with_code("other-company")
      }
      Fault::InstallWithheld => Refused::new(
        StatusCode::FORBIDDEN,
        "The person's organisation does not let them install apps shared with them",
      )
      .with_code("install-withheld"),
      Fault::NotFound(what) => Refused::new(StatusCode::NOT_FOUND, what).with_code("not-found"),
      Fault::Withdrawn(id) => {
        Refused::new(StatusCode::CONFLICT, format!("the app {id} was withdrawn")).with_code("withdrawn")
      }
      Fault::AwaitingApproval(id) => Refused::new(
        StatusCode::CONFLICT,
        format!("the newest version of {id} waits for a head's approval"),
      )
      .with_code("awaiting-approval"),
      Fault::NotOffered(id) => Refused::new(
        StatusCode::FORBIDDEN,
        format!("the person's organisation does not offer the app {id} to them"),
      )
      .with_code("not-offered"),
      Fault::DependencyMissing(why) => {
        Refused::new(StatusCode::CONFLICT, why).with_code("dependency-missing")
      }
      Fault::DependencyWithheld(why) => {
        Refused::new(StatusCode::FORBIDDEN, why).with_code("dependency-withheld")
      }
      Fault::DependencyCycle(why) => Refused::new(StatusCode::CONFLICT, why).with_code("dependency-cycle"),
      Fault::NameTaken(why) => Refused::new(StatusCode::CONFLICT, why).with_code("name-taken"),
      Fault::Moved(why) => Refused::new(StatusCode::CONFLICT, why).with_code("repository-moved"),
      Fault::Blocked(why) => Refused::new(StatusCode::FORBIDDEN, why).with_code("repository-blocked"),
      Fault::ReviewRefused(why) => Refused::new(StatusCode::FORBIDDEN, why).with_code("review-refused"),
      Fault::Unreviewed(why) => Refused::new(StatusCode::BAD_GATEWAY, why).with_code("review-unavailable"),
      Fault::Skill(fault) => fault.into(),
      Fault::Locked(why) => Refused::new(StatusCode::CONFLICT, why).with_code("locked"),
      Fault::NoSpeech => {
        Refused::new(StatusCode::CONFLICT, "Nothing here speaks, so no voice can be shared.")
          .with_code("no-speech")
      }
      Fault::VoiceNotReady(name) => {
        Refused::new(StatusCode::CONFLICT, format!("The voice {name} is not ready to be shared."))
          .with_code("voice-not-ready")
      }
      Fault::SpeechFailed(why) => Refused::new(StatusCode::BAD_GATEWAY, why).with_code("upstream-failed"),
      Fault::Forbidden(why) => Refused::new(StatusCode::FORBIDDEN, why).with_code("forbidden"),
      Fault::Recalled(why) => Refused::new(StatusCode::CONFLICT, why).with_code("recalled"),
      Fault::BadRequest(why) => Refused::new(StatusCode::BAD_REQUEST, why),
      Fault::RateLimited(why) => Refused::new(StatusCode::TOO_MANY_REQUESTS, why).with_code("rate-limited"),
      Fault::Picture(code, why) => Refused::new(StatusCode::UNPROCESSABLE_ENTITY, why).with_code(code),
      Fault::Unchecked => crate::organisation::unchecked(),
    }
  }
}

// The app as the reader sees it, or not found where they do not.
async fn seen_app(ground: &Ground, reader: &Reader, id: &str) -> Result<(Kept, CatalogueApp), Fault> {
  let app = one(ground, reader.company(), id).await?;
  let mut asked = Asked::default();
  let headed = headed_links(ground, &mut asked, reader).await;
  let editable = !owners::editable(ground, reader, std::slice::from_ref(&app)).await.is_empty();
  let view = view(ground, &mut asked, reader, &app, &headed, editable)
    .await
    .ok_or_else(|| Fault::NotFound(format!("the catalogue holds no app {id}")))?;

  Ok((app, view))
}

/// One app as the reader sees it.
pub async fn entry(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  seen_app(ground, reader, id).await.map(|(_, view)| view)
}

/// One picture of the app's listing, its type and bytes, for a reader who sees the app.
pub async fn picture(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  sha256: &str,
) -> Result<(String, Vec<u8>), Fault> {
  seen_app(ground, reader, id).await?;
  kept_picture(ground, reader.company(), id, sha256).await
}

// A picture the record of a company's app names, as the tool host keeps it.
async fn kept_picture(
  ground: &Ground,
  company: i64,
  id: &str,
  sha256: &str,
) -> Result<(String, Vec<u8>), Fault> {
  let company = company.to_string();
  let read = kept_json(ground, &["picture", "--company", &company, id, "--sha256", sha256]).await;
  let read = read.map_err(|fault| match fault {
    Fault::Picture("picture-missing", why) => Fault::NotFound(why),
    other => other,
  })?;
  let unread = || Fault::App(AppFault::Refused("the picture does not read".to_owned()));
  let kind = read["type"].as_str().ok_or_else(unread)?.to_owned();
  let bytes = read["data"].as_str().and_then(|data| STANDARD.decode(data).ok()).ok_or_else(unread)?;

  Ok((kind, bytes))
}

/// A version's source, for a reader who sees the app.
pub async fn source(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  version: Option<&str>,
) -> Result<CatalogueSource, Fault> {
  seen_app(ground, reader, id).await?;

  let company = reader.company().to_string();
  let mut words = vec!["source", "--company", company.as_str(), id];

  if let Some(version) = version {
    words.extend(["--version", version]);
  }

  let read = kept_json(ground, &words).await?;

  serde_json::from_value(read)
    .map_err(|why| Fault::App(AppFault::Refused(format!("the source does not read: {why}"))))
}

// What a target needs of the maker's ceiling: each scope it reaches beyond, refused where it stands outside the
// maker's company.
async fn needs(
  ground: &Ground,
  asked: &mut Asked,
  maker: &Place,
  target: &Value,
) -> Result<BTreeSet<String>, Fault> {
  let one = |scope: &str| Ok(BTreeSet::from([scope.to_owned()]));
  let home = maker.home();

  for scope in ["team", "heads", "company"] {
    if target[scope] == true {
      return one(scope);
    }
  }

  let number = |field: &str| target[field].as_i64().or_else(|| target[field].as_str()?.parse().ok());

  if let Some(person) = number("person") {
    let theirs = place_of(ground, person)
      .await
      .map_err(|_| Fault::OtherCompany(format!("the person {person}")))?;

    if theirs.company != maker.company {
      return Err(Fault::OtherCompany(format!("the person {person}")));
    }

    if theirs.home() == home {
      return one("team");
    }

    let heads = crate::organisation::heads(ground, Acting::Person(person), key_of_scope(), home)
      .await
      .unwrap_or(false);

    return one(if heads { "heads" } else { "company" });
  }

  if let Some(unit) = number("unit") {
    let path = unit_path(ground, unit).await?;

    if path.first() != Some(&maker.company) {
      return Err(Fault::OtherCompany(format!("the unit {unit}")));
    }

    return one(if path.contains(&home) { "team" } else { "company" });
  }

  if let Some(group) = number("group") {
    let read =
      chain::read(&crate::apps::service(ground), &format!("/chain/groups/{group}"), Some(maker.person))
        .await
        .map_err(|_| Fault::Unchecked)?;

    if !read.ok() {
      return Err(Fault::OtherCompany(format!("the group {group}")));
    }

    let mut all = BTreeSet::new();

    for member in read.body["members"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
      let target = json!({ "person": member });

      all.extend(Box::pin(needs(ground, asked, maker, &target)).await?);
    }

    return Ok(all);
  }

  Err(Fault::BadRequest(format!(
    "{target} is no target: team, heads, company, a person, a group or a unit"
  )))
}

/// Files who owns a plugin an install from outside shared.
pub(crate) async fn file_owner(ground: &Ground, company: i64, id: &str, owner: &str) {
  owners::file(ground, company, &[(id, owner)]).await;
}

// The app offered to its maker's company alone: the platform's rule naming the company, written in the maker's
// name. The account service takes that one rule from agency where the maker does not write the platform, and
// refuses it for an app recalled there.
pub(crate) async fn offer_to_company(
  ground: &Ground,
  key: &str,
  company: i64,
  maker: i64,
) -> Result<(), Fault> {
  let rules = json!([{ "who": format!("unit:{company}"), "value": true }]);
  let written = chain::write_rules(
    &crate::apps::service(ground),
    &format!("app.{key}.offered"),
    "platform",
    maker,
    rules,
  )
  .await
  .map_err(|_| Fault::Unchecked)?;

  match written.status {
    status if (200..300).contains(&status) => Ok(()),
    403 => Err(Fault::Forbidden(format!(
      "the account service lets nobody offer {key} in this person's name"
    ))),
    409 => Err(Fault::Recalled(format!(
      "the app {key} was recalled: an administrator alone offers it again"
    ))),
    _ => Err(Fault::Unchecked),
  }
}
