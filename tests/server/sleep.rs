//! The agents' sleep (docs/sleep.md): the clock's judgement driven by moments a test hands it — the hour, the
//! window, the day a window past midnight is for, one try an hour, a day slept and a setting turned off; one
//! supervisor's sleep through a stand-in for what it reaches — put off under a card's claim, passed over with no
//! brain, rested with nothing to sleep on, and otherwise run, its summary written labelled with the day and its owner
//! told in one line, after its brain was tended and in as many sends as leave nothing waiting; and the pass over the
//! store, recording each try and each day slept and alerting a missed night and an unreached memory once.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use agency_server::peers::brain::Pending;
use agency_server::sleep::{
  Alert, Going, Judged, Night, Outcome, Report, Setting, Tried, Underway, claimed_in, instruction, judged,
  pass, report_of, set, setting, sleep_one, window,
};
use bmo_brain_client::{Tending, TendingCounts};
use policy::sleep::{SLEEP, Sleep};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::support::scratch::Scratch;

const HOUR: i64 = 60 * 60 * 1_000;

/// 2026-11-24 00:00 on the deployment's clock, in epoch milliseconds.
fn midnight() -> i64 {
  chrono::NaiveDate::from_ymd_opt(2026, 11, 24)
    .unwrap()
    .and_hms_opt(0, 0, 0)
    .unwrap()
    .and_utc()
    .timestamp_millis()
    - i64::from(SLEEP.utc_offset_hours) * HOUR
}

fn rules() -> Sleep {
  Sleep {
    utc_offset_hours: SLEEP.utc_offset_hours,
    hour: 4,
    window_hours: 3,
    tick_seconds: SLEEP.tick_seconds,
    start_delay_seconds: SLEEP.start_delay_seconds,
    budget_tokens: SLEEP.budget_tokens,
    instruction: SLEEP.instruction.clone(),
    tending_poll_seconds: SLEEP.tending_poll_seconds,
    tending_wait_minutes: SLEEP.tending_wait_minutes,
    unreached_percent: 10,
    missed_order: SLEEP.missed_order.clone(),
    unreached_order: SLEEP.unreached_order.clone(),
  }
}

fn due(date: &str) -> Judged {
  Judged::Due {
    date: date.to_owned(),
  }
}

#[test]
fn a_supervisor_is_due_within_its_window_once_a_day_and_once_an_hour() {
  let rules = rules();
  let fresh = Setting::default();
  let at = |hours: f64| midnight() + (hours * HOUR as f64) as i64;

  assert_eq!(judged(&fresh, &rules, at(3.99)), Judged::Outside);
  assert_eq!(judged(&fresh, &rules, at(4.0)), due("2026-11-24"));
  assert_eq!(judged(&fresh, &rules, at(6.9)), due("2026-11-24"));
  assert_eq!(judged(&fresh, &rules, at(7.0)), Judged::Outside);

  // Tried at 04:10: not again before 05:00, and again then.
  let tried = Setting {
    tried_at: Some(at(4.17)),
    ..Setting::default()
  };

  assert_eq!(judged(&tried, &rules, at(4.9)), Judged::TriedThisHour);
  assert_eq!(judged(&tried, &rules, at(5.0)), due("2026-11-24"));

  // Slept for the day: nothing more that window, and the next day's window is due again.
  let slept = Setting {
    slept_on: Some("2026-11-24".to_owned()),
    ..Setting::default()
  };

  assert_eq!(judged(&slept, &rules, at(5.5)), Judged::Slept);
  assert_eq!(judged(&slept, &rules, at(28.0)), due("2026-11-25"));

  let off = Setting {
    on: false,
    ..Setting::default()
  };

  assert_eq!(judged(&off, &rules, at(4.5)), Judged::Off);
}

#[test]
fn a_window_past_midnight_is_for_the_day_it_began_on_and_a_supervisors_own_hour_stands() {
  let rules = rules();
  let late = Setting {
    hour: Some(23),
    ..Setting::default()
  };

  assert_eq!(judged(&late, &rules, midnight() + 23 * HOUR + HOUR / 2), due("2026-11-24"));
  assert_eq!(judged(&late, &rules, midnight() + 25 * HOUR + HOUR / 2), due("2026-11-24"));
  assert_eq!(judged(&late, &rules, midnight() + 26 * HOUR), Judged::Outside);
  assert_eq!(judged(&late, &rules, midnight() + 4 * HOUR), Judged::Outside);
}

#[test]
fn the_instruction_names_the_day_and_the_budget_and_the_answer_is_read_out_of_its_words() {
  let asked = instruction(&SLEEP, "2026-11-24", 1_234);

  assert!(
    asked.contains("2026-11-24") && asked.contains(&SLEEP.budget_tokens.to_string()),
    "{asked}"
  );
  assert!(asked.contains("1234"), "{asked}");
  assert!(!asked.contains("{date}") && !asked.contains("{budget}") && !asked.contains("{since}"));

  let fenced = "Done.\n```json\n{\"summary\": \"Learned two facts.\", \"learned\": 2, \"merged\": 1, \"closed\": 0, \"left\": 0}\n```";

  assert_eq!(
    report_of(fenced),
    Ok(Report {
      summary: "Learned two facts.".to_owned(),
      learned: 2,
      merged: 1,
      closed: 0,
      checked: 0,
      left: 0,
    })
  );

  let refused = |answer: &str| report_of(answer).unwrap_err();

  assert!(refused(r#"{"summary": "Done.", "learned": 2}"#).contains("missing field `left`"));

  for left in [r#""a few""#, "null", "-1", "1.5", "[]"] {
    let why = refused(&format!(r#"{{"summary": "Done.", "left": {left}}}"#));

    assert!(why.contains("`left` is not a whole number"), "{left}: {why}");
  }

  assert!(refused("I slept well.").contains("no JSON object"));
  assert!(refused("} then {").contains("no JSON object"));
  assert!(refused(r#"{"summary": "  ", "left": 0}"#).contains("empty `summary`"));
}

#[test]
fn a_card_under_a_claim_anywhere_holds_the_cards() {
  let free = json!({ "nodes": [{ "cards": [{ "claim": null, "turn": { "serviceName": "llm" } }] }] });
  let claimed = json!({ "nodes": [{ "cards": [{ "claim": null }] }, { "cards": [{ "claim": { "claimantName": "owner-a" } }] }] });

  assert!(!claimed_in(&free));
  assert!(claimed_in(&claimed));
  assert!(!claimed_in(&json!({})));
}

/// A stand-in for what a sleep reaches, recording what it was asked.
#[derive(Default)]
struct StandIn {
  claimed: bool,
  pending: Option<Pending>,
  answer: String,
  /// The supervisor whose sends wait until `release` is notified.
  held: Option<&'static str>,
  release: Notify,
  /// The answers of the sends in turn, before `answer`.
  answers: Mutex<VecDeque<Result<String, String>>>,
  /// What each ask of a tending and each reading of one answers, in turn.
  tendings: Mutex<VecDeque<Tending>>,
  steps: Mutex<Vec<&'static str>>,
  clock: AtomicI64,
  alerts: Mutex<Vec<(String, Alert)>>,
  asked: Mutex<Vec<String>>,
  summaries: Mutex<Vec<(String, String, String)>>,
  told: Mutex<Vec<(String, Value)>>,
}

impl StandIn {
  fn read(&self, step: &'static str) -> Option<Tending> {
    self.steps.lock().unwrap().push(step);
    self.tendings.lock().unwrap().pop_front()
  }
}

impl Night for StandIn {
  fn now(&self) -> i64 {
    self.clock.load(Ordering::Relaxed)
  }

  fn pause(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
    Box::pin(async move {
      self.clock.fetch_add(30_000, Ordering::Relaxed);
    })
  }

  fn tend<'a>(&'a self, _agent: &'a str) -> Going<'a, Option<Tending>> {
    Box::pin(async move { Ok(self.read("tend")) })
  }

  fn tending<'a>(&'a self, _agent: &'a str) -> Going<'a, Option<Tending>> {
    Box::pin(async move { Ok(self.read("tending")) })
  }

  fn alert<'a>(&'a self, agent: &'a str, alert: Alert) -> Going<'a, ()> {
    Box::pin(async move {
      self.alerts.lock().unwrap().push((agent.to_owned(), alert));

      Ok(())
    })
  }

  fn claimed(&self) -> Going<'_, bool> {
    Box::pin(async move { Ok(self.claimed) })
  }

  fn pending<'a>(&'a self, _agent: &'a str) -> Going<'a, Option<Pending>> {
    Box::pin(async move { Ok(self.pending) })
  }

  fn sleep<'a>(&'a self, agent: &'a str, instruction: &'a str) -> Going<'a, String> {
    Box::pin(async move {
      self.asked.lock().unwrap().push(format!("{agent}: {instruction}"));
      self.steps.lock().unwrap().push("sleep");
      if self.held == Some(agent) {
        self.release.notified().await;
      }

      self.answers.lock().unwrap().pop_front().unwrap_or_else(|| Ok(self.answer.clone()))
    })
  }

  fn summary<'a>(&'a self, agent: &'a str, date: &'a str, summary: &'a str) -> Going<'a, ()> {
    Box::pin(async move {
      self
        .summaries
        .lock()
        .unwrap()
        .push((agent.to_owned(), date.to_owned(), summary.to_owned()));

      Ok(())
    })
  }

  fn tell<'a>(&'a self, agent: &'a str, line: Value) -> Going<'a, ()> {
    Box::pin(async move {
      self.told.lock().unwrap().push((agent.to_owned(), line));

      Ok(())
    })
  }
}

const ANSWER: &str = r#"{"summary": "Learned that the member keeps bees; merged two names; closed one promise.", "learned": 3, "merged": 1, "closed": 1, "left": 0}"#;

fn waiting() -> Option<Pending> {
  Some(Pending {
    unconsolidated: 4,
    written_since: 9,
  })
}

async fn slept(night: &StandIn) -> Tried {
  sleep_one(night, &rules(), "agent-a", "2026-11-24", (0, HOUR), false).await
}

fn tending(running: bool, ended: bool, needed: i64, unreached: i64) -> Tending {
  Tending {
    running,
    ended_at: ended.then_some(1),
    counts: TendingCounts {
      needed,
      unreached,
      ..TendingCounts::default()
    },
    ..Tending::default()
  }
}

fn answer(summary: &str, learned: i64, left: i64) -> Result<String, String> {
  Ok(json!({ "summary": summary, "learned": learned, "left": left }).to_string())
}

#[test]
fn a_window_runs_from_the_supervisors_hour_through_the_policys_hours() {
  let four = midnight() + 4 * HOUR;

  assert_eq!(window(&Setting::default(), &rules(), four + HOUR + 5), (four, four + 3 * HOUR));
}

#[tokio::test]
async fn the_brain_is_tended_to_its_end_before_the_run_even_where_the_run_then_fails() {
  let night = StandIn {
    pending: waiting(),
    answers: Mutex::new([Err("the login's limit is reached".to_owned())].into()),
    // Under way, then cut off by a restart of the brain, then asked for again and ended.
    tendings: Mutex::new(
      [tending(true, false, 0, 0), tending(false, false, 0, 0), tending(false, true, 4, 0)].into(),
    ),
    ..StandIn::default()
  };

  let came = slept(&night).await;

  assert_eq!(came.outcome, Outcome::Failed("the login's limit is reached".to_owned()));
  assert_eq!(came.tending.unwrap().counts.needed, 4);
  assert_eq!(*night.steps.lock().unwrap(), ["tend", "tending", "tend", "sleep"]);
}

#[tokio::test]
async fn a_sleep_takes_sends_until_nothing_is_left_or_one_gets_nowhere() {
  let twice = StandIn {
    pending: waiting(),
    answers: Mutex::new([answer("First.", 2, 5), answer("Second.", 1, 0)].into()),
    ..StandIn::default()
  };
  let came = slept(&twice).await.outcome;

  assert!(
    matches!(&came, Outcome::Slept { report, .. } if report.learned == 3 && report.left == 0),
    "{came:?}"
  );
  assert_eq!(twice.summaries.lock().unwrap()[0].2, "First. Second.");
  assert_eq!(twice.summaries.lock().unwrap().len(), 1);

  let stuck = StandIn {
    pending: waiting(),
    answers: Mutex::new(
      [answer("First.", 2, 5), answer("Nothing.", 0, 5), answer("Unasked.", 1, 0)].into(),
    ),
    ..StandIn::default()
  };
  let came = slept(&stuck).await.outcome;

  assert!(matches!(&came, Outcome::Slept { report, .. } if report.left == 5), "{came:?}");
  assert_eq!(stuck.asked.lock().unwrap().len(), 2);

  let broken = StandIn {
    pending: waiting(),
    answers: Mutex::new([answer("First.", 2, 5), Err("the run was cut".to_owned())].into()),
    ..StandIn::default()
  };

  let left_over = StandIn {
    pending: Some(Pending::default()),
    answer: ANSWER.to_owned(),
    ..StandIn::default()
  };
  let came = sleep_one(&left_over, &rules(), "agent-a", "2026-11-24", (0, HOUR), true).await;

  assert!(
    matches!(came.outcome, Outcome::Slept { .. }),
    "what was left is not rested over: {came:?}"
  );

  assert!(matches!(slept(&broken).await.outcome, Outcome::Failed(_)));
  assert!(
    broken.summaries.lock().unwrap().is_empty(),
    "the next hour's try still finds it unslept"
  );
}

#[tokio::test]
async fn a_count_that_is_no_number_is_none_and_the_night_is_still_slept() {
  let night = StandIn {
    pending: waiting(),
    answer: r#"{"summary": "Done.", "learned": "2", "merged": null, "closed": [1], "checked": "all of them", "left": "0"}"#
      .to_owned(),
    ..StandIn::default()
  };

  let came = slept(&night).await.outcome;

  let Outcome::Slept { report, .. } = came else {
    panic!("{came:?}");
  };

  assert_eq!(
    (report.learned, report.merged, report.closed, report.checked, report.left),
    (2, 0, 0, 0, 0)
  );
  assert_eq!(night.asked.lock().unwrap().len(), 1);
  assert_eq!(night.summaries.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_send_that_counts_nothing_is_gone_on_from_while_what_is_left_has_shrunk() {
  let night = StandIn {
    pending: waiting(),
    answers: Mutex::new(
      [
        Ok(r#"{"summary": "First.", "checked": "several rows", "left": 5}"#.to_owned()),
        answer("Second.", 0, 3),
        answer("Third.", 0, 0),
      ]
      .into(),
    ),
    ..StandIn::default()
  };

  let came = slept(&night).await.outcome;

  assert!(matches!(&came, Outcome::Slept { report, .. } if report.left == 0), "{came:?}");
  assert_eq!(night.asked.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn a_last_try_that_names_nothing_left_writes_nothing_and_alerts_with_that_reason() {
  let scratch = Scratch::new().await;

  supervisor(&scratch, "agent-a").await;

  let at_six = midnight() + 6 * HOUR + 60_000;
  let night = StandIn {
    pending: waiting(),
    answer: r#"{"summary": "Done.", "left": "nothing much"}"#.to_owned(),
    clock: AtomicI64::new(at_six),
    ..StandIn::default()
  };

  let came = pass(scratch.db(), &night, &rules(), &Underway::default(), at_six).await.unwrap();

  assert!(matches!(came[0].1, Outcome::Failed(_)), "{came:?}");
  assert!(night.summaries.lock().unwrap().is_empty() && night.told.lock().unwrap().is_empty());
  assert!(matches!(
    night.alerts.lock().unwrap().as_slice(),
    [(_, Alert::Missed { why, .. })] if why.contains("`left` is not a whole number")
  ));
}

#[tokio::test]
async fn a_missed_night_and_an_unreached_memory_are_each_alerted_once() {
  let scratch = Scratch::new().await;

  supervisor(&scratch, "agent-a").await;

  let rules = rules();
  let at = |hours: i64| midnight() + hours * HOUR + 60_000;
  let night = StandIn {
    pending: waiting(),
    answers: Mutex::new((0..3).map(|_| Err("no login".to_owned())).collect()),
    tendings: Mutex::new((0..3).map(|_| tending(false, true, 10, 2)).collect()),
    ..StandIn::default()
  };

  for hour in [4, 5, 6] {
    night.clock.store(at(hour), Ordering::Relaxed);
    pass(scratch.db(), &night, &rules, &Underway::default(), at(hour)).await.unwrap();
  }

  let missed = Alert::Missed {
    date: "2026-11-24".to_owned(),
    why: "no login".to_owned(),
  };
  let unreached = Alert::Unreached {
    unreached: 2,
    needed: 10,
  };

  assert_eq!(
    *night.alerts.lock().unwrap(),
    [("agent-a".to_owned(), unreached.clone()), ("agent-a".to_owned(), missed)]
  );

  // Well again the next night, then short again: told anew.
  night.alerts.lock().unwrap().clear();
  *night.tendings.lock().unwrap() = [tending(false, true, 10, 1), tending(false, true, 10, 2)].into();

  for day in [28, 52] {
    night.clock.store(at(day), Ordering::Relaxed);
    pass(scratch.db(), &night, &rules, &Underway::default(), at(day)).await.unwrap();
  }

  assert_eq!(*night.alerts.lock().unwrap(), [("agent-a".to_owned(), unreached)]);
}

// Waits until the stand-in was asked for that many sends.
async fn asked(night: &StandIn, sends: usize) {
  within(async {
    while night.asked.lock().unwrap().len() < sends {
      tokio::task::yield_now().await;
    }
  })
  .await;
}

async fn within<T>(waited: impl Future<Output = T>) -> T {
  tokio::time::timeout(Duration::from_secs(30), waited).await.expect("it did not come")
}

fn sends_to(night: &StandIn, agent: &str) -> usize {
  let asked = night.asked.lock().unwrap();

  asked.iter().filter(|asked| asked.starts_with(&format!("{agent}: "))).count()
}

#[tokio::test]
async fn a_supervisor_held_in_its_send_keeps_no_other_from_sleeping_that_night() {
  let scratch = Scratch::new().await;

  supervisor(&scratch, "agent-a").await;
  supervisor(&scratch, "agent-b").await;

  let at_four = midnight() + 4 * HOUR + 60_000;
  let night = StandIn {
    pending: waiting(),
    answer: ANSWER.to_owned(),
    held: Some("agent-a"),
    ..StandIn::default()
  };
  let (rules, underway) = (rules(), Underway::default());
  let (came, ()) = tokio::join!(
    pass(scratch.db(), &night, &rules, &underway, at_four),
    within(async {
      while setting(scratch.db(), "agent-b").await.unwrap().slept_on.is_none() {
        tokio::task::yield_now().await;
      }

      night.release.notify_one();
    })
  );

  assert!(came.unwrap().iter().all(|(_, outcome)| outcome.slept()));
}

#[tokio::test]
async fn a_later_pass_tries_the_failed_again_and_leaves_the_one_still_sleeping_alone() {
  let scratch = Scratch::new().await;

  supervisor(&scratch, "agent-a").await;
  supervisor(&scratch, "agent-b").await;

  let at_four = midnight() + 4 * HOUR + 60_000;
  let night = StandIn {
    pending: waiting(),
    answer: ANSWER.to_owned(),
    // The held send takes no answer until it is released, so this one is agent-b's.
    answers: Mutex::new([Err("no login".to_owned())].into()),
    held: Some("agent-a"),
    ..StandIn::default()
  };
  let (rules, underway) = (rules(), Underway::default());
  let (first, later) = tokio::join!(
    pass(scratch.db(), &night, &rules, &underway, at_four),
    within(async {
      asked(&night, 2).await;

      let later = loop {
        let came = pass(scratch.db(), &night, &rules, &underway, at_four + HOUR).await.unwrap();

        if !came.is_empty() {
          break came;
        }

        tokio::task::yield_now().await;
      };

      night.release.notify_one();
      later
    })
  );

  assert!(
    matches!(later.as_slice(), [(agent, Outcome::Slept { .. })] if agent == "agent-b"),
    "{later:?}"
  );
  assert_eq!(first.unwrap().len(), 2);
  assert_eq!(sends_to(&night, "agent-a"), 1);
  assert_eq!(sends_to(&night, "agent-b"), 2);
}

// The last try of agent-a's window cut in the middle of its send, as a restart cuts it.
async fn cut_in_its_last_try(scratch: &Scratch) {
  supervisor(scratch, "agent-a").await;

  let at_six = midnight() + 6 * HOUR + 60_000;
  let night = StandIn {
    pending: waiting(),
    held: Some("agent-a"),
    clock: AtomicI64::new(at_six),
    ..StandIn::default()
  };
  let (rules, underway) = (rules(), Underway::default());

  tokio::select! {
    _ = pass(scratch.db(), &night, &rules, &underway, at_six) => panic!("the held send ended"),
    () = asked(&night, 1) => {}
  }
}

#[tokio::test]
async fn a_last_try_a_restart_cut_is_made_once_more_past_its_window() {
  let scratch = Scratch::new().await;

  cut_in_its_last_try(&scratch).await;

  let after = midnight() + 7 * HOUR + 60_000;
  let night = StandIn {
    pending: waiting(),
    answer: ANSWER.to_owned(),
    clock: AtomicI64::new(after),
    ..StandIn::default()
  };
  let (rules, underway) = (rules(), Underway::default());
  let came = pass(scratch.db(), &night, &rules, &underway, after).await.unwrap();

  assert!(matches!(came.as_slice(), [(_, Outcome::Slept { .. })]), "{came:?}");
  assert_eq!(setting(scratch.db(), "agent-a").await.unwrap().slept_on.as_deref(), Some("2026-11-24"));
  assert!(night.alerts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_try_made_again_that_fails_alerts_once_with_its_reason_and_is_not_repeated() {
  let scratch = Scratch::new().await;

  cut_in_its_last_try(&scratch).await;

  let after = midnight() + 7 * HOUR + 60_000;
  let night = StandIn {
    pending: waiting(),
    answer: ANSWER.to_owned(),
    answers: Mutex::new([Err("no login".to_owned())].into()),
    clock: AtomicI64::new(after),
    ..StandIn::default()
  };
  let (rules, underway) = (rules(), Underway::default());

  pass(scratch.db(), &night, &rules, &underway, after).await.unwrap();

  let again = pass(scratch.db(), &night, &rules, &underway, after + HOUR).await.unwrap();

  assert!(again.is_empty(), "{again:?}");
  assert_eq!(
    *night.alerts.lock().unwrap(),
    [(
      "agent-a".to_owned(),
      Alert::Missed {
        date: "2026-11-24".to_owned(),
        why: "no login".to_owned(),
      }
    )]
  );
}

#[tokio::test]
async fn a_tending_past_its_wait_is_not_waited_for_and_the_run_goes_out_within_the_window() {
  let night = StandIn {
    pending: waiting(),
    answer: ANSWER.to_owned(),
    tendings: Mutex::new((0..10).map(|_| tending(true, false, 0, 0)).collect()),
    ..StandIn::default()
  };
  let rules = Sleep {
    tending_wait_minutes: 1,
    ..rules()
  };

  let came = sleep_one(&night, &rules, "agent-a", "2026-11-24", (0, 3 * HOUR), false).await;

  assert!(matches!(came.outcome, Outcome::Slept { .. }), "{came:?}");
  assert_eq!(night.now(), 60_000);
}

#[tokio::test]
async fn a_tending_that_ends_after_the_run_too_far_out_of_reach_is_alerted_once() {
  let scratch = Scratch::new().await;

  supervisor(&scratch, "agent-a").await;

  let at_four = midnight() + 4 * HOUR + 60_000;
  // Under way when asked for, at both readings of its wait and at the one after the run; then ended.
  let mut readings: VecDeque<_> = (0..4).map(|_| tending(true, false, 0, 0)).collect();

  readings.extend([tending(false, true, 10, 2), tending(false, true, 10, 2)]);

  let night = StandIn {
    pending: waiting(),
    answer: ANSWER.to_owned(),
    tendings: Mutex::new(readings),
    clock: AtomicI64::new(at_four),
    ..StandIn::default()
  };
  let rules = Sleep {
    tending_wait_minutes: 1,
    ..rules()
  };
  let underway = Underway::default();

  pass(scratch.db(), &night, &rules, &underway, at_four).await.unwrap();
  assert!(night.alerts.lock().unwrap().is_empty());

  for later in [1, 2] {
    pass(scratch.db(), &night, &rules, &underway, at_four + later * 60_000).await.unwrap();
  }

  assert_eq!(
    *night.alerts.lock().unwrap(),
    [(
      "agent-a".to_owned(),
      Alert::Unreached {
        unreached: 2,
        needed: 10
      }
    )]
  );
  assert_eq!(night.tendings.lock().unwrap().len(), 1, "one judged is read no more");
}

#[tokio::test]
async fn pairs_left_open_before_a_failed_run_are_not_rested_over_at_the_next_try() {
  let scratch = Scratch::new().await;

  supervisor(&scratch, "agent-a").await;

  let at_four = midnight() + 4 * HOUR + 60_000;
  let mut left_open = tending(false, true, 0, 0);

  left_open.counts.open = 1;

  let night = StandIn {
    pending: Some(Pending::default()),
    answer: ANSWER.to_owned(),
    answers: Mutex::new([Err("no login".to_owned())].into()),
    tendings: Mutex::new([left_open, tending(false, true, 0, 0)].into()),
    ..StandIn::default()
  };

  pass(scratch.db(), &night, &rules(), &Underway::default(), at_four).await.unwrap();

  let came = pass(scratch.db(), &night, &rules(), &Underway::default(), at_four + HOUR)
    .await
    .unwrap();

  assert!(matches!(came[0].1, Outcome::Slept { .. }), "{came:?}");
}

#[tokio::test]
async fn a_sleep_writes_one_summary_labelled_with_its_day_and_tells_the_owner_in_one_line() {
  let night = StandIn {
    pending: waiting(),
    answer: ANSWER.to_owned(),
    ..StandIn::default()
  };

  let came = slept(&night).await.outcome;

  assert!(
    matches!(&came, Outcome::Slept { told: true, report } if report.learned == 3),
    "{came:?}"
  );
  assert_eq!(night.asked.lock().unwrap().len(), 1);
  assert_eq!(
    *night.summaries.lock().unwrap(),
    [(
      "agent-a".to_owned(),
      "2026-11-24".to_owned(),
      "Learned that the member keeps bees; merged two names; closed one promise.".to_owned()
    )]
  );
  assert_eq!(
    *night.told.lock().unwrap(),
    [(
      "agent-a".to_owned(),
      json!({ "code": "slept", "agent": "agent-a", "date": "2026-11-24", "learned": 3, "merged": 1, "closed": 1 })
    )]
  );
}

#[tokio::test]
async fn a_claim_puts_the_sleep_off_and_nothing_to_sleep_on_or_no_brain_runs_nothing() {
  let claimed = StandIn {
    claimed: true,
    pending: waiting(),
    answer: ANSWER.to_owned(),
    ..StandIn::default()
  };

  assert_eq!(slept(&claimed).await.outcome, Outcome::Claimed);
  assert!(claimed.asked.lock().unwrap().is_empty(), "no run went out under a claim");

  let rested = StandIn {
    pending: Some(Pending::default()),
    answer: ANSWER.to_owned(),
    ..StandIn::default()
  };

  assert_eq!(slept(&rested).await.outcome, Outcome::Rested);
  assert!(rested.asked.lock().unwrap().is_empty());

  let brainless = StandIn {
    answer: ANSWER.to_owned(),
    ..StandIn::default()
  };

  assert_eq!(slept(&brainless).await.outcome, Outcome::NoBrain);

  let unread = StandIn {
    pending: waiting(),
    answer: "I tidied things up.".to_owned(),
    ..StandIn::default()
  };

  assert!(matches!(slept(&unread).await.outcome, Outcome::Failed(_)));
  assert!(unread.summaries.lock().unwrap().is_empty() && unread.told.lock().unwrap().is_empty());
}

async fn supervisor(scratch: &Scratch, name: &str) {
  scratch
    .run(
      r#"INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "created_at", "updated_at")
         VALUES ($1, 'room', 'pieces', 0, 0)"#,
      vec![name.into()],
    )
    .await;
}

#[tokio::test]
async fn the_pass_records_each_try_and_each_day_slept_and_holds_a_supervisors_own_setting() {
  let scratch = Scratch::new().await;

  supervisor(&scratch, "agent-a").await;
  supervisor(&scratch, "agent-b").await;
  set(scratch.db(), "agent-b", false, None).await.unwrap();

  let rules = rules();
  let at_four = midnight() + 4 * HOUR + 60_000;

  // Under a claim, the try is recorded and the day stays unslept.
  let claimed = StandIn {
    claimed: true,
    pending: waiting(),
    answer: ANSWER.to_owned(),
    ..StandIn::default()
  };
  let came = pass(scratch.db(), &claimed, &rules, &Underway::default(), at_four).await.unwrap();

  assert_eq!(came, [("agent-a".to_owned(), Outcome::Claimed)], "agent-b sleeps not");
  assert_eq!(setting(scratch.db(), "agent-a").await.unwrap().tried_at, Some(at_four));
  assert_eq!(setting(scratch.db(), "agent-a").await.unwrap().slept_on, None);

  // Within the same hour nothing is tried; the next hour the cards are free and it sleeps.
  let night = StandIn {
    pending: waiting(),
    answer: ANSWER.to_owned(),
    ..StandIn::default()
  };

  assert!(
    pass(scratch.db(), &night, &rules, &Underway::default(), at_four + 10 * 60_000)
      .await
      .unwrap()
      .is_empty()
  );

  let came = pass(scratch.db(), &night, &rules, &Underway::default(), at_four + HOUR).await.unwrap();

  assert!(
    matches!(came.as_slice(), [(agent, Outcome::Slept { .. })] if agent == "agent-a"),
    "{came:?}"
  );
  assert_eq!(setting(scratch.db(), "agent-a").await.unwrap().slept_on.as_deref(), Some("2026-11-24"));
  assert!(
    pass(scratch.db(), &night, &rules, &Underway::default(), at_four + 2 * HOUR)
      .await
      .unwrap()
      .is_empty(),
    "slept for the day"
  );

  // A supervisor's own hour and switch stand as written.
  set(scratch.db(), "agent-b", true, Some(23)).await.unwrap();
  assert_eq!(
    setting(scratch.db(), "agent-b").await.unwrap(),
    Setting {
      on: true,
      hour: Some(23),
      slept_on: None,
      tried_at: None,
    }
  );
}
