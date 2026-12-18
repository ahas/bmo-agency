use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use agency_server::door::place_run::*;
use agency_server::lines::place::{FAILURE_KIND, PLACE_VARIABLE};
use policy::resident_run::RESIDENT_RUN;
use serde_json::Value;

fn place() -> tempfile::TempDir {
  tempfile::tempdir().expect("a temporary place")
}

#[test]
fn a_run_begun_is_ended_once_and_a_person_s_send_is_never_marked_handed() {
  let dir = place();

  begin_run(
    dir.path(),
    "bmo-word-w-1",
    "the owner's word",
    10,
    BTreeMap::from([("BMO_RUN_NAME".into(), "r".into())]),
  )
  .unwrap();
  hand_run(dir.path(), true);
  assert!(handed_file(dir.path()).exists());
  hand_run(dir.path(), false);
  assert!(!handed_file(dir.path()).exists());
  end_run(dir.path(), 20).unwrap();
  end_run(dir.path(), 30).unwrap();

  let run = read_run(dir.path()).unwrap();

  assert_eq!((run.started_at, run.ended_at, run.person), (10, Some(20), false));
  assert_eq!(
    serde_json::to_value(&run).unwrap(),
    serde_json::json!({ "name": "bmo-word-w-1", "title": "the owner's word", "person": false, "startedAt": 10, "endedAt": 20, "env": { "BMO_RUN_NAME": "r" } })
  );

  std::fs::write(
    run_file(dir.path()),
    r#"{"name":null,"title":null,"person":true,"startedAt":1,"endedAt":null}"#,
  )
  .unwrap();
  hand_run(dir.path(), true);
  assert!(!handed_file(dir.path()).exists());
}

#[test]
fn a_word_on_its_way_into_the_record_holds_the_bot_s_run_open_against_a_send_s_end_for_as_long_as_its_mark_is_fresh()
 {
  let dir = place();

  begin_run(dir.path(), "job-1", "a job", 10, BTreeMap::new()).unwrap();

  let before = agency_server::now_ms();

  push_run(dir.path(), true);
  assert!(push_pending(dir.path(), before), "a mark made after the end was stamped is fresh to it");

  // A mark its door never took back holds nothing once the wait it covers has passed.
  let past = agency_server::now_ms() + RESIDENT_RUN.submit_ms as i64;

  assert!(!push_pending(dir.path(), past));

  for kind in ["stop", FAILURE_KIND] {
    record_call(dir.path(), kind, &Value::Null, agency_server::now_ms(), false, None).unwrap();
    assert_eq!(read_run(dir.path()).unwrap().ended_at, None, "{kind}");
  }

  record_call(dir.path(), "stop", &Value::Null, past, false, None).unwrap();
  assert_eq!(read_run(dir.path()).unwrap().ended_at, Some(past));

  end_run(dir.path(), past).unwrap();
  assert!(!pushing_file(dir.path()).exists(), "the send's end takes the mark");

  push_run(dir.path(), true);
  begin_run(dir.path(), "job-2", "the next", 20, BTreeMap::new()).unwrap();
  assert!(!pushing_file(dir.path()).exists(), "a run begun takes no mark of the one before");

  push_run(dir.path(), true);
  push_run(dir.path(), false);
  assert!(!push_pending(dir.path(), before));
}

#[test]
fn a_person_s_send_is_never_marked_pushing_and_ends_with_its_stop() {
  let dir = place();
  let person = r#"{"name":null,"title":null,"person":true,"startedAt":1,"endedAt":null}"#;

  push_run(dir.path(), true);
  assert!(!pushing_file(dir.path()).exists(), "a place naming no run is marked nothing");

  begin_run(dir.path(), "job-1", "a job", 10, BTreeMap::new()).unwrap();
  push_run(dir.path(), true);
  std::fs::write(run_file(dir.path()), person).unwrap();
  record_call(dir.path(), "stop", &Value::Null, agency_server::now_ms(), false, None).unwrap();
  assert!(read_run(dir.path()).unwrap().ended_at.is_some(), "a mark left holds no person's send");

  push_run(dir.path(), false);
  push_run(dir.path(), true);
  assert!(!pushing_file(dir.path()).exists());
}

#[test]
fn a_failed_request_s_end_closes_the_run_and_is_the_latest_send_s_until_a_prompt_or_a_stop_follows() {
  let dir = place();
  let failed = serde_json::json!({
    "hook_event_name": "StopFailure",
    "error": "server_error",
    "last_assistant_message": "API Error: 503 card busy",
  });

  begin_run(dir.path(), "chat-1", "a send", 10, BTreeMap::new()).unwrap();
  record_call(dir.path(), "submit", &Value::Null, 11, false, None).unwrap();
  record_call(dir.path(), FAILURE_KIND, &failed, 12, false, None).unwrap();

  assert_eq!(read_run(dir.path()).unwrap().ended_at, Some(12));

  let failure = latest_failure(dir.path(), 10).expect("the send's failure");

  assert_eq!(
    failure.failure(),
    ("API Error: 503 card busy".to_owned(), Some("server_error".to_owned()))
  );
  // Since a moment after it, there is none.
  assert!(latest_failure(dir.path(), 13).is_none());

  // A prompt after it is a send the failure is not.
  record_call(dir.path(), "submit", &Value::Null, 14, false, None).unwrap();
  assert!(latest_failure(dir.path(), 10).is_none());

  // A failure naming nothing still says what it was.
  record_call(dir.path(), FAILURE_KIND, &Value::Null, 15, false, None).unwrap();
  assert_eq!(
    latest_failure(dir.path(), 10).unwrap().failure(),
    ("the request failed".to_owned(), None)
  );
  record_call(dir.path(), "stop", &Value::Null, 16, false, None).unwrap();
  assert!(latest_failure(dir.path(), 10).is_none());
}

// A background task's notice the program handed itself is its own bookkeeping, not a word said to the
// send: the failure its send ended on stands under it, and the notice opens no send of anyone's.
#[test]
fn a_notice_after_a_failure_hides_it_neither_and_opens_no_send() {
  let dir = place();
  let failed = serde_json::json!({
    "hook_event_name": "StopFailure",
    "error": "rate_limit",
    "last_assistant_message": "You've hit your weekly limit · resets Oct 16, 6am",
  });
  let notice = serde_json::json!({
    "prompt": "<task-notification>\n<task-id>t-1</task-id>\n<status>completed</status>\n<summary>done</summary>\n</task-notification>",
    "session_id": "s",
  });

  begin_run(dir.path(), "job-1", "a job", 10, BTreeMap::new()).unwrap();
  record_call(dir.path(), FAILURE_KIND, &failed, 12, false, None).unwrap();
  record_call(dir.path(), "submit", &notice, 13, false, None).unwrap();

  let failure = latest_failure(dir.path(), 10).expect("the notice leaves the failure the latest send's");

  assert_eq!(failure.kind, FAILURE_KIND);
  assert_eq!(failure.failure().1, Some("rate_limit".to_owned()));
  // The notice closed nothing and opened nothing: the run stands as the failure left it.
  let run = read_run(dir.path()).unwrap();

  assert!(!run.person, "a notice is no person's send");
  assert_eq!(run.ended_at, Some(12), "the failure closed the run and the notice reopened nothing");

  // The call itself is kept: the record says the notice went in, whatever the run does.
  assert!(
    read_hooks(dir.path(), 0).iter().any(|hook| hook.kind == "submit" && hook.at == 13),
    "the notice's submit stands in the record"
  );

  // A word of the conversation after it is a send of its own: the failure is no longer the latest send's.
  record_call(
    dir.path(),
    "submit",
    &serde_json::json!({ "prompt": "go on", "session_id": "s" }),
    14,
    false,
    None,
  )
  .unwrap();
  assert!(latest_failure(dir.path(), 10).is_none(), "a real prompt bounds the failure");
}

// A notice the program hands itself after its run ended takes back no mark for a word of the bot's still
// to arrive: the submit that follows the mark is the bot's own word, and the notice must not eat it.
#[test]
fn a_notice_submit_leaves_an_ended_run_ended_and_its_handed_mark_standing() {
  let dir = place();
  let notice = serde_json::json!({
    "prompt": "<task-notification>\n<task-id>t-1</task-id>\n<status>completed</status>\n</task-notification>",
    "session_id": "s",
  });

  begin_run(dir.path(), "job-1", "a job", 10, BTreeMap::new()).unwrap();
  end_run(dir.path(), 11).unwrap();
  hand_run(dir.path(), true);
  record_call(dir.path(), "submit", &notice, 12, false, None).unwrap();

  assert_eq!(read_run(dir.path()).unwrap().ended_at, Some(11), "the ended run stands ended");
  assert!(handed_file(dir.path()).exists(), "the mark for a word still to arrive stands");
}

#[test]
fn a_failure_ends_the_holds_count_as_a_stop_does() {
  let dir = place();

  begin_run(dir.path(), "job-1", "a job", 10, BTreeMap::new()).unwrap();
  record_call(dir.path(), "held", &Value::Null, 11, false, None).unwrap();
  record_call(dir.path(), "held", &Value::Null, 12, false, None).unwrap();
  assert_eq!(open_hold(dir.path(), STOP_HOLDS).unwrap().held, 2);

  // Kept open, as a round still owing a send keeps it, so the holds are read again.
  record_call(dir.path(), FAILURE_KIND, &Value::Null, 13, true, None).unwrap();
  assert_eq!(read_run(dir.path()).unwrap().ended_at, None);
  assert_eq!(open_hold(dir.path(), STOP_HOLDS).unwrap().held, 0);
}

/// names the run going and when it started
#[test]
fn the_status_line_names_the_run_going_and_when_it_started_on_seouls_clock() {
  use policy::door_words::DOOR_WORDS;
  use policy::fill_marks;

  let started = chrono::NaiveDate::from_ymd_opt(2026, 9, 21)
    .and_then(|day| day.and_hms_opt(3, 22, 0))
    .map(|at| at.and_utc().timestamp_millis())
    .unwrap();
  let run = PlaceRun {
    name: Some("bmo-chat-2".into()),
    title: Some("room test".into()),
    person: false,
    started_at: started,
    ended_at: None,
    env: None,
  };

  assert_eq!(
    status_line(Some(&run)),
    fill_marks(
      &DOOR_WORDS.status_line.running,
      &[("name", "bmo-chat-2"), ("title", "room test"), ("at", "12:22")]
    )
  );
  assert_eq!(status_line(None), DOOR_WORDS.status_line.resting);
  assert_eq!(
    status_line(Some(&PlaceRun {
      ended_at: Some(started + 60_000),
      ..run.clone()
    })),
    fill_marks(&DOOR_WORDS.status_line.rested_after_run, &[("at", "12:23"), ("name", "bmo-chat-2")])
  );
  assert_eq!(
    status_line(Some(&PlaceRun {
      person: true,
      ..run
    })),
    fill_marks(&DOOR_WORDS.status_line.person, &[("at", "12:22")])
  );
}

#[test]
fn the_readings_around_a_send_are_the_session_s_own_and_never_the_one_stamped_at_its_end() {
  let reading = |at: i64, session: &str, total: f64| StatusRecord {
    at,
    payload: serde_json::json!({ "session_id": session, "cost": { "total_cost_usd": total } }),
    login: None,
  };
  let records = [
    reading(5, "s", 1.0),
    reading(6, "other", 9.0),
    reading(20, "s", 2.0),
    reading(21, "s", 3.0),
  ];
  let newest_first = || records.iter().rev().cloned();
  let around = status_around(newest_first(), 10, 20, Some("s"));

  assert_eq!(around.before, Some(records[0].payload.clone()));
  assert_eq!(around.after, Some(records[3].payload.clone()));
  assert_eq!(status_around(newest_first(), 10, 20, None).before, Some(records[1].payload.clone()));
  assert_eq!(status_around(newest_first(), 4, 30, Some("s")), StatusAround::default());
}

#[test]
fn a_place_s_lines_that_do_not_parse_are_passed_over() {
  let dir = place();

  std::fs::write(
    dir.path().join("hooks.jsonl"),
    "{\"at\":1,\"kind\":\"stop\",\"payload\":{}}\nnot json\n\n{\"at\":2,\"kind\":\"submit\"}\n",
  )
  .unwrap();

  let hooks = read_hooks(dir.path(), 0);

  assert_eq!(
    hooks.iter().map(|hook| (hook.at, hook.kind.as_str())).collect::<Vec<_>>(),
    [(1, "stop"), (2, "submit")]
  );
}

#[test]
fn a_session_s_lines_are_taken_out_of_both_records_and_every_line_where_no_session_is_named() {
  let dir = place();
  let call = |session: &str, words: &str| serde_json::json!({ "at": 1, "payload": { "session_id": session, "prompt": words } });
  let other = [call("other", "kept"), serde_json::json!({ "at": 2, "payload": {} })];

  for file in [status_file(dir.path()), hooks_file(dir.path())] {
    write_lines(
      &file,
      &[call("taken", "taken words"), other[0].clone(), call("taken", "more"), other[1].clone()],
    );
    append_text(&file, "not json\n");
  }

  forget_records(dir.path(), Some("taken")).unwrap();

  let kept = format!("{}\n{}\nnot json\n", other[0], other[1]);

  assert_eq!(std::fs::read_to_string(status_file(dir.path())).unwrap(), kept);
  assert_eq!(std::fs::read_to_string(hooks_file(dir.path())).unwrap(), kept);
  assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);

  forget_records(dir.path(), None).unwrap();

  assert_eq!(std::fs::read_to_string(status_file(dir.path())).unwrap(), "");
  assert_eq!(std::fs::read_to_string(hooks_file(dir.path())).unwrap(), "");

  // A place that never kept a record has nothing to take.
  let empty = place();

  forget_records(empty.path(), Some("taken")).unwrap();
  forget_records(empty.path(), None).unwrap();
  assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);
}

fn append_text(path: &Path, text: &str) {
  use std::io::Write as _;

  std::fs::OpenOptions::new()
    .append(true)
    .open(path)
    .unwrap()
    .write_all(text.as_bytes())
    .unwrap();
}

fn write_lines(path: &Path, lines: &[Value]) {
  let text: String = lines.iter().map(|line| format!("{line}\n")).collect();

  std::fs::write(path, text).unwrap();
}

fn append_lines(path: &Path, lines: &[Value]) {
  for line in lines {
    append(path, line).unwrap();
  }
}

#[test]
fn a_reading_since_a_moment_goes_back_a_crossing_s_while_and_no_further() {
  let dir = place();
  let since = 1_000_000;
  let hook = |at: i64, kind: &str| serde_json::json!({ "at": at, "kind": kind, "payload": {} });

  write_lines(
    &dir.path().join("hooks.jsonl"),
    &[
      // Stamped after the moment, but behind a line older than any crossing: never reached.
      hook(since + 500, "stop"),
      hook(since - CROSSED_MS - 1, "submit"),
      hook(since + 10, "submit"),
      // Crossed with the line before it: passed over without ending the reading.
      hook(since - 10, "held"),
      hook(since + 20, "stop"),
    ],
  );

  assert_eq!(
    read_hooks(dir.path(), since)
      .iter()
      .map(|hook| (hook.at, hook.kind.as_str()))
      .collect::<Vec<_>>(),
    [(since + 10, "submit"), (since + 20, "stop")]
  );
}

#[tokio::test(start_paused = true)]
async fn the_reading_before_a_send_is_found_however_far_back_and_the_one_after_as_it_arrives() {
  let dir = place();
  let path = status_file(dir.path());
  let (started_at, ended_at) = (10_000_000, 10_000_100);
  let reading = |at: i64, session: &str, total: i64| serde_json::json!({ "at": at, "payload": { "session_id": session, "cost": { "total_cost_usd": total } } });

  write_lines(
    &path,
    &[reading(1_000, "s", 1), reading(2_000, "other", 9), reading(started_at + 50, "s", 2)],
  );

  let arriving = {
    let path = path.clone();
    let mut after = reading(ended_at + 900, "s", 3);

    after["login"] = serde_json::json!({ "configDir": "/home/tester/.claude", "token": null });

    tokio::spawn(async move {
      tokio::time::sleep(Duration::from_secs(2)).await;
      append_lines(&path, &[reading(ended_at + 800, "other", 8), after]);
    })
  };
  let around = status_after_send(
    dir.path(),
    started_at,
    ended_at,
    Some("s"),
    Duration::from_secs(1),
    Duration::from_secs(10),
    || true,
    || std::future::ready(false),
  )
  .await
  .expect("no stop stood over the run");

  arriving.await.unwrap();

  assert_eq!(around.before.map(|before| before["cost"]["total_cost_usd"].clone()), Some(1.into()));
  assert_eq!(around.after.map(|after| after["cost"]["total_cost_usd"].clone()), Some(3.into()));
  assert_eq!(around.login.map(|login| login.config_dir), Some("/home/tester/.claude".to_owned()));
}

// A program standing on a node answers its status line through the home bridge, and a call made while the node's
// link was being made again never reaches the place: the send the record closed is not held on it.
#[tokio::test(start_paused = true)]
async fn a_reading_that_never_follows_a_send_s_end_is_given_up_at_the_bound_with_the_program_alive() {
  let dir = place();
  let (started_at, ended_at) = (10_000_000, 10_000_100);
  let reading = |at: i64, total: i64| serde_json::json!({ "at": at, "payload": { "session_id": "s", "cost": { "total_cost_usd": total } } });

  write_lines(&status_file(dir.path()), &[reading(started_at - 10, 1), reading(started_at + 50, 2)]);

  let began = tokio::time::Instant::now();
  let around = status_after_send(
    dir.path(),
    started_at,
    ended_at,
    Some("s"),
    Duration::from_secs(1),
    Duration::from_secs(10),
    || true,
    || std::future::ready(false),
  )
  .await
  .expect("no stop stood over the run");

  assert_eq!(around.before.map(|before| before["cost"]["total_cost_usd"].clone()), Some(1.into()));
  assert_eq!(around.after, None, "no reading followed the send's end");
  assert_eq!(
    began.elapsed(),
    Duration::from_secs(10),
    "the wait ends at its bound, not before and not later"
  );
}

#[tokio::test(start_paused = true)]
async fn a_stop_ends_the_wait_for_the_reading_after_a_send_whatever_the_program_does() {
  let dir = place();
  let stopped = std::sync::atomic::AtomicBool::new(false);
  let began = tokio::time::Instant::now();
  let waited = status_after_send(
    dir.path(),
    10_000_000,
    10_000_100,
    Some("s"),
    Duration::from_secs(1),
    Duration::from_secs(600),
    || true,
    || {
      // The stop stands from the third look on.
      let now = began.elapsed() >= Duration::from_secs(2);

      stopped.store(now, std::sync::atomic::Ordering::SeqCst);
      std::future::ready(now)
    },
  )
  .await;

  assert_eq!(waited, None, "a stop ends the wait and the send ends stopped");
  assert!(stopped.load(std::sync::atomic::Ordering::SeqCst));
  assert!(began.elapsed() < Duration::from_secs(4), "{:?}", began.elapsed());
}

#[test]
fn the_run_s_variables_go_into_the_place_and_the_program_s_environment_keeps_none_of_them() {
  let env = BTreeMap::from([
    ("PATH".to_owned(), "/bin".to_owned()),
    ("BMO_RUN_NAME".to_owned(), "r".to_owned()),
    ("BMO_RUN_ROOM".to_owned(), "1".to_owned()),
  ]);

  assert_eq!(run_variables(&env).keys().collect::<Vec<_>>(), ["BMO_RUN_NAME", "BMO_RUN_ROOM"]);
  assert_eq!(
    resident_environment(&env, Path::new("/p")),
    BTreeMap::from([("PATH".to_owned(), "/bin".to_owned()), (PLACE_VARIABLE.to_owned(), "/p".to_owned())])
  );
}

fn ended_record() -> Vec<Value> {
  vec![
    serde_json::json!({ "type": "user", "message": { "content": "the round" } }),
    serde_json::json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": "the answer" }] } }),
    serde_json::json!({ "type": "system", "subtype": "turn_duration" }),
  ]
}

/// the foreground rests, whatever the screen reads, once the place's last call bounding a send is a stop stamped
/// since the moment asked and the record ends on a send's end; a submit after it, or a stop before that moment,
/// is not rest
#[test]
fn the_foreground_rests_on_a_stop_since_the_prompt_and_a_record_ended() {
  let dir = place();
  let running =
    serde_json::json!({ "background_tasks": [{ "id": "a60", "type": "subagent", "status": "running" }] });

  record_call(dir.path(), "submit", &Value::Null, 10, false, None).unwrap();
  assert!(!foreground_rests(dir.path(), &ended_record(), 0), "a send going");

  record_call(dir.path(), "stop", &running, 20, false, None).unwrap();
  assert!(foreground_rests(dir.path(), &ended_record(), 15));
  assert!(!foreground_rests(dir.path(), &ended_record(), 25), "a stop before the prompt");
  assert!(!foreground_rests(dir.path(), &ended_record()[..2], 15), "a record still writing");

  record_call(dir.path(), "submit", &Value::Null, 30, false, None).unwrap();
  assert!(!foreground_rests(dir.path(), &ended_record(), 15), "a send going again");
}

/// the tasks a stop ends are those the last stop named running that nothing in the background record ended since,
/// and once written stopped they are no longer among them
#[test]
fn a_stop_ends_what_the_last_stop_named_running_and_nothing_since_ended() {
  let dir = place();
  let stop = serde_json::json!({ "background_tasks": [
    { "id": "a60", "type": "subagent", "status": "running", "description": "split" },
    { "id": "b1", "type": "shell", "status": "running", "description": "find" },
    { "id": "b2", "type": "shell", "status": "completed", "description": "done" },
  ] });

  record_call(dir.path(), "stop", &stop, 10, false, None).unwrap();

  let ids = |tasks: Vec<RunningTask>| tasks.into_iter().map(|task| task.id).collect::<Vec<_>>();

  assert_eq!(ids(last_stop_tasks(dir.path())), ["a60", "b1"]);

  write_stopped(dir.path(), &["b1".to_owned()], 11).unwrap();
  assert_eq!(ids(last_stop_tasks(dir.path())), ["a60"]);
}

#[test]
fn a_typed_line_is_read_only_while_a_typed_line_opened_it_and_it_has_not_ended() {
  let submit = |prompt: &str| serde_json::json!({ "prompt": prompt, "session_id": "s" });
  let dir = place();

  // A line typed while no run of the bot's stands opens a person's send the read answers until it ends.
  record_call(dir.path(), "submit", &submit("read my mail"), 10, false, None).unwrap();
  assert_eq!(typed_line(dir.path()), Some(10));
  record_call(dir.path(), "stop", &Value::Null, 11, false, None).unwrap();
  assert_eq!(typed_line(dir.path()), None);

  // A slash command opens a person's send in the record but no typed one; a background task's notice opens
  // neither, and leaves the ended run as it stands.
  record_call(dir.path(), "submit", &submit("/compact"), 20, false, None).unwrap();
  assert_eq!(read_run(dir.path()).map(|run| run.person), Some(true));
  assert_eq!(typed_line(dir.path()), None);
  record_call(dir.path(), "stop", &Value::Null, 21, false, None).unwrap();
  record_call(dir.path(), "submit", &submit("<task-notification> done"), 30, false, None).unwrap();
  assert_eq!(
    read_run(dir.path()).map(|run| (run.person, run.ended_at)),
    Some((true, Some(21))),
    "the notice opened no send of anyone's"
  );
  assert_eq!(typed_line(dir.path()), None);
  record_call(dir.path(), "stop", &Value::Null, 31, false, None).unwrap();

  // The bot's send, and a word of the bot's that lands after its send ended, are never a person's.
  begin_run(dir.path(), "chat-1", "a round", 40, BTreeMap::new()).unwrap();
  record_call(dir.path(), "submit", &submit("the round"), 41, false, None).unwrap();
  assert_eq!(typed_line(dir.path()), None);
  record_call(dir.path(), "stop", &Value::Null, 42, false, None).unwrap();
  hand_run(dir.path(), true);
  record_call(dir.path(), "submit", &submit("a pushed word"), 43, false, None).unwrap();
  assert_eq!(typed_line(dir.path()), None);
  record_call(dir.path(), "stop", &Value::Null, 44, false, None).unwrap();

  // A send whose run names it a person's but whose opening submit the record does not hold is no typed one.
  std::fs::write(
    run_file(dir.path()),
    r#"{"name":null,"title":null,"person":true,"startedAt":50,"endedAt":null}"#,
  )
  .unwrap();
  assert_eq!(typed_line(dir.path()), None);
}

#[test]
fn the_numbers_pushed_into_a_run_are_noted_in_order_and_read_only_under_the_run_s_name() {
  let dir = place();

  assert!(pushed_messages(dir.path(), "run-a").is_empty());

  note_pushed(dir.path(), "run-a", &[]).unwrap();
  assert!(!pushed_file(dir.path()).exists());

  note_pushed(dir.path(), "run-a", &[7]).unwrap();
  note_pushed(dir.path(), "run-a", &[9, 7, 11]).unwrap();
  assert_eq!(pushed_messages(dir.path(), "run-a"), vec![7, 9, 11]);
  assert!(pushed_messages(dir.path(), "run-b").is_empty());

  note_pushed(dir.path(), "run-b", &[20]).unwrap();
  assert_eq!(pushed_messages(dir.path(), "run-b"), vec![20]);
  assert!(pushed_messages(dir.path(), "run-a").is_empty());
}
