//! The words the door puts into a working send, as the send's line takes them (docs/agent-control.md, 「Words put
//! into a working send are kept in the record」): a chat's send is typed no lead and no head line, and every word
//! put into it stands as one line of the chat page's grammar, `[session][whisper][time:MM-DD HH:MM]: <words>`; a
//! job's send keeps its own words.

use std::collections::BTreeMap;
use std::time::Duration;

use agency_server::door::execution::Identity;
use agency_server::door::looks::GoneConfirm;
use agency_server::door::resident::{ResidentRun, Seat, Timings, chat_line, line_time};
use agency_server::door::stand::Interrupt;
use agency_server::door::tool_clock::ToolClock;
use policy::door_words::DOOR_WORDS;
use policy::fill_marks;
use policy::resident_run::RESIDENT_RUN;
use policy::tool_clock::TOOL_CLOCK;

// 2026-12-11 07:09:00 UTC, which the deployment's clock (UTC+9) reads as 16:09 the same day.
const AT: i64 = 1_796_972_940_000;

fn send_on(line: &str) -> ResidentRun {
  ResidentRun {
    name: "run-1".into(),
    title: "a send".into(),
    seat: Seat::Own(herdr::Herdr::there("/nowhere".into()), None),
    cwd: "/nowhere".into(),
    command: vec![],
    env: BTreeMap::new(),
    prompt: "the words".into(),
    session: "s".into(),
    identity: Identity {
      agent: None,
      root: None,
      parent: None,
      role: None,
      model: None,
      effort: None,
    },
    line: line.into(),
    provider: "claude-code".into(),
    lead: String::new(),
    trusts_folder: true,
    ends_what_it_starts: false,
    clock: None,
    interrupt: Interrupt::Keys(vec!["escape".into()]),
    timings: Timings {
      poll: Duration::from_millis(30),
      redraw: Duration::from_millis(500),
      submit: Duration::from_secs(5),
      gone: GoneConfirm::default(),
    },
  }
}

/// a moment is shown as month-day and hour-minute on the deployment's fixed clock, whatever the machine's zone
#[test]
fn a_moment_is_shown_on_the_deployments_clock() {
  assert_eq!(line_time(AT), "12-11 16:09");
}

/// every word put into a chat's send is one tagged whispered line with the moment it went in
#[test]
fn a_word_put_into_a_chat_is_one_session_line() {
  assert_eq!(
    chat_line(&DOOR_WORDS.chat.compacted, AT),
    "[session][whisper][time:12-11 16:09]: compacted"
  );
  assert_eq!(chat_line(&DOOR_WORDS.chat.stop, AT), "[session][whisper][time:12-11 16:09]: stop");
}

/// a chat's send takes the chat's key of each word and a job's takes its own
#[test]
fn a_chat_takes_the_chat_key_of_a_word_and_a_job_keeps_its_own() {
  let chat = send_on("chat");
  let job = send_on("worker");

  assert!(chat.on_chat() && !job.on_chat());
  assert!(
    chat
      .spoken(&DOOR_WORDS.notes.compacted, &DOOR_WORDS.chat.compacted)
      .ends_with("]: compacted")
  );
  assert_eq!(
    job.spoken(&DOOR_WORDS.notes.compacted, &DOOR_WORDS.chat.compacted),
    DOOR_WORDS.notes.compacted
  );
  assert!(chat.wrapped("call cut: x").starts_with("[session][whisper][time:"));
  assert!(chat.wrapped("call cut: x").ends_with("]: call cut: x"));
  assert_eq!(job.wrapped("words as they are"), "words as they are");
}

/// the words of a chat's call clock are the one lines of its key, and a job's clock keeps its sentences
#[test]
fn the_call_clock_of_a_chat_words_its_cuts_as_lines() {
  let chat = ToolClock::chat();
  let job = ToolClock::from(&TOOL_CLOCK.call);

  assert_eq!(chat.in_process_cut, TOOL_CLOCK.chat.in_process_cut);
  assert_eq!(chat.silent.cut, TOOL_CLOCK.chat.cut);
  assert_eq!(chat.silent.cut_background, TOOL_CLOCK.chat.cut_background);
  assert_eq!(job.in_process_cut, TOOL_CLOCK.call.in_process_cut);
  assert_eq!(chat.stall_ms, job.stall_ms, "the bounds are the same");

  for words in [
    &TOOL_CLOCK.chat.in_process_cut,
    &TOOL_CLOCK.chat.cut,
    &TOOL_CLOCK.chat.cut_background,
    &TOOL_CLOCK.chat.repeat_words,
    &TOOL_CLOCK.chat.wake_words,
    &TOOL_CLOCK.chat.failing_words,
  ] {
    assert!(!words.contains('\n') && !words.contains("<<"), "{words}");
  }
}

// The sentence a job's send is told in, up to its first mark: what no word put into a chat's send may carry.
fn lead_of(template: &str) -> &str {
  template.split('{').next().unwrap_or_default().trim()
}

// One line the chat page reads under the session tag: whispered, with its moment as month-day and hour-minute.
fn is_one_tagged_line(line: &str) -> bool {
  let Some(rest) = line.strip_prefix("[session][whisper][time:") else { return false };
  let Some((moment, words)) = rest.split_once("]: ") else { return false };
  let digits = |text: &str| text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_digit());
  let shaped = moment.split_once(' ').is_some_and(|(day, clock)| {
    day.split_once('-').is_some_and(|(month, day)| digits(month) && digits(day))
      && clock.split_once(':').is_some_and(|(hour, minute)| digits(hour) && digits(minute))
  });

  shaped && !words.is_empty() && !line.contains('\n')
}

/// every word the door types into a chat's working send is exactly one tagged line with its moment, and none of
/// them carries a job's sentence, the typed lead or a `<<` marker
#[test]
fn no_word_put_into_a_chat_carries_a_lead_sentence_or_a_marker() {
  let chat = send_on("chat");
  let marks = [
    ("tool", "Bash"),
    ("seconds", "42"),
    ("why", "no output"),
    ("count", "6"),
    ("command", "cargo test"),
    ("minutes", "9"),
    ("failed", "3"),
    ("passed", "40"),
    ("log", "/tmp/run.log"),
    ("what", "the command was refused"),
  ];
  let said = [
    chat.spoken(&DOOR_WORDS.notes.compacted, &DOOR_WORDS.chat.compacted),
    chat.spoken(&policy::run_stop::RUN_STOP.instruction, &DOOR_WORDS.chat.stop),
    chat.spoken(&TOOL_CLOCK.round.wake_words, &TOOL_CLOCK.chat.wake_words),
    chat.wrapped(&fill_marks(&DOOR_WORDS.chat.refused, &marks)),
    chat.wrapped(&fill_marks(&TOOL_CLOCK.chat.in_process_cut, &marks)),
    chat.wrapped(&fill_marks(&TOOL_CLOCK.chat.cut, &marks)),
    chat.wrapped(&fill_marks(&TOOL_CLOCK.chat.cut_background, &marks)),
    chat.wrapped(&fill_marks(&TOOL_CLOCK.chat.repeat_words, &marks)),
    chat.wrapped(&fill_marks(&TOOL_CLOCK.chat.failing_words, &marks)),
  ];
  let old = [
    lead_of(&RESIDENT_RUN.pasted_lead),
    lead_of(&DOOR_WORDS.notes.compacted),
    lead_of(&policy::run_stop::RUN_STOP.instruction),
    lead_of(&TOOL_CLOCK.round.wake_words),
    lead_of(&TOOL_CLOCK.round.failing_words),
    lead_of(&TOOL_CLOCK.stall.repeat_words),
    lead_of(&TOOL_CLOCK.call.in_process_cut),
    lead_of(&TOOL_CLOCK.call.silent.cut),
    lead_of(&TOOL_CLOCK.call.silent.cut_background),
  ];

  for line in &said {
    assert!(is_one_tagged_line(line), "not one tagged line with its moment: {line}");
    assert!(!line.contains("[time:") || line.matches("[time:").count() == 1, "{line}");
    assert!(
      !line
        .as_bytes()
        .windows(3)
        .any(|at| at[0] == b'<' && at[1] == b'<' && at[2].is_ascii_uppercase()),
      "a marker stands in {line}"
    );

    for lead in old.iter().filter(|lead| !lead.is_empty()) {
      assert!(!line.contains(lead), "the sentence {lead:?} stands in {line}");
    }
  }
}
