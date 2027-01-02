//! The programs of rooms' own and live talks' places let go while their sessions are kept: one idle for its span,
//! and a talk's session put to rest at the talk's end (docs/supervisors.md, 「The live talk's own session」). What
//! is owed stands in the place itself, so it holds across a restart.

use std::path::Path;

use policy::resident_run::RESIDENT_RUN;

use super::*;
use crate::lines::place::Place;
use crate::places::locks::{agent_lock_path, try_hold};
use crate::supervisor_run::own_rooms::{first_place_key, place_named};
use crate::supervisor_run::run::{Release, take_down_in};
use crate::watches::background_work::running_tasks;

const REST_FILE: &str = "rest.json";

// The moment kept for a workspace that would not close after its program was let go idle: no rest is waited out.
const CLOSE_OWED: i64 = 0;

// When a rest was asked of the place's program, in epoch milliseconds; none where nothing is owed.
fn owed(place: &Path) -> Option<i64> {
  crate::deployed::read_json(&place.join(REST_FILE))?.get("at").and_then(Value::as_i64)
}

// Kept in a place that stands alone: a session that never had a program owes nothing.
fn owe(place: &Path, at: i64) -> std::io::Result<()> {
  if !place.is_dir() {
    return Ok(());
  }

  agent_host::disk::publish_bytes(
    &place.join(REST_FILE),
    serde_json::json!({ "at": at }).to_string().as_bytes(),
  )
}

/// A rest asked of a place's program taken back.
pub(super) fn withdraw(place: &Path) {
  if let Err(why) = std::fs::remove_file(place.join(REST_FILE))
    && why.kind() != std::io::ErrorKind::NotFound
  {
    eprintln!("{}: the rest asked of its program was not taken back: {why}", place.display());
  }
}

/// The key of every place of a room's own program, of a live talk's or of its first words'.
pub(super) fn place_keys(ground: &Ground) -> Vec<String> {
  std::fs::read_dir(crate::lines::place::places_dir(&ground.roots.data))
    .into_iter()
    .flatten()
    .flatten()
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .filter(|name| place_named(name).is_some())
    .collect()
}

/// A talk's place held as being made ready, until it is dropped.
pub(super) struct Starting<'a> {
  held: &'a Mutex<HashSet<String>>,
  place: String,
}

impl Drop for Starting<'_> {
  fn drop(&mut self) {
    self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&self.place);
  }
}

impl HerdrSessions {
  pub(super) fn starting(&self, place: String) -> Starting<'_> {
    self
      .starting
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .insert(place.clone());

    Starting {
      held: &self.starting,
      place,
    }
  }

  pub(super) fn is_starting(&self, place: &str) -> bool {
    self.starting.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(place)
  }

  /// A live talk's session put to rest: its program and workspace are taken down once the rest span has passed
  /// with no talk standing in the room again, the session kept for the next one.
  pub async fn rest_session(&self, session: &SessionId) -> Result<(), Fault> {
    let (agent, scope) = self.scope_held(session)?;

    self.admitted(&agent, &scope).await?;

    if !matches!(scope, Scope::LiveTalk(_)) {
      return Err(fault(
        FaultKind::Refused,
        format!("{session} is no live talk's session, which alone rests"),
      ));
    }

    if self.live_busy(session).await? {
      return Err(fault(FaultKind::Busy, format!("{session} is in a run")));
    }

    let mut places = vec![program_place(&agent, &scope)];

    // The first words' program beside the talk's goes with it.
    if let Scope::LiveTalk(room) = &scope {
      places.push(first_place_key(&agent, room));
    }

    for place in places {
      owe(&self.ground().roots.place(&place), now_ms()).map_err(|why| {
        fault(FaultKind::Refused, format!("the rest of {session} was not written: {why}"))
      })?;
    }

    Ok(())
  }

  /// Every room's own and live talk's program that has carried no send for its idle span, or whose rest is due,
  /// and runs no background work let go: taken down and its workspace closed; the session it stood on is kept
  /// (docs/supervisors.md, 「A room with a program of its own」). One this process has seen no send of is counted
  /// idle from the first pass that finds it standing.
  pub async fn release_idle_own(&self) {
    self
      .release_own_idle_for(Duration::from_secs(SUPERVISOR_RUNNER.own_room_idle_seconds))
      .await;
  }

  /// `release_idle_own` with the idle span the caller names.
  pub async fn release_own_idle_for(&self, idle: Duration) {
    self
      .release_own_after(idle, Duration::from_millis(RESIDENT_RUN.live_rest_after_ms))
      .await;
  }

  /// `release_idle_own` with the idle and rest spans the caller names.
  pub async fn release_own_after(&self, idle: Duration, rest: Duration) {
    for key in place_keys(self.ground()) {
      self.release_due(&key, idle, rest).await;
    }
  }

  async fn release_due(&self, key: &str, idle: Duration, rest: Duration) {
    let ground = self.ground();
    let place = Place::of(&ground.roots.data, key);
    let asked = owed(&place.path);
    let used = || self.own_used.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    match asked {
      // A program stands in the workspace again, so it is closed no more.
      Some(CLOSE_OWED) if place.program().is_some() => return withdraw(&place.path),
      Some(CLOSE_OWED) => {}
      // A send that began after the ask puts the rest off by as long again.
      Some(at) => {
        let waited = Duration::from_millis(u64::try_from(now_ms() - at).unwrap_or_default());

        if waited < rest || used().get(key).is_some_and(|used| used.elapsed() < rest) {
          return;
        }
      }
      None => {
        if place.program_alive().is_none()
          || used().entry(key.to_owned()).or_insert_with(Instant::now).elapsed() < idle
        {
          return;
        }
      }
    }

    if place.program().is_some()
      && (!running_tasks(&place).is_empty() || !take_down_in(ground, key, &Release::Asked, |_| true).await)
    {
      return;
    }

    // The workspace goes under the lock a send holds, so no send that began meanwhile loses its pane.
    let Some(_held) = try_hold(&agent_lock_path(&ground.roots.data, key)) else { return };

    if owed(&place.path) != asked || place.program().is_some() {
      return;
    }

    if self.close_screen(key).await {
      withdraw(&place.path);
      used().remove(key);
    } else if asked.is_none()
      && let Err(why) = owe(&place.path, CLOSE_OWED)
    {
      eprintln!("{}: the workspace left to close was not written down: {why}", place.path.display());
    }
  }

  /// The workspace of the place a key names closed where it stands; answers whether none stands there now.
  pub(super) async fn close_screen(&self, key: &str) -> bool {
    let closed = match self.ground().home_at(key).await {
      Ok(Some(home)) => home.close().await.map(drop).map_err(|why| why.message),
      Ok(None) => Ok(()),
      Err(why) => Err(why.detail),
    };

    if let Err(why) = &closed {
      eprintln!("{key}: its workspace was not closed: {why}");
    }

    closed.is_ok()
  }
}
