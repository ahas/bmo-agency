//! A send's progress kept as one moment (docs/agent-control.md, 「A run's tool calls are held to a clock」, a job's
//! send that makes no progress): a send that stands still past the stall span is told once, and again only after
//! it moved and stood still again; a line alike the last few, digits aside, is no progress; nothing is told while
//! the supervisor already holds the wait. Every moment is the test's own.

use agency_server::door::stall::{Progress, StallChange, StallClock, Stalled, Standstill, Waits, alike};
use serde_json::{Value, json};

const SPAN: i64 = 900_000;

fn clock() -> StallClock {
  StallClock {
    after_ms: SPAN,
    end_at_rest_ms: SPAN,
    end_working_ms: 4 * SPAN,
    idle_cpu_percent: 5,
    recent: 4,
    lines: 5,
    chars: 300,
  }
}

fn stamp(ms: i64) -> String {
  chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms).unwrap().to_rfc3339()
}

fn called(command: &str, at: i64) -> Value {
  json!({
    "type": "assistant", "timestamp": stamp(at),
    "message": { "content": [
      { "type": "tool_use", "id": format!("t{at}"), "name": "Bash", "input": { "command": command } }
    ] }
  })
}

fn answered(text: &str, at: i64) -> Value {
  json!({
    "type": "user", "timestamp": stamp(at),
    "message": { "content": [
      { "type": "tool_result", "tool_use_id": format!("t{at}"), "content": text }
    ] }
  })
}

fn waits() -> Vec<Waits> {
  vec![Waits {
    tool: "Bash until rg -q '^exit ' run.txt; do sleep 30; done".to_owned(),
    lines: vec!["every card it may use is taken; asking again every minute".to_owned()],
    resting: None,
  }]
}

fn changes(progress: &mut Progress) -> Vec<StallChange> {
  std::iter::from_fn(|| progress.take()).collect()
}

fn stalled_since(changes: &[StallChange]) -> Vec<i64> {
  changes
    .iter()
    .filter_map(|change| match change {
      StallChange::Stalled(Stalled { since, .. }) => Some(*since),
      StallChange::Resumed => None,
    })
    .collect()
}

#[test]
fn a_send_that_stands_still_is_told_once_and_again_only_after_it_moved_and_stood_still_again() {
  let mut progress = Progress::new(clock());
  let mut records = vec![called("cargo build", 0)];

  progress.records(&records, 0, 1_000);

  let mut told = vec![];

  for now in (1_000..=3 * SPAN).step_by(10_000) {
    progress.judge(now, false, waits);
    told.extend(changes(&mut progress));
  }

  assert_eq!(
    stalled_since(&told),
    [0],
    "told once, its stall counted from the record's last line: {told:?}"
  );
  assert!(!told.contains(&StallChange::Resumed));

  let StallChange::Stalled(stall) = &told[0] else { unreachable!() };

  assert_eq!(stall.at, SPAN + 1_000, "told at the first read past the span");
  assert_eq!(stall.waits, waits(), "carrying what it waits on");

  // The model writes a new line: the stall is over, said once.
  let moved_at = 3 * SPAN + 5_000;

  records.push(answered("Finished release profile", moved_at));
  progress.records(&records, 0, moved_at);
  progress.judge(moved_at, false, waits);
  assert_eq!(changes(&mut progress), [StallChange::Resumed]);

  // Standing still again, it is told again, counted from the move.
  progress.judge(moved_at + SPAN - 1, false, waits);
  assert!(changes(&mut progress).is_empty(), "not before the span");
  progress.judge(moved_at + SPAN, false, waits);
  assert_eq!(stalled_since(&changes(&mut progress)), [moved_at]);
}

#[test]
fn a_send_whose_model_keeps_writing_new_lines_is_never_told() {
  let mut progress = Progress::new(clock());
  let mut records = vec![];

  for (step, now) in (0..4 * SPAN).step_by(60_000).enumerate() {
    // Digits are no difference between two lines, so each crate is named by a letter.
    let name = ["store", "server", "policy", "herdr", "tools", "gateway", "siren"][step % 7];

    records.push(called(&format!("cargo test -p {name}"), now));
    records.push(answered(&format!("test result for {name}: ok"), now));
    progress.records(&records, 0, now);
    progress.judge(now, false, waits);
    assert!(changes(&mut progress).is_empty(), "a working send is not told, at {now}");
  }
}

#[test]
fn a_poll_made_again_and_again_with_the_same_answer_is_no_progress() {
  let mut progress = Progress::new(clock());
  let mut records = vec![];
  let mut told = vec![];

  for (pass, now) in (0..2 * SPAN).step_by(60_000).enumerate() {
    records.push(called("sleep 60; tail -3 /tmp/run.txt", now));
    records.push(answered(&format!("asking again every minute ({pass} tries)"), now));
    progress.records(&records, 0, now);
    progress.judge(now, false, waits);
    told.extend(changes(&mut progress));
  }

  assert_eq!(stalled_since(&told).len(), 1, "the poll is told once: {told:?}");
  assert_eq!(alike("waited 12s, 3 ahead"), alike("waited 140s, 1 ahead"));
  assert_ne!(alike("Compiling store v0.1.0"), alike("Compiling server v0.1.0"));
}

#[test]
fn the_same_command_made_again_under_new_words_is_no_progress() {
  let mut progress = Progress::new(clock());
  let mut records = vec![];
  let mut told = vec![];

  for (pass, now) in (0..2 * SPAN).step_by(60_000).enumerate() {
    records.push(json!({
      "type": "assistant", "timestamp": stamp(now),
      "message": { "content": [
        { "type": "tool_use", "id": format!("t{now}"), "name": "Bash",
          "input": { "command": "rg -rn needle src", "description": format!("Search again, try {pass}") } }
      ] }
    }));
    records.push(answered("src/a.rs:n", now));
    progress.records(&records, 0, now);
    progress.judge(now, false, waits);
    told.extend(changes(&mut progress));
  }

  assert_eq!(stalled_since(&told).len(), 1, "the loop is told once: {told:?}");
}

#[test]
fn output_grown_with_a_new_last_line_is_progress_and_a_repeated_line_is_not() {
  let mut progress = Progress::new(clock());

  progress.records(&[], 0, 0);
  progress.output("run.txt", 77, || Some("asking again every minute (1)".to_owned()), 0);

  // The same line with a new count, every minute: the send stands still.
  for (pass, now) in (60_000..=SPAN).step_by(60_000).enumerate() {
    let line = format!("asking again every minute ({})", pass + 2);

    progress.output("run.txt", 77 + 30 * (pass as u64 + 1), || Some(line), now);
  }

  progress.judge(SPAN, false, waits);
  assert_eq!(stalled_since(&changes(&mut progress)), [0]);

  // A new line moves it.
  progress.output("run.txt", 10_000, || Some("clip step finished".to_owned()), SPAN + 10_000);
  assert_eq!(changes(&mut progress), [StallChange::Resumed]);

  // A source that only stays at its size is no progress, nor is its first read; one grown with no line is.
  progress.output("run.txt", 10_000, || panic!("a source that did not grow is not read"), SPAN + 20_000);
  progress.output("agent-a.jsonl", 500, || None, SPAN + 20_000);
  progress.output("agent-a.jsonl", 900, || None, 2 * SPAN);
  progress.judge(2 * SPAN + SPAN / 2, false, waits);
  assert!(changes(&mut progress).is_empty(), "the subagent's record grew");
}

#[test]
fn processor_time_above_the_idle_share_is_progress_and_below_it_is_not() {
  let mut progress = Progress::new(clock());

  progress.records(&[], 0, 0);

  for now in (10_000..=SPAN).step_by(10_000) {
    progress.burned(100, 10_000, now);
  }

  progress.judge(SPAN, false, waits);
  assert_eq!(stalled_since(&changes(&mut progress)), [0], "a poll's share is no progress");

  progress.burned(9_000, 10_000, SPAN + 10_000);
  assert_eq!(changes(&mut progress), [StallChange::Resumed], "a build's is");
}

#[test]
fn nothing_is_told_while_the_supervisor_holds_the_wait_and_it_is_told_once_he_no_longer_does() {
  let mut progress = Progress::new(clock());

  progress.records(&[], 0, 0);
  progress.judge(2 * SPAN, true, || panic!("what it waits on is not read while it is not told"));
  assert!(changes(&mut progress).is_empty());

  progress.judge(2 * SPAN + 10_000, false, waits);
  assert_eq!(stalled_since(&changes(&mut progress)), [0]);
}

#[test]
fn a_send_taken_up_says_its_first_move_so_a_stall_told_before_it_is_let_go() {
  let mut progress = Progress::taken_up(clock());

  progress.records(&[called("bmo check", 0)], 0, 5_000);
  assert!(changes(&mut progress).is_empty(), "the first read only learns the record");

  progress.records(&[called("bmo check", 0), answered("check passed", 6_000)], 0, 6_000);
  assert_eq!(changes(&mut progress), [StallChange::Resumed]);

  progress.records(
    &[called("bmo check", 0), answered("check passed", 6_000), called("git push", 7_000)],
    0,
    7_000,
  );
  assert!(changes(&mut progress).is_empty(), "said once");
}

#[test]
fn a_send_handed_to_its_rest_tells_no_stall_left_untaken_and_says_its_next_move() {
  let mut progress = Progress::new(clock());

  progress.records(&[called("bmo check", 0)], 0, 1_000);
  progress.judge(SPAN, false, waits);
  progress.hand_to_rest(SPAN);
  progress.judge(SPAN + 1_000, false, waits);
  assert!(changes(&mut progress).is_empty(), "the rest judges it from here");

  progress.records(&[called("bmo check", 0), answered("check passed", SPAN + 2_000)], 0, SPAN + 2_000);
  assert_eq!(changes(&mut progress), [StallChange::Resumed]);
}

#[test]
fn a_run_of_alike_calls_is_told_once_at_the_policy_s_count() {
  let mut progress = Progress::new(clock());
  let mut records = vec![called("ls src", 0), answered("a.rs", 0)];
  let count = policy::tool_clock::TOOL_CLOCK.stall.repeat_say;

  // The first read only learns the record.
  progress.records(&records, 0, 0);

  let mut told = vec![];

  for at in 1..=(count as i64 + 3) {
    let now = at * 1_000;

    records.push(called("ls src", now));
    records.push(answered("a.rs", now));
    progress.records(&records, 0, now);
    told.extend(std::iter::from_fn(|| progress.take_repeated()));
  }

  assert_eq!(told, [count], "told once, as the run reaches the count");

  // Going on to the stop count it is told once more, which ends the job's send.
  let stop = policy::tool_clock::TOOL_CLOCK.stall.repeat_stop;

  for at in (count as i64 + 4)..=(stop as i64 + 2) {
    let now = at * 1_000;

    records.push(called("ls src", now));
    records.push(answered("a.rs", now));
    progress.records(&records, 0, now);
    told.extend(std::iter::from_fn(|| progress.take_repeated()));
  }

  assert_eq!(told, [count, stop]);

  // A call answered otherwise starts the run again.
  records.push(called("ls src", 99_000));
  records.push(answered("a.rs b.rs", 99_000));
  progress.records(&records, 0, 99_000);
  assert_eq!(progress.take_repeated(), None);
}

#[test]
fn the_alike_call_run_carries_from_one_send_to_the_next_and_across_a_restart() {
  let count = policy::tool_clock::TOOL_CLOCK.stall.repeat_say;
  let mut records = vec![];
  let mut told = vec![];

  // One send counts part of the run and leaves it. The first read only learns, so the record begins empty
  // and the pairs are read as they come.
  let mut first = Progress::new(clock());

  for step in 0..(count as i64 - 2) {
    let now = step * 1_000;

    records.push(called("ls src", now));
    records.push(answered("a.rs", now));
    first.records(&records, 0, now);
    told.extend(std::iter::from_fn(|| first.take_repeated()));
  }

  assert!(told.is_empty(), "short of the count nothing is told");

  let left = first.take_call_run().expect("the run the send leaves for its job");

  assert_eq!(left.repeats, count - 2);
  assert!(first.take_call_run().is_none(), "asked again, nothing moved");

  // The next send carries it, and the run reaching the count there is told.
  let mut next = Progress::carried(clock(), Some(left.clone()));

  for step in (count as i64 - 2)..(count as i64 + 1) {
    let now = step * 1_000;

    records.push(called("ls src", now));
    records.push(answered("a.rs", now));
    next.records(&records, 0, now);
    told.extend(std::iter::from_fn(|| next.take_repeated()));
  }

  assert_eq!(told, [count], "the run counted on from the send before");

  // A restart takes the send up on the run its job left. The first read only learns the record, and what
  // the run had reached before is told no second time; it is the stop count the carried run goes on to.
  let left = next.take_call_run().expect("the run the send left");
  let mut taken = Progress::taken_up_carried(clock(), Some(left));
  let stop = policy::tool_clock::TOOL_CLOCK.stall.repeat_stop;

  for step in (count as i64 + 2)..=(stop as i64 + 2) {
    let now = step * 1_000;

    records.push(called("ls src", now));
    records.push(answered("a.rs", now));
    taken.records(&records, 0, now);
    told.extend(std::iter::from_fn(|| taken.take_repeated()));
  }

  assert_eq!(told, [count, stop], "the run went on across the restart to its stop count");
}

#[test]
fn calls_made_side_by_side_pair_with_their_own_answers() {
  let count = policy::tool_clock::TOOL_CLOCK.stall.repeat_say;
  let mut progress = Progress::new(clock());
  let mut records = vec![];
  let mut told = vec![];

  // Two alike calls at once, answered in the other order: each answer counts against its own call, so one
  // round moves the run by two, and the count is reached in half the rounds.
  for step in 0..(count as i64 / 2 + 1) {
    let now = step * 1_000;

    records.push(json!({
      "type": "assistant", "timestamp": stamp(now),
      "message": { "content": [
        { "type": "tool_use", "id": format!("a{now}"), "name": "Bash", "input": { "command": "ls src" } },
        { "type": "tool_use", "id": format!("b{now}"), "name": "Bash", "input": { "command": "ls src" } },
      ] }
    }));
    records.push(json!({
      "type": "user", "timestamp": stamp(now),
      "message": { "content": [
        { "type": "tool_result", "tool_use_id": format!("b{now}"), "content": "a.rs" },
        { "type": "tool_result", "tool_use_id": format!("a{now}"), "content": "a.rs" },
      ] }
    }));
    progress.records(&records, 0, now);
    told.extend(std::iter::from_fn(|| progress.take_repeated()));
  }

  assert_eq!(told, [count], "both pairs counted, so the run reaches the count at once");
}

#[test]
fn a_loop_cycling_through_several_calls_is_told_and_stopped() {
  let say = policy::tool_clock::TOOL_CLOCK.stall.repeat_say;
  let stop = policy::tool_clock::TOOL_CLOCK.stall.repeat_stop;
  let mut progress = Progress::new(clock());
  let mut records = vec![];
  let mut told = vec![];

  // Three greps made in turn, each answered as before: no two calls in a row are alike, yet each repeats.
  for round in 0..(stop as i64 + 1) {
    for (at, command) in ["grep a f1", "grep a f2", "grep a f3"].into_iter().enumerate() {
      let now = round * 10_000 + at as i64 * 1_000;

      records.push(called(command, now));
      records.push(answered("exit 1", now));
    }

    progress.records(&records, 0, round * 10_000 + 3_000);
    told.extend(std::iter::from_fn(|| progress.take_repeated()));
  }

  assert_eq!(told, [say, stop], "the cycle is told at the say count and stopped at the stop count");
}

#[test]
fn a_call_a_long_job_makes_now_and_then_is_not_a_loop() {
  let mut progress = Progress::new(clock());
  let mut records = vec![];
  let mut told = vec![];

  // `git status`, answered alike, between fifty other calls each time: never within the recent window often enough.
  for round in 0..30_i64 {
    let base = round * 100_000;

    records.push(called("git status", base));
    records.push(answered("clean", base));

    for other in 0..50_i64 {
      let now = base + 1_000 + other * 1_000;

      // Letters, not digits: the stall reads digits away, so names told apart by numbers alone read alike.
      let name: String = [round, other]
        .iter()
        .map(|n| char::from(b'a' + u8::try_from(n % 26).unwrap()))
        .collect();
      let shelf: String = [other / 26, round / 26]
        .iter()
        .map(|n| char::from(b'a' + u8::try_from(*n).unwrap()))
        .collect();

      records.push(called(&format!("cat {name}{shelf}"), now));
      records.push(answered(&format!("text of {name}{shelf}"), now));
    }

    progress.records(&records, 0, base + 60_000);
    told.extend(std::iter::from_fn(|| progress.take_repeated()));
  }

  assert!(told.is_empty(), "told {told:?}");
}

#[test]
fn a_send_with_new_lines_a_subagent_s_record_growing_or_processor_time_is_never_ended_however_long_it_runs()
{
  let clock = clock();
  let kinds: [fn(&mut Progress, u64, i64); 3] = [
    |progress, pass, now| {
      let line = answered(&format!("step {}", "x".repeat(pass as usize)), now);

      progress.records(&[line], 0, now);
    },
    |progress, pass, now| progress.output("agent-a.jsonl", 500 * pass, || None, now),
    |progress, _, now| progress.burned(9_000, 10_000, now),
  ];

  for moves in kinds {
    let (mut progress, mut standstill) = (Progress::new(clock.clone()), Standstill::default());

    progress.records(&[], 0, 0);
    progress.output("agent-a.jsonl", 1, || None, 0);

    for pass in 1..=48 {
      let now = pass as i64 * SPAN / 2;

      moves(&mut progress, pass, now);
      assert_eq!(standstill.ended(&clock, progress.moved_at(), now, true), None, "pass {pass}");
    }
  }
}

#[test]
fn a_still_send_is_ended_sooner_at_rest_than_at_work_and_one_just_come_to_rest_is_given_its_span() {
  let clock = clock();
  let ends = |standstill: &mut Standstill, now: i64, working: bool| {
    standstill.ended(&clock, Some(0), now, working).is_some()
  };

  // A long answer writes no line until it is whole, and the program comes to rest on it.
  let mut standstill = Standstill::default();

  assert!(!ends(&mut standstill, 3 * SPAN, true));
  assert!(!ends(&mut standstill, 3 * SPAN + 1, false), "it has only just come to rest");
  assert!(ends(&mut standstill, 4 * SPAN + 1, false));

  // Looks changing between rest and work never carry it past the span at work.
  let mut standstill = Standstill::default();

  for pass in 0..8 {
    assert!(!ends(&mut standstill, pass * SPAN / 2, pass % 2 == 0), "pass {pass}");
  }

  assert!(ends(&mut standstill, 4 * SPAN, false));
  assert_eq!(standstill.ended(&clock, None, 100 * SPAN, false), None, "nothing of it has been read");
}
