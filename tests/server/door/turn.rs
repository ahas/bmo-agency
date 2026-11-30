//! A turn put into a program's pane ending on its program's error (docs/agent-control.md, 「Telling that a turn's
//! program is gone」): a failed request the program reported through its failure hook ends the wait the moment
//! it is read, whatever herdr reads the pane as, and the error the program wrote in the answer's place once the
//! pane is no longer working. A turn's end waits on the rest of its round where its program stands, and where the
//! program is the turn's own only while background work it left goes (docs/agent-control.md, 「What a round owes,
//! read off the record」).

use agency_server::door::record::Notices;
use agency_server::door::turn::{RoundRest, end_written, over_on_error, rests_on_an_end, round_waited};
use serde_json::json;

#[test]
fn a_reported_failure_ends_the_wait_however_herdr_reads_the_pane() {
  // herdr can go on reading `working` for a look or two after the program gave the turn up.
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
fn a_turn_that_goes_on_past_a_retry_inside_its_program_is_untouched() {
  // No failure reported and no error in the record: a request the program retried and got past.
  assert!(!over_on_error(true, false, false));
  assert!(!over_on_error(false, false, false));
}

#[test]
fn a_turn_a_failed_request_ended_is_not_waited_on_for_an_end_line_it_never_writes() {
  // The record holds a partial answer and the program's error, and no line a turn ends with.
  assert!(end_written(false, false, true));
  assert!(end_written(true, false, false));
  assert!(end_written(false, true, false));
  assert!(!end_written(false, false, false), "a turn still writing its answer is waited on");
}

#[test]
fn a_round_whose_latest_turn_failed_is_read_as_over_once_its_program_rests() {
  assert!(rests_on_an_end(true, false, true), "no end line follows a failed request");
  assert!(rests_on_an_end(true, true, false));
  assert!(!rests_on_an_end(false, false, true), "a program still working owes its turn");
  assert!(!rests_on_an_end(true, false, false), "a record ending mid-turn has more to come");
}

/// a round whose count expects a turn none is coming for is over once its program rests on an end over an unchanged
/// record on two looks, and never while background work it left still goes
#[test]
fn a_round_is_over_on_a_second_look_at_rest_over_an_unchanged_record_with_nothing_going() {
  let mut rest = RoundRest::default();

  assert!(!rest.over(40, true, true, false, false), "one look is not enough");
  assert!(rest.over(40, true, true, false, false));

  let mut rest = RoundRest::default();

  assert!(!rest.over(40, true, true, false, false));
  assert!(!rest.over(41, true, true, false, false), "the record grew between the looks");
  assert!(rest.over(41, true, true, false, false));

  let mut rest = RoundRest::default();

  assert!(!rest.over(40, true, true, false, true));
  assert!(
    !rest.over(40, true, true, false, true),
    "a shell left going is still to write its notice"
  );
}

/// a turn in a pane of its own that ended on a shell it left in the background waits for that shell's notice
#[test]
fn a_program_of_the_turn_s_own_waits_on_the_round_only_while_its_background_work_goes() {
  let answered = vec![
    json!({ "type": "assistant", "message": { "role": "assistant",
            "content": [{ "type": "tool_use", "id": "toolu_s", "name": "Bash",
                          "input": { "command": "bmo check", "run_in_background": true } }] } }),
    json!({ "type": "user", "message": { "role": "user",
            "content": [{ "type": "tool_result", "tool_use_id": "toolu_s",
                          "content": "Command running in background with ID: bcheck1." }] } }),
  ];

  assert!(round_waited(false, Notices::Joined, &answered), "the shell's notice is still to come");
  assert!(!round_waited(false, Notices::Apart, &answered), "a line carrying its background apart");
  assert!(!round_waited(false, Notices::Joined, &answered[..1]), "nothing left going");
  assert!(round_waited(true, Notices::Joined, &[]), "a standing program owes its queued words too");
}
