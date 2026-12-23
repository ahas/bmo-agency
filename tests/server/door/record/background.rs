//! The work a send left going in the background.

use super::*;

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
