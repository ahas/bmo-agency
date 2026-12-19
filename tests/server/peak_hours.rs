//! Peak hours (docs/peak-hours.md): when a window and a provider's windows together are on, across midnight and a
//! clock change, and which provider's hours a road falls under.

use std::collections::{BTreeMap, BTreeSet};

use agency_server::control::custom_providers::Custom;
use agency_server::peak_hours::{Span, Window, supplier, until};
use chrono::DateTime;

fn at(moment: &str) -> i64 {
  DateTime::parse_from_rfc3339(moment).unwrap().timestamp()
}

fn window(days: &[u8], starts: &str, ends: &str, zone: &str) -> Window {
  Window::read(days, starts, ends, zone).ok().unwrap()
}

fn span(starts: &str, ends: &str) -> Option<Span> {
  Some(Span {
    starts_at: at(starts),
    ends_at: at(ends),
  })
}

#[test]
fn a_window_keeps_its_zones_clock_through_summer_time() {
  let weekdays = window(&[1, 2, 3, 4, 5], "05:00", "11:00", "America/Los_Angeles");

  assert_eq!(
    weekdays.next(at("2026-01-05T00:00:00Z")),
    span("2026-01-05T13:00:00Z", "2026-01-05T19:00:00Z")
  );
  assert_eq!(
    weekdays.next(at("2026-07-06T00:00:00Z")),
    span("2026-07-06T12:00:00Z", "2026-07-06T18:00:00Z")
  );
  // Running, it is the one answered; over, the next day's is; the weekend has none.
  assert_eq!(
    weekdays.next(at("2026-07-06T17:59:59Z")),
    span("2026-07-06T12:00:00Z", "2026-07-06T18:00:00Z")
  );
  assert_eq!(
    weekdays.next(at("2026-07-10T18:00:00Z")),
    span("2026-07-13T12:00:00Z", "2026-07-13T18:00:00Z")
  );
}

#[test]
fn a_window_past_midnight_belongs_to_the_day_it_starts_and_equal_ends_make_a_day() {
  let night = [window(&[1], "22:00", "02:00", "Asia/Seoul")];
  // Tuesday 01:00 in Seoul, from Monday's window.
  assert_eq!(until(&night, at("2026-01-05T16:00:00Z")), Some(at("2026-01-05T17:00:00Z")));
  assert_eq!(until(&night, at("2026-01-05T17:00:00Z")), None);
  // Tuesday 23:00 in Seoul.
  assert_eq!(until(&night, at("2026-01-06T14:00:00Z")), None);

  let whole = [window(&[1], "09:00", "09:00", "UTC")];

  assert_eq!(until(&whole, at("2026-01-06T08:59:59Z")), Some(at("2026-01-06T09:00:00Z")));
}

#[test]
fn a_skipped_time_is_the_instant_after_and_a_repeated_one_takes_the_longer_reading() {
  let spring = window(&[7], "02:30", "03:30", "America/Los_Angeles");

  assert_eq!(
    spring.next(at("2026-03-08T00:00:00Z")),
    span("2026-03-08T10:00:00Z", "2026-03-08T10:30:00Z")
  );

  let autumn = window(&[7], "01:15", "01:45", "America/Los_Angeles");

  assert_eq!(
    autumn.next(at("2026-11-01T00:00:00Z")),
    span("2026-11-01T08:15:00Z", "2026-11-01T09:45:00Z")
  );
}

#[test]
fn windows_that_overlap_or_adjoin_end_together() {
  let windows = [
    window(&[1], "09:00", "11:00", "UTC"),
    window(&[1], "11:00", "13:00", "UTC"),
    // 12:00 to 14:00 UTC, written on another zone's clock.
    window(&[1], "21:00", "23:00", "Asia/Seoul"),
    window(&[1], "15:00", "16:00", "UTC"),
  ];

  assert_eq!(until(&windows, at("2026-01-05T08:59:59Z")), None);
  assert_eq!(until(&windows, at("2026-01-05T10:00:00Z")), Some(at("2026-01-05T14:00:00Z")));
  assert_eq!(until(&windows, at("2026-01-05T14:00:00Z")), None);

  // Windows that leave no gap still answer an end.
  let always = [window(&[1, 2, 3, 4, 5, 6, 7], "00:00", "00:00", "UTC")];
  let now = at("2026-01-05T10:00:00Z");

  assert!(until(&always, now).is_some_and(|end| end > now + 7 * 24 * 60 * 60));
}

fn custom(name: &str, enabled: bool, models: &[&str]) -> Custom {
  Custom {
    name: name.into(),
    label: name.into(),
    protocol: "openai".into(),
    key_file: None,
    enabled,
    addresses: vec![],
    models: models.iter().map(|model| (*model).to_owned()).collect(),
    owner_account: Some(1),
    owner_unit: None,
    headers: BTreeMap::new(),
  }
}

#[test]
fn a_road_falls_under_the_provider_that_supplies_it() {
  let customs = [custom("off", false, &["shared"]), custom("lab", true, &["shared", "dq8"])];
  let endpoints = BTreeSet::from(["elsewhere".to_owned()]);
  let of = |provider, model, account| supplier(provider, model, account, &customs, &endpoints);

  assert_eq!(of("claude-code", Some("dq8"), Some("own")), Some("claude-code"));
  assert_eq!(of("claude-code", None, Some("elsewhere")), None);
  assert_eq!(of("registered", Some("dq8@main"), None), Some("lab"));
  assert_eq!(of("registered", Some("shared"), None), Some("lab"));
  assert_eq!(of("registered", Some("plain"), None), Some("registered"));
}
