//! The keeping: a reading replaces its slot's whole set and no other slot's, a window that has not come
//! back keeping its higher figure until that one has gone unread for a while, a slot is read back with the
//! freshness its provider's reader declares, and a window stands while its reading is young and later than
//! the account's unread mark, which keeps the moment it was first set until a reading lifts it.

use std::sync::Arc;
use std::time::Duration;

use usage_windows::reader::Passing;
use usage_windows::{Keeping, Reader, Slot, Window};

use crate::support::scratch::Scratch;

const NOW: i64 = 1_800_000_000;

struct Declares;

impl Reader for Declares {
  fn mode(&self) -> &str {
    "claude-code"
  }

  fn cadence(&self) -> Duration {
    Duration::from_secs(300)
  }

  fn fresh(&self) -> Duration {
    Duration::from_secs(1800)
  }

  fn pass<'a>(&'a self, _keeping: &'a Keeping, _now_ms: i64) -> Passing<'a> {
    Box::pin(async {})
  }
}

fn keeping(scratch: &Scratch) -> Keeping {
  Keeping::new(scratch.db().clone(), vec![Arc::new(Declares)])
}

fn window(name: &str, utilization: f64) -> Window {
  Window {
    name: name.into(),
    utilization,
    resets_at: Some(NOW + 3600),
    duration_minutes: None,
    limit_name: None,
  }
}

const MAIN: Slot<'static> = Slot {
  mode: "claude-code",
  account: "main",
};

#[tokio::test]
async fn a_reading_replaces_its_slots_whole_set_and_leaves_every_other_slot_as_it_was() {
  let scratch = Scratch::new().await;
  let keeping = keeping(&scratch);
  let spare = Slot {
    mode: "claude-code",
    account: "spare",
  };

  keeping
    .replace(MAIN, &[window("five_hour", 0.5), window("seven_day", 0.2)], NOW - 60)
    .await
    .unwrap();
  keeping.replace(spare, &[window("five_hour", 0.9)], NOW - 60).await.unwrap();
  keeping.replace(MAIN, &[window("seven_day", 0.3)], NOW).await.unwrap();

  let main = keeping.read(MAIN).await.unwrap();

  assert_eq!(main.windows.len(), 1, "a window the new reading did not state is gone");
  assert_eq!(main.windows[0].window, window("seven_day", 0.3));
  assert_eq!(main.windows[0].seen_at, NOW);
  assert_eq!(keeping.read(spare).await.unwrap().windows[0].window, window("five_hour", 0.9));
}

fn resetting(utilization: f64, resets_at: i64) -> Window {
  Window {
    resets_at: Some(resets_at),
    ..window("seven_day", utilization)
  }
}

async fn kept_after(keeping: &Keeping, reading: Window, seen_at: i64) -> Window {
  keeping.replace(MAIN, &[reading], seen_at).await.unwrap();
  keeping.read(MAIN).await.unwrap().windows.remove(0).window
}

#[tokio::test]
async fn an_older_figure_of_the_same_window_never_lowers_the_one_kept() {
  let scratch = Scratch::new().await;
  let keeping = keeping(&scratch);
  let reset = NOW + 3600;

  keeping.replace(MAIN, &[resetting(0.05, reset)], NOW - 60).await.unwrap();

  assert_eq!(kept_after(&keeping, resetting(0.04, reset), NOW).await, resetting(0.05, reset));
  assert_eq!(
    keeping.read(MAIN).await.unwrap().windows[0].seen_at,
    NOW,
    "the reading is still the newer one"
  );
  assert_eq!(
    kept_after(&keeping, resetting(0.04, reset + 5), NOW).await,
    resetting(0.05, reset + 5),
    "two sources naming a reset seconds apart name one window"
  );
  assert_eq!(kept_after(&keeping, resetting(0.06, reset), NOW).await, resetting(0.06, reset));
}

#[tokio::test]
async fn a_lower_figure_is_taken_once_the_kept_one_has_gone_unread_for_four_minutes() {
  let scratch = Scratch::new().await;
  let keeping = keeping(&scratch);
  let reset = NOW + 3600;
  let used = |utilization| resetting(utilization, reset);

  keeping.replace(MAIN, &[used(0.9)], NOW).await.unwrap();

  assert_eq!(kept_after(&keeping, used(0.1), NOW + 240).await, used(0.1));

  keeping.replace(MAIN, &[], NOW).await.unwrap();
  keeping.replace(MAIN, &[used(0.9)], NOW).await.unwrap();

  assert_eq!(kept_after(&keeping, used(0.1), NOW + 239).await, used(0.9));
  assert_eq!(
    kept_after(&keeping, used(0.1), NOW + 241).await,
    used(0.1),
    "a lower reading held off does not renew the kept figure"
  );

  keeping.replace(MAIN, &[], NOW).await.unwrap();
  keeping.replace(MAIN, &[used(0.5)], NOW).await.unwrap();
  keeping.replace(MAIN, &[used(0.49)], NOW + 200).await.unwrap();

  assert_eq!(
    kept_after(&keeping, used(0.3), NOW + 400).await,
    used(0.5),
    "a reading a point under the kept figure reads it again"
  );
}

#[tokio::test]
async fn a_window_that_reset_or_came_back_is_written_as_read() {
  let scratch = Scratch::new().await;
  let keeping = keeping(&scratch);
  let reset = NOW + 3600;
  let next = reset + 18_000;

  keeping.replace(MAIN, &[resetting(0.5, reset)], NOW).await.unwrap();

  assert_eq!(
    kept_after(&keeping, resetting(0.1, next), NOW).await,
    resetting(0.1, next),
    "a later reset is a new window"
  );
  assert_eq!(
    kept_after(&keeping, resetting(0.0, next), next).await,
    resetting(0.0, next),
    "the kept reset has passed"
  );

  keeping.replace(MAIN, &[resetting(1.0, reset)], NOW).await.unwrap();

  assert_eq!(
    kept_after(&keeping, resetting(0.2, reset), NOW).await,
    resetting(0.2, reset),
    "a full window came back early"
  );
}

#[tokio::test]
async fn writers_of_one_slot_at_once_leave_the_highest_figure() {
  let scratch = Scratch::new().await;
  let keeping = keeping(&scratch);
  let reset = NOW + 3600;

  for round in 0..20 {
    keeping.replace(MAIN, &[resetting(0.0, reset)], NOW).await.unwrap();

    let writes = [0.04, 0.03, 0.02, 0.01].map(|used| {
      let (keeping, reading) = (keeping.clone(), [resetting(used, reset)]);

      async move { keeping.replace(MAIN, &reading, NOW).await.unwrap() }
    });

    futures_util::future::join_all(writes).await;

    assert_eq!(keeping.read(MAIN).await.unwrap().windows[0].window.utilization, 0.04, "round {round}");
  }
}

#[tokio::test]
async fn a_slot_is_read_with_its_readers_freshness_and_none_where_no_reader_reads_its_provider() {
  let scratch = Scratch::new().await;
  let keeping = keeping(&scratch);
  let codex = Slot {
    mode: "codex",
    account: "",
  };

  keeping.replace(codex, &[window("codex:default:primary", 0.4)], NOW).await.unwrap();

  assert_eq!(keeping.read(MAIN).await.unwrap().fresh, Duration::from_secs(1800));

  let read = keeping.read(codex).await.unwrap();

  assert_eq!(read.fresh, Duration::ZERO);
  assert_eq!(
    read.standing(NOW + 1).count(),
    0,
    "a reading no reader declares a span for stands for none"
  );
}

#[tokio::test]
async fn a_window_stands_while_its_reading_is_young_and_later_than_the_accounts_unread_mark() {
  let scratch = Scratch::new().await;
  let keeping = keeping(&scratch);

  keeping.replace(MAIN, &[window("five_hour", 1.0)], NOW - 1800).await.unwrap();

  let read = keeping.read(MAIN).await.unwrap();

  assert_eq!(read.standing(NOW).count(), 1, "a reading as old as its span stands");
  assert_eq!(read.standing(NOW + 1).count(), 0, "one older than its span does not");

  keeping.mark_unread("main", NOW - 1800).await.unwrap();

  let marked = keeping.read(MAIN).await.unwrap();

  assert_eq!(marked.unread_at, Some(NOW - 1800));
  assert_eq!(marked.standing(NOW).count(), 0, "a reading seen at the mark is stale");

  keeping.replace(MAIN, &[window("five_hour", 1.0)], NOW - 10).await.unwrap();

  assert_eq!(keeping.read(MAIN).await.unwrap().standing(NOW).count(), 1, "one seen after it stands");
}

#[tokio::test]
async fn the_unread_mark_keeps_the_moment_it_was_first_set_until_it_is_lifted() {
  let scratch = Scratch::new().await;
  let keeping = keeping(&scratch);

  keeping.mark_unread("main", NOW - 600).await.unwrap();
  keeping.mark_unread("main", NOW).await.unwrap();

  assert_eq!(keeping.unread_at("main").await.unwrap(), Some(NOW - 600));
  assert_eq!(keeping.unread_at("spare").await.unwrap(), None, "a mark is its own account's");
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "settings" WHERE "key" = $1"#,
        vec!["usage_windows_unread:main".into()]
      )
      .await,
    1,
    "the mark stands in the settings family docs/store.md names"
  );

  keeping.lift_unread("main").await.unwrap();

  assert_eq!(keeping.unread_at("main").await.unwrap(), None);
}
