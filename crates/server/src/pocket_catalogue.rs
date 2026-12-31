//! The tool host serves the marketplace catalogue (docs/api.md, 「Calls agency makes」): agency registers itself as
//! its receiver of installed items, hands over what it still keeps of the catalogue, hands the settings the host
//! judges by over to its declaring, and asks it first to keep an account's copies.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bmo_pocket_client::catalogue::{
  CatalogueHandover, CatalogueHandoverAnswer, Handed, HandoverCounts, ItemReceiver, RegistryRow,
  RepositoryRow,
};
use bmo_pocket_client::{ErrorCode, Failure, Pocket};
use policy::person_nodes::PERSON_NODES;
use reqwest::Method;
use sea_orm::QueryResult;
use store::all;
use tokio::sync::Mutex;

use crate::clock::every;
use crate::lines::token::issuer_pocket;
use crate::places::Ground;
use crate::{apps, catalogue, catalogue_index, chain};

/// What the passes before have settled: the line last said, and whether the settings' declaring was taken.
#[derive(Default)]
pub struct Registrar {
  said: String,
  declared: bool,
}

/// The registration on its clock, for the server of the machine's own data root, and the copies' keeping
/// (docs/person-nodes.md, 「Keeping the copies」).
pub fn stand(ground: &Arc<Ground>, address: SocketAddr) {
  let period = Duration::from_secs(PERSON_NODES.copies_seconds);
  let copies = ground.clone();

  tokio::spawn(async move {
    every("shared apps' copies", period, period, move || {
      let ground = copies.clone();

      async move { catalogue::pass(&ground).await }
    })
    .await
  });

  // A server on a copy of the data root or a test's receives nothing for the machine's tool host.
  if !ground.roots.own_data_root() || ground.testing() {
    return;
  }

  let registered = ground.clone();
  let registrar = Arc::new(Mutex::new(Registrar::default()));

  tokio::spawn(async move {
    every("tool host's catalogue", Duration::ZERO, period, move || {
      let (ground, registrar) = (registered.clone(), registrar.clone());

      async move {
        registrar.lock().await.pass(&ground, address).await;
        Ok(())
      }
    })
    .await
  });
}

impl Registrar {
  /// One registration: the line it came to is logged where it differs from the last one.
  pub async fn pass(&mut self, ground: &Ground, address: SocketAddr) -> Option<String> {
    let said = match register(ground, address).await {
      Ok(Some(answer)) => counted(&answer),
      Ok(None) => return None,
      Err(why) => format!("the tool host did not take the catalogue: {why}"),
    };

    if !self.declared {
      match chain::declare_pocket(&apps::service(ground)).await {
        Ok(()) => self.declared = true,
        Err(why) if said != self.said => eprintln!("agency: {why}"),
        Err(_) => {}
      }
    }

    if said == self.said {
      return None;
    }

    eprintln!("agency: {said}");
    self.said.clone_from(&said);
    Some(said)
  }
}

// The receiver registered and the handover made: none where there is no host to ask or it has no such route.
async fn register(ground: &Ground, address: SocketAddr) -> Result<Option<CatalogueHandoverAnswer>, String> {
  let Some(pocket) = issuer_pocket(ground) else {
    return Ok(None);
  };
  let receiver = ItemReceiver {
    address: format!("http://{address}"),
  };

  match pocket.set_item_receiver(&receiver).await {
    Ok(()) => {}
    Err(Failure::Refused { error, .. }) if error.code == ErrorCode::NoRoute => return Ok(None),
    Err(why) => return Err(why.to_string()),
  }

  let handover = handover(ground).await?;

  pocket.hand_over_catalogue(&handover).await.map(Some).map_err(|why| why.to_string())
}

// What agency keeps of the catalogue: the origins of the installs and the list setting, left out where none is kept.
async fn handover(ground: &Ground) -> Result<CatalogueHandover, String> {
  let github = rows(
    ground,
    r#"SELECT "company", "item", "repository", "git_ref", "commit", "account", "checked_at", "upstream",
              "waiting", "listed"
       FROM "catalogue_github" ORDER BY "company", "item""#,
    |row| {
      Ok(RepositoryRow {
        repository: row.try_get("", "repository")?,
        git_ref: row.try_get("", "git_ref")?,
        commit: row.try_get("", "commit")?,
        account: row.try_get("", "account")?,
        checked_at: row.try_get("", "checked_at")?,
        upstream: row.try_get("", "upstream")?,
        waiting: row.try_get::<i64>("", "waiting")? != 0,
        listed: row.try_get::<i64>("", "listed")? != 0,
      })
    },
  )
  .await?;
  let registry = rows(
    ground,
    r#"SELECT "company", "item", "registry", "publisher", "slug", "version", "source_hash", "verdict",
              "account", "checked_at", "upstream", "waiting"
       FROM "catalogue_registry" ORDER BY "company", "item""#,
    |row| {
      Ok(RegistryRow {
        registry: row.try_get("", "registry")?,
        publisher: row.try_get("", "publisher")?,
        slug: row.try_get("", "slug")?,
        version: row.try_get("", "version")?,
        source_hash: row.try_get("", "source_hash")?,
        verdict: row.try_get("", "verdict")?,
        account: row.try_get("", "account")?,
        checked_at: row.try_get("", "checked_at")?,
        upstream: row.try_get("", "upstream")?,
        waiting: row.try_get::<i64>("", "waiting")? != 0,
      })
    },
  )
  .await?;
  let indexes = catalogue_index::kept_setting(&ground.db)
    .await?
    .map(|kept| serde_json::to_value(kept).and_then(serde_json::from_value))
    .transpose()
    .map_err(|why| format!("the list setting does not hand over: {why}"))?;

  Ok(CatalogueHandover {
    github,
    registry,
    indexes,
  })
}

async fn rows<T>(
  ground: &Ground,
  query: &str,
  read: impl Fn(&QueryResult) -> Result<T, sea_orm::DbErr>,
) -> Result<Vec<Handed<T>>, String> {
  let unread = |why: sea_orm::DbErr| format!("an origin was not read: {why}");
  let found = all(&ground.db, query, vec![]).await.map_err(|why| why.to_string())?;

  found
    .iter()
    .map(|row| {
      Ok(Handed {
        company: row.try_get("", "company").map_err(unread)?,
        item: row.try_get("", "item").map_err(unread)?,
        row: read(row).map_err(unread)?,
      })
    })
    .collect()
}

fn counted(answer: &CatalogueHandoverAnswer) -> String {
  let of = |name: &str, counts: HandoverCounts| {
    let HandoverCounts {
      given,
      held,
      kept,
      missing,
    } = counts;

    format!("{name} {given} given, {held} held, {kept} kept, {missing} missing")
  };

  format!(
    "catalogue handed over to the tool host: {}; {}; {}",
    of("repositories", answer.github),
    of("registries", answer.registry),
    of("lists", answer.indexes)
  )
}

/// The accounts' copies kept in the background, by the tool host where it does, else by agency.
pub fn spawn_keep(ground: &Arc<Ground>, accounts: Vec<String>) {
  let wait = Duration::from_secs(PERSON_NODES.keep_wait_seconds);

  for account in accounts {
    let ground = ground.clone();

    tokio::spawn(async move {
      if let Some(Err(why)) = keep(&ground, &account, wait).await {
        eprintln!("catalogue: the copies of account {account} were not kept: {why}");
      }
    });
  }
}

/// One account's copies kept: the tool host is asked first, and waited on no longer than `wait`. None where it
/// kept them; anything but its success leaves the keeping to agency, whose outcome is answered.
pub async fn keep(ground: &Ground, account: &str, wait: Duration) -> Option<Result<(), String>> {
  if let Some(pocket) = issuer_pocket(ground)
    && kept_by(&pocket, account, wait).await
  {
    return None;
  }

  Some(catalogue::keep(ground, account).await)
}

async fn kept_by(pocket: &Pocket, account: &str, wait: Duration) -> bool {
  let path = format!("/catalogue/{account}/keep");
  let asked = tokio::time::timeout(wait, pocket.ask(Method::POST, &path, None)).await;

  matches!(asked, Ok(Ok(reply)) if reply.status.is_success())
}
