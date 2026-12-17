//! A send re-attached to by its caller's key (docs/api.md, 「sessions」; docs/sessions.md, 「A restart hands
//! the session over」). A send naming a key holds its send under it: the sends standing under a key — those
//! this server sent and those it picked up at its start — are held here, each with the one answer every
//! caller waiting on it is given once it settles, and a keyed send's end is kept in the settings for the
//! span the policy names, so a repeat after the end, after a restart of either side, is answered with it
//! rather than sending it again.

use std::collections::HashMap;
use std::sync::Mutex;

use agent_session::{Fault, FaultKind, Outcome, SendEnd};
use policy::send_keys::SEND_KEYS;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::now_ms;
use crate::queue::settings;

/// The settings family a keyed send's end is kept under, by its session and its key.
pub const PREFIX: &str = "send_end:";

/// What a keyed send's end is kept as: the session and the key it stands under, the end, any refusal,
/// and when it ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptEnd {
  pub session: String,
  pub key: String,
  pub end: SendEnd,
  /// The prefix the command went out under, which the end leaves out of its own serialization.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prefix: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub refused: Option<String>,
  pub at: i64,
}

impl KeptEnd {
  /// A send's end as it is kept under its session and key.
  pub fn of(session: &str, key: &str, end: &SendEnd) -> Self {
    Self {
      session: session.to_owned(),
      key: key.to_owned(),
      end: end.clone(),
      prefix: end.prefix.clone(),
      refused: None,
      at: now_ms(),
    }
  }

  /// The end of a send the backend refused once it had begun, its `refused` naming the fault's code,
  /// so a caller of the send tells the refusal from a send that ran and failed.
  pub fn refused(mut self, kind: FaultKind) -> Self {
    self.refused = Some(kind.code().to_owned());
    self
  }

  /// The send's answer for this end.
  pub fn answer(&self) -> Value {
    let mut whole = serde_json::to_value(&self.end).unwrap_or_default();

    if let Some(prefix) = self.prefix.as_ref().or(self.end.prefix.as_ref()) {
      whole["prefix"] = json!(prefix);
    }

    if let Some(refused) = &self.refused {
      whole["refused"] = json!(refused);
    }

    whole
  }
}

/// An outcome as the send answers it.
pub fn outcome_word(outcome: Outcome) -> String {
  format!("{outcome:?}").to_lowercase()
}

/// How a send standing under a key settled: its end, or the refusal its send met before it began.
#[derive(Clone, Debug)]
pub enum Settled {
  Ended(Box<KeptEnd>),
  Refused(Fault),
}

/// A send's claim on its key: the send standing under it to wait on, its end as kept, or the key held for a
/// send this send now begins, whose settling it waits on.
pub enum Claim {
  Standing(Waiting),
  Kept(Box<KeptEnd>),
  New(Waiting),
}

/// A wait on the send standing under a key.
pub struct Waiting(watch::Receiver<Option<Settled>>);

impl Waiting {
  /// How the send settled, once it has; none where the send was let go of with no settling, which the
  /// process ending is.
  pub async fn settled(mut self) -> Option<Settled> {
    let settled = self.0.wait_for(Option::is_some).await.map(|settled| settled.clone());

    settled.unwrap_or_else(|_| self.0.borrow().clone())
  }
}

// The sends standing under their keys, each by its session and key with the answer its callers wait on.
type Standing = HashMap<(String, String), watch::Sender<Option<Settled>>>;

/// The sends standing under their callers' keys in this process, by session and key.
#[derive(Default)]
pub struct SendKeys {
  standing: Mutex<Standing>,
}

impl SendKeys {
  fn standing(&self) -> std::sync::MutexGuard<'_, Standing> {
    self.standing.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
  }

  /// A send's claim on its key: attached to the send standing under it, answered with its end where one is
  /// kept, or holding the key for the send it begins. The key is held before the store is read, so two sends
  /// of one key never both begin a send.
  pub async fn claim(&self, db: &sea_orm::DatabaseConnection, session: &str, key: &str) -> Claim {
    let waiting = {
      let mut standing = self.standing();
      let named = (session.to_owned(), key.to_owned());

      if let Some(held) = standing.get(&named) {
        return Claim::Standing(Waiting(held.subscribe()));
      }

      let (held, waiting) = watch::channel(None);

      standing.insert(named, held);
      Waiting(waiting)
    };

    match kept(db, session, key).await {
      Some(end) => {
        let end = Box::new(end);

        self.settle(session, key, Settled::Ended(end.clone()));
        Claim::Kept(end)
      }
      None => Claim::New(waiting),
    }
  }

  /// A send picked up at the server's start held under its key, so a repeat of its send attaches to it.
  pub fn stand(&self, session: &str, key: &str) {
    self
      .standing()
      .entry((session.to_owned(), key.to_owned()))
      .or_insert_with(|| watch::Sender::new(None));
  }

  /// Whether a send stands under a key in this process.
  pub fn holds(&self, session: &str, key: &str) -> bool {
    self.standing().contains_key(&(session.to_owned(), key.to_owned()))
  }

  /// The send under a key settled: every caller waiting on it is answered, and the key no longer holds a
  /// standing send. A key holding none is left as it is.
  pub fn settle(&self, session: &str, key: &str, settled: Settled) {
    if let Some(held) = self.standing().remove(&(session.to_owned(), key.to_owned())) {
      held.send_replace(Some(settled));
    }
  }

  /// A keyed send's end kept and handed on under its session and key.
  pub async fn ended(&self, db: &sea_orm::DatabaseConnection, session: &str, key: &str, end: &SendEnd) {
    self.keep(db, KeptEnd::of(session, key, end)).await;
  }

  /// A keyed send's end kept in the store and handed to every caller waiting on its key. A store that would
  /// not take it is said and never fails the send: the callers waiting now are answered all the same.
  pub async fn keep(&self, db: &sea_orm::DatabaseConnection, kept: KeptEnd) {
    let (session, key) = (kept.session.clone(), kept.key.clone());
    let text = serde_json::to_string(&kept).unwrap_or_default();

    if let Err(why) = settings::set(db, &setting(&session, &key), &text).await {
      eprintln!("{session}: the end of the send under key {key} was not kept: {}", why.detail);
    }

    self.settle(&session, &key, Settled::Ended(Box::new(kept)));
  }
}

// The settings key a session's keyed end stands under.
fn setting(session: &str, key: &str) -> String {
  format!("{PREFIX}{session}:{key}")
}

/// The end kept under a session's key, where one is kept, is the session's and the key's, and is younger than
/// the span the policy keeps one for.
pub async fn kept(db: &sea_orm::DatabaseConnection, session: &str, key: &str) -> Option<KeptEnd> {
  let text = settings::get(db, &setting(session, key)).await.ok().flatten()?;
  let kept: KeptEnd = serde_json::from_str(&text).ok()?;

  (kept.session == session && kept.key == key && !stale(&kept, now_ms())).then_some(kept)
}

/// The ends kept of the sends of a room's sessions moved to the same agents' sessions in another room, so a send
/// repeated there is answered with them; how many were. The sessions of the agents in `staying` are left, and an end
/// whose new key is taken.
pub async fn move_room(
  db: &impl sea_orm::ConnectionTrait,
  from: i64,
  to: i64,
  staying: &[String],
) -> Result<u64, crate::Refusal> {
  let rows = store::all(
    db,
    r#"SELECT "key", "value" FROM "settings" WHERE starts_with("key", $1) AND strpos("key", $2) > 0"#,
    vec![PREFIX.into(), format!("@{from}:").into()],
  )
  .await?;
  let mut moved = 0;

  for row in rows {
    let (name, text): (String, String) = (row.try_get("", "key")?, row.try_get("", "value")?);
    let Ok(mut kept) = serde_json::from_str::<Value>(&text) else { continue };
    let (Some(session), Some(key)) = (kept["session"].as_str(), kept["key"].as_str()) else {
      continue;
    };
    let Some(renamed) = crate::rooms::renamed(session, '@', from, to, staying) else {
      continue;
    };

    if name != setting(session, key) {
      continue;
    }

    let moving = setting(&renamed, key);

    kept["session"] = json!(renamed);
    moved += store::run(
      db,
      r#"UPDATE "settings" SET "key" = $2, "value" = $3
         WHERE "key" = $1 AND NOT EXISTS (SELECT 1 FROM "settings" WHERE "key" = $2)"#,
      vec![name.into(), moving.into(), kept.to_string().into()],
    )
    .await?;
  }

  Ok(moved)
}

// Whether a kept end is past the span the policy keeps one for.
fn stale(kept: &KeptEnd, now: i64) -> bool {
  let span = i64::try_from(SEND_KEYS.kept_seconds.saturating_mul(1000)).unwrap_or(i64::MAX);

  now.saturating_sub(kept.at) > span
}

/// The kept ends past the policy's span, and those that do not read, dropped; how many were.
pub async fn prune(db: &sea_orm::DatabaseConnection) -> usize {
  let now = now_ms();
  let mut dropped = 0;

  for rest in settings::named(db, PREFIX).await.unwrap_or_default() {
    let name = format!("{PREFIX}{rest}");
    let Ok(Some(text)) = settings::get(db, &name).await else { continue };
    let gone = serde_json::from_str::<KeptEnd>(&text).map_or(true, |kept| stale(&kept, now));

    if gone && settings::forget(db, &name).await.is_ok() {
      dropped += 1;
    }
  }

  dropped
}
