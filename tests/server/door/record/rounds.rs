//! A round read off the record: the sends owed, the notices and where it ends.

use super::*;

#[test]
fn a_round_is_going_until_its_end_line_and_a_word_taken_inside_it_leaves_nothing_queued() {
  assert_eq!(
    read_round(&[json!({ "type": "user" }), step("a")], Notices::Joined).state,
    RoundState::Working
  );

  let done =
    read_round(&[json!({ "type": "user" }), step("a"), response("b", "answer"), end()], Notices::Joined);

  assert_eq!((done.state, done.text.as_str()), (RoundState::Ended, "answer"));
  assert_eq!(
    read_send(&[json!({ "type": "user" }), step("a"), response("b", "answer"), end()], 0).spend[0]
      .input_tokens,
    Some(13)
  );
  assert_eq!(
    {
      let spend = &read_send(&[json!({ "type": "user" }), response("b", "answer"), end()], 0).spend[0];
      (spend.cache_read_tokens, spend.cache_write_tokens, spend.tokens)
    },
    (None, None, 15),
    "a kind the transcript's usage does not carry is none, not 0"
  );

  let lines = [
    step("a"),
    queue("enqueue"),
    queue("remove"),
    json!({ "type": "attachment" }),
    response("b", "both"),
    end(),
  ];

  assert_eq!(sends_owed(&lines, Notices::Joined).queued, 0);
  assert_eq!(read_round(&lines, Notices::Joined).state, RoundState::Ended);
}

#[test]
fn a_word_pushed_after_the_last_tool_call_opens_a_send_of_its_own_and_the_round_answers_with_the_last() {
  let lines = vec![step("a"), queue("enqueue"), response("b", "first answer"), end()];

  assert_eq!(sends_owed(&lines, Notices::Joined).queued, 1);
  assert_eq!(read_round(&lines, Notices::Joined).state, RoundState::Working);

  let after = [lines, vec![queue("dequeue"), words("WORD-X"), response("c", "PINEAPPLE"), end()]].concat();
  let round = read_round(&after, Notices::Joined);

  assert_eq!(sends_owed(&after, Notices::Joined).queued, 0);
  assert_eq!((round.state, round.text.as_str()), (RoundState::Ended, "PINEAPPLE"));
}

#[test]
fn a_round_hands_on_each_sends_answer_with_what_opened_the_send() {
  let notice =
    json!({ "type": "user", "message": { "content": "<task-notification>done</task-notification>" } });
  let lines = [
    words("ROUND"),
    step("a"),
    queue("enqueue"),
    response("b", "the first reply"),
    end_at("1970-01-01T00:00:01Z"),
    queue("dequeue"),
    words("MORE FOR THIS SEND."),
    response("c", "the second reply"),
    end_at("1970-01-01T00:00:02Z"),
    notice,
    response("d", "the task finished"),
    end(),
  ];
  let round = read_round(&lines, Notices::Joined);

  assert_eq!(round.text, "the second reply\n\nthe task finished");
  assert_eq!(
    round.answers,
    [
      agent_session::SpannedAnswer {
        text: "the first reply".into(),
        opened: agent_session::Opened::Handed,
        ended_at: Some(1_000),
      },
      agent_session::SpannedAnswer {
        text: "the second reply".into(),
        opened: agent_session::Opened::Handed,
        ended_at: Some(2_000),
      },
      agent_session::SpannedAnswer {
        text: "the task finished".into(),
        opened: agent_session::Opened::Program,
        ended_at: None,
      },
    ]
  );
}

fn end_at(stamp: &str) -> Value {
  let mut line = end();

  line["timestamp"] = json!(stamp);
  line
}

fn notice_words() -> Value {
  words(&format!("{} \n\n{}", RESIDENT_RUN.notice_lead, DOOR_WORDS.notes.compacted))
}

// A send that answered, then the one a queued word opened.
fn then_queued(word: Value, reply: &str) -> Vec<Value> {
  vec![
    words("ROUND"),
    step("a"),
    queue("enqueue"),
    response("b", "the plan"),
    end_at("1970-01-01T00:00:01Z"),
    queue("dequeue"),
    word,
    response("c", reply),
    end_at("1970-01-01T00:00:02Z"),
  ]
}

fn answers_of(round: &Round) -> Vec<(&str, agent_session::Opened, Option<i64>)> {
  round.answers.iter().map(|one| (one.text.as_str(), one.opened, one.ended_at)).collect()
}

#[test]
fn a_notice_s_send_adds_to_the_answer_before_it_and_never_takes_its_place() {
  use agent_session::Opened::Handed;

  let lines = then_queued(notice_words(), "noted");
  let joined = read_round(&lines, Notices::Joined);

  assert_eq!(joined.text, "the plan\n\nnoted");
  assert_eq!(answers_of(&joined), [("the plan\n\nnoted", Handed, Some(2_000))]);

  let chat = chat_line(&DOOR_WORDS.chat.compacted, 0);
  let apart = read_round(&then_queued(words(&chat), "noted"), Notices::Apart);

  assert_eq!(apart.text, "the plan");
  assert_eq!(answers_of(&apart), [("the plan", Handed, Some(1_000))]);

  let wrapped = format!("<pasted_content id=\"1a\">\n{chat}\n</pasted_content id=\"1a\">");

  assert_eq!(read_round(&then_queued(words(&wrapped), "noted"), Notices::Apart).text, "the plan");

  // A record kept before the lead was shortened reads as a notice all the same.
  let kept = words(&format!(
    "{}: it is no new task. \n\n{}",
    RESIDENT_RUN.notice_lead, DOOR_WORDS.notes.compacted
  ));

  assert_eq!(read_round(&then_queued(kept, "noted"), Notices::Apart).text, "the plan");

  // With no answer before it, the notice's send is all the round has.
  let alone = [notice_words(), response("a", "noted"), end()];

  assert_eq!(read_round(&alone, Notices::Joined).text, "noted");
  assert_eq!(read_round(&alone, Notices::Apart).text, "noted");
}

#[test]
fn words_that_are_more_than_a_notice_are_read_as_handed() {
  let summary = json!({ "type": "user", "isCompactSummary": true, "message": { "content": "This session is being continued" } });
  let handed = [
    words("a word handed over from outside"),
    words(&format!("{} \n\n{}", RESIDENT_RUN.joined_lead, TOOL_CLOCK.round.wake_words)),
    words(&chat_line(&TOOL_CLOCK.round.wake_words, 0)),
    words(&format!("{}\nand a person's line", chat_line(&DOOR_WORDS.chat.compacted, 0))),
  ];

  for word in handed {
    assert_eq!(read_round(&then_queued(word, "rewritten"), Notices::Joined).text, "rewritten");
  }

  let mut beside = then_queued(notice_words(), "rewritten");
  beside.insert(7, words("a person's word"));

  assert_eq!(read_round(&beside, Notices::Joined).text, "rewritten");

  // The summary a compaction writes into the notice's send is nobody's word.
  let mut compacted = then_queued(notice_words(), "noted");
  compacted.insert(7, summary);

  assert_eq!(read_round(&compacted, Notices::Joined).text, "the plan\n\nnoted");
}

#[test]
fn a_notice_taken_inside_a_task_notification_s_send_leaves_it_the_program_s_own() {
  let notification =
    json!({ "type": "user", "message": { "content": "<task-notification>done</task-notification>" } });
  let absorbed = json!({
    "type": "attachment",
    "attachment": { "type": "queued_command", "commandMode": "prompt", "prompt": notice_words()["message"]["content"] },
  });
  let lines = [
    words("ROUND"),
    response("a", "the plan"),
    end(),
    notification,
    absorbed,
    response("b", "it ran"),
    end(),
  ];
  let round = read_round(&lines, Notices::Joined);

  assert_eq!(round.answers[1].opened, agent_session::Opened::Program);
  assert_eq!(round.text, "the plan\n\nit ran");
}

#[test]
fn words_that_waited_together_open_one_send_and_an_answer_written_again_goes_out_once() {
  let stop_summary = json!({ "type": "system", "subtype": "stop_hook_summary" });
  let lines = vec![
    words("ROUND"),
    step("a"),
    queue("enqueue"),
    queue("remove"),
    step("b"),
    queue("enqueue"),
    queue("enqueue"),
    response("c", "first answer"),
    queue("dequeue"),
    queue("dequeue"),
    stop_summary.clone(),
    end(),
  ];

  assert_eq!(sends_owed(&lines, Notices::Joined).queued, 0);
  assert_eq!(read_round(&lines, Notices::Joined).state, RoundState::Working);

  let after = [
    lines,
    vec![
      words("WORD-X"),
      json!({ "type": "attachment" }),
      words("WORD-Y"),
      response("d", "both words"),
      stop_summary.clone(),
      end(),
    ],
  ]
  .concat();
  let round = read_round(&after, Notices::Joined);

  assert_eq!((round.state, round.text.as_str()), (RoundState::Ended, "both words"));

  let draft = "Not written yet.\n\n| Gate | Accuracy |\n|---|---|\n| people-search | 0.878 |";
  let rewritten = format!("{draft}\n\nThe audio for B-1000 sentence 2 is uploaded again.");
  let lines = [
    words("ROUND"),
    step("a"),
    queue("enqueue"),
    response("b", draft),
    queue("dequeue"),
    stop_summary.clone(),
    end(),
    words("More for the answer you are making now: and upload the audio too so I can check it"),
    step("c"),
    step("d"),
    response("e", &rewritten),
    stop_summary,
    end(),
  ];
  let round = read_round(&lines, Notices::Joined);

  assert_eq!((round.state, round.text.as_str()), (RoundState::Ended, rewritten.as_str()));
}

#[test]
fn sends_owed_count_takings_off_words_taken_straight_and_words_pulled_back() {
  let lines = vec![
    step("a"),
    queue("enqueue"),
    queue("enqueue"),
    response("b", "one"),
    queue("dequeue"),
    end(),
    words("WORD-X"),
    response("c", "two"),
    queue("dequeue"),
    end(),
    words("WORD-Y"),
  ];

  assert_eq!(
    sends_owed(&lines, Notices::Joined),
    Owed {
      queued: 0,
      owed: 3,
      queued_notices: 0,
      take_off_sends: 2,
      turn_unbegun: false,
    }
  );
  assert_eq!(read_round(&lines, Notices::Joined).state, RoundState::Working);
  assert_eq!(
    read_round(&[lines, vec![response("d", "three"), end()]].concat(), Notices::Joined).state,
    RoundState::Ended
  );

  let lines = vec![
    words("ROUND"),
    response("a", "first"),
    json!({ "type": "system", "subtype": "stop_hook_summary" }),
    end(),
    words("More for the answer you are making now: 2 new message(s)"),
  ];

  assert_eq!(
    sends_owed(&lines, Notices::Joined),
    Owed {
      queued: 0,
      owed: 2,
      queued_notices: 0,
      take_off_sends: 0,
      turn_unbegun: false,
    }
  );
  assert_eq!(read_round(&lines, Notices::Joined).state, RoundState::Working);

  let ended = read_round(&[lines, vec![response("b", "rewritten"), end()]].concat(), Notices::Joined);

  assert_eq!((ended.state, ended.text.as_str()), (RoundState::Ended, "rewritten"));

  let pulled = [
    step("a"),
    queue("enqueue"),
    queue("enqueue"),
    queue("popAll"),
    response("b", "x"),
    end(),
  ];

  assert_eq!(
    sends_owed(&pulled, Notices::Joined),
    Owed {
      queued: 0,
      owed: 1,
      queued_notices: 0,
      take_off_sends: 0,
      turn_unbegun: false,
    }
  );
  assert_eq!(read_round(&pulled, Notices::Joined).state, RoundState::Ended);
}

#[test]
fn an_escape_is_an_interrupted_round_and_the_program_s_error_answers_nothing() {
  let escaped = [
    step("a"),
    json!({ "type": "user", "message": { "content": [{ "type": "text", "text": "[Request interrupted by user for tool use]" }] } }),
  ];

  assert_eq!(read_round(&escaped, Notices::Joined).state, RoundState::Interrupted);

  let failed = json!({ "type": "assistant", "isApiErrorMessage": true, "message": { "id": "e", "model": "<synthetic>", "content": [{ "type": "text", "text": "API Error: 529 Overloaded" }] } });

  assert_eq!(
    read_send(&[failed.clone(), end()], 0).error.as_deref(),
    Some("API Error: 529 Overloaded")
  );
  // An error line that names no kind has none.
  assert_eq!(read_send(&[failed.clone(), end()], 0).error_kind, None);
  assert_eq!(read_round(&[failed, end()], Notices::Joined).text, "");
}

const OTHER: &str = "<task-notification>\n<task-id>a61</task-id>\n<tool-use-id>toolu_2</tool-use-id>\n<status>completed</status>\n<summary>the second run finished</summary>\n</task-notification>";

/// read with notices apart, a round ends at its own send's end, a notice queued after it is no word it handed
/// over, and the send the program opens on that notice is no round's: it owes it nothing and takes nothing from
/// it; read joined, the same notice holds the round and adds its answer, as a job's send reads it
#[test]
fn a_round_read_with_notices_apart_ends_at_its_own_send_and_takes_nothing_from_a_notice_s_send() {
  let answered = vec![words("[chat:1] the round"), response("a", "the answer"), end()];
  let queued_after = [answered.clone(), vec![queued("enqueue", NOTICE)]].concat();

  assert_eq!(read_round(&queued_after, Notices::Apart).state, RoundState::Ended);
  assert_eq!(sends_owed(&queued_after, Notices::Apart).queued, 0);
  assert_eq!(read_round(&queued_after, Notices::Joined).state, RoundState::Working);

  let notice_send = [
    queued_after.clone(),
    vec![queued("dequeue", ""), words(NOTICE), response("b", "noted"), end()],
  ]
  .concat();
  let apart = read_round(&notice_send, Notices::Apart);
  let joined = read_round(&notice_send, Notices::Joined);

  assert_eq!(
    (apart.state, apart.text.as_str(), apart.answers.len()),
    (RoundState::Ended, "the answer", 1)
  );
  assert_eq!((joined.state, joined.text.as_str()), (RoundState::Ended, "the answer\n\nnoted"));
}

/// read with notices apart, a round whose words went in while a notice's send worked waits for the send its
/// words were taken into, and answers with that send alone
#[test]
fn a_round_whose_words_wait_behind_a_notice_s_send_ends_with_the_send_they_went_into() {
  let behind = vec![queued("enqueue", "[chat:2] the round"), words(NOTICE), response("a", "noted"), end()];

  assert_eq!(sends_owed(&behind, Notices::Apart).queued, 1);
  assert_eq!(read_round(&behind, Notices::Apart).state, RoundState::Working);

  let taken = [
    behind,
    vec![queued("dequeue", ""), words("[chat:2] the round"), response("b", "the answer"), end()],
  ]
  .concat();
  let round = read_round(&taken, Notices::Apart);

  assert_eq!((round.state, round.text.as_str()), (RoundState::Ended, "the answer"));
}

/// the foreground rests, read off the record, where its last line of the conversation is a send's end, a notice
/// queued or taken up inside a send passed over, and no word handed over waits in the queue
#[test]
fn the_foreground_rests_on_a_send_s_end_whatever_notices_come_after_it() {
  let ended = vec![words("the round"), response("a", "the answer"), end()];

  assert!(rests_apart(&ended));
  assert!(rests_apart(
    &[ended.clone(), vec![queued("enqueue", NOTICE), queued("remove", NOTICE)]].concat()
  ));
  assert!(!rests_apart(&[ended.clone(), vec![queued("enqueue", "more words")]].concat()));
  assert!(!rests_apart(&[ended, vec![words(NOTICE), step("b")]].concat()));
}

/// a notice the program queued twice under one task stands in its queue once, so the single take-off the
/// record holds leaves nothing queued and the round is not left owing a send none is coming for
#[test]
fn a_notice_queued_twice_under_one_task_stands_queued_once() {
  let twice = vec![
    words("the round"),
    response("a", "the answer"),
    queued("enqueue", NOTICE),
    queued("enqueue", NOTICE),
    queued("dequeue", ""),
    end(),
    words(NOTICE),
    response("b", "noted"),
    end(),
  ];

  assert_eq!(
    sends_owed(&twice, Notices::Joined),
    Owed {
      queued: 0,
      owed: 2,
      queued_notices: 0,
      take_off_sends: 1,
      turn_unbegun: false,
    }
  );
  assert_eq!(read_round(&twice, Notices::Joined).state, RoundState::Ended);
  assert!(at_round_end(&twice, Notices::Joined));
}

/// entries the program queued together and took off its queue together are answered in one send, so the
/// taking off owes one send and not one per entry: once the send they opened has written its end line nothing
/// is coming, the round is read as ended, and the record ends the round
#[test]
fn entries_taken_off_together_owe_one_send_and_not_one_each() {
  let waiting = vec![
    words("the round"),
    response("a", "the answer"),
    queued("enqueue", NOTICE),
    queued("enqueue", OTHER),
    queued("dequeue", ""),
    queued("dequeue", ""),
    end(),
  ];

  assert!(
    send_coming(&waiting, Notices::Joined),
    "the send the taking off opened has written no end line yet"
  );
  assert!(
    !send_coming(&waiting, Notices::Apart),
    "a line carrying its background apart owes the notice's send nothing"
  );

  let answered = [waiting, vec![words(NOTICE), words(OTHER), response("b", "both are in"), end()]].concat();

  assert_eq!(
    sends_owed(&answered, Notices::Joined),
    Owed {
      queued: 0,
      owed: 2,
      queued_notices: 0,
      take_off_sends: 1,
      turn_unbegun: false,
    },
    "one taking off opened the send both notices answered"
  );
  assert_eq!(read_round(&answered, Notices::Joined).state, RoundState::Ended);
  assert!(
    !send_coming(&answered, Notices::Joined),
    "two entries answered in one send owe one end line"
  );
  assert!(at_round_end(&answered, Notices::Joined));
}

/// the same read of words handed over queued together and taken off together
#[test]
fn words_taken_off_together_owe_one_send_and_not_one_each() {
  let waiting = vec![
    words("the round"),
    response("a", "the answer"),
    queued("enqueue", "the first word"),
    queued("enqueue", "the second word"),
    queue("dequeue"),
    queue("dequeue"),
    end(),
  ];

  assert!(send_coming(&waiting, Notices::Joined));

  let answered = [
    waiting,
    vec![words("the first word"), words("the second word"), response("b", "both answered"), end()],
  ]
  .concat();

  assert_eq!(read_round(&answered, Notices::Joined).state, RoundState::Ended);
  assert!(!send_coming(&answered, Notices::Joined));
  assert!(at_round_end(&answered, Notices::Joined));
}

/// a taking off that comes after the send the one before it opened has begun — its own user line written —
/// opens a send of its own, though both takings off stand between the same two end lines: the send the first
/// notice opened is still working when the second goes off the queue, and its own end line covers the first
/// send alone, so the round is not over there
#[test]
fn a_notice_taken_up_while_the_send_before_it_works_opens_a_send_of_its_own() {
  let resting = vec![
    words("the round"),
    response("a", "Resting on the run's notice."),
    end(),
    queued("enqueue", NOTICE),
    queued("dequeue", ""),
    words(NOTICE),
    step("b"),
    response("c", "Resting on the check's notice."),
    queued("enqueue", OTHER),
    queued("dequeue", ""),
    end(),
  ];

  assert_eq!(
    sends_owed(&resting, Notices::Joined),
    Owed {
      queued: 0,
      owed: 3,
      queued_notices: 0,
      take_off_sends: 2,
      turn_unbegun: false,
    },
    "the second notice went off the queue after the first notice's send had begun"
  );
  assert!(
    send_coming(&resting, Notices::Joined),
    "the send the second notice opened has written no end line yet"
  );
  assert!(
    !at_round_end(&resting, Notices::Joined),
    "a program resting over this record has a send still coming"
  );
  assert_eq!(read_round(&resting, Notices::Joined).state, RoundState::Working);
  assert!(
    at_round_end(&resting, Notices::Apart),
    "a line carrying its background apart owes neither notice's send anything"
  );

  let answered = [resting, vec![words(OTHER), response("d", "the check passed"), end()]].concat();

  assert_eq!(
    sends_owed(&answered, Notices::Joined),
    Owed {
      queued: 0,
      owed: 3,
      queued_notices: 0,
      take_off_sends: 2,
      turn_unbegun: false,
    }
  );
  assert!(!send_coming(&answered, Notices::Joined));
  assert!(at_round_end(&answered, Notices::Joined));
  assert_eq!(read_round(&answered, Notices::Joined).state, RoundState::Ended);
}

/// the same read of words handed over: a word taken off the queue while the send the word before it opened is
/// working opens a send of its own, and the round is read as ended only once that send has written its end line
#[test]
fn words_taken_up_while_the_send_before_them_works_open_a_send_of_their_own() {
  let resting = vec![
    words("the round"),
    response("a", "the first answer"),
    end(),
    queued("enqueue", "the first word"),
    queued("dequeue", ""),
    words("the first word"),
    response("b", "the second answer"),
    queued("enqueue", "the second word"),
    queued("dequeue", ""),
    end(),
  ];

  assert_eq!(
    sends_owed(&resting, Notices::Joined),
    Owed {
      queued: 0,
      owed: 3,
      queued_notices: 0,
      take_off_sends: 2,
      turn_unbegun: true,
    }
  );
  assert!(send_coming(&resting, Notices::Joined));
  assert!(!at_round_end(&resting, Notices::Joined));

  let answered =
    [resting, vec![words("the second word"), response("c", "the third answer"), end()]].concat();

  assert!(!send_coming(&answered, Notices::Joined));
  assert!(at_round_end(&answered, Notices::Joined));
  assert_eq!(read_round(&answered, Notices::Joined).state, RoundState::Ended);
}

/// the shape of a job's own record where its program rests on a run's notice twice over: the first notice is
/// taken up as a send of its own, a second is answered inside that send — removed rather than taken off, so it
/// opens nothing — and a third goes off the queue over the send's last words, opening a send of its own that
/// this end line does not cover
#[test]
fn a_notice_answered_inside_a_send_opens_no_send_while_one_taken_off_the_queue_after_it_owes_one() {
  let between = "<task-notification>\n<task-id>a62</task-id>\n<status>completed</status>\n<summary>the brace fix finished</summary>\n</task-notification>";
  let resting = vec![
    words("the round"),
    response("a", "Resting on the run's notice."),
    end(),
    queued("enqueue", NOTICE),
    queued("dequeue", ""),
    words(NOTICE),
    step("b"),
    queued("enqueue", between),
    queued("remove", between),
    step("c"),
    response("d", "Resting on the review's result."),
    queued("enqueue", OTHER),
    queued("dequeue", ""),
    end(),
  ];

  assert_eq!(
    sends_owed(&resting, Notices::Joined),
    Owed {
      queued: 0,
      owed: 3,
      queued_notices: 0,
      take_off_sends: 2,
      turn_unbegun: false,
    },
    "the notice answered inside the send opened nothing, the one taken off the queue after it opens one"
  );
  assert!(send_coming(&resting, Notices::Joined));
  assert!(!at_round_end(&resting, Notices::Joined));
  assert_eq!(read_round(&resting, Notices::Joined).state, RoundState::Working);

  let answered = [resting, vec![words(OTHER), response("e", "the review passed"), end()]].concat();

  assert!(!send_coming(&answered, Notices::Joined));
  assert!(at_round_end(&answered, Notices::Joined));
  assert_eq!(read_round(&answered, Notices::Joined).state, RoundState::Ended);
}

/// a notice queued before a reader's floor, as that reader keeps it: its mark names the task, so the notice
/// still stands queued, the stop over it is no end of the round, and a line carrying its background apart
/// owes that notice nothing
#[test]
fn a_notice_held_as_a_mark_still_stands_queued() {
  let standing = vec![
    words("the round"),
    response("a", "waiting on the run"),
    json!({
      "type": "queue-operation", "operation": "enqueue", "content": "<task-notification>", "task": "a60",
    }),
    end(),
  ];

  assert_eq!(sends_owed(&standing, Notices::Joined).queued_notices, 1);
  assert!(send_coming(&standing, Notices::Joined));
  assert!(!at_round_end(&standing, Notices::Joined));
  assert!(
    !send_coming(&standing, Notices::Apart),
    "a line carrying its background apart owes no notice's send"
  );
}

// A round read with notices joined owes the send each subagent, workflow or shell it put in the background opens on
// its notice, so a job's program may end its send on such work and be woken by it: the round goes on until the
// notice's send has ended. A round read with notices apart waits for none (docs/agent-control.md, 「What a round
// owes, read off the record」).
#[test]
fn a_joined_round_is_not_over_while_work_it_put_in_the_background_still_goes() {
  let launched = vec![
    words("ROUND"),
    tool(
      "toolu_a",
      "Agent",
      json!({ "description": "Review", "prompt": "x", "run_in_background": true }),
    ),
    launched_as("toolu_a", "Async agent launched successfully.\nagentId: a1"),
    response("b", "handed to a subagent"),
    end(),
  ];

  assert!(branches_going(&launched));
  assert_eq!(read_round(&launched, Notices::Joined).state, RoundState::Working);
  assert_eq!(read_round(&launched, Notices::Apart).state, RoundState::Ended);

  let noticed = [
    launched.clone(),
    vec![
      ended_as("toolu_a", "completed"),
      queue("dequeue"),
      words("<task-notification>done</task-notification>"),
    ],
  ]
  .concat();

  assert!(!branches_going(&noticed));
  assert_eq!(
    read_round(&noticed, Notices::Joined).state,
    RoundState::Working,
    "the notice's send is owed"
  );

  let answered = [noticed, vec![response("c", "the review is in"), end()]].concat();

  assert_eq!(read_round(&answered, Notices::Joined).state, RoundState::Ended);

  let shell = vec![
    words("ROUND"),
    tool("toolu_s", "Bash", json!({ "command": "bmo check", "run_in_background": true })),
    launched_as("toolu_s", "Command running in background with ID: bcheck1."),
    response("b", "the check runs"),
    end(),
  ];

  assert!(background_going(&shell));
  assert_eq!(read_round(&shell, Notices::Joined).state, RoundState::Working);
  assert_eq!(read_round(&shell, Notices::Apart).state, RoundState::Ended);

  let notice =
    "<task-notification>\n<task-id>bcheck1</task-id>\n<status>completed</status>\n</task-notification>";
  let reported = [
    shell,
    vec![
      json!({ "type": "queue-operation", "operation": "enqueue", "content": notice }),
      queue("dequeue"),
      words(notice),
      response("c", "the check passed"),
      end(),
    ],
  ]
  .concat();
  let round = read_round(&reported, Notices::Joined);

  assert!(!background_going(&reported));
  assert_eq!(
    (round.state, round.text.as_str()),
    (RoundState::Ended, "the check runs\n\nthe check passed")
  );

  let flow = [
    words("ROUND"),
    workflow("review"),
    launched_as("w1", WORKFLOW_LAUNCH),
    response("b", "the workflow runs"),
    end(),
  ];

  assert_eq!(read_round(&flow, Notices::Joined).state, RoundState::Working);
}

/// the shape these programs' records hold, measured: a notice the program took up once it had rested goes in as
/// the round's next send, and the line that took it off the queue stands a moment behind its own line. The round
/// is not over while that send works, and once it has written its end the round answers with its words
/// (docs/agent-control.md, 「What a round owes, read off the record」).
#[test]
fn a_notice_taken_up_after_the_send_ended_keeps_the_round_open_till_its_own_send_ends() {
  let waking = vec![
    words("the round"),
    response("a", "Resting on the check."),
    end(),
    queued("enqueue", NOTICE),
    words(NOTICE),
    queued("remove", NOTICE),
    response("b", "The check passed; the report is filed."),
  ];

  assert_eq!(
    sends_owed(&waking, Notices::Joined),
    Owed {
      queued: 0,
      owed: 2,
      queued_notices: 0,
      take_off_sends: 1,
      turn_unbegun: false,
    },
    "the notice gone off the queue opened the send the round owes"
  );
  assert!(send_coming(&waking, Notices::Joined));
  assert!(!at_round_end(&waking, Notices::Joined));
  assert_eq!(read_round(&waking, Notices::Joined).state, RoundState::Working);

  let ended = [waking.clone(), vec![end()]].concat();
  let round = read_round(&ended, Notices::Joined);

  assert!(!send_coming(&ended, Notices::Joined));
  assert!(at_round_end(&ended, Notices::Joined));
  assert_eq!(
    (round.state, round.text.as_str()),
    (RoundState::Ended, "Resting on the check.\n\nThe check passed; the report is filed."),
    "the words of the send the notice woke stand in the round's answer"
  );

  // Read apart, as a line that carries its background apart reads every round, the same lines owe the notice
  // nothing.
  assert_eq!(
    sends_owed(&waking, Notices::Apart),
    Owed {
      queued: 0,
      owed: 1,
      queued_notices: 0,
      take_off_sends: 0,
      turn_unbegun: false,
    }
  );
}

/// a subagent's background command finishes while the program rests: its notice goes on the main queue and off it
/// again with no line of its own in the main conversation, so it opens no send, and the round that ended on its
/// last send's end is over rather than left owing a send that never comes
#[test]
fn a_notice_removed_at_rest_with_no_line_of_its_own_opens_no_send() {
  let resting = vec![
    words("the round"),
    response("a", "Resting on the review."),
    end(),
    queued("enqueue", OTHER),
    queued("remove", OTHER),
    queued("enqueue", NOTICE),
    queued("dequeue", ""),
    words(NOTICE),
    response("b", "The review is in; here is the report."),
    end(),
  ];

  assert_eq!(
    sends_owed(&resting, Notices::Joined),
    Owed {
      queued: 0,
      owed: 2,
      queued_notices: 0,
      take_off_sends: 1,
      turn_unbegun: false,
    },
    "only the notice that went into the conversation opened a send"
  );
  assert!(!send_coming(&resting, Notices::Joined));
  assert!(at_round_end(&resting, Notices::Joined));

  let round = read_round(&resting, Notices::Joined);

  assert_eq!(round.state, RoundState::Ended);
  assert!(round.text.ends_with("here is the report."), "{}", round.text);

  // A notice line of another task since the end does not stand for the one removed.
  let other_line = vec![
    words("the round"),
    response("a", "Resting."),
    end(),
    queued("enqueue", NOTICE),
    words(NOTICE),
    queued("remove", NOTICE),
    response("b", "Done."),
    end(),
    queued("enqueue", OTHER),
    queued("remove", OTHER),
  ];

  assert_eq!(sends_owed(&other_line, Notices::Joined).owed, 2);
  assert!(!send_coming(&other_line, Notices::Joined));
  assert_eq!(read_round(&other_line, Notices::Joined).state, RoundState::Ended);
}

/// the check ends while the send still works: its notice goes off the queue inside that send, which answers it
/// and opens no send of its own, so the round ends on that send's own end line
#[test]
fn a_notice_taken_up_while_the_send_works_opens_no_send_of_its_own() {
  let working = vec![
    words("the round"),
    response("a", "The check runs."),
    step("b"),
    queued("enqueue", NOTICE),
    words(NOTICE),
    queued("remove", NOTICE),
    response("c", "The check passed, and the work goes on."),
    end(),
  ];

  assert_eq!(
    sends_owed(&working, Notices::Joined),
    Owed {
      queued: 0,
      owed: 1,
      queued_notices: 0,
      take_off_sends: 0,
      turn_unbegun: false,
    },
    "the notice was answered inside the send that was already working"
  );
  assert!(!send_coming(&working, Notices::Joined));
  assert!(at_round_end(&working, Notices::Joined));

  let round = read_round(&working, Notices::Joined);

  assert_eq!(round.state, RoundState::Ended);
  assert!(round.text.contains("the work goes on"), "{}", round.text);
}

/// the check ends a moment before the send's last words, its notice gone off the queue with no line of its own
/// written yet: the send absorbs it all the same and the round owes the one send it opened with
#[test]
fn a_notice_answered_before_the_send_s_last_words_owes_no_further_send() {
  let lines = vec![
    words("the round"),
    step("a"),
    queued("enqueue", NOTICE),
    queued("remove", NOTICE),
    response("b", "The check passed; here is the report."),
    end(),
  ];

  assert_eq!(
    sends_owed(&lines, Notices::Joined),
    Owed {
      queued: 0,
      owed: 1,
      queued_notices: 0,
      take_off_sends: 0,
      turn_unbegun: false,
    }
  );
  assert_eq!(read_round(&lines, Notices::Joined).state, RoundState::Ended);
}

/// a compaction between the send's end and the notice that wakes the program changes nothing the round owes:
/// the woken send is owed and waited for as ever
#[test]
fn a_compaction_between_the_send_s_end_and_the_notice_waking_it_owes_the_same_send() {
  let waking = vec![
    words("the round"),
    response("a", "Resting on the check."),
    end(),
    json!({ "type": "system", "subtype": "compact_boundary" }),
    queued("enqueue", NOTICE),
    words(NOTICE),
    queued("remove", NOTICE),
    response("b", "The check passed."),
  ];

  assert_eq!(
    sends_owed(&waking, Notices::Joined),
    Owed {
      queued: 0,
      owed: 2,
      queued_notices: 0,
      take_off_sends: 1,
      turn_unbegun: false,
    }
  );
  assert!(send_coming(&waking, Notices::Joined));
  assert!(!at_round_end(&waking, Notices::Joined));
  assert_eq!(read_round(&waking, Notices::Joined).state, RoundState::Working);

  let ended = [waking, vec![end()]].concat();

  assert_eq!(read_round(&ended, Notices::Joined).state, RoundState::Ended);
}

/// two checks ending one after the other: each notice wakes a send of its own, the round waits for the second
/// and hands over the words of the send it woke
#[test]
fn two_notices_waking_one_send_after_the_other_owe_a_send_each() {
  let one = vec![
    words("the round"),
    response("a", "Both checks run."),
    end(),
    queued("enqueue", NOTICE),
    words(NOTICE),
    queued("remove", NOTICE),
    response("b", "The first check passed."),
    end(),
  ];

  assert_eq!(
    sends_owed(&one, Notices::Joined),
    Owed {
      queued: 0,
      owed: 2,
      queued_notices: 0,
      take_off_sends: 1,
      turn_unbegun: false,
    }
  );
  assert_eq!(
    read_round(&one, Notices::Joined).state,
    RoundState::Ended,
    "the second notice had not come yet"
  );

  let two = [
    one,
    vec![
      queued("enqueue", OTHER),
      words(OTHER),
      queued("remove", OTHER),
      response("c", "The second check passed."),
    ],
  ]
  .concat();

  assert_eq!(
    sends_owed(&two, Notices::Joined),
    Owed {
      queued: 0,
      owed: 3,
      queued_notices: 0,
      take_off_sends: 2,
      turn_unbegun: false,
    },
    "the second notice opened a send of its own after the first had ended"
  );
  assert!(send_coming(&two, Notices::Joined));
  assert_eq!(read_round(&two, Notices::Joined).state, RoundState::Working);

  let ended = [two, vec![end()]].concat();
  let round = read_round(&ended, Notices::Joined);

  assert_eq!(
    (
      round.state,
      round.text.as_str(),
      round.answers.last().map(|answer| answer.text.as_str())
    ),
    (
      RoundState::Ended,
      "Both checks run.\n\nThe first check passed.\n\nThe second check passed.",
      Some("The second check passed.")
    ),
    "the words of the send the last notice woke are what the round hands over last"
  );
}

/// the round a stop wakes is read from the words the stop went in at, so the handoff is that send's answer
/// alone: the answer the round holds from before those words is left out, as are the notice's words the
/// program took up beside them (docs/sessions.md, 「The handoff a job's session leaves」).
#[test]
fn a_round_read_from_the_stop_s_words_answers_with_that_send_alone() {
  let stop = "Stop here. End properly and answer with your handoff.";
  let resting = vec![
    words("the round"),
    response("a", "The check runs; I wait for its notice."),
    end(),
    queued("enqueue", NOTICE),
    words(NOTICE),
    queued("remove", NOTICE),
    response("b", "The check passed; the work went on."),
    end(),
  ];
  let woke = [
    resting.clone(),
    vec![
      words(stop),
      response("c", "HANDOFF: the change is committed; one file left open."),
      end(),
    ],
  ]
  .concat();

  // Where the stop's words went in: the record's length at that line, as the door keeps it.
  let at = resting.len();

  assert_eq!(
    read_round(&resting, Notices::Joined).text,
    "The check runs; I wait for its notice.\n\nThe check passed; the work went on.",
    "the round read whole carries what it answered on its own"
  );
  assert_eq!(
    read_round(&woke[at..], Notices::Joined).text,
    "HANDOFF: the change is committed; one file left open.",
    "read from the stop's words, the round answers with the handoff alone"
  );
  assert_eq!(
    read_round(&woke, Notices::Joined).state,
    RoundState::Ended,
    "the send the stop opened ends the round it was woken into"
  );
}

/// A stop's own send is over once its end line stands, whatever else the round owes behind it: a background
/// notice that went in only after that send would otherwise hold the handoff the stop's words had just woke,
/// until its own send was answered or the stop's bound passed
/// (docs/sessions.md, 「The handoff a job's session leaves」).
#[test]
fn the_send_a_stop_woke_is_over_though_its_notice_came_after_it() {
  let stop = "Stop here. End properly and answer with your handoff.";
  let woke = vec![
    words(stop),
    response("c", "HANDOFF: the change is committed; one file left open."),
    end(),
    queued("enqueue", NOTICE),
    words(NOTICE),
    queued("remove", NOTICE),
  ];

  assert_eq!(
    words_handed_over(&woke, 0, stop),
    Some(0),
    "the words the stop gave are read as a send's own first line"
  );
  assert!(
    send_ended_since(&woke, 0),
    "the send those words opened wrote its end, which is what the stop's wait waits for"
  );
  assert_eq!(
    read_round(&woke, Notices::Joined).state,
    RoundState::Working,
    "the round still owes the send the notice that came after it opens"
  );
  assert_eq!(
    read_round(&woke, Notices::Joined).text,
    "HANDOFF: the change is committed; one file left open.",
    "the handoff stands in the round's answer all the same, since the notice's send has answered nothing"
  );
}

// A word cut into a working send, as the program's record holds it: queued, taken off and handed in as a line
// of its own, with no end written for what it cut.
#[test]
fn a_word_that_cuts_into_a_send_leaves_one_send_working_until_one_end_line() {
  let mut records = vec![
    json!({ "type": "user", "message": { "content": "write a story" } }),
    json!({ "type": "queue-operation", "operation": "enqueue", "content": "[chat] are you there",
      "timestamp": "2026-12-22T12:09:41.851Z" }),
    json!({ "type": "queue-operation", "operation": "dequeue", "timestamp": "2026-12-22T12:09:42.588Z" }),
    json!({ "type": "user", "message": { "content": "[chat] are you there" } }),
  ];

  assert_eq!(word_taken_after_ms(&records[1..]), 737);
  assert_eq!(read_round(&records, Notices::Apart).state, RoundState::Working);

  records.push(
    json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": "yes, here" }] } }),
  );
  records.push(json!({ "type": "system", "subtype": "turn_duration" }));

  let round = read_round(&records, Notices::Apart);

  assert_eq!(round.state, RoundState::Ended);
  assert_eq!(round.text, "yes, here");
}

#[test]
fn a_word_read_at_once_is_held_until_a_later_look_shows_it_taken() {
  let mut records =
    vec![json!({ "type": "queue-operation", "operation": "enqueue", "content": "[chat] hello",
    "timestamp": "2026-12-22T12:09:41.851Z" })];
  let mut timing = WordTiming::new("run", tokio::time::Instant::now(), tokio::time::Instant::now());

  timing.seen(0);

  let mut held = vec![timing];

  note_taken(&mut held, &records);
  assert_eq!(held.len(), 1, "queued and not read yet");

  records.push(
    json!({ "type": "queue-operation", "operation": "dequeue", "timestamp": "2026-12-22T12:09:42.588Z" }),
  );
  records.push(json!({ "type": "user", "message": { "content": "[chat] hello" } }));

  note_taken(&mut held, &records);
  assert!(held.is_empty(), "read, so its times are logged");
}

#[test]
fn the_words_still_queued_are_told_by_the_places_of_their_lines() {
  let notice = |operation: &str, task: &str| {
    let content = format!("<task-notification><task-id>{task}</task-id></task-notification>");

    json!({ "type": "queue-operation", "operation": operation, "content": content })
  };
  let standing = |lines: &[Value]| word_queue(lines.iter().zip(0..).map(|(line, at)| (at, line))).standing;

  assert_eq!(standing(&[queue("enqueue"), queue("enqueue"), queue("dequeue")]), [1]);
  assert_eq!(
    standing(&[
      notice("enqueue", "a"),
      queue("enqueue"),
      queue("enqueue"),
      queue("dequeue"),
      queue("remove")
    ]),
    [2]
  );
  assert_eq!(
    standing(&[queue("enqueue"), notice("remove", "queued before the reading")]),
    [0],
    "a notice never seen queued takes no word off"
  );
  assert_eq!(standing(&[queue("enqueue"), queue("enqueue"), queue("popAll")]), [0u64; 0]);
}

#[test]
fn a_note_typed_at_rest_after_a_notice_s_send_keeps_the_round_going_through_a_stop_of_its_shell() {
  let shell = |call: &str, task: &str| {
    [
      tool(call, "Bash", json!({ "command": "bun run test", "run_in_background": true })),
      launched_as(
        call,
        &format!("Command running in background with ID: {task}. Output is being written."),
      ),
    ]
  };
  let notice =
    "<task-notification>\n<task-id>bfirst</task-id>\n<status>completed</status>\n</task-notification>";
  let lines = [
    &[words("ROUND")][..],
    &shell("t1", "bfirst"),
    &[end(), queued("enqueue", notice), words(notice), queued("remove", notice)],
    &shell("t2", "bsecond"),
    &[
      end(),
      words("a note"),
      tool("s1", "TaskStop", json!({ "task_id": "bsecond" })),
      answered("s1"),
    ],
  ]
  .concat();

  assert_eq!(read_round(&lines, Notices::Joined).state, RoundState::Working);

  let after = [lines, vec![response("a", "noted"), end()]].concat();

  assert_eq!(read_round(&after, Notices::Joined).state, RoundState::Ended);
}

/// read with notices apart, a word taken off the queue holds the round past the end line of the send before
/// it, until the word's own turn is written and ended
#[test]
fn a_word_taken_off_the_queue_keeps_the_round_open_until_its_turn_begins() {
  let gap = vec![
    words("the round"),
    queued("enqueue", "more words"),
    response("a", "first"),
    queued("dequeue", ""),
    end(),
  ];

  assert_eq!(read_round(&gap, Notices::Apart).state, RoundState::Working);
  assert!(!rests_apart(&gap));

  let answered = [gap, vec![words("more words"), response("b", "second"), end()]].concat();
  let round = read_round(&answered, Notices::Apart);

  assert_eq!((round.state, round.text.as_str()), (RoundState::Ended, "second"));
  assert!(rests_apart(&answered));
}

/// the same after a word that cut into the send before it, which wrote no end line of its own
#[test]
fn a_word_taken_off_after_one_that_cut_in_keeps_the_round_open_too() {
  let gap = vec![
    words("the round"),
    queued("enqueue", "a word cutting in"),
    queued("dequeue", ""),
    words("a word cutting in"),
    queued("enqueue", "more words"),
    response("a", "first"),
    queued("dequeue", ""),
    end(),
  ];

  assert_eq!(read_round(&gap, Notices::Apart).state, RoundState::Working);
  assert!(!rests_apart(&gap));
}

/// a word whose line never comes holds the round no longer than the next send's end, and a notice taken up
/// in its place lets it go at once
#[test]
fn a_word_whose_line_never_comes_is_given_up_at_the_next_send_s_end() {
  let gap = vec![words("the round"), queued("enqueue", "more words"), queued("dequeue", ""), end()];
  let summary =
    json!({ "type": "user", "isCompactSummary": true, "message": { "content": "what was said so far" } });

  assert_eq!(read_round(&gap, Notices::Apart).state, RoundState::Working);
  // With nothing more written, the rest rule wakes the program over a send still coming.
  assert!(send_coming(&gap, Notices::Apart));
  assert_eq!(
    read_round(&[gap.clone(), vec![summary]].concat(), Notices::Apart).state,
    RoundState::Working
  );

  let ended = [gap.clone(), vec![end()]].concat();

  assert_eq!(read_round(&ended, Notices::Apart).state, RoundState::Ended);
  assert!(rests_apart(&ended));
  assert_eq!(
    read_round(&[gap, vec![words(NOTICE)]].concat(), Notices::Apart).state,
    RoundState::Ended
  );
}

/// a notice's send inside the round writes an end line no taking off of words owes: the word taken off after
/// it is still a send coming, so no rest reads the round as over in the gap or waits on it unbounded
#[test]
fn a_word_taken_off_after_a_notice_s_send_is_still_a_send_coming() {
  let working = vec![
    words("the round"),
    queued("enqueue", NOTICE),
    queued("enqueue", "more words"),
    response("a", "first"),
    end(),
    queued("dequeue", ""),
    words(NOTICE),
    response("b", "noted"),
  ];

  for tail in [vec![end(), queued("dequeue", "")], vec![queued("dequeue", ""), end()]] {
    let gap = [working.clone(), tail].concat();

    assert!(send_coming(&gap, Notices::Apart));
    assert!(!at_round_end(&gap, Notices::Apart));
  }
}
