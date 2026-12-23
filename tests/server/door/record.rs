use policy::door_words::DOOR_WORDS;
use policy::resident_run::RESIDENT_RUN;
use policy::tool_clock::TOOL_CLOCK;
use serde_json::{Value, json};

use agency_server::door::place_run::transcript_since;
use agency_server::door::record::*;
use agency_server::door::resident::chat_line;
use agency_server::door::word_timing::{WordTiming, note_taken};

fn assistant(text: Option<&str>, model: &str, sidechain: bool, usage: [i64; 4]) -> Value {
  let [read, made, input, output] = usage;
  let content: Vec<Value> = text.map(|text| json!({ "type": "text", "text": text })).into_iter().collect();

  json!({
    "type": "assistant",
    "isSidechain": sidechain,
    "effort": "high",
    "message": {
      "role": "assistant",
      "model": model,
      "content": content,
      "usage": { "input_tokens": input, "output_tokens": output, "cache_read_input_tokens": read, "cache_creation_input_tokens": made },
    },
  })
}

fn said(text: &str) -> Value {
  assistant(Some(text), "claude-opus-5", false, [0, 0, 0, 0])
}

fn tool(id: &str, name: &str, input: Value) -> Value {
  let mut line = assistant(None, "claude-opus-5", false, [0, 0, 0, 0]);

  line["message"]["content"] = json!([{ "type": "tool_use", "id": id, "name": name, "input": input }]);
  line
}

fn answered(id: &str) -> Value {
  json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": id, "content": "done" }] } })
}

fn launched_as(id: &str, text: &str) -> Value {
  json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": id, "content": [{ "type": "text", "text": text }] }] } })
}

fn ended_as(id: &str, status: &str) -> Value {
  json!({
    "type": "queue-operation",
    "operation": "enqueue",
    "content": format!("<task-notification>\n<task-id>t-{id}</task-id>\n<tool-use-id>{id}</tool-use-id>\n<status>{status}</status>\n<summary>done</summary>\n</task-notification>"),
  })
}

const WORKFLOW_LAUNCH: &str = "Workflow launched in background. Task ID: wqdscirps\nSummary: two answers";

fn workflow(name: &str) -> Value {
  tool(
    "w1",
    "Workflow",
    json!({ "script": format!("export const meta = {{ name: '{name}', description: 'x' }}") }),
  )
}

#[test]
fn a_response_split_into_several_lines_is_counted_once_and_answers_with_all_of_its_text() {
  let split = |block: Value| {
    let mut line = assistant(None, "claude-opus-5", false, [0, 53_544, 2, 100]);

    line["message"]["id"] = json!("msg_one");
    line["message"]["content"] = json!([block]);
    line
  };
  let lines = [
    said("an earlier answer"),
    split(json!({ "type": "thinking", "thinking": "…" })),
    split(json!({ "type": "text", "text": "Kept " })),
    assistant(Some("a co-worker's words"), "claude-opus-5", true, [0, 0, 0, 0]),
    split(json!({ "type": "text", "text": "warm." })),
  ];
  let send = read_send(&lines[1..], 0);

  assert_eq!(
    serde_json::to_value(&send.spend).unwrap(),
    json!([{ "mode": "claude-code", "model": "claude-opus-5", "tokens": 53_646, "inputTokens": 2, "outputTokens": 100, "cacheReadTokens": 0, "cacheWriteTokens": 53_544, "cost": 0.0 }])
  );
  assert_eq!(send.text, "Kept warm.");
  assert_eq!(
    answer_since(&lines, 1),
    send.text,
    "the output read answers what the whole reading does"
  );
}

#[test]
fn the_answer_is_the_last_thing_said_and_the_cost_every_line_the_send_added() {
  assert_eq!(read_send(&[said("thinking about it"), said("the answer")], 0).text, "the answer");

  let mut call = assistant(None, "claude-opus-5", false, [33_330, 31_080, 2, 122]);

  call["message"]["content"] = json!([{ "type": "tool_use", "id": "t1", "name": "Bash", "input": {} }]);

  let send = read_send(
    &[
      call,
      answered("t1"),
      assistant(Some("DONE"), "claude-opus-5", false, [64_410, 161, 2, 5]),
    ],
    0,
  );
  let spend = &send.spend[0];

  assert_eq!(spend.tokens, 33_330 + 31_080 + 2 + 122 + 64_410 + 161 + 2 + 5);
  assert_eq!((spend.input_tokens, spend.output_tokens), (Some(4), Some(127)));
  assert_eq!(
    (spend.cache_read_tokens, spend.cache_write_tokens),
    (Some(33_330 + 64_410), Some(31_080 + 161))
  );
}

#[test]
fn what_came_before_the_send_is_not_the_send_s_and_a_co_worker_s_lines_are_paid_for_but_not_the_answer() {
  let records = [
    assistant(Some("an earlier send"), "claude-opus-5", false, [0, 0, 0, 500]),
    assistant(Some("this one"), "claude-opus-5", false, [0, 0, 0, 7]),
  ];
  let send = read_send(&records, 1);

  assert_eq!((send.text.as_str(), send.spend[0].output_tokens), ("this one", Some(7)));

  let send = read_send(
    &[
      assistant(Some("the answer"), "claude-opus-5", false, [0, 0, 0, 10]),
      assistant(Some("a co-worker's report"), "claude-opus-5", true, [0, 0, 0, 4_000]),
      assistant(None, "claude-haiku-4-5", true, [0, 0, 0, 30]),
    ],
    0,
  );

  assert_eq!(send.text, "the answer");
  assert_eq!(
    send.spend.iter().map(|one| (one.model.as_str(), one.output_tokens)).collect::<Vec<_>>(),
    [("claude-opus-5", Some(4_010)), ("claude-haiku-4-5", Some(30))]
  );
}

#[test]
fn the_model_effort_and_context_come_off_the_last_line_and_an_empty_send_says_so() {
  let send = read_send(&[assistant(Some("ok"), "claude-opus-5", false, [64_410, 161, 2, 0])], 0);

  assert_eq!(
    (send.model.as_deref(), send.effort.as_deref(), send.context_tokens),
    (Some("claude-opus-5"), Some("high"), Some(64_573))
  );

  let none = read_send(&[said("an earlier send")], 1);

  assert_eq!(
    (none.text.as_str(), none.model, none.context_tokens, none.spend.len()),
    ("", None, None, 0)
  );

  let mut two = said("");

  two["message"]["content"] =
    json!([{ "type": "text", "text": "first line\n" }, { "type": "text", "text": "second line" }]);
  assert_eq!(read_send(&[two], 0).text, "first line\nsecond line");
}

#[test]
fn only_a_person_s_prompt_after_the_point_counts_as_submitted() {
  let before = vec![json!({ "type": "user", "message": { "role": "user", "content": "an earlier send" } })];
  let coming = vec![
    json!({ "type": "system", "subtype": "local_command" }),
    json!({ "type": "attachment" }),
    json!({ "type": "user", "isMeta": true, "message": { "role": "user", "content": "<local-command-caveat>" } }),
    json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "tool_result", "content": "done" }] } }),
    json!({ "type": "user", "isSidechain": true, "message": { "role": "user", "content": "a co-worker's" } }),
  ];
  let mut records = [before.clone(), coming].concat();

  assert!(!prompted_since(&records, 1));
  records.push(json!({ "type": "user", "message": { "role": "user", "content": "the job" } }));
  assert!(prompted_since(&records, 1));
  assert!(prompted_since(
    &[
      before[0].clone(),
      json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "text", "text": "the job" }] } })
    ],
    1
  ));
}

#[test]
fn the_work_a_send_walked_away_from_is_its_own_launches_with_no_ending() {
  let left = read_send(&[workflow("review-changes"), launched_as("w1", WORKFLOW_LAUNCH), said("going")], 0);

  assert_eq!(
    left.workflows,
    [RunWorkflow {
      call: "w1".into(),
      name: "review-changes".into(),
      status: None
    }]
  );

  let stopped = read_send(
    &[workflow("stopped-one"), launched_as("w1", WORKFLOW_LAUNCH), ended_as("w1", "stopped")],
    0,
  );
  let taken_up = json!({ "type": "attachment", "attachment": { "type": "queued_command", "prompt": ended_as("w1", "completed")["content"] } });
  let finished = read_send(&[workflow("done-one"), launched_as("w1", WORKFLOW_LAUNCH), taken_up], 0);

  assert_eq!(stopped.workflows[0].status.as_deref(), Some("stopped"));
  assert_eq!(finished.workflows[0].status.as_deref(), Some("completed"));
  assert!(
    read_send(
      &[
        workflow("broken"),
        launched_as("w1", "<tool_use_error>Invalid workflow script</tool_use_error>")
      ],
      0
    )
    .workflows
    .is_empty()
  );

  let branch = tool("b1", "Task", json!({ "subagent_type": "scout", "description": "find the caller" }));

  assert_eq!(
    read_send(std::slice::from_ref(&branch), 0).live_tasks,
    [LiveTask {
      id: "b1".into(),
      description: "find the caller".into()
    }]
  );
  assert!(read_send(&[branch, answered("b1")], 0).live_tasks.is_empty());

  let launch = [
    tool("c1", "Bash", json!({ "command": "bun run test", "description": "seed the repository" })),
    launched_as(
      "c1",
      "Command running in background with ID: bz1925uj5. Output is being written to: /tmp/x.output.",
    ),
  ];

  assert_eq!(
    read_send(&launch, 0).live_tasks,
    [LiveTask {
      id: "c1".into(),
      description: "seed the repository".into()
    }]
  );
  assert!(
    read_send(&[launch[0].clone(), launch[1].clone(), ended_as("c1", "completed")], 0)
      .live_tasks
      .is_empty()
  );
  assert!(
    read_send(&[workflow("left-behind"), launched_as("w1", WORKFLOW_LAUNCH), said("done")], 2)
      .workflows
      .is_empty()
  );

  let ordinary = read_send(&[tool("t1", "Bash", json!({ "command": "ls" })), answered("t1")], 0);

  assert!(ordinary.live_tasks.is_empty() && ordinary.workflows.is_empty());
}

fn response(id: &str, text: &str) -> Value {
  json!({ "type": "assistant", "sessionId": "s1", "message": { "id": id, "model": "claude-sonnet-5", "content": [{ "type": "text", "text": text }], "usage": { "input_tokens": 10, "output_tokens": 5 } } })
}

fn step(id: &str) -> Value {
  json!({ "type": "assistant", "sessionId": "s1", "message": { "id": id, "model": "claude-sonnet-5", "content": [{ "type": "tool_use", "id": format!("t{id}"), "name": "Bash", "input": {} }], "usage": { "input_tokens": 3, "output_tokens": 2 } } })
}

fn end() -> Value {
  json!({ "type": "system", "subtype": "turn_duration" })
}

fn queue(operation: &str) -> Value {
  json!({ "type": "queue-operation", "operation": operation })
}

fn words(text: &str) -> Value {
  json!({ "type": "user", "message": { "content": text } })
}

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
    words(&chat_line(&TOOL_CLOCK.chat.wake_words, 0)),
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
      take_off_sends: 2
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
      take_off_sends: 0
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
      take_off_sends: 0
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

// The 429 a full window answers with, as Claude Code writes it into the record before standing at its own
// choice of what to do next: the send is over by the record, whatever the pane shows.
#[test]
fn a_send_the_program_ended_on_a_full_window_is_over_by_its_record() {
  let full = json!({ "type": "assistant", "isApiErrorMessage": true, "error": "rate_limit", "apiErrorStatus": 429, "message": { "id": "r", "model": "<synthetic>", "content": [{ "type": "text", "text": "You've hit your weekly limit · resets Oct 16, 6am (Asia/Seoul)" }] } });
  let prompt = json!({ "type": "user", "message": { "content": "say hi" } });

  assert!(ended_on_error(&[prompt.clone(), full.clone(), end()], 0));
  assert_eq!(
    read_send(&[prompt.clone(), full.clone(), end()], 0).error_kind.as_deref(),
    Some("rate_limit")
  );
  // Not before the line the send ends with, and not past it.
  assert!(!ended_on_error(&[prompt.clone(), full.clone()], 0));
  assert!(!ended_on_error(&[prompt.clone(), full, end()], 3));
  assert!(!ended_on_error(&[prompt, assistant(Some("hi"), "m", false, [1, 1, 0, 0]), end()], 0));
}

// On a full window Claude Code writes its error in the answer's place and opens its own choice of what to do
// next, writing no closing line: a send whose conversation ends on that error has ended on it.
#[test]
fn a_send_whose_conversation_ends_on_the_program_s_error_rests_on_it() {
  let full = json!({ "type": "assistant", "isApiErrorMessage": true, "error": "rate_limit", "message": { "id": "r", "model": "<synthetic>", "content": [{ "type": "text", "text": "You've hit your weekly limit" }] } });
  let prompt = json!({ "type": "user", "message": { "content": "say hi" } });
  let notice = json!({ "type": "system", "subtype": "informational", "content": "Unknown command: /rate-limit-options" });

  assert!(rests_on_error(&[prompt.clone(), full.clone(), notice.clone()], 0));
  // Not where the send went on past it, nor for an error before the send began.
  assert!(!rests_on_error(&[prompt.clone(), full.clone(), said("hi")], 0));
  assert!(!rests_on_error(&[full.clone(), prompt.clone()], 0));
  assert!(!rests_on_error(&[full, notice, prompt], 2));
}

// The notice of a background task the program took up as a line, the queue operation that carried it and a
// tool's answer with nothing of anyone's beside it are what the program wrote beside the conversation: the
// send keeps resting on the error under them, and a word of the conversation after it is the send going on.
#[test]
fn a_send_rests_on_its_error_under_the_lines_the_program_wrote_beside_the_conversation() {
  let full = json!({ "type": "assistant", "isApiErrorMessage": true, "error": "rate_limit", "message": { "id": "r", "model": "<synthetic>", "content": [{ "type": "text", "text": "You've hit your weekly limit" }] } });
  let prompt = json!({ "type": "user", "message": { "content": "say hi" } });
  let taken_notice = json!({ "type": "user", "message": { "role": "user", "content": "<task-notification>\n<task-id>t-1</task-id>\n<status>completed</status>\n<summary>done</summary>\n</task-notification>" } });
  let queued = json!({ "type": "queue-operation", "operation": "dequeue", "content": "<task-notification>\n<task-id>t-1</task-id>\n<status>completed</status>\n</task-notification>" });
  let tool_answer = json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "t-1", "content": "done" }] } });

  assert!(rests_on_error(&[prompt.clone(), full.clone(), taken_notice.clone()], 0));
  assert!(rests_on_error(&[prompt.clone(), full.clone(), queued.clone(), tool_answer.clone()], 0));
  // The error's own words and kind are still read off the line behind them.
  let read = read_send(&[prompt.clone(), full.clone(), taken_notice.clone(), queued.clone()], 0);

  assert_eq!(read.error.as_deref(), Some("You've hit your weekly limit"));
  assert_eq!(read.error_kind.as_deref(), Some("rate_limit"));

  // A word of the conversation after the error is the send going on past it.
  let spoke = |words: &str| json!({ "type": "user", "message": { "role": "user", "content": words } });

  assert!(!rests_on_error(
    &[prompt.clone(), full.clone(), taken_notice.clone(), spoke("go on")],
    0
  ));
  assert!(!rests_on_error(&[prompt, full, tool_answer, spoke("and now this")], 0));
}

// An answer the record holds is the round's once a send wrote its end after it: a step a send took before its failed
// request, whose error has not reached the record, is none, and neither is an end with no answer before it.
#[test]
fn an_answer_is_written_once_a_send_wrote_its_end_after_it() {
  let prompt = json!({ "type": "user", "message": { "content": "say hi" } });
  let step = json!({ "type": "assistant", "message": { "id": "s", "content": [
    { "type": "text", "text": "Reading on." },
    { "type": "tool_use", "id": "t", "name": "Bash", "input": {} }] } });
  let answer = assistant(Some("hi"), "m", false, [1, 1, 0, 0]);

  assert!(!answer_written(&[prompt.clone(), step.clone()], 0));
  assert!(!answer_written(&[prompt.clone(), end()], 0));
  assert!(answer_written(&[prompt.clone(), answer.clone(), end()], 0));
  // A finished send's answer stands for the round, whatever the send after it is doing.
  assert!(answer_written(
    &[prompt.clone(), answer.clone(), end(), prompt.clone(), step.clone()],
    0
  ));
  // Not before `from`.
  assert!(!answer_written(&[prompt.clone(), answer, end(), prompt, step], 3));
}

// A failed request's end the place recorded names the send's error where the record holds no answer yet,
// and lends its kind to an error the record names none for; an answered send is no error whatever the place
// recorded.
#[test]
fn a_send_s_error_is_its_record_s_own_or_its_place_s_failure_where_the_record_holds_no_answer() {
  let prompt = json!({ "type": "user", "message": { "content": "say hi" } });
  let unnamed = json!({ "type": "assistant", "isApiErrorMessage": true, "message": { "id": "e", "model": "<synthetic>", "content": [{ "type": "text", "text": "API Error: 503 card busy" }] } });
  let failure = || Some(("API Error: 503 card busy".to_owned(), Some("server_error".to_owned())));
  let errored = read_send(&[prompt.clone(), unnamed, end()], 0);
  let answered = read_send(&[prompt.clone(), assistant(Some("hi"), "m", false, [1, 1, 0, 0]), end()], 0);
  let nothing = read_send(&[prompt], 0);

  assert_eq!(
    send_error(&errored, true, failure()),
    Some(("API Error: 503 card busy".to_owned(), Some("server_error".to_owned())))
  );
  assert_eq!(send_error(&errored, true, None), Some(("API Error: 503 card busy".to_owned(), None)));
  assert_eq!(send_error(&nothing, false, failure()), failure());
  assert_eq!(send_error(&nothing, false, None), None);
  assert_eq!(send_error(&answered, true, failure()), None);
}

fn status(session: &str, total: f64, limits: Option<Value>) -> Value {
  let mut reading = json!({ "session_id": session, "model": { "id": "claude-sonnet-5" }, "cost": { "total_cost_usd": total }, "context_window": { "used_percentage": 12 } });

  if let Some(limits) = limits {
    reading["rate_limits"] = limits;
  }

  reading
}

#[test]
fn the_money_is_the_running_total_s_difference_within_one_session_and_nothing_across_two() {
  let same = status_figures(Some(&status("s1", 0.25, None)), Some(&status("s1", 0.3, None)));

  assert!((same.money.unwrap() - 0.05).abs() < 1e-10);
  assert_eq!(
    status_figures(Some(&status("s1", 0.25, None)), Some(&status("s2", 0.01, None))).money,
    None
  );
  assert_eq!(status_figures(None, Some(&status("s1", 0.3, None))).money, None);
}

#[test]
fn windows_come_from_the_reading_after_the_send_as_fractions_and_are_absent_before_a_request() {
  let limits = json!({ "five_hour": { "used_percentage": 22, "resets_at": 1_789_962_600 }, "seven_day": { "used_percentage": 10, "resets_at": 1_790_528_400 } });
  let read = status_figures(None, Some(&status("s1", 0.1, Some(limits))));
  let none = status_figures(None, Some(&status("s1", 0.1, None)));

  assert_eq!(
    read.session_usage,
    Some(SessionUsage {
      utilization: 0.22,
      resets_at: 1_789_962_600.0,
      weekly_utilization: Some(0.1),
      weekly_resets_at: Some(1_790_528_400.0)
    })
  );
  assert_eq!(
    read.windows.iter().map(|window| window.name.as_str()).collect::<Vec<_>>(),
    ["five_hour", "seven_day"]
  );
  assert!((read.context_ratio.unwrap() - 0.12).abs() < 1e-10);
  assert_eq!(read.session_id.as_deref(), Some("s1"));
  assert_eq!((none.session_usage, none.windows.len()), (None, 0));
}

#[test]
fn the_last_activity_names_the_tool_called_with_what_it_was_given() {
  let mut call = tool("t1", "Bash", json!({ "command": "bun   test\n  server", "description": "x" }));

  call["timestamp"] = json!("2026-10-08T01:02:03.000Z");

  let activity = last_activity(&[said("before"), call], 0);

  assert_eq!(activity.what.as_deref(), Some("called Bash (bun test server)"));
  assert_eq!(
    activity.at,
    Some(
      chrono::DateTime::parse_from_rfc3339("2026-10-08T01:02:03.000Z")
        .unwrap()
        .timestamp_millis()
    )
  );
  assert_eq!(last_activity(&[answered("t1")], 0).what.as_deref(), Some("a tool's answer came back"));
  assert_eq!(last_activity(&[words("x")], 0).what, None);
  assert_eq!(
    last_activity(
      &[json!({ "type": "user", "message": { "content": [{ "type": "text", "text": "x" }] } })],
      0
    )
    .what
    .as_deref(),
    Some("was handed words")
  );
  assert_eq!(
    last_activity(&[], 0),
    Activity {
      at: None,
      what: None
    }
  );
}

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
      records: 4,
      raw_bytes: 0
    },
    "before the floor: the last end, the account line, the queue operation and the last line of the conversation"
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
  assert_eq!(tail.held().records, 8);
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
    2 + 3,
    "the last line of the conversation and the last end, then the last round"
  );
  assert_eq!(read_send(tail.look(), 27).text, "x".repeat(2000));
}

#[test]
fn a_child_is_asked_for_by_its_call_and_ended_by_its_notice() {
  let mut reader = ChildReader::default();
  let asked = tool("toolu_1", "Agent", json!({}));
  let said = reader.read(&asked, |_| false);

  assert_eq!(
    said,
    [ChildEvidence {
      id: "toolu_1".into(),
      state: "requested",
      evidence: "claude.tool_use".into()
    }]
  );

  let launched = json!({ "type": "user", "toolUseResult": { "status": "async_launched", "agentId": "a1" }, "message": { "content": [{ "type": "tool_result", "tool_use_id": "toolu_1" }] } });

  assert_eq!(reader.read(&launched, |id| id == "toolu_1")[0].state, "started");

  let notice =
    json!({ "type": "system", "subtype": "task_notification", "task_id": "a1", "status": "completed" });
  let ended = reader.read(&notice, |id| id == "toolu_1");

  assert_eq!(
    ended,
    [ChildEvidence {
      id: "toolu_1".into(),
      state: "completed",
      evidence: "claude.task_notification:completed".into()
    }]
  );
}

fn spent(mode: &str, model: &str, tokens: i64) -> ModelSpend {
  ModelSpend {
    mode: mode.into(),
    model: model.into(),
    tokens,
    input_tokens: Some(tokens),
    output_tokens: Some(0),
    cache_read_tokens: Some(0),
    cache_write_tokens: Some(0),
    cost: 0.5,
  }
}

#[test]
fn what_a_run_spent_is_published_row_by_row_under_each_rows_login_and_nothing_where_it_spent_nothing() {
  let spend = [
    spent("claude-code", "model-a", 10),
    spent("codex", "model-b", 4),
    spent("claude-code", "model-c", 0),
  ];
  let published = UsageSpent::of("worker", Some("run-1"), 100, &spend, |one| {
    if one.mode == "codex" { String::new() } else { "acct".into() }
  })
  .unwrap();

  assert_eq!(published.rows.len(), 2, "a model that spent nothing is no row");
  assert_eq!(
    serde_json::to_value(&published).unwrap(),
    json!({
      "agent": "worker",
      "run": "run-1",
      "at": 100,
      "rows": [
        { "account": "acct", "mode": "claude-code", "model": "model-a", "tokens": 10, "inputTokens": 10,
          "outputTokens": 0, "cacheReadTokens": 0, "cacheWriteTokens": 0, "cost": 0.5 },
        { "account": "", "mode": "codex", "model": "model-b", "tokens": 4, "inputTokens": 4,
          "outputTokens": 0, "cacheReadTokens": 0, "cacheWriteTokens": 0, "cost": 0.5 },
      ],
    })
  );
  assert_eq!(UsageSpent::of("worker", None, 100, &spend[2..], |_| String::new()), None);
}

// The lines a command of the program's own writes, as Claude Code 2.1.318 was measured to write them.
#[test]
fn a_command_s_words_are_read_off_its_user_or_system_line_and_its_error_apart() {
  let lines = |said: Value| vec![json!({ "type": "user", "message": { "content": "/compact" } }), said];
  let compacted = lines(json!({ "type": "user", "message": { "content":
    "<local-command-stdout>\u{1b}[2mCompacted (ctrl+o to see full summary)\u{1b}[22m\n\u{1b}[2mPreCompact completed\u{1b}[22m</local-command-stdout>" } }));
  let thin = lines(json!({ "type": "system", "subtype": "local_command",
    "content": "<local-command-stdout>Not enough messages to compact.</local-command-stdout>" }));
  let failed = lines(json!({ "type": "system", "subtype": "local_command",
    "content": "<local-command-stderr>Error during compaction: API Error</local-command-stderr>" }));

  assert_eq!(
    command_words(&compacted, 0),
    Some(CommandWords {
      text: "Compacted (ctrl+o to see full summary)\nPreCompact completed".to_owned(),
      error: false
    })
  );
  assert_eq!(
    command_words(&thin, 0),
    Some(CommandWords {
      text: "Not enough messages to compact.".to_owned(),
      error: false
    })
  );
  assert_eq!(
    command_words(&failed, 0),
    Some(CommandWords {
      text: "Error during compaction: API Error".to_owned(),
      error: true
    })
  );
  assert_eq!(command_words(&failed, 2), None, "only what follows the point named");
  assert_eq!(
    command_words(
      &[
        json!({ "type": "user", "message": { "content": "a person quoting <local-command-stdout>x</local-command-stdout>" } })
      ],
      0
    ),
    None,
    "only a line that is nothing but the command's words"
  );
}

#[test]
fn a_command_s_closing_and_the_compacted_marker_are_read_after_the_point_named() {
  let caveat = json!({ "type": "user", "isMeta": true, "message": { "content": "<local-command-caveat>Run directly.</local-command-caveat>" } });
  let boundary =
    json!({ "type": "system", "subtype": "compact_boundary", "content": "Conversation compacted" });
  let word = json!({ "type": "user", "message": { "content": "/compact" } });

  assert!(!command_closing_since(std::slice::from_ref(&word), 0));
  assert!(command_closing_since(&[word.clone(), caveat.clone()], 0));
  assert!(!command_closing_since(&[caveat, word.clone()], 1));
  assert!(compacted_since(&[word.clone(), boundary.clone()], 0));
  assert!(!compacted_since(&[boundary, word], 1));
}

#[test]
fn a_send_whose_program_compacted_inside_it_says_so_on_its_reply_and_an_earlier_compaction_does_not() {
  let boundary =
    json!({ "type": "system", "subtype": "compact_boundary", "content": "Conversation compacted" });
  let prompt = json!({ "type": "user", "message": { "content": "go on" } });
  let lines = [boundary, prompt, said("the answer")];

  assert!(read_send(&lines, 0).reply("s-1", vec![]).compacted);
  assert!(!read_send(&lines, 1).reply("s-1", vec![]).compacted);
}

const NOTICE: &str = "<task-notification>\n<task-id>a60</task-id>\n<tool-use-id>toolu_1</tool-use-id>\n<output-file>/tmp/s/tasks/a60.output</output-file>\n<status>completed</status>\n<summary>Agent \"Split\" finished</summary>\n<result>Six sets made.\nAll owned.</result>\n</task-notification>";

const OTHER: &str = "<task-notification>\n<task-id>a61</task-id>\n<tool-use-id>toolu_2</tool-use-id>\n<status>completed</status>\n<summary>the second run finished</summary>\n</task-notification>";
fn queued(operation: &str, content: &str) -> Value {
  json!({ "type": "queue-operation", "operation": operation, "content": content })
}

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
      take_off_sends: 1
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
      take_off_sends: 1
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
      take_off_sends: 2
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
      take_off_sends: 2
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
      take_off_sends: 2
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
      take_off_sends: 2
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

/// reads what a background task's notice says, and nothing from a prompt that is no notice
#[test]
fn a_task_notice_is_read_for_its_task_status_result_and_output() {
  let notice = task_notice(NOTICE).unwrap();

  assert_eq!(notice.task, "a60");
  assert_eq!(notice.call.as_deref(), Some("toolu_1"));
  assert_eq!(notice.status.as_deref(), Some("completed"));
  assert_eq!(notice.result.as_deref(), Some("Six sets made.\nAll owned."));
  assert_eq!(notice.output.as_deref(), Some("/tmp/s/tasks/a60.output"));
  assert!(notice.ended());

  let resumed = task_notice(
    "<task-notification>\n<task-id>a60</task-id>\n<summary>resumed</summary>\n</task-notification>",
  );

  assert!(!resumed.unwrap().ended());
  assert!(!is_notice("the round") && task_notice("the round").is_none());
}

/// reads the shells a subagent's own record put in the background that no notice in it has ended
#[test]
fn a_subagent_s_background_shells_are_those_no_notice_ended() {
  let call = |id: &str, command: &str| {
    json!({ "type": "assistant", "isSidechain": true, "timestamp": "2026-11-17T13:30:00Z", "message": { "content": [
      { "type": "tool_use", "id": id, "name": "Bash", "input": { "command": command, "run_in_background": true } }
    ] } })
  };
  let launched = |id: &str, task: &str| {
    json!({ "type": "user", "isSidechain": true, "message": { "content": [
      { "type": "tool_result", "tool_use_id": id, "content": format!("Command running in background with ID: {task}") }
    ] } })
  };
  let left = shells_left(&[
    call("t1", "find / -name x"),
    launched("t1", "bfind"),
    call("t2", "while pgrep -f find; do sleep 5; done"),
    launched("t2", "bwait"),
    queued(
      "enqueue",
      "<task-notification>\n<task-id>bfind</task-id>\n<status>completed</status>\n</task-notification>",
    ),
  ]);

  assert_eq!(left.len(), 1);
  assert_eq!(
    (left[0].task.as_str(), left[0].command.as_str()),
    ("bwait", "while pgrep -f find; do sleep 5; done")
  );
}

/// counts a shell the program stopped itself as ended, so a round never waits on work it cut off
#[test]
fn a_background_shell_the_program_stopped_is_no_shell_left() {
  let call = |id: &str, name: &str, input: Value| {
    json!({ "type": "assistant", "timestamp": "2026-11-30T03:00:00Z", "message": { "content": [
      { "type": "tool_use", "id": id, "name": name, "input": input }
    ] } })
  };
  let launched = |id: &str, task: &str| {
    json!({ "type": "user", "message": { "content": [
      { "type": "tool_result", "tool_use_id": id, "content": format!("Command running in background with ID: {task}") }
    ] } })
  };
  let left = shells_left(&[
    call(
      "t1",
      "Bash",
      json!({ "command": "bun tests/support/browser-console.ts", "run_in_background": true }),
    ),
    launched("t1", "bconsole"),
    call(
      "t2",
      "Bash",
      json!({ "command": "bmo-testbed run -- bun test a.test.ts", "run_in_background": true }),
    ),
    launched("t2", "bfiles"),
    call("t3", "TaskStop", json!({ "task_id": "bconsole" })),
  ]);

  // The console stopped by the program is gone; the run whose result the job waits on is left, so the round
  // waits on it and its notice wakes the program.
  assert_eq!(left.iter().map(|shell| shell.task.as_str()).collect::<Vec<_>>(), ["bfiles"]);
}

/// reads a launch only from the program's own launch line opening a line of the answer: a command whose output
/// quotes the line — a record or a test read back — launched nothing, so the round owes it no notice
#[test]
fn a_launch_line_quoted_in_a_command_s_output_is_no_background_work() {
  let call = |id: &str, command: &str| {
    json!({ "type": "assistant", "timestamp": "2026-11-30T15:24:07Z", "message": { "content": [
      { "type": "tool_use", "id": id, "name": "Bash", "input": { "command": command } }
    ] } })
  };
  let answered = |id: &str, text: &str| {
    json!({ "type": "user", "message": { "content": [
      { "type": "tool_result", "tool_use_id": id, "content": text }
    ] } })
  };
  let quoted = [
    call("t1", "jq -c . session.jsonl"),
    answered(
      "t1",
      "{\"t\":\"15:23:29\",\"c\":[\"tool_result:Command running in background with ID: bs3ft7hh8\"]}",
    ),
    call("t2", "rg -n launched_as tests"),
    answered(
      "t2",
      "1226-    launched_as(\"toolu_s\", \"Command running in background with ID: bcheck1.\"),",
    ),
  ];

  assert!(shells_left(&quoted).is_empty());
  assert!(!background_going(&quoted));

  // A shell pushed back after its timeout says so on the line after the output it wrote, and goes on.
  let moved = [
    call("t3", "bmo-testbed run -- cargo test"),
    answered(
      "t3",
      "compiled 12 crates\nCommand did not complete within its 120s timeout and was moved to the background (ID: bx438bm0y). \
       Output is being written to: /tmp/x.output.",
    ),
  ];

  assert_eq!(
    shells_left(&moved).iter().map(|shell| shell.task.as_str()).collect::<Vec<_>>(),
    ["bx438bm0y"]
  );
}

// The program writes a request's call and answer once more, untimed, lines or whole sends after them.
#[test]
fn a_copy_of_a_request_is_not_read_as_the_call_or_the_launch_again() {
  let call =
    json!([ { "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "bmo check" } } ]);
  let answer = json!([
    { "type": "tool_result", "tool_use_id": "t1", "content": "Command running in background with ID: bq1" }
  ]);
  let line = |kind: &str, content: &Value| {
    let message = json!({ "content": content });

    json!({ "type": kind, "timestamp": "2026-12-20T10:00:00Z", "message": message })
  };
  let copy = |role: &str, content: &Value| {
    let message = json!({ "role": role, "content": content });

    json!({ "type": "api-request-blob", "hash": "h", "message": message })
  };
  let at = chrono::DateTime::parse_from_rfc3339("2026-12-20T10:00:00Z").unwrap().timestamp_millis();
  let starts = |records: &[Value]| shells_left(records).iter().map(|shell| shell.at).collect::<Vec<_>>();
  let copied_after = [
    line("assistant", &call),
    line("user", &answer),
    copy("assistant", &call),
    copy("user", &answer),
  ];
  let copied_first = [copy("assistant", &call), line("assistant", &call), line("user", &answer)];
  let copies = [copy("assistant", &call), copy("user", &answer)];

  assert_eq!(starts(&copied_after), [Some(at)]);
  assert_eq!(starts(&copied_first), [Some(at)]);
  assert!(shells_left(&copies).is_empty());
  assert!(!background_going(&copies));
}

// A coder printing a transcript, a log or a table gets back another call's launch line opening a line of the
// output, with output after it; only the program's own answer, at the place it writes it, launches anything.
#[test]
fn a_launch_line_a_printed_transcript_holds_is_no_background_work() {
  let call = |id: &str, name: &str, command: &str| {
    json!({ "type": "assistant", "timestamp": "2026-11-30T15:24:07Z", "message": { "content": [
      { "type": "tool_use", "id": id, "name": name, "input": { "command": command } }
    ] } })
  };
  let answered = |id: &str, text: &str| {
    json!({ "type": "user", "message": { "content": [
      { "type": "tool_result", "tool_use_id": id, "content": text }
    ] } })
  };
  let printed = [
    call("t1", "Bash", "cat session.log"),
    answered(
      "t1",
      "[15:23:29] TOOL: bmo check\nCommand running in background with ID: bs3ft7hh8. Output is being written \
       to: /tmp/x.output.\n[15:25:02] ASSISTANT: the check passed",
    ),
    call("t2", "Bash", "rg -n background agent_log.tsv"),
    answered(
      "t2",
      "12\ttool_result\nCommand did not complete within its 120s timeout and was moved to the background \
       (ID: bx438bm0y).\n13\tassistant\tdone",
    ),
    call("t3", "Agent", "jq -r .content transcript.jsonl"),
    answered("t3", "the scout reported\nAsync agent launched successfully.\nagentId: a1"),
  ];

  assert!(shells_left(&printed).is_empty());
  assert!(!branches_going(&printed));
  assert!(!background_going(&printed));

  // A shell pushed back after its timeout still launches with the program's own notes after its line.
  let noted = [
    call("t4", "Bash", "bmo check"),
    answered(
      "t4",
      "142\nCommand was moved to the background (ID: bq1). Output is being written to: /tmp/q.output\n\
       Session cwd remains $HOME/repo\n<system-reminder>\nA hook ran.\n</system-reminder>",
    ),
  ];

  assert_eq!(shells_left(&noted).iter().map(|shell| shell.task.as_str()).collect::<Vec<_>>(), ["bq1"]);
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
  assert!(tail.held().records <= 2 + 1, "the last end before the send, and the send's own line");

  for look in 0..200 {
    appended(&path, &[step(&format!("s{look}"))]);

    let records = tail.look();

    assert_eq!(records.len(), 902 + look);
    assert!(prompted_since(records, begins));
    tail.forget_raw_before(902 + look);
    assert!(tail.held().records <= 2 + 1 + look + 1);
    assert_eq!(tail.held().raw_bytes, 0);
  }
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

/// A subagent's notices may name its task alone, with no call, as a subagent that stopped while work of its own
/// still ran writes them: the task its launch named finds the call, a notice saying it waits on its own work
/// leaves it going, and its last notice ends it, so the round ends on the send that notice opens.
#[test]
fn a_subagent_noticed_by_its_task_alone_ends_on_its_last_notice() {
  let notice = |summary: &str| {
    format!(
      "<task-notification>\n<task-id>a7f3</task-id>\n<output-file>/tmp/a7f3.output</output-file>\n<status>completed</status>\n<summary>Agent \"Review\" {summary}</summary>\n</task-notification>"
    )
  };
  let taken = |text: &str| {
    vec![
      json!({ "type": "queue-operation", "operation": "enqueue", "content": text }),
      queue("dequeue"),
      words(text),
    ]
  };
  let launched = vec![
    words("ROUND"),
    tool(
      "toolu_a",
      "Agent",
      json!({ "description": "Review", "prompt": "x", "run_in_background": true }),
    ),
    launched_as(
      "toolu_a",
      "Async agent launched successfully.\nagentId: a7f3 (internal ID)\nThe agent is working in the background.",
    ),
    response("b", "handed to a subagent"),
    end(),
  ];
  let waiting = [
    launched.clone(),
    taken(&notice("is waiting on its own background work")),
    vec![response("c", "still waiting"), end()],
  ]
  .concat();

  assert!(branches_going(&waiting), "the subagent waits on work of its own");
  assert_eq!(read_round(&waiting, Notices::Joined).state, RoundState::Working);

  let finished =
    [waiting, taken(&notice("finished")), vec![response("d", "the review is in"), end()]].concat();

  assert!(!branches_going(&finished), "its last notice names its task alone");
  assert!(!background_going(&finished));
  assert_eq!(read_round(&finished, Notices::Joined).state, RoundState::Ended);
}

/// A resumed subagent's notice writes the call that resumed it: its task still finds the call that launched it.
#[test]
fn a_resumed_subagent_noticed_with_the_resuming_call_ends_its_launch() {
  let notice = "<task-notification>\n<task-id>a7f3</task-id>\n<tool-use-id>toolu_m</tool-use-id>\n<status>killed</status>\n<summary>Agent \"Review\" was stopped</summary>\n</task-notification>";
  let records = vec![
    words("ROUND"),
    tool(
      "toolu_a",
      "Agent",
      json!({ "description": "Review", "prompt": "x", "run_in_background": true }),
    ),
    launched_as("toolu_a", "Async agent launched successfully.\nagentId: a7f3 (internal ID)"),
    tool("toolu_m", "SendMessage", json!({ "to": "a7f3", "message": "go on" })),
    launched_as("toolu_m", r#"{"success":true,"resumedAgentId":"a7f3"}"#),
    response("b", "handed back to the subagent"),
    end(),
    json!({ "type": "queue-operation", "operation": "enqueue", "content": notice }),
    queue("dequeue"),
    words(notice),
    response("c", "the review is in"),
    end(),
  ];

  assert!(!branches_going(&records));
  assert!(!background_going(&records));
  assert_eq!(read_round(&records, Notices::Joined).state, RoundState::Ended);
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
      take_off_sends: 1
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
      take_off_sends: 0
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
      take_off_sends: 1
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
      take_off_sends: 0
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
      take_off_sends: 0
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
      take_off_sends: 1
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
      take_off_sends: 1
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
      take_off_sends: 2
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

// The two lines the program answers an MCP tool it moved to the background with, and the notice that ends it,
// which names the task and no call.
#[test]
fn an_mcp_tool_moved_to_the_background_goes_until_its_notice_or_its_stop() {
  let call = json!({ "type": "assistant", "message": { "content": [
    { "type": "tool_use", "id": "m1", "name": "mcp__agency__stop_job", "input": {} }
  ] } });
  let answered = |text: &str| {
    json!({ "type": "user", "message": { "content": [
      { "type": "tool_result", "tool_use_id": "m1", "content": [{ "type": "text", "text": text }] }
    ] } })
  };
  let notice = json!({ "type": "queue-operation", "operation": "enqueue", "content":
    "<task-notification>\n<task-id>kb5ew2z44</task-id>\n<status>completed</status>\n<summary>MCP task kb5ew2z44 \
     (agency/stop_job) completed.</summary>\n</task-notification>" });

  for said in [
    "MCP tool \"agency/stop_job\" is still running after 120s. It was moved to the background as task kb5ew2z44 and \
     keeps running; you'll receive a notification with the result when it completes.",
    "MCP tool \"agency/stop_job\" was moved to the background as task kb5ew2z44 so that a message that arrived while \
     it was running can reach you; it was not interrupted and keeps running.",
  ] {
    let moved = [call.clone(), answered(said)];

    assert!(background_going(&moved), "{said}");
    assert!(
      !background_going(&[call.clone(), answered(said), notice.clone()]),
      "its notice ends it: {said}"
    );

    let stopped = json!({ "type": "assistant", "message": { "content": [
      { "type": "tool_use", "id": "s1", "name": "TaskStop", "input": { "task_id": "kb5ew2z44" } }
    ] } });

    assert!(!background_going(&[call.clone(), answered(said), stopped]), "a stop ends it: {said}");
  }

  let quoted = answered("12\nMCP tool \"a/b\" was moved to the background as task k1 so that a message");

  assert!(!background_going(&[call, quoted]), "a line a command printed launches nothing");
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
