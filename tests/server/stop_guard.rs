//! The stop's guard (docs/sessions.md, 「A restart hands the session over」): the stop ended at its deadline and a
//! stalled runtime reported, read off a beat, with no runtime turning at all.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use agency_server::stop_guard::{Beat, Bell, Guard, Spans, Step, start};

const SPANS: Spans = Spans {
  deadline: Duration::from_secs(50),
  stall: Duration::from_secs(30),
  look: Duration::from_secs(1),
};

fn at(base: Instant, seconds: u64) -> Instant {
  base + Duration::from_secs(seconds)
}

#[test]
fn a_stop_ends_the_process_at_its_deadline_and_not_before() {
  let base = Instant::now();
  let mut guard = Guard::new(SPANS, base);

  assert!(guard.look(at(base, 1), 1).is_empty());

  guard.stop_asked(at(base, 2));
  guard.stop_asked(at(base, 20));

  assert!(guard.look(at(base, 51), 50).is_empty());
  assert_eq!(guard.look(at(base, 52), 51), vec![Step::Deadline]);
}

#[test]
fn a_runtime_without_its_beat_is_reported_stalled_once_and_turning_again_once() {
  let base = Instant::now();
  let mut guard = Guard::new(SPANS, base);

  assert!(guard.look(at(base, 5), 3).is_empty());
  assert!(guard.look(at(base, 34), 3).is_empty());
  assert_eq!(guard.look(at(base, 35), 3), vec![Step::Stalled(Duration::from_secs(30))]);
  assert!(guard.look(at(base, 90), 3).is_empty());
  assert_eq!(guard.look(at(base, 95), 4), vec![Step::TurnedAgain(Duration::from_secs(90))]);
  assert!(guard.look(at(base, 96), 5).is_empty());
}

#[test]
fn a_rung_bell_reaches_the_deadline_on_the_guards_own_thread_with_no_runtime_turning() {
  let spans = Spans {
    deadline: Duration::ZERO,
    stall: Duration::from_secs(3600),
    look: Duration::from_millis(5),
  };
  let bell = Bell::new().unwrap();
  let (told, steps) = mpsc::channel();

  bell.rope().ring();

  let guard = start(spans, Beat::default(), bell, move |step| {
    let _ = told.send(step);
  })
  .unwrap();

  assert_eq!(steps.recv_timeout(Duration::from_secs(10)), Ok(Step::Deadline));

  guard.join().unwrap();
}

#[test]
fn a_runtime_with_every_worker_blocked_is_reported_stalled_and_still_ends_at_the_deadline() {
  let runtime = tokio::runtime::Builder::new_multi_thread()
    .worker_threads(2)
    .enable_all()
    .build()
    .unwrap();
  let beat = Beat::default();
  let (release, held) = mpsc::channel::<()>();
  let held = std::sync::Arc::new(std::sync::Mutex::new(held));
  let (blocked, workers) = mpsc::channel();

  runtime.block_on(async { beat.keep(Duration::from_millis(5)) });

  // Every worker held in a blocking wait, as the trust lock's endless retry held one.
  for _ in 0..2 {
    let (held, blocked) = (held.clone(), blocked.clone());

    runtime.spawn(async move {
      let _ = blocked.send(());
      let _ = held.lock().map(|held| held.recv());
    });
  }

  let spans = Spans {
    deadline: Duration::ZERO,
    stall: Duration::from_millis(500),
    look: Duration::from_millis(5),
  };
  let bell = Bell::new().unwrap();
  let rope = bell.rope();
  let (told, steps) = mpsc::channel();
  let guard = start(spans, beat, bell, move |step| {
    let _ = told.send(step);
  })
  .unwrap();
  let bound = Duration::from_secs(10);

  for _ in 0..2 {
    workers.recv_timeout(bound).unwrap();
  }

  assert!(matches!(steps.recv_timeout(bound), Ok(Step::Stalled(_))));

  rope.ring();

  assert_eq!(steps.recv_timeout(bound), Ok(Step::Deadline));

  guard.join().unwrap();
  drop(release);
  runtime.shutdown_timeout(bound);
}
