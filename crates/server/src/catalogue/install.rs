//! A copy installed, updated, dropped and adopted.

use bmo_agency_client::CatalogueApp;
use policy::organisation::ORGANISATION;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{
  Asked, CONTENT, Fault, Kept, MEMORY_PACK, Part, Place, Reader, entry, forget_pieces, kept_json, listed,
  one, parts, seen_app, settle_one, settle_voices, source_files,
};
use crate::control::Refused;
use crate::places::Ground;
use crate::{chain, personal_apps};

// The hold every change of an account's copy of a plugin is made under, its items placed or dropped one at a time.
fn plugin_hold(account: &str, id: &str) -> Arc<tokio::sync::Mutex<()>> {
  personal_apps::hold(account, &format!("plugin:{id}"))
}

// The account's copy moved onto a version, every item it holds placed and what it holds no more dropped; `how` is
// `self` or `unit`. A name already taken or a PC not connected places nothing; a first install that fails takes back
// what it placed, and a failed update stays as it stands until it is asked again. `seen` is the installed version the
// caller decided on: where the copy has moved since, nothing is done.
pub(super) async fn install_version(
  ground: &Ground,
  account: &str,
  app: &Kept,
  version: &str,
  how: &str,
  company: i64,
  seen: Option<&str>,
) -> Result<(), Fault> {
  let held = plugin_hold(account, &app.id);
  let _held = held.lock().await;
  // Read again under the hold: another change of this copy may have ended since the caller read it.
  let app = &one(ground, company, &app.id).await?;

  if app.installs.get(account).map(|copy| copy.version.as_str()) != seen {
    return Ok(());
  }

  let kept = app
    .version(version)
    .ok_or_else(|| Fault::NotFound(format!("the app {} has no version {version}", app.id)))?;
  let parts = app.parts(kept);

  parts::check_names(ground, account, app, &parts).await?;

  let before = parts::standing(ground, account, app).await?;
  let moved = async {
    let company = company.to_string();

    // A memory pack places nothing, so a plugin of one alone needs no source.
    if parts.iter().any(|part| part.kind != MEMORY_PACK) {
      let (source, files) = source_files(ground, &company, &app.id, version).await?;
      let hash = source["sourceHash"].as_str().unwrap_or_default();
      let mut ordered: Vec<&Part> = parts.iter().collect();

      // The PC's items first: theirs are the places likeliest to refuse.
      ordered.sort_by_key(|part| !part.on_pc());

      for part in ordered {
        parts::place(ground, account, app, part, version, &files, hash).await?;
      }
    }

    for part in before.iter().filter(|old| !parts.iter().any(|part| part.same(old))) {
      parts::drop(ground, account, part).await?;
    }

    forget_pieces(ground, account, &app.key, &parts::pieces(app, &parts)).await;

    let installed = [
      "install",
      "--company",
      company.as_str(),
      app.id.as_str(),
      "--account",
      account,
      "--version",
      version,
      "--how",
      how,
    ];

    kept_json(ground, &installed).await.map(|_| ())
  }
  .await;

  if moved.is_err() {
    if !app.installs.contains_key(account) {
      take_back(ground, account, app, &before).await;
    }

    settle_voices(ground, account).await;
  }

  moved
}

// What a first install placed before it failed, taken away; what cannot be is said, and the first failure stands.
async fn take_back(ground: &Ground, account: &str, app: &Kept, before: &[Part]) {
  let said = |fault: Fault| {
    eprintln!(
      "catalogue: {account}'s install of {} was not taken back whole: {}",
      app.id,
      Refused::from(fault).error
    )
  };

  match parts::standing(ground, account, app).await {
    Ok(standing) => {
      for part in standing.iter().filter(|part| !before.iter().any(|old| old.same(part))) {
        if let Err(why) = parts::drop(ground, account, part).await {
          said(why);
        }
      }
    }
    Err(why) => said(why),
  }

  forget_pieces(ground, account, &app.key, &[]).await;
}

// A copy taken off the account whole and let go in the catalogue.
pub(super) async fn drop_copy(
  ground: &Ground,
  account: &str,
  app: &Kept,
  company: i64,
) -> Result<(), Fault> {
  let held = plugin_hold(account, &app.id);
  let _held = held.lock().await;
  // Read again under the hold, so what a version shared since holds goes too.
  let app = &one(ground, company, &app.id).await?;

  for part in parts::standing(ground, account, app).await? {
    parts::drop(ground, account, &part).await?;
  }

  forget_pieces(ground, account, &app.key, &[]).await;
  kept_json(ground, &["uninstall", "--company", &company.to_string(), &app.id, "--account", account])
    .await?;
  Ok(())
}

// Whether a copy of these items holds any to take as one's own: nothing of a content item stands on a PC or as a home
// skill.
pub(super) fn adoptable(parts: &[Part]) -> bool {
  parts.iter().any(|part| !CONTENT.contains(&part.kind.as_str()))
}

// The person's own link of the app's `on` written, refused where a lock above holds it.
async fn write_own(ground: &Ground, app: &Kept, person: i64, value: Value) -> Result<(), Fault> {
  let answered = chain::write_value(
    &crate::apps::service(ground),
    &app.setting("on"),
    &format!("person:{person}"),
    person,
    value,
  )
  .await
  .map_err(|_| Fault::Unchecked)?;

  match answered.status {
    status if (200..300).contains(&status) => Ok(()),
    409 => Err(Fault::Locked(format!(
      "the person's organisation keeps the app {} as it set it",
      app.id
    ))),
    403 => Err(Fault::Forbidden(format!("the app {} is not the person's to switch", app.id))),
    _ => Err(Fault::Unchecked),
  }
}

// Whether the person's own link of the app's `on` is theirs to change now.
async fn own_is_open(ground: &Ground, app: &Kept, person: i64) -> Result<(), Fault> {
  let read =
    chain::entry(&crate::apps::service(ground), &app.setting("on"), &format!("person:{person}"), person)
      .await
      .map_err(|_| Fault::Unchecked)?;

  if read.ok() && read.body["writable"] == false {
    return Err(Fault::Locked(format!("the person's organisation keeps the app {} on for them", app.id)));
  }

  Ok(())
}

/// The app's newest version installed for the reader, with everything it stands for: its declared dependencies and
/// the members of its pack, each resolved as the reader sees it and placed for them, the whole refused with a clear
/// reason where one of them cannot be installed (docs/person-nodes.md, 「Installing one」).
pub async fn install(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  let Some(place) = reader.member() else {
    return Err(Fault::Forbidden(
      "the administrator installs no shared app of a company they are no member of".to_owned(),
    ));
  };
  let (app, view) = seen_app(ground, reader, id).await?;
  let latest = app.latest().ok_or_else(|| Fault::NotFound(format!("the app {id} has no version")))?;

  if view.installed.is_some() {
    return Ok(view);
  }

  if app.withdrawn.is_some() {
    return Err(Fault::Withdrawn(id.to_owned()));
  }

  if !latest.approved() {
    return Err(Fault::AwaitingApproval(id.to_owned()));
  }

  let mut asked = Asked::default();

  if !asked
    .flag(ground, place.person, ORGANISATION.personal_apps.install.key.as_str(), true)
    .await
  {
    return Err(Fault::InstallWithheld);
  }

  if !asked.flag(ground, place.person, &app.setting("offered"), true).await {
    return Err(Fault::NotOffered(id.to_owned()));
  }

  let account = reader.account();

  // Resolve every dependency and pack member before any copy is placed, so a member that cannot be installed leaves
  // nothing of the item behind. Each is named `<publisher>.<name>` and found among the apps the reader sees by that
  // publisher and name — a shared app carries the `{account}-{name}` id, not the `{publisher}-{name}` a built-in
  // shares, so the publisher a dependency names is read off the target's own manifest.
  let resolver = members_of(ground, reader).await?;
  let members = needing(&resolver, ground, &mut asked, place.person, &account, &app).await?;

  for one in members.iter().chain([&app]) {
    if let Some(version) = one.latest() {
      parts::check_names(ground, &account, one, &one.parts(version)).await?;
    }
  }

  for member in &members {
    let Some(version) = member.latest() else {
      continue;
    };

    install_version(ground, &account, member, &version.version, "self", place.company, None).await?;
    settle_one(ground, &account, place.company, &member.id).await;
    write_own(ground, member, place.person, Value::Bool(true)).await?;
  }

  install_version(ground, &account, &app, &latest.version, "self", place.company, None).await?;
  settle_one(ground, &account, place.company, &app.id).await;
  write_own(ground, &app, place.person, Value::Bool(true)).await?;
  entry(ground, reader, id).await
}

/// The apps the reader sees, indexed by the `publisher` and `name` a dependency names. A dependency is
/// `<publisher>.<name>`, the publisher being the name an item's own manifest gives it — not the account the record
/// answers to, which is what a shared app's id carries — so this is how a named member is found. An item naming no
/// publisher is indexed under none and so named by no dependency.
async fn members_of(ground: &Ground, reader: &Reader) -> Result<BTreeMap<(String, String), Kept>, Fault> {
  let account = reader.account();
  let (apps, _) = listed(ground, reader.company(), Some(&account)).await?;
  let mut resolver = BTreeMap::new();

  for kept in apps {
    let publisher = kept
      .latest()
      .and_then(|version| version.extension.as_ref())
      .and_then(|one| one.publisher.clone());

    if let Some(publisher) = publisher {
      resolver.insert((publisher, kept.name.clone()), kept);
    }
  }

  Ok(resolver)
}

/// Every dependency and pack member `app` stands for, and each of theirs in turn, in an order that names a needed
/// item before the item that needs it, leaving out the ones the reader already holds. Each member is looked up in
/// `resolver` by its `<publisher>` and `name`: an item no copy of which is shared with the reader, has no version,
/// was withdrawn, waits for approval or is not offered refuses the whole before anything is placed; members that
/// name one another in a ring — an item naming itself among them — are refused as a cycle (docs/person-nodes.md,
/// 「Installing one」).
async fn needing(
  resolver: &BTreeMap<(String, String), Kept>,
  ground: &Ground,
  asked: &mut Asked,
  person: i64,
  account: &str,
  app: &Kept,
) -> Result<Vec<Kept>, Fault> {
  // A post-order walk over the need-graph: `Enter` reads one item's members and queues them, `Exit` adds the item to
  // the answer once its members are added, so a member stands before its dependent. `open` holds the items on the
  // path now walked, so a member leading back onto it is a cycle; `done` holds every item queued, so a member shared
  // by two dependents (a diamond) is walked once.
  enum Walk {
    Enter(Kept),
    Exit(Kept),
  }

  let mut order = Vec::new();
  let mut done: BTreeSet<String> = BTreeSet::new();
  let mut open: BTreeSet<String> = BTreeSet::new();
  let mut stack = vec![Walk::Exit(app.clone()), Walk::Enter(app.clone())];

  while let Some(walk) = stack.pop() {
    match walk {
      Walk::Exit(one) => {
        open.remove(&one.id);

        if one.id != app.id && !one.installs.contains_key(account) {
          order.push(one);
        }
      }
      Walk::Enter(one) => {
        open.insert(one.id.clone());
        let Some(extension) = one.latest().and_then(|version| version.extension.as_ref()) else {
          continue;
        };

        for member in extension.dependencies.iter().chain(extension.pack.iter()) {
          let (publisher, name) = match member.split_once('.') {
            Some((publisher, name)) => (publisher.to_owned(), name.to_owned()),
            None => {
              return Err(Fault::DependencyMissing(format!(
                "the app {} names the member {member}, which is no <publisher>.<name>",
                one.id
              )));
            }
          };

          // Found among the apps the reader sees, or it is no item shared with them and cannot be installed.
          let Some(seen) = resolver.get(&(publisher, name)).cloned() else {
            return Err(Fault::DependencyMissing(format!(
              "the app {} needs {member}, which is no item shared with you",
              one.id
            )));
          };

          if open.contains(&seen.id) {
            return Err(Fault::DependencyCycle(format!(
              "the app {} needs {member}, which leads back to an app that needs it",
              one.id
            )));
          }

          if done.contains(&seen.id) {
            continue;
          }

          done.insert(seen.id.clone());

          if !seen.installs.contains_key(account) {
            let Some(version) = seen.latest() else {
              return Err(Fault::DependencyMissing(format!(
                "the app {} needs {member}, which has no version",
                one.id
              )));
            };

            if seen.withdrawn.is_some() {
              return Err(Fault::DependencyWithheld(format!(
                "the app {} needs {member}, which was withdrawn",
                one.id
              )));
            }

            if !version.approved() {
              return Err(Fault::DependencyWithheld(format!(
                "the app {} needs {member}, whose newest version waits for a head's approval",
                one.id
              )));
            }

            if !asked.flag(ground, person, &seen.setting("offered"), true).await {
              return Err(Fault::DependencyWithheld(format!(
                "the app {} needs {member}, which is not offered to you",
                one.id
              )));
            }
          }

          stack.push(Walk::Exit(seen.clone()));
          stack.push(Walk::Enter(seen));
        }
      }
    }
  }

  Ok(order)
}

/// The reader's copy moved onto the newest version, what it asks for confirmed by asking.
pub async fn update(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  let Some(place) = reader.member() else {
    return Err(Fault::Forbidden(
      "the administrator holds no copy in a company they are no member of".to_owned(),
    ));
  };
  // An item installed from a repository is read from it again first: what its ref stands on now is shared as a new
  // version, and the copy then moves onto it as any copy does.
  crate::catalogue_github::share_newest(ground, reader, id).await?;
  crate::catalogue_registry::share_newest(ground, reader, id).await?;
  let (app, _) = seen_app(ground, reader, id).await?;
  let account = reader.account();
  let copy = app
    .installs
    .get(&account)
    .ok_or_else(|| Fault::NotFound(format!("the person holds no copy of {id}")))?;
  let latest = app.latest().ok_or_else(|| Fault::NotFound(format!("the app {id} has no version")))?;

  if !latest.approved() {
    return Err(Fault::AwaitingApproval(id.to_owned()));
  }

  if copy.version != latest.version {
    install_version(ground, &account, &app, &latest.version, &copy.how, place.company, Some(&copy.version))
      .await?;
    settle_one(ground, &account, place.company, &app.id).await;
  }

  entry(ground, reader, id).await
}

// The reader's place, the app and their account, where they are a member holding a copy of it.
async fn held_copy<'a>(
  ground: &Ground,
  reader: &'a Reader,
  id: &str,
) -> Result<(&'a Place, Kept, String), Fault> {
  let Some(place) = reader.member() else {
    return Err(Fault::Forbidden(
      "the administrator holds no copy in a company they are no member of".to_owned(),
    ));
  };
  let (app, _) = seen_app(ground, reader, id).await?;
  let account = reader.account();

  if !app.installs.contains_key(&account) {
    return Err(Fault::NotFound(format!("the person holds no copy of {id}")));
  }

  Ok((place, app, account))
}

/// The reader's copy dropped, their own link of the app's `on` turned off so a unit's turning on brings it not back.
pub async fn uninstall(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  let (place, app, account) = held_copy(ground, reader, id).await?;

  own_is_open(ground, &app, place.person).await?;
  write_own(ground, &app, place.person, Value::Bool(false)).await?;
  drop_copy(ground, &account, &app, place.company).await?;
  settle_one(ground, &account, place.company, &app.id).await;
  entry(ground, reader, id).await
}

/// The reader's copy adopted as their own: every item of it that can be, its content pieces let go, and no update
/// reaches it again.
pub async fn adopt(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  let (place, app, account) = held_copy(ground, reader, id).await?;
  let copy = app.installs.get(&account).and_then(|copy| app.version(&copy.version));

  if !copy.is_some_and(|copy| adoptable(&app.parts(copy))) {
    return Err(Fault::Forbidden(format!("{id} holds nothing to adopt as one's own")));
  }

  own_is_open(ground, &app, place.person).await?;
  personal_apps::may_make(ground, &account).await?;

  let held = plugin_hold(&account, &app.id);
  let _held = held.lock().await;
  let app = one(ground, place.company, &app.id).await?;
  let mut standing = parts::standing(ground, &account, &app).await?;

  // The PC is asked for once and its items adopted first, so one not connected leaves every item as it was.
  standing.sort_by_key(|part| !part.on_pc());

  let runner = match standing.iter().any(Part::on_pc) {
    true => Some(personal_apps::runner(ground, &account).await?),
    false => None,
  };

  for part in standing {
    match &runner {
      Some(runner) if part.on_pc() => {
        let adopted =
          personal_apps::ask(runner, &json!({ "owner": account, "adopt": { "tool": part.name } })).await?;

        personal_apps::expect(&adopted, "adopted")?;
        personal_apps::put(ground, &account, &part.name).await?;
      }
      _ => crate::skills::adopt(&ground.roots.data, &account, &part.name)?,
    }
  }

  forget_pieces(ground, &account, &app.key, &[]).await;
  write_own(ground, &app, place.person, Value::Bool(false)).await?;
  kept_json(
    ground,
    &["uninstall", "--company", &place.company.to_string(), &app.id, "--account", &account],
  )
  .await?;
  settle_one(ground, &account, place.company, &app.id).await;
  entry(ground, reader, id).await
}
