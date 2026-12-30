//! The service's own clocks: a pass run on a period for as long as the process stands.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use tokio::time::MissedTickBehavior;

/// One pass of a clock, boxed so passes of different kinds stand in one list.
pub type Passing = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

/// One pass once the first wait is over and once a period after, a pass never overlapping the one
/// before it; a pass that fails is said on the process's own output under its name and the next one
/// goes on.
/// A pass run at once and then again after the while each pass answers, a pass that fails waiting `fallback`: a clock
/// whose pace follows what its pass found.
pub async fn paced<Pass, Passed>(name: &'static str, fallback: Duration, pass: Pass)
where
  Pass: Fn() -> Passed,
  Passed: Future<Output = Result<Duration, String>>,
{
  loop {
    let wait = match pass().await {
      Ok(wait) => wait,
      Err(why) => {
        eprintln!("agency: the {name}: {why}");
        fallback
      }
    };

    tokio::time::sleep(wait).await;
  }
}

pub async fn every<Pass, Passed>(name: &'static str, first: Duration, period: Duration, pass: Pass)
where
  Pass: Fn() -> Passed,
  Passed: Future<Output = Result<(), String>>,
{
  let mut clock = tokio::time::interval_at(tokio::time::Instant::now() + first, period);

  clock.set_missed_tick_behavior(MissedTickBehavior::Delay);

  loop {
    clock.tick().await;

    if let Err(why) = pass().await {
      eprintln!("agency: the {name}: {why}");
    }
  }
}
