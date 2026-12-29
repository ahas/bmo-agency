//! A record read as it grows, and what a reading holds.

use super::*;

#[test]
fn a_record_is_read_as_it_grows_and_a_last_line_still_being_written_counts_only_once_whole() {
  let dir = tempfile::tempdir().unwrap();
  let path = dir.path().join("s.jsonl");
  let mut tail = Tail::new(&path);

  assert!(tail.look().is_empty());
  std::fs::write(&path, "{\"a\":1}\nnot json\n{\"b\":").unwrap();
  assert_eq!(tail.look(), [json!({ "a": 1 })]);
  std::fs::write(&path, "{\"a\":1}\nnot json\n{\"b\":2}").unwrap();
  assert_eq!(tail.look(), [json!({ "a": 1 }), json!({ "b": 2 })]);
  std::fs::write(&path, "{\"c\":3}\n").unwrap();
  assert_eq!(tail.look(), [json!({ "c": 3 })]);
}

fn appended(path: &std::path::Path, lines: &[Value]) {
  use std::io::Write;

  let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();

  for line in lines {
    writeln!(file, "{line}").unwrap();
  }
}

fn account(tokens: i64) -> Value {
  json!({ "type": "cost-state", "modelUsage": { "claude-sonnet-5": { "inputTokens": tokens, "costUSD": 0.5 } } })
}

// A long session's history: many rounds, each a prompt, a long answer and its end.
fn history(rounds: usize) -> Vec<Value> {
  let long = "x".repeat(2000);

  (0..rounds)
    .flat_map(|at| [words(&format!("prompt {at}")), response(&format!("r{at}"), &long), end()])
    .collect()
}

// The reader a picked-up send is judged off reads what the whole-record reading of the lines since its start
// reads, however the record grows: a compaction summary stamped before the send, lines with no stamp, queue lines
// and a background shell with its notice among them.
#[test]
fn a_reader_stamped_from_a_moment_reads_what_the_lines_since_then_say() {
  let dir = tempfile::tempdir().unwrap();
  let path = dir.path().join("s.jsonl");
  let since = chrono::DateTime::parse_from_rfc3339("2026-01-01T10:00:00Z").unwrap().timestamp_millis();
  let at = |time: &str, mut line: Value| {
    line["timestamp"] = json!(format!("2026-01-01T{time}Z"));
    line
  };
  let call = json!({ "type": "assistant", "message": { "id": "a", "content": [{ "type": "tool_use", "id": "t",
    "name": "Bash", "input": { "command": "make", "run_in_background": true } }] } });
  let launched = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t",
    "content": "Command running in background with ID: b1" }] } });
  let notice = "<task-notification><task-id>b1</task-id><status>completed</status></task-notification>";
  let taken =
    |operation: &str| json!({ "type": "queue-operation", "operation": operation, "content": notice });
  let parts = [
    vec![
      at("09:00:00", words("an earlier send")),
      at("09:00:01", response("o", "old")),
      at("09:00:02", end()),
    ],
    vec![at("10:00:00", words("the work")), json!({ "type": "summary" }), at("10:00:01", call)],
    vec![
      at("10:00:02", launched),
      at("09:19:00", words("a summary of what was compacted")),
      queue("enqueue"),
    ],
    vec![
      at("10:00:03", response("b", "Waiting on the build.")),
      at("10:00:04", end()),
      words("unstamped"),
    ],
    vec![
      at("10:00:05", taken("enqueue")),
      at("10:00:06", taken("dequeue")),
      at("10:00:07", words(notice)),
    ],
    vec![
      at("10:00:08", response("c", "Built.")),
      at("10:00:09", end()),
      json!({ "type": "summary" }),
    ],
  ];
  let mut tail = Tail::from_line(&path, 3).stamped_from(since);

  for part in parts {
    appended(&path, &part);

    let held = tail.look().get(3..).unwrap_or_default();
    let whole = transcript_since(&path, since).unwrap();
    let read: Vec<&Value> = held.iter().filter(|line| !line.is_null()).collect();

    assert_eq!(read, whole.iter().collect::<Vec<_>>());

    for notices in [Notices::Joined, Notices::Apart] {
      assert_eq!(at_round_end(held, notices), at_round_end(&whole, notices));
      assert_eq!(send_coming(held, notices), send_coming(&whole, notices));
      assert_eq!(sends_owed(held, notices), sends_owed(&whole, notices));
      assert_eq!(read_round(held, notices), read_round(&whole, notices));
    }

    assert_eq!(read_send(held, 0), read_send(&whole, 0));

    assert_eq!(background_going(held), background_going(&whole));
    assert_eq!(shells_left(held), shells_left(&whole));
    assert_eq!(answer_written(held, 0), answer_written(&whole, 0));
    assert_eq!(duration_ends(held), duration_ends(&whole));
  }

  assert_eq!(tail.raw().len(), tail.lines().len());
  assert!(
    tail.raw().iter().skip(3).all(|line| !line.is_empty()),
    "every line as written is kept to be filed"
  );
}

#[test]
fn a_reader_from_the_end_holds_only_what_the_record_gained_and_what_a_whole_reading_turns_on() {
  let dir = tempfile::tempdir().unwrap();
  let path = dir.path().join("s.jsonl");

  appended(&path, &history(2000));
  appended(&path, &[account(100), queue("enqueue"), words("still being answered")]);

  let mut tail = Tail::at_end(&path);
  let from = tail.count();

  assert_eq!(from, 6003, "every line keeps its number from the record's start");
  assert_eq!(
    tail.held(),
    Held {
      records: 5,
      raw_bytes: 0
    },
    "before the floor: the last end, the account line, the queue operation, the last turn's first line and the \
     last line of the conversation"
  );

  appended(&path, &[queue("dequeue"), response("new", "the send's answer"), account(130), end()]);

  let mut whole = Tail::new(&path);
  let records = tail.look();

  assert_eq!(records.len(), from + 4);
  assert_eq!(read_send(records, from).text, "the send's answer");
  assert_eq!(
    agency_server::door::resident::spend_since(records, from).unwrap()[0].input_tokens,
    Some(30),
    "the spend is measured from the account line before the send"
  );
  assert_eq!(rests_apart(records), rests_apart(whole.look()));
  assert_eq!(ends_on_send_end(records), ends_on_send_end(whole.look()));
  assert_eq!(
    sends_owed(records, Notices::Apart).queued,
    sends_owed(whole.look(), Notices::Apart).queued
  );
  assert_eq!(tail.held().records, 9);
}

// A word taken off the queue and answered before the floor is not read as still waiting for its turn.
#[test]
fn a_reader_from_the_end_reads_a_word_answered_before_its_floor_as_answered() {
  let dir = tempfile::tempdir().unwrap();
  let path = dir.path().join("s.jsonl");

  appended(&path, &[queue("enqueue"), queue("dequeue"), end()]);
  appended(&path, &[words("the word"), response("a", "the answer"), end()]);

  let mut tail = Tail::at_end(&path);
  tail.look();

  assert!(rests_apart(tail.lines()));
}

#[test]
fn a_reader_from_the_end_of_a_record_not_written_yet_holds_all_it_gains() {
  let dir = tempfile::tempdir().unwrap();
  let path = dir.path().join("s.jsonl");
  let mut tail = Tail::at_end(&path);

  assert_eq!(tail.count(), 0);
  appended(&path, &[words("the first prompt"), response("a", "the first answer")]);
  assert_eq!(read_send(tail.look(), 0).text, "the first answer");
  assert_eq!(tail.held().records, 2);
}

#[test]
fn a_line_still_being_written_stays_above_a_floor_set_at_the_end() {
  let dir = tempfile::tempdir().unwrap();
  let path = dir.path().join("s.jsonl");

  std::fs::write(&path, format!("{}\n{}", words("before"), response("a", "being written"))).unwrap();

  let mut tail = Tail::at_end(&path);

  assert_eq!(tail.count(), 2);
  std::fs::write(&path, format!("{}\n{}\n", words("before"), response("a", "being written"))).unwrap();
  assert_eq!(read_send(tail.look(), 1).text, "being written");
}

#[test]
fn a_raised_floor_lets_go_of_the_lines_before_it_and_a_filed_line_of_its_words_as_written() {
  let dir = tempfile::tempdir().unwrap();
  let path = dir.path().join("s.jsonl");

  appended(&path, &history(10));

  let mut tail = Tail::new(&path);

  tail.look();
  assert_eq!(tail.held().records, 30);
  tail.forget_raw_before(30);
  assert_eq!(tail.held().raw_bytes, 0);
  assert_eq!(tail.raw().len(), 30, "a line as written keeps its place once let go");
  tail.forget_before(27);
  assert_eq!(
    tail.held().records,
    3 + 3,
    "the last turn's first line, the last answer and the last end, then the last round"
  );
  assert_eq!(read_send(tail.look(), 27).text, "x".repeat(2000));
}

// What a reader holds of a record's lines before `from`, written out: the marks it keeps there.
fn held_before(lines: &[Value], from: usize) -> usize {
  lines[..from]
    .iter()
    .filter(|line| !line.is_null())
    .map(|line| line.to_string().len())
    .sum()
}

#[test]
fn a_reader_for_each_of_many_sends_on_a_growing_session_holds_its_send_and_small_marks_before_it() {
  let dir = tempfile::tempdir().unwrap();
  let path = dir.path().join("s.jsonl");
  let asked = "w".repeat(4000);
  let long = "x".repeat(2000);
  let notice = format!("<task-notification><task-id>t1</task-id>{asked}</task-notification>");

  // A long supervisor session: every round its words queued and taken, a long answer and its end.
  for round in 0..300 {
    appended(
      &path,
      &[
        queued("enqueue", &asked),
        queued("dequeue", ""),
        words(&format!("prompt {round}")),
        response(&format!("r{round}"), &long),
        end(),
        account(100 + round as i64),
      ],
    );
  }

  // A notice queued before the sends, which keeps one entry standing in the queue through all of them.
  appended(&path, &[queued("enqueue", &notice)]);

  let mut first_marks = 0;

  for send in 0..30 {
    let mut tail = Tail::at_end(&path);
    let from = tail.count();
    let on_disk = std::fs::metadata(&path).unwrap().len() as usize;
    let marks = held_before(tail.lines(), from);

    if send == 0 {
      first_marks = marks;
    }

    assert!(
      marks * 20 < on_disk,
      "send {send}: {marks} bytes held before the send of {on_disk} written"
    );
    assert!(
      marks <= first_marks + send * 200,
      "send {send}: what is held before the send grows by the marks of the sends since, no more"
    );

    appended(
      &path,
      &[
        queued("enqueue", &asked),
        queued("dequeue", ""),
        words(&format!("send {send}")),
        response(&format!("n{send}"), &format!("answer {send}")),
        account(5000 + send as i64),
        end(),
      ],
    );

    let records = tail.look();
    let count = records.len();

    assert_eq!(count, from + 6);
    assert_eq!(read_round(&records[from..], Notices::Apart).text, format!("answer {send}"));
    assert_eq!(sends_owed(records, Notices::Joined).queued, 1, "one entry still stands queued");

    // What the whole record says is read the same off what the reader keeps, at the first send and the last.
    if send == 0 || send == 29 {
      let mut whole = Tail::new(&path);

      assert_eq!(sends_owed(whole.look(), Notices::Joined).queued, 1);
      assert_eq!(
        sends_owed(records, Notices::Apart).queued,
        sends_owed(whole.look(), Notices::Apart).queued,
        "a queued notice is told from queued words off its mark alone"
      );
      assert_eq!(rests_apart(records), rests_apart(whole.look()));
      assert_eq!(ends_on_send_end(records), ends_on_send_end(whole.look()));
    }

    tail.forget_raw_before(count);
    assert_eq!(tail.held().raw_bytes, 0);
    assert!(tail.held().records <= 6 + 4 + 2 * (300 + send) + 1);
  }
}

#[test]
fn a_reader_from_a_line_found_a_line_at_a_time_holds_only_the_lines_from_there_across_many_looks() {
  let dir = tempfile::tempdir().unwrap();
  let path = dir.path().join("s.jsonl");

  appended(&path, &history(300));
  appended(&path, &[words("the send picked up")]);

  // Where the send begins is found as the pickup finds it, a line at a time.
  let mut begins = None;

  each_line(&path, |at, record| {
    if record.pointer("/message/content").and_then(Value::as_str) == Some("the send picked up") {
      begins = Some(at);
    }
  });

  let begins = begins.unwrap();
  let mut tail = Tail::from_line(&path, begins);

  assert_eq!(begins, 900);
  assert_eq!(tail.count(), 901);
  assert!(
    tail.held().records <= 3 + 1,
    "the last end, turn's first line and answer before the send, and its line"
  );

  for look in 0..200 {
    appended(&path, &[step(&format!("s{look}"))]);

    let records = tail.look();

    assert_eq!(records.len(), 902 + look);
    assert!(prompted_since(records, begins));
    tail.forget_raw_before(902 + look);
    assert!(tail.held().records <= 3 + 1 + look + 1);
    assert_eq!(tail.held().raw_bytes, 0);
  }
}
