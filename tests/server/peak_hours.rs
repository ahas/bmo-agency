//! Peak hours (docs/peak-hours.md): when a window and a provider's windows together are on, across midnight and a
//! clock change, and which provider's hours a road falls under.

use std::collections::{BTreeMap, BTreeSet};

use agency_server::control::custom_providers::Custom;
use agency_server::order::Entry;
use agency_server::peak_hours::{Peaks, Span, Window, supplier, until};
use agency_server::queue::routes::block_route;
use agency_server::role_agents;
use chrono::DateTime;

use crate::support::grounds::seeded;
use crate::support::rows::{no_rest_windows, rest_window};
use crate::support::scratch::Scratch;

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

// Over one window of an explicit day, so the peak's end and what follows it are read at moments of the test's own.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_rests_while_no_road_of_its_own_is_free_of_a_peak() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  no_rest_windows(&scratch).await;
  rest_window(&scratch, None, Some(&["deepseek"]), "10:00", "12:00").await;
  rest_window(&scratch, None, Some(&["codex"]), "10:00", "13:00").await;

  let road = |provider: &str| Entry {
    provider: provider.to_owned(),
    account: None,
    model: "a-model".to_owned(),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  };
  let mut agent = role_agents::of_role(&ground.db, "worker").await.unwrap().remove(0);

  agent.peak_rest = true;
  agent.provider = Some("deepseek".to_owned());
  agent.model = Some("a-model".to_owned());
  agent.account = None;
  agent.road_in_use = None;
  agent.fallbacks = vec![road("codex")];

  let mut other = agent.clone();

  other.name = "other".to_owned();
  other.peak_rest = false;
  other.fallbacks = vec![];

  let peaks = Peaks::read(&ground.db, [&agent]).await.ok().unwrap();
  let peak = at("2026-01-05T11:00:00Z");

  // Free when the first road leaves its peak; working through it lasts to the latest end.
  assert_eq!(peaks.rests(&agent, peak), Some(at("2026-01-05T12:00:00Z")));
  assert_eq!(peaks.latest_end(&agent, peak), Some(at("2026-01-05T13:00:00Z")));
  assert_eq!(peaks.rests(&agent, at("2026-01-05T12:00:00Z")), None);

  // A road outside every peak leaves it at work.
  let mut spare = agent.clone();

  spare.fallbacks.push(road("claude-code"));
  assert_eq!(peaks.rests(&spare, peak), None);

  // A road a block stands on, or of a provider switched off, is none left to it.
  let free_at = Some(at("2026-01-05T12:00:00Z"));
  let reread = async || Peaks::read(&ground.db, [&spare]).await.ok().unwrap();

  block_route(&ground.db, "claude-code::a-model", 99_999_999_999_999, "why", None)
    .await
    .unwrap();
  assert_eq!(reread().await.rests(&spare, peak), free_at);

  scratch
    .run(r#"DELETE FROM "settings" WHERE "key" LIKE 'job_route_block:%'"#, vec![])
    .await;
  assert_eq!(reread().await.rests(&spare, peak), None);

  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('provider_switch:claude-code', 'off')
         ON CONFLICT ("key") DO UPDATE SET "value" = excluded."value""#,
      vec![],
    )
    .await;
  assert_eq!(reread().await.rests(&spare, peak), free_at);

  // A walk over seats passes a road only where every seat holding it rests from it.
  let providers = |agents: &[_]| {
    peaks
      .closed_to_all(agents, peak)
      .into_iter()
      .map(|closed| closed.provider)
      .collect::<Vec<_>>()
  };

  assert_eq!(providers(&[agent.clone()]), ["deepseek", "codex"]);
  assert_eq!(providers(&[agent.clone(), other]), ["codex"]);

  agent.peak_work_until = Some(at("2026-01-05T13:00:00Z"));
  assert_eq!(peaks.rests(&agent, peak), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_rests_at_its_account_s_windows_and_the_platform_s_it_takes() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  no_rest_windows(&scratch).await;

  let mut agent = role_agents::of_role(&ground.db, "worker").await.unwrap().remove(0);

  agent.peak_rest = true;
  agent.owner_account = Some(7);
  agent.provider = Some("deepseek".to_owned());
  agent.model = Some("a-model".to_owned());
  agent.account = None;
  agent.road_in_use = None;
  agent.fallbacks = vec![];

  let ends = async |agent: &role_agents::RoleAgent, moment| {
    Peaks::read(&ground.db, [agent]).await.ok().unwrap().rests(agent, at(moment))
  };
  let owned = |owner| {
    let mut other = agent.clone();

    other.owner_account = owner;
    other
  };

  // Where the platform holds no window, the account's own still judge.
  rest_window(&scratch, Some(7), Some(&["deepseek", "codex"]), "14:00", "15:00").await;
  assert_eq!(ends(&agent, "2026-01-05T14:30:00Z").await, Some(at("2026-01-05T15:00:00Z")));

  // The platform's for one provider and for every one, which theirs add to; another account's and the deployment's
  // own agents take the platform's alone.
  rest_window(&scratch, None, Some(&["deepseek"]), "10:00", "12:00").await;
  rest_window(&scratch, None, None, "18:00", "19:00").await;

  let provider_end = Some(at("2026-01-05T12:00:00Z"));
  let every_end = Some(at("2026-01-05T19:00:00Z"));

  for owner in [Some(7), Some(8), None] {
    assert_eq!(ends(&owned(owner), "2026-01-05T11:00:00Z").await, provider_end, "{owner:?}");
    assert_eq!(ends(&owned(owner), "2026-01-05T18:30:00Z").await, every_end, "{owner:?}");
  }

  assert_eq!(ends(&owned(Some(8)), "2026-01-05T14:30:00Z").await, None);

  // A login of another supplier falls under the windows for every provider alone.
  scratch
    .run(
      r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at")
         VALUES ('elsewhere', 'elsewhere', 9, 1, 'endpoint', '/tmp/none', 1)"#,
      vec![],
    )
    .await;

  let mut endpoint = agent.clone();

  endpoint.account = Some("elsewhere".to_owned());
  assert_eq!(ends(&endpoint, "2026-01-05T11:00:00Z").await, None);
  assert_eq!(ends(&endpoint, "2026-01-05T14:30:00Z").await, None);
  assert_eq!(ends(&endpoint, "2026-01-05T18:30:00Z").await, every_end);

  // A provider they take none of the platform's for keeps their own windows alone.
  scratch
    .run(r#"INSERT INTO "account_rest_without_defaults" VALUES (7, 'deepseek')"#, vec![])
    .await;
  assert_eq!(ends(&agent, "2026-01-05T11:00:00Z").await, None);
  assert_eq!(ends(&agent, "2026-01-05T18:30:00Z").await, None);
  assert_eq!(ends(&agent, "2026-01-05T14:30:00Z").await, Some(at("2026-01-05T15:00:00Z")));
  assert_eq!(ends(&owned(Some(8)), "2026-01-05T11:00:00Z").await, provider_end);
}
