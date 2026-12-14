//! The decisions agency hands up (docs/api.md, 「Hooks」). Each point a decision is asked at is a type of
//! its own, which names what it asks, what it is answered, and its default; a consumer registers its
//! answer at the point, and agency asks it there. A point nobody registered at answers its default,
//! never a failure. A consumer across the boundary registers at a point by its name and an address: agency
//! posts each ask to it as JSON and reads its answer back, and a call that fails answers what the point says an
//! unanswered ask stands for, its default unless it says otherwise. A point may declare that its registration
//! outlives a restart: its address is kept in the store's settings and its token in a file under the data root's
//! `env/`, and the server registers it again from them as it starts.

use std::any::{Any, TypeId};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, RwLock};

use credential::Credential;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

/// One point a decision is asked at.
pub trait HookPoint: 'static {
  /// What agency hands the consumer.
  type Ask: Send + 'static;
  /// What the consumer answers.
  type Answer: Send + 'static;
  /// The kebab-case name the point is known by.
  const NAME: &'static str;

  /// Whether a consumer's registration at the point outlives the server's restart.
  const KEPT: bool = false;

  /// What the point answers where nobody registered at it: a default that does nothing.
  fn default_answer(ask: Self::Ask) -> Self::Answer;

  /// What the point answers where a consumer registered at it and did not answer, or answered what does not
  /// read: its default, unless the point needs another.
  fn unanswered(ask: Self::Ask) -> Self::Answer {
    Self::default_answer(ask)
  }
}

/// A registered answer's future.
pub type Answering<A> = Pin<Box<dyn Future<Output = A> + Send>>;

type Registered<H> =
  Arc<dyn Fn(<H as HookPoint>::Ask) -> Answering<<H as HookPoint>::Answer> + Send + Sync>;

/// Every answer registered, by its point. Cloned freely: every clone is the one set of hooks.
#[derive(Clone, Default)]
pub struct Hooks {
  registered: Arc<RwLock<HashMap<TypeId, Box<dyn Any + Send + Sync>>>>,
  // The points a consumer in this process answers: an address may not take one of them over, nor let it go.
  held_here: Arc<RwLock<HashSet<TypeId>>>,
  // The data root agency's own key is read from, where the server set one.
  keyed: Arc<RwLock<Option<PathBuf>>>,
}

impl Hooks {
  /// Every consumer standing on this machine asked under agency's key of `data_root` first, and once more under
  /// the token it registered where it refuses the key 401 or 403; a consumer elsewhere is handed no key.
  pub fn under_key(&self, data_root: &Path) {
    *self.keyed.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(data_root.to_path_buf());
  }

  /// The answer of a consumer in this process at a point, standing in for any registered there before: from now on
  /// no address registers there, nor takes it away.
  pub fn register<H, Answer, Answered>(&self, answer: Answer)
  where
    H: HookPoint,
    Answer: Fn(H::Ask) -> Answered + Send + Sync + 'static,
    Answered: Future<Output = H::Answer> + Send + 'static,
  {
    self
      .held_here
      .write()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .insert(TypeId::of::<H>());
    self.put::<H, _, _>(answer);
  }

  /// Whether a consumer in this process answers the point.
  pub fn held_here<H: HookPoint>(&self) -> bool {
    self
      .held_here
      .read()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .contains(&TypeId::of::<H>())
  }

  // An answer put at a point, by whoever registers it.
  fn put<H, Answer, Answered>(&self, answer: Answer)
  where
    H: HookPoint,
    Answer: Fn(H::Ask) -> Answered + Send + Sync + 'static,
    Answered: Future<Output = H::Answer> + Send + 'static,
  {
    let boxed: Registered<H> = Arc::new(move |ask| Box::pin(answer(ask)));

    self
      .registered
      .write()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .insert(TypeId::of::<H>(), Box::new(boxed));
  }

  /// The point's registered answer taken away, so it answers its default again.
  pub fn unregister<H: HookPoint>(&self) {
    self
      .held_here
      .write()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .remove(&TypeId::of::<H>());
    self
      .registered
      .write()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .remove(&TypeId::of::<H>());
  }

  /// Whether a consumer registered at the point.
  pub fn registered<H: HookPoint>(&self) -> bool {
    self
      .registered
      .read()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .contains_key(&TypeId::of::<H>())
  }

  /// The decision asked at a point: the registered answer's, or the point's default.
  pub async fn ask<H: HookPoint>(&self, ask: H::Ask) -> H::Answer {
    let registered = self
      .registered
      .read()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .get(&TypeId::of::<H>())
      .and_then(|answer| answer.downcast_ref::<Registered<H>>())
      .cloned();

    match registered {
      Some(answer) => answer(ask).await,
      None => H::default_answer(ask),
    }
  }
}

/// A consumer's answer at a point, reached at its address: each ask posted as `{ point, ask }`, under agency's
/// key where the consumer stands on this machine (`Hooks::under_key`), with its token behind the key or alone
/// where no key is sent, and the answer read from the `answer` of what it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
  pub url: String,
  pub token: Option<String>,
}

/// One point a consumer across the boundary may register at, by its name.
pub struct Wired {
  pub name: &'static str,
  pub kept: bool,
  /// Registers the address; refused where a consumer in this process answers the point.
  pub register: fn(&Hooks, Remote) -> Result<(), HeldHere>,
  pub unregister: fn(&Hooks),
  pub registered: fn(&Hooks) -> bool,
  /// Whether a consumer in this process answers the point, so no address takes it over or lets it go.
  pub held_here: fn(&Hooks) -> bool,
}

/// An address refused at a point a consumer in this process answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldHere;

inventory::collect!(Wired);

/// Makes a point one a consumer across the boundary registers at: `crate::wired!(RoomTitle);`
#[macro_export]
macro_rules! wired {
  ($point:ty) => {
    $crate::control::inventory::submit! {
      $crate::hooks::Wired {
        name: <$point as $crate::hooks::HookPoint>::NAME,
        kept: <$point as $crate::hooks::HookPoint>::KEPT,
        register: $crate::hooks::register_remote::<$point>,
        unregister: $crate::hooks::Hooks::unregister::<$point>,
        registered: $crate::hooks::Hooks::registered::<$point>,
        held_here: $crate::hooks::Hooks::held_here::<$point>,
      }
    }
  };
}

/// Every point a consumer across the boundary may register at.
pub fn wired() -> impl Iterator<Item = &'static Wired> {
  inventory::iter::<Wired>.into_iter()
}

/// The point a consumer across the boundary names, where there is one.
pub fn wired_named(name: &str) -> Option<&'static Wired> {
  wired().find(|point| point.name == name)
}

// How long an address is given to answer one ask before the point's unanswered answer stands.
const REMOTE_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// A consumer's address registered at a point: every ask there posted to it. Refused where a consumer in this
/// process answers the point.
pub fn register_remote<H>(hooks: &Hooks, remote: Remote) -> Result<(), HeldHere>
where
  H: HookPoint,
  H::Ask: Serialize,
  H::Answer: DeserializeOwned,
{
  if hooks.held_here::<H>() {
    return Err(HeldHere);
  }

  let client = reqwest::Client::builder().timeout(REMOTE_WAIT).build().unwrap_or_default();
  let remote = Arc::new(remote);
  // The cell alone, so the answer kept in the hooks does not hold the hooks.
  let keyed = hooks.keyed.clone();

  hooks.put::<H, _, _>(move |ask: H::Ask| {
    let (client, remote) = (client.clone(), remote.clone());
    let keyed = keyed.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();

    // The ask is written out before anything is awaited, and kept for the default.
    let body = serde_json::to_value(&ask).map(|ask| json!({ "point": H::NAME, "ask": ask }));

    async move {
      let answered = match body {
        Ok(body) => asked::<H>(&client, &remote, keyed, &body).await,
        Err(why) => Err(why.to_string()),
      };

      match answered {
        Ok(answer) => answer,
        Err(why) => {
          eprintln!(
            "hook {}: {} did not answer ({why}); its unanswered default stands",
            H::NAME,
            remote.url
          );
          H::unanswered(ask)
        }
      }
    }
  });

  Ok(())
}

// Whether an address names this machine by its loopback, the one place agency's key is sent to.
fn on_this_machine(address: &str) -> bool {
  match reqwest::Url::parse(address).ok().as_ref().and_then(reqwest::Url::host) {
    Some(url::Host::Domain(name)) => name == "localhost",
    Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
    Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
    None => false,
  }
}

async fn asked<H>(
  client: &reqwest::Client,
  remote: &Remote,
  keyed: Option<PathBuf>,
  body: &serde_json::Value,
) -> Result<H::Answer, String>
where
  H: HookPoint,
  H::Answer: DeserializeOwned,
{
  const CONSUMER: &str = "consumer of a hook";

  let key = keyed
    .filter(|_| on_this_machine(&remote.url))
    .and_then(|root| tool_call::account_service::identity_key(&root));
  let credential = match key {
    Some(key) => Some(Credential::new(CONSUMER, key).or_old(remote.token.clone())),
    None => remote.token.clone().map(|token| Credential::new(CONSUMER, token)),
  };
  let answer = credential::send(credential.as_ref(), client.post(&remote.url).json(body))
    .await
    .map_err(|why| why.to_string())?;
  let status = answer.status();

  if !status.is_success() {
    return Err(format!("it answered {status}"));
  }

  let mut body: serde_json::Value = answer.json().await.map_err(|why| why.to_string())?;

  serde_json::from_value(body["answer"].take()).map_err(|why| why.to_string())
}

/// The settings family a kept registration is written under, by its point.
pub const KEPT_PREFIX: &str = "hook_kept:";

/// Where a kept registration's token stands under the data root.
pub fn kept_token_path(data_root: &std::path::Path, point: &str) -> std::path::PathBuf {
  data_root.join("env").join("agency-hooks").join(format!("{point}.token"))
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
  url: String,
  #[serde(default)]
  token_file: Option<String>,
}

/// A registration kept to outlive a restart: its address in the settings, its token in its own private file.
pub async fn keep<C: sea_orm::ConnectionTrait>(
  db: &C,
  data_root: &std::path::Path,
  point: &str,
  remote: &Remote,
) -> Result<(), crate::Refusal> {
  let token_file = match &remote.token {
    Some(token) => {
      let path = kept_token_path(data_root, point);
      let folder = path.parent().expect("a kept token stands in a folder");

      std::fs::create_dir_all(folder)
        .map_err(|why| crate::Refusal::failed(format!("{}: {why}", folder.display())))?;
      agent_host::disk::private_file(&path)
        .and_then(|mut file| std::io::Write::write_all(&mut file, token.as_bytes()))
        .map_err(|why| crate::Refusal::failed(format!("{}: {why}", path.display())))?;
      Some(path.to_string_lossy().into_owned())
    }
    None => {
      match std::fs::remove_file(kept_token_path(data_root, point)) {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => {
          return Err(crate::Refusal::failed(why.to_string()));
        }
        _ => {}
      }

      None
    }
  };
  let kept = Kept {
    url: remote.url.clone(),
    token_file,
  };

  crate::queue::settings::set(db, &format!("{KEPT_PREFIX}{point}"), &json!(kept).to_string()).await
}

/// A kept registration let go: its setting and its token file.
pub async fn forget<C: sea_orm::ConnectionTrait>(
  db: &C,
  data_root: &std::path::Path,
  point: &str,
) -> Result<(), crate::Refusal> {
  crate::queue::settings::forget(db, &format!("{KEPT_PREFIX}{point}")).await?;

  match std::fs::remove_file(kept_token_path(data_root, point)) {
    Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(crate::Refusal::failed(why.to_string())),
    _ => Ok(()),
  }
}

/// Whether the store keeps a registration at a point.
pub async fn is_kept<C: sea_orm::ConnectionTrait>(db: &C, point: &str) -> Result<bool, crate::Refusal> {
  Ok(crate::queue::settings::get(db, &format!("{KEPT_PREFIX}{point}")).await?.is_some())
}

/// Every kept registration registered again, as the server starts: how many were.
pub async fn restore<C: sea_orm::ConnectionTrait>(hooks: &Hooks, db: &C) -> Result<usize, crate::Refusal> {
  restored_of(hooks, db, wired().filter(|point| point.kept)).await
}

/// The kept registrations another process took or let go brought into these hooks, for a process beside the
/// server: every point no consumer here answers is registered as the store keeps it, and let go where it keeps
/// none. Answers how many stand.
pub async fn follow_kept<C: sea_orm::ConnectionTrait>(
  hooks: &Hooks,
  db: &C,
) -> Result<usize, crate::Refusal> {
  let mut kept = vec![];

  for point in wired().filter(|point| point.kept && !(point.held_here)(hooks)) {
    if is_kept(db, point.name).await? {
      kept.push(point);
    } else {
      (point.unregister)(hooks);
    }
  }

  restored_of(hooks, db, kept.into_iter()).await
}

async fn restored_of<C: sea_orm::ConnectionTrait>(
  hooks: &Hooks,
  db: &C,
  points: impl Iterator<Item = &'static Wired>,
) -> Result<usize, crate::Refusal> {
  let mut restored = 0;

  for point in points {
    let Some(text) = crate::queue::settings::get(db, &format!("{KEPT_PREFIX}{}", point.name)).await? else {
      continue;
    };
    let Ok(kept) = serde_json::from_str::<Kept>(&text) else {
      eprintln!("hook {}: its kept registration does not read; it is not registered", point.name);
      continue;
    };
    let token = kept
      .token_file
      .as_deref()
      .and_then(|file| std::fs::read_to_string(file).ok())
      .map(|token| token.trim().to_owned())
      .filter(|token| !token.is_empty());

    let remote = Remote {
      url: kept.url,
      token,
    };

    if (point.register)(hooks, remote).is_err() {
      println!(
        "hook {}: a consumer in this process answers it; its kept address is not registered",
        point.name
      );
      continue;
    }

    restored += 1;
  }

  Ok(restored)
}
