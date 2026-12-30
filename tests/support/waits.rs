//! Waits bounded by the time passed, never by a count of tries, that say what they waited for as they give up.

use std::future::Future;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// The longest a wait lasts.
const LIMIT: Duration = Duration::from_secs(60);

/// The longest one try of a wait is given.
pub const TRY_LIMIT: Duration = Duration::from_secs(10);

/// Waits until the condition holds, for a condition that answers at once.
pub fn wait_for(what: &str, mut holds: impl FnMut() -> bool) {
  wait_for_try(what, |_| holds());
}

/// Waits until a try holds. A try that can block is handed the time it has, never zero, and bounds its reads by it.
pub fn wait_for_try(what: &str, mut holds: impl FnMut(Duration) -> bool) {
  let began = Instant::now();

  loop {
    let left = LIMIT.saturating_sub(began.elapsed());

    assert!(!left.is_zero(), "{what} never came in {:?}", began.elapsed());

    if holds(left.min(TRY_LIMIT)) {
      return;
    }

    sleep(Duration::from_millis(50));
  }
}

/// What `waited` answers, the try under way cut off as the time runs out.
pub async fn within<T>(what: &str, waited: impl Future<Output = T>) -> T {
  tokio::time::timeout(LIMIT, waited)
    .await
    .unwrap_or_else(|_| panic!("{what} never came in {LIMIT:?}"))
}
