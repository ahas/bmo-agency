//! The waits of the tests: each on what must happen, under the one bound for what never comes.

use std::process::Child;
use std::thread;
use std::time::{Duration, Instant};

/// How long a wait goes on before what it waits for is taken never to come.
pub const NEVER: Duration = Duration::from_secs(120);

const PAUSE: Duration = Duration::from_millis(10);

/// What `holds` answers, once it answers. Fails as soon as `gone` says why it can no longer come, or past
/// `NEVER`, saying what was waited for and the `state` then.
#[track_caller]
pub fn until<T>(
  what: &str,
  mut holds: impl FnMut() -> Option<T>,
  mut gone: impl FnMut() -> Option<String>,
  state: impl FnOnce() -> String,
) -> T {
  let began = Instant::now();

  loop {
    // Asked before `holds`, so that what a peer did just before it ended is still seen.
    let left = gone();

    if let Some(found) = holds() {
      return found;
    }

    if let Some(why) = left.or_else(|| overdue(began)) {
      panic!("{why}, waiting for {what}\n{}", state());
    }

    thread::sleep(PAUSE);
  }
}

/// `until` for what is asked on the test's runtime.
pub async fn until_async<T, F: Future<Output = Option<T>>>(
  what: &str,
  mut holds: impl FnMut() -> F,
  mut gone: impl FnMut() -> Option<String>,
  state: impl FnOnce() -> String,
) -> T {
  let began = Instant::now();

  loop {
    let left = gone();

    if let Some(found) = holds().await {
      return found;
    }

    if let Some(why) = left.or_else(|| overdue(began)) {
      panic!("{why}, waiting for {what}\n{}", state());
    }

    tokio::time::sleep(PAUSE).await;
  }
}

/// Why a wait on the process `child` can no longer be answered by it: it has ended.
pub fn exited(child: &mut Child) -> Option<String> {
  child.try_wait().unwrap().map(|status| format!("the process ended ({status})"))
}

fn overdue(began: Instant) -> Option<String> {
  (began.elapsed() >= NEVER).then(|| format!("nothing came in {NEVER:?}"))
}
