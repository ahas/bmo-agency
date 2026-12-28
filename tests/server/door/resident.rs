//! A send put into a program's pane ending on its program's error (docs/agent-control.md, 「Telling that a send's
//! program is gone」): a failed request the program reported through its failure hook ends the wait the moment
//! it is read, whatever herdr reads the pane as, and the error the program wrote in the answer's place once the
//! pane is no longer working. A send's end waits on the rest of its round where its program stands, and where
//! the program is the send's own while background work it left goes or a send its record still owes has written
//! no end line (docs/agent-control.md, 「What a round owes, read off the record」).

use agency_server::door::record::{Notices, at_round_end, background_going};
use agency_server::door::resident::{
  AsideOutcome, RestStep, RoundLook, RoundRest, Spaced, Timings, end_written, over_on_error,
  rests_on_an_end, round_waited, standing_outcome, takes_word,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

// How a round's wait is looked at in these tests: the record's length, the program's rest, whether the record
// ends on a send's end the round is done with, whether a failed request was reported, whether background work
// of the round goes still, and whether the record says a send is coming — with a rest on a send that never
// comes woken after three looks and ended after six of them.
const WAKE_BOUND: u32 = 3;
const KILL_BOUND: u32 = 6;

fn look(lines: usize, at_rest: bool, at_end: bool, failure: bool, going: bool, coming: bool) -> RoundLook {
  RoundLook {
    lines,
    at_rest,
    at_end,
    failure_reported: failure,
    work_going: going,
    send_coming: coming,
    wake_after: Some(WAKE_BOUND),
    kill_after: KILL_BOUND,
    unwritten_after: None,
  }
}

// The same look where the wait holds no road to the program at all.
fn nowake(lines: usize, coming: bool) -> RoundLook {
  let mut one = look(lines, true, false, false, false, coming);

  one.wake_after = None;
  one
}

#[test]
fn a_reported_failure_ends_the_wait_however_herdr_reads_the_pane() {
  // herdr can go on reading `working` for a look or two after the program gave the send up.
  assert!(over_on_error(true, false, true), "reported while herdr reads working");
  assert!(over_on_error(false, false, true), "reported at rest");
  assert!(over_on_error(true, true, true));
}

#[test]
fn an_error_written_in_the_answer_s_place_ends_the_wait_once_the_pane_is_not_working() {
  assert!(!over_on_error(true, true, false), "still working on past it");
  assert!(over_on_error(false, true, false));
}

#[test]
fn a_send_that_goes_on_past_a_retry_inside_its_program_is_untouched() {
  // No failure reported and no error in the record: a request the program retried and got past.
  assert!(!over_on_error(true, false, false));
  assert!(!over_on_error(false, false, false));
}

#[test]
fn a_send_a_failed_request_ended_is_not_waited_on_for_an_end_line_it_never_writes() {
  // The record holds a partial answer and the program's error, and no line a send ends with.
  assert!(end_written(false, false, true));
  assert!(end_written(true, false, false));
  assert!(end_written(false, true, false));
  assert!(!end_written(false, false, false), "a send still writing its answer is waited on");
}

#[test]
fn a_round_whose_latest_send_failed_is_read_as_over_once_its_program_rests() {
  assert!(rests_on_an_end(true, false, true), "no end line follows a failed request");
  assert!(rests_on_an_end(true, true, false));
  assert!(!rests_on_an_end(false, false, true), "a program still working owes its send");
  assert!(!rests_on_an_end(true, false, false), "a record ending mid-send has more to come");
}

/// a round whose count expects a send none is coming for is over once its program rests on an end over an unchanged
/// record on two looks, and never while background work it left still goes
#[test]
fn a_round_is_over_on_a_second_look_at_rest_over_an_unchanged_record_with_nothing_going() {
  let mut rest = RoundRest::default();

  assert_eq!(
    rest.step(look(40, true, true, false, false, false)),
    RestStep::Waiting,
    "one look is not enough"
  );
  assert_eq!(rest.step(look(40, true, true, false, false, false)), RestStep::Over);

  let mut rest = RoundRest::default();

  assert_eq!(rest.step(look(40, true, true, false, false, false)), RestStep::Waiting);
  assert_eq!(
    rest.step(look(41, true, true, false, false, false)),
    RestStep::Waiting,
    "the record grew between the looks"
  );
  assert_eq!(rest.step(look(41, true, true, false, false, false)), RestStep::Over);

  let mut rest = RoundRest::default();

  assert_eq!(rest.step(look(40, true, true, false, true, false)), RestStep::Waiting);
  assert_eq!(
    rest.step(look(40, true, true, false, true, false)),
    RestStep::Waiting,
    "a shell left going is still to write its notice"
  );
}

/// a wait holding another word that the send ended is over once the program has rested on a record that never
/// came to that end for the bound's looks, counted again from any look that breaks the rest
#[test]
fn a_record_that_never_comes_to_its_end_is_waited_for_no_longer_than_its_bound() {
  let resting = |lines: usize, after: Option<u32>| {
    let mut one = look(lines, true, false, false, false, false);

    one.unwritten_after = after;
    one
  };
  let mut rest = RoundRest::default();

  assert_eq!(rest.step(resting(0, Some(3))), RestStep::Waiting);
  assert_eq!(rest.step(resting(0, Some(3))), RestStep::Waiting);
  assert_eq!(rest.step(resting(1, Some(3))), RestStep::Waiting, "the record grew");
  assert_eq!(rest.step(resting(1, Some(3))), RestStep::Waiting);

  let mut working = resting(1, Some(3));

  working.work_going = true;
  assert_eq!(rest.step(working), RestStep::Waiting);
  assert_eq!(rest.step(resting(1, Some(3))), RestStep::Waiting, "counted again from the start");
  assert_eq!(rest.step(resting(1, Some(3))), RestStep::Waiting);
  assert_eq!(rest.step(resting(1, Some(3))), RestStep::Over);

  let mut rest = RoundRest::default();

  for _ in 0..KILL_BOUND {
    assert_eq!(rest.step(resting(0, None)), RestStep::Waiting, "no word of an end");
  }
}

/// a round the record says a send is still coming for is not waited out in silence: once the program has
/// rested on a record that writes nothing new for the wake bound's looks, agency's own words are put into it,
/// and a session that writes nothing after them is ended at its own bound. The count starts again on a record
/// that grows, on a program that works again, and where nothing was coming; a send of the round still going
/// holds both off.
#[test]
fn a_notice_that_never_goes_in_wakes_the_program_and_ends_a_session_that_stays_silent() {
  let coming = look(40, true, false, false, false, true);
  let mut rest = RoundRest::default();

  assert_eq!(rest.step(coming), RestStep::Waiting, "one look at rest");
  assert_eq!(rest.step(coming), RestStep::Waiting, "two looks of a wake bound of three");
  assert_eq!(rest.step(coming), RestStep::Wake, "its notice is put to the program");
  assert_eq!(rest.step(coming), RestStep::Waiting, "it was woken once, not again every look");

  // The wake's own words stand in the record: the silence past them is counted from there.
  let mut rest = RoundRest::default();

  rest.step(coming);
  rest.step(coming);
  assert_eq!(rest.step(coming), RestStep::Wake);
  assert_eq!(
    rest.step(look(41, true, false, false, false, true)),
    RestStep::Waiting,
    "the record grew"
  );

  for nth in 0..KILL_BOUND - 2 {
    assert_eq!(
      rest.step(look(41, true, false, false, false, true)),
      RestStep::Waiting,
      "look {nth} of the silence past the wake"
    );
  }

  assert_eq!(rest.step(look(41, true, false, false, false, true)), RestStep::Kill);

  // A program that works again, and a round with nothing coming, hold no wake and no kill.
  let mut rest = RoundRest::default();

  rest.step(coming);
  assert_eq!(
    rest.step(look(40, false, false, false, false, true)),
    RestStep::Waiting,
    "the program works"
  );
  assert_eq!(
    rest.step(look(40, true, false, false, false, false)),
    RestStep::Waiting,
    "nothing stands coming"
  );
  assert_eq!(rest.step(coming), RestStep::Waiting, "the wait starts again from nothing woken");
  assert_eq!(rest.step(coming), RestStep::Waiting);
  assert_eq!(rest.step(coming), RestStep::Wake, "the next wake bound wakes it");

  // A send of the round still going holds both off: its notice has not had its chance to go in.
  let mut rest = RoundRest::default();

  for _ in 0..KILL_BOUND {
    assert_eq!(
      rest.step(look(40, true, false, false, true, true)),
      RestStep::Waiting,
      "the work it waits on still goes"
    );
  }

  // Where the wait holds no road to the program, the silence bound ends it without a wake.
  let mut rest = RoundRest::default();

  for _ in 0..KILL_BOUND - 1 {
    assert_eq!(rest.step(nowake(40, true)), RestStep::Waiting);
  }

  assert_eq!(rest.step(nowake(40, true)), RestStep::Kill, "no wake to send, so the bound ends it");
  assert_eq!(
    rest.step(nowake(40, false)),
    RestStep::Waiting,
    "with nothing coming there is nothing to end"
  );

  // Where the record does end on a send's end the round is done with, that is the end the wait takes.
  let mut rest = RoundRest::default();

  assert_eq!(rest.step(look(40, true, true, false, false, false)), RestStep::Waiting);
  assert_eq!(rest.step(look(40, true, true, false, false, false)), RestStep::Over);
}

/// a send in a pane of its own that ended on a shell it left in the background waits for that shell's
/// notice, and one that left nothing going waits on the round no further
#[test]
fn a_program_of_the_send_s_own_waits_on_the_round_while_its_background_work_goes() {
  let answered = vec![launch(), answer(LAUNCHED)];

  assert!(round_waited(false, Notices::Joined, &answered), "the shell's notice is still to come");
  assert!(!round_waited(false, Notices::Apart, &answered), "a line carrying its background apart");
  assert!(!round_waited(false, Notices::Joined, &answered[..1]), "nothing left going");
  assert!(round_waited(true, Notices::Joined, &[]), "a standing program owes its queued words too");
}

fn words(text: &str) -> Value {
  json!({ "type": "user", "message": { "content": text } })
}

fn said(text: &str) -> Value {
  json!({ "type": "assistant", "message": { "role": "assistant", "content": [{ "type": "text", "text": text }] } })
}

fn answer(text: &str) -> Value {
  json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "toolu_s", "content": text }] } })
}

fn launch() -> Value {
  json!({ "type": "assistant", "message": { "role": "assistant",
          "content": [{ "type": "tool_use", "id": "toolu_s", "name": "Bash",
                        "input": { "command": "bmo check", "run_in_background": true } }] } })
}

fn end() -> Value {
  json!({ "type": "system", "subtype": "turn_duration" })
}

fn queue(operation: &str, content: &str) -> Value {
  json!({ "type": "queue-operation", "operation": operation, "content": content })
}

// How the program answers a shell call it has put in its own background, and the notice it queues when that
// shell ends: the notice names the task and the status it ended on, so nothing of the launch is left going
// while the notice itself still waits in the queue.
const LAUNCHED: &str = "Command running in background with ID: bcheck1.";
const NOTICE: &str = "<task-notification>\n<task-id>bcheck1</task-id>\n<tool-use-id>toolu_s</tool-use-id>\n<status>completed</status>\n<summary>the check ended</summary>\n</task-notification>";

/// the record a job's stop left when the run it had put in the background ended while its answer was being
/// written, in the order the program wrote them: the notice queued, the answer, the notice taken off the
/// queue, the stop's summary and the end line, with nothing left running. That stop is no end of the send —
/// the notice was taken up to open a send of its own, which has written no end line yet — and the send goes
/// on to that send's stop, whose words are the answer (docs/agent-control.md, 「What a round owes, read off
/// the record」)
#[test]
fn a_stop_over_a_notice_taken_up_off_its_queue_is_no_end_of_the_send() {
  let stopped = vec![
    words("ROUND"),
    launch(),
    answer(LAUNCHED),
    said("Waiting on the current run."),
    queue("enqueue", NOTICE),
    queue("dequeue", ""),
    end(),
  ];

  assert!(!background_going(&stopped), "the notice names the status its task ended on");
  assert!(
    round_waited(false, Notices::Joined, &stopped),
    "the notice's send has written no end line yet"
  );
  assert!(
    !at_round_end(&stopped, Notices::Joined),
    "a program resting over this record is not at its round's end"
  );

  let answered = [stopped.clone(), vec![words(NOTICE), said("the check passed"), end()]].concat();

  assert!(!round_waited(false, Notices::Joined, &answered), "every owed send has written its end");
  assert!(at_round_end(&answered, Notices::Joined));
  assert!(
    !round_waited(false, Notices::Apart, &stopped),
    "a line carrying its background apart owes the notice's send nothing"
  );
}

/// the same stop read where the program had not taken the notice off its queue yet: the notice stands queued,
/// so the send is still not over, and the rest rule passes the stop over all the same
#[test]
fn a_stop_over_a_notice_still_queued_is_no_end_of_the_send() {
  let stopped = vec![
    words("ROUND"),
    launch(),
    answer(LAUNCHED),
    queue("enqueue", NOTICE),
    said("Resting on the format run's notice."),
    end(),
  ];

  assert!(
    round_waited(false, Notices::Joined, &stopped),
    "the queued notice is still to open a send"
  );
  assert!(!at_round_end(&stopped, Notices::Joined), "the notice has still to be taken up");

  let taken_up = [stopped, vec![queue("dequeue", ""), words(NOTICE), said("it passed"), end()]].concat();

  assert!(
    !round_waited(false, Notices::Joined, &taken_up),
    "the notice's send has written its end"
  );
}

/// a record read from part of its way through, as a send picked up after agency's restart reads it, holds a
/// notice taken off a queue whose queueing line stands before what the reading sees. That take-off opens no
/// send of this round's and is no reason to keep waiting: the rest rule reads the round as over, which is what
/// keeps a picked-up send from waiting on an end line none is coming for
#[test]
fn a_take_off_the_record_never_showed_queued_holds_the_send_no_further() {
  let left = vec![
    words("ROUND"),
    said("the answer"),
    queue("dequeue", ""),
    json!({ "type": "system", "subtype": "stop_hook_summary" }),
    end(),
  ];

  assert!(!round_waited(false, Notices::Joined, &left), "no entry was taken off the queue");
  assert!(
    at_round_end(&left, Notices::Joined),
    "the count expects a send none is coming for, so the rest rule ends it"
  );
}

// Where a word for the job goes into its program: while the send works, on a shell command of its own or on the
// model's answer, and while it rests on background work of the round's own that still goes. A program at rest
// with nothing of its round going takes none (docs/agent-control.md, 「Words for a running job」).
#[test]
fn a_word_goes_in_while_the_send_works_or_rests() {
  assert!(takes_word(true, false), "at work");
  assert!(takes_word(false, true), "at rest");
  assert!(!takes_word(false, false), "gone, or standing on a person's answer");
}

#[test]
fn a_word_that_cannot_go_in_now_is_answered_waiting_or_kept() {
  assert_eq!(standing_outcome(true), AsideOutcome::Waiting);
  assert_eq!(standing_outcome(false), AsideOutcome::Refused);
}

// A live talk's program is looked at as often as a word in it, and only looks as far apart as another send's
// confirm that it rests.
#[test]
fn a_live_talk_looks_often_and_confirms_at_the_usual_pace() {
  let usual = Timings::default();
  let live = Timings::live_talk();

  assert_eq!(live.poll, Duration::from_millis(100));
  assert_eq!(live.settle, usual.poll);
  assert_eq!(usual.settle, Duration::ZERO);

  let start = Instant::now();
  let mut spaced = Spaced::new(live.settle);
  let due: Vec<u64> = (0..=20)
    .map(|look| look * 100)
    .filter(|at| spaced.due(start + Duration::from_millis(*at)))
    .collect();

  assert_eq!(due, [0, 1000, 2000]);
}
