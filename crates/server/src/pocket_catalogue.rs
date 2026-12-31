//! The tool host serves the marketplace catalogue (docs/api.md, 「Calls agency makes」): agency registers itself as
//! its receiver of installed items, asks it to keep an account's copies, and reads what an account has installed.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use bmo_pocket_client::catalogue::{CatalogueInstalled, CatalogueInstalledList, ItemReceiver};
use bmo_pocket_client::{ErrorCode, Failure, Pocket};
use policy::person_nodes::PERSON_NODES;
use reqwest::Method;

use crate::clock::every;
use crate::lines::token::issuer_pocket;
use crate::places::Ground;

// The nodes heard at the last pass, so a PC heard again is one that was not among them.
static HEARD: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Default::default);

// The accounts whose keeping the tool host did not answer, by their data root; each is asked again at the next pass.
static OWED: LazyLock<Mutex<BTreeSet<(PathBuf, String)>>> = LazyLock::new(Default::default);

/// What the pass before has said, so a line is logged where it differs.
#[derive(Default)]
pub struct Registrar {
  said: String,
}

/// The registration on its clock, for the server of the machine's own data root, and the copies' keeping
/// (docs/person-nodes.md, 「Installed items」).
pub fn stand(ground: &Arc<Ground>, address: SocketAddr) {
  let period = Duration::from_secs(PERSON_NODES.copies_seconds);
  let copies = ground.clone();

  tokio::spawn(async move {
    every("shared apps' copies", period, period, move || {
      let ground = copies.clone();

      async move { pass(&ground).await }
    })
    .await
  });

  // A server on a copy of the data root or a test's receives nothing for the machine's tool host.
  if !ground.roots.own_data_root() || ground.testing() {
    return;
  }

  let registered = ground.clone();
  let registrar = Arc::new(tokio::sync::Mutex::new(Registrar::default()));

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
      Ok(true) => "the tool host places installed items through this server".to_owned(),
      Ok(false) => return None,
      Err(why) => format!("the tool host did not take the catalogue's receiver: {why}"),
    };

    if said == self.said {
      return None;
    }

    eprintln!("agency: {said}");
    self.said.clone_from(&said);
    Some(said)
  }
}

// The receiver registered: not where there is no host to ask or it has no such route.
async fn register(ground: &Ground, address: SocketAddr) -> Result<bool, String> {
  let Some(pocket) = issuer_pocket(ground) else {
    return Ok(false);
  };
  let receiver = ItemReceiver {
    address: format!("http://{address}"),
  };

  match pocket.set_item_receiver(&receiver).await {
    Ok(()) => Ok(true),
    Err(Failure::Refused { error, .. }) if error.code == ErrorCode::NoRoute => Ok(false),
    Err(why) => Err(why.to_string()),
  }
}

/// One pass of the copies' keeping: each account whose PC's link is heard now and was not at the last pass, and each
/// still owed one, has its copies kept, in the background.
pub async fn pass(ground: &Arc<Ground>) -> Result<(), String> {
  let nodes = crate::person_nodes::every(&ground.db).await.map_err(|why| why.detail)?;
  let mut heard_now = BTreeSet::new();
  let mut fresh = BTreeSet::new();

  for node in nodes {
    if crate::watches::links::link_heard(&ground.roots.data, &node.node) {
      if !locked(&HEARD).contains(&node.node) {
        fresh.insert(node.owner_account.clone());
      }

      heard_now.insert(node.node);
    }
  }

  *locked(&HEARD) = heard_now;

  locked(&OWED).retain(|(root, account)| {
    let ours = *root == ground.roots.data;

    if ours {
      fresh.insert(account.clone());
    }

    !ours
  });

  spawn_keep(ground, fresh.into_iter().collect());
  Ok(())
}

fn locked<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
  held.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The account whose copies are kept again as an agent's brain is born (docs/supervisors.md, 「Adding and removing
/// a supervisor」): its owner's, where the brain was newly made, so a memory pack no holder could stand before the
/// account owned a brain stands in it; none where the brain was kept, is not deployed or failed, or it has no owner.
pub fn kept_on_birth(birth: bmo_agency_client::BrainBirth, owner: Option<i64>) -> Option<String> {
  (birth == bmo_agency_client::BrainBirth::Made)
    .then_some(owner)
    .flatten()
    .map(|owner| owner.to_string())
}

/// The accounts' copies kept in the background by the tool host.
pub fn spawn_keep(ground: &Arc<Ground>, accounts: Vec<String>) {
  let wait = Duration::from_secs(PERSON_NODES.keep_wait_seconds);

  for account in accounts {
    let ground = ground.clone();

    tokio::spawn(async move { keep(&ground, &account, wait).await });
  }
}

/// One account's copies kept by the tool host, waited on no longer than `wait`. One it did not answer, or failed
/// at, is owed to the next pass; what it refused is not asked again.
pub async fn keep(ground: &Ground, account: &str, wait: Duration) {
  let Some(pocket) = issuer_pocket(ground) else {
    return;
  };
  let path = format!("/catalogue/{account}/keep");
  let (why, owed) = match tokio::time::timeout(wait, pocket.ask(Method::POST, &path, None)).await {
    Ok(Ok(reply)) if reply.status.is_success() => return,
    Ok(Ok(reply)) => (format!("answered {}", reply.status), reply.status.is_server_error()),
    Ok(Err(why)) => (why.to_string(), true),
    Err(_) => ("did not answer in time".to_owned(), true),
  };

  eprintln!("catalogue: the copies of account {account} were not kept: the tool host {why}");

  if owed {
    locked(&OWED).insert((ground.roots.data.clone(), account.to_owned()));
  }
}

// One reading of the account's catalogue, waited on no longer than a person waits at a screen.
async fn read(pocket: &Pocket, path: &str) -> Result<bmo_pocket_client::transport::Reply, String> {
  let wait = Duration::from_secs(PERSON_NODES.catalogue_read_seconds);
  let reply = tokio::time::timeout(wait, pocket.ask(Method::GET, path, None))
    .await
    .map_err(|_| "the tool host did not answer in time".to_owned())?
    .map_err(|why| why.to_string())?;

  if !reply.status.is_success() {
    return Err(format!("the tool host answered {}", reply.status));
  }

  Ok(reply)
}

/// The personas and voices installed for the account, as the tool host's catalogue titles and pictures them.
pub async fn installed(ground: &Ground, account: &str) -> Result<Vec<CatalogueInstalled>, String> {
  let pocket = issuer_pocket(ground).ok_or("there is no tool host to ask")?;
  let reply = read(&pocket, &format!("/catalogue/{account}/installed")).await?;

  serde_json::from_slice::<CatalogueInstalledList>(&reply.body)
    .map(|list| list.items)
    .map_err(|why| format!("the tool host's installed items do not read: {why}"))
}

/// A picture of an app of the account's catalogue, its type and bytes.
pub async fn picture(
  ground: &Ground,
  account: &str,
  app: &str,
  sha256: &str,
) -> Result<(String, Vec<u8>), String> {
  let pocket = issuer_pocket(ground).ok_or("there is no tool host to ask")?;
  let reply = read(&pocket, &format!("/catalogue/{account}/apps/{app}/pictures/{sha256}")).await?;
  let kind = reply
    .headers
    .get(reqwest::header::CONTENT_TYPE)
    .and_then(|kind| kind.to_str().ok())
    .ok_or("the picture names no type")?;

  Ok((kind.to_owned(), reply.body.to_vec()))
}
