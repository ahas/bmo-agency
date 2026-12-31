//! Each person's copies kept to what the chain and the catalogue say as their PC is heard.

use bmo_agency_client::CatalogueIcon;
use policy::organisation::ORGANISATION;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use store::all;

use super::{
  Asked, Fault, Kept, KeptVersion, Part, drop_copy, install_version, kept_picture, listed, one, place_of,
};
use crate::catalogue_pictures;
use crate::control::Refused;
use crate::installed_items::{PERSONA, VOICE, settle_lessons, settle_voices};
use crate::personal_apps::Fault as AppFault;
use crate::places::Ground;
use crate::{chain, personal_apps};

// One keeping of an account's copies at a time: a keeping asked while one runs waits for it, then keeps again.
static KEEPING: LazyLock<std::sync::Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>> =
  LazyLock::new(Default::default);

/// The account whose copies are kept again as an agent's brain is born (docs/supervisors.md, 「Adding and removing
/// a supervisor」): its owner's, where the brain was newly made, so a memory pack no holder could stand before the
/// account owned a brain stands in it; none where the brain was kept, is not deployed or failed, or it has no owner.
pub fn kept_on_birth(birth: bmo_agency_client::BrainBirth, owner: Option<i64>) -> Option<String> {
  (birth == bmo_agency_client::BrainBirth::Made)
    .then_some(owner)
    .flatten()
    .map(|owner| owner.to_string())
}

/// The accounts' copies kept in the background, each account's keepings one at a time (「keep」); what fails is
/// logged, since nobody waits on it.
pub fn spawn_keep(ground: &Arc<Ground>, accounts: Vec<String>) {
  for account in accounts {
    let ground = ground.clone();

    tokio::spawn(async move {
      if let Err(why) = keep(&ground, &account).await {
        eprintln!("catalogue: the copies of account {account} were not kept: {why}");
      }
    });
  }
}

/// The person's copies kept to what the chain and the catalogue say (docs/person-nodes.md, 「Keeping the copies」):
/// a copy no longer offered taken away, one on an older version moved where the newest asks for nothing more, and one
/// a unit turned on for them installed where they hold none. Nothing of an app or an MCP server is done where their PC
/// has no runner; their skills stand at home and are kept whatever their PC is.
pub async fn keep(ground: &Ground, account: &str) -> Result<(), String> {
  let held = KEEPING
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .entry(account.to_owned())
    .or_default()
    .clone();
  let _held = held.lock().await;

  keep_now(ground, account).await
}

async fn keep_now(ground: &Ground, account: &str) -> Result<(), String> {
  let said = |fault: Fault| Refused::from(fault).error;
  let person: i64 = account.parse().map_err(|_| format!("{account} is no person's account"))?;
  let pc = personal_apps::runner(ground, account).await.is_ok();

  let place = place_of(ground, person).await.map_err(said)?;
  let (apps, _) = listed(ground, place.company, None).await.map_err(said)?;
  let mut asked = Asked::default();
  let may_install = asked.flag(ground, person, ORGANISATION.personal_apps.install.key.as_str(), true).await;

  for app in &apps {
    let Some(latest) = app.latest() else { continue };
    let copy = app.installs.get(account);
    let from = copy.and_then(|copy| app.version(&copy.version));
    // A copy is taken away only on the chain's word that the app is no longer offered, never on its silence.
    let Ok(offered) = asked.resolved(ground, person, &app.setting("offered")).await else {
      continue;
    };
    let offered = chain::flag(offered.as_ref(), true);
    // Nothing that stands or would stand on the PC is touched while it is not heard.
    let on_pc = |version: &KeptVersion| app.parts(version).iter().any(Part::on_pc);
    let needs_pc = match copy {
      // A recall waits for the PC only where all the copy holds is there: a skill or a prompt goes whatever it is.
      Some(_) if !offered => from.is_some_and(|from| app.parts(from).iter().all(Part::on_pc)),
      Some(_) => from.is_some_and(on_pc) || on_pc(latest),
      None => on_pc(latest),
    };

    if needs_pc && !pc {
      continue;
    }

    let done = match copy {
      Some(_) if !offered => drop_copy(ground, account, app, place.company).await,
      Some(copy) if copy.version != latest.version && latest.approved() => {
        if from.is_none_or(|from| app.grows(from, latest)) {
          Ok(())
        } else {
          install_version(
            ground,
            account,
            app,
            &latest.version,
            &copy.how,
            place.company,
            Some(&copy.version),
          )
          .await
        }
      }
      Some(_) => Ok(()),
      None => {
        let on = asked.resolved(ground, person, &app.setting("on")).await.ok().flatten();
        let by_unit = on.as_ref().is_some_and(|on| {
          on["value"] == true && on["from"].as_str().is_some_and(|from| from.starts_with("unit:"))
        });

        if by_unit && offered && may_install && app.withdrawn.is_none() && latest.approved() {
          install_version(ground, account, app, &latest.version, "unit", place.company, None).await
        } else {
          Ok(())
        }
      }
    };

    if let Err(fault) = done {
      eprintln!("catalogue: {account}'s copy of {} was not kept: {}", app.id, said(fault));
    }
  }

  // The copies as they now stand decide whose brains hold each item's memory pack.
  let (apps, _) = listed(ground, place.company, None).await.map_err(said)?;
  settle_packs(ground, account, &apps).await;
  settle_voices(ground, account).await;

  Ok(())
}

// One item's memory pack and the account's installed voices settled as its copy now stands, after a change the
// person asked for.
pub(super) async fn settle_one(ground: &Ground, account: &str, company: i64, id: &str) {
  if let Ok(app) = one(ground, company, id).await {
    settle_packs(ground, account, std::slice::from_ref(&app)).await;
  }

  settle_voices(ground, account).await;
}

/// Each item's memory pack held as the account's copy of it now stands (「settle_lessons」).
async fn settle_packs(ground: &Ground, account: &str, apps: &[Kept]) {
  for app in apps {
    // A persona once stood in the brain, so a plugin carrying one has its holder settled still.
    let content = app
      .versions
      .iter()
      .any(|version| app.parts(version).iter().any(|part| part.kind == PERSONA));

    if !content && !app.versions.iter().any(|version| !version.memories.is_empty()) {
      continue;
    }

    let memories = app
      .installs
      .get(account)
      .and_then(|copy| app.version(&copy.version))
      .map(|version| version.memories.as_slice())
      .unwrap_or_default();

    settle_lessons(ground, account, &app.key, memories).await;
  }
}

// Which nodes' links were heard at the last pass, so a node heard again is kept once.
static HEARD: LazyLock<std::sync::Mutex<BTreeSet<String>>> = LazyLock::new(Default::default);
static PERSONAS_KEPT: AtomicBool = AtomicBool::new(false);

/// One pass of the copies' keeping: each account whose PC's link is heard now and was not at the last pass has its
/// copies kept, in the background.
pub async fn pass(ground: &Arc<Ground>) -> Result<(), String> {
  let nodes = crate::person_nodes::every(&ground.db).await.map_err(|why| why.detail)?;
  let mut heard_now = BTreeSet::new();
  let mut fresh = Vec::new();

  for node in nodes {
    if crate::watches::links::link_heard(&ground.roots.data, &node.node) {
      heard_now.insert(node.node.clone());

      if !HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&node.node) {
        fresh.push(node.owner_account.clone());
      }
    }
  }

  *HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = heard_now;

  // A persona stood in a brain by an earlier release goes at that account's next keeping, which an account with no
  // PC has none of unasked, so each start keeps every persona's holder once.
  if !PERSONAS_KEPT.load(Ordering::Relaxed) {
    let holders = all(
      &ground.db,
      r#"SELECT DISTINCT "account" FROM "catalogue_pieces" WHERE "kind" = $1"#,
      vec![PERSONA.into()],
    )
    .await
    .map_err(|why| why.to_string())?;

    for row in holders {
      let account: String = row.try_get("", "account").map_err(|why| why.to_string())?;

      if !fresh.contains(&account) {
        fresh.push(account);
      }
    }

    PERSONAS_KEPT.store(true, Ordering::Relaxed);
  }
  crate::pocket_catalogue::spawn_keep(ground, fresh);
  Ok(())
}

/// One persona or voice installed for an account.
pub(crate) struct Installed {
  pub kind: String,
  pub item: String,
  /// Its titles by locale, as the catalogue records them.
  pub titles: BTreeMap<String, String>,
  /// The id of the plugin holding it.
  pub app: String,
  pub icon: Option<CatalogueIcon>,
}

/// The personas and voices standing for the account, each with the titles the catalogue gives it.
pub(crate) async fn installed_choices(ground: &Ground, account: &str) -> Result<Vec<Installed>, Fault> {
  let person: i64 = account
    .parse()
    .map_err(|_| Fault::BadRequest(format!("{account} is no person's account")))?;
  let standing: BTreeSet<String> = all(
    &ground.db,
    r#"SELECT "item" FROM "catalogue_pieces" WHERE "account" = $1 AND "kind" IN ($2, $3)"#,
    vec![account.into(), PERSONA.into(), VOICE.into()],
  )
  .await
  .and_then(|rows| rows.iter().map(|row| Ok(row.try_get::<String>("", "item")?)).collect())
  .map_err(|why| Fault::App(AppFault::Refused(format!("the pieces were not read: {why}"))))?;

  if standing.is_empty() {
    return Ok(Vec::new());
  }

  let (apps, _) = listed(ground, place_of(ground, person).await?.company, None).await?;
  let mut installed = Vec::new();

  for app in &apps {
    let Some(version) = app.installs.get(account).and_then(|copy| app.version(&copy.version)) else {
      continue;
    };

    for part in app.parts(version) {
      let item = part.piece(&app.key);

      if standing.contains(&item) {
        installed.push(Installed {
          kind: part.kind,
          item,
          titles: part.titles,
          app: app.id.clone(),
          icon: app.listing.icon.clone(),
        });
      }
    }
  }

  Ok(installed)
}

/// The picture of a persona standing for the account, its plugin's icon: none where the account holds no such
/// persona or its plugin's icon is no file.
pub(crate) async fn persona_picture(
  ground: &Ground,
  account: &str,
  item: &str,
) -> Result<Option<(String, Vec<u8>)>, Fault> {
  let held = installed_choices(ground, account).await?;
  let Some(persona) = held.into_iter().find(|one| one.kind == PERSONA && one.item == item) else {
    return Ok(None);
  };
  let Some(icon) = persona.icon else {
    return Ok(None);
  };

  if let Some(svg) = icon.svg {
    return Ok(Some((catalogue_pictures::SVG.to_owned(), svg.into_bytes())));
  }

  let Some(picture) = icon.picture else {
    return Ok(None);
  };
  let person = account
    .parse()
    .map_err(|_| Fault::BadRequest(format!("{account} is no person's account")))?;
  let company = place_of(ground, person).await?.company;

  kept_picture(ground, company, &persona.app, &picture.sha256).await.map(Some)
}
