mod background;
mod reading;
mod rounds;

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

// An idle program compacts after its send is over, writing its summary as a user line that is nobody's words.
#[test]
fn a_compaction_after_a_send_s_end_leaves_it_ended_and_one_inside_a_send_leaves_it_going() {
  let summary = [
    json!({ "type": "system", "subtype": "compact_boundary" }),
    json!({ "type": "user", "isCompactSummary": true, "message": { "content": "a summary" } }),
    json!({ "type": "attachment" }),
  ];
  let ended = [&[words("say hi"), response("r", "hi"), end()][..], &summary].concat();
  let going = [&[words("say hi"), step("r")][..], &summary].concat();

  assert!(ends_on_send_end(&ended));
  assert!(rests_apart(&ended));
  assert!(!ends_on_send_end(&going));
  assert!(!rests_apart(&going));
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
fn queued(operation: &str, content: &str) -> Value {
  json!({ "type": "queue-operation", "operation": operation, "content": content })
}
