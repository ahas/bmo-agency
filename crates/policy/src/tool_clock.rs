//! The clock a run's tool calls are held to (docs/agent-control.md, 「A run's tool calls are held to a
//! clock」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolClock {
  pub call: CallClock,
  pub send: SendClock,
  pub round: RoundClock,
  pub stall: StallClock,
  pub chat: ChatClock,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallClock {
  /// How long a call goes before the clock watches it at all.
  pub min_seconds: u64,
  /// How long a call's process tree may burn no processor time, begin no process and write no output
  /// before the call is stopped.
  pub stall_seconds: u64,
  /// How often the call's process tree is read.
  pub look_seconds: u64,
  /// How long a call with no process of its own may run before it is cut.
  pub in_process_seconds: u64,
  /// After such a call is cut, how long it may still stand unanswered before the send is ended.
  pub in_process_grace_seconds: u64,
  /// The words put into the working send when such a call is cut.
  pub in_process_cut: String,
  /// Why a job's send was cut at the grace after a cut call did not take the words.
  pub in_process_grace_cut: String,
  /// When the first still-running line is written for a call.
  pub log_after_seconds: u64,
  /// How often the still-running line is repeated.
  pub still_every_seconds: u64,
  /// On a stop, how long a running call may burn no processor time before it is stopped.
  pub stop_stall_seconds: u64,
  /// A stop the job has not ended with itself within this long is ended by the interrupt.
  pub stop_bound_seconds: u64,
  /// The rule that asks the supervisor about a call gone silent and idle.
  pub silent: SilentCallClock,
}

/// A call that owns processes, wrote no output for its window and burned under its idle share is asked
/// about, never cut by the clock.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SilentCallClock {
  /// How long a call may write no output with its processes idle before it is asked about.
  pub window_seconds: u64,
  /// The share of one processor, in percent across the window, under which a call's processes are idle.
  pub idle_cpu_percent: u64,
  /// How many characters of the call's command and of its output's last line an ask carries.
  pub ask_chars: usize,
  /// What an ask says the call is; `{job}`, `{item}`, `{tool}`, `{cpu}` and `{minutes}`, its silence as
  /// counted, are filled.
  pub what: String,
  /// What an ask says the call is where its silence counts from the job's own work it waited on; the marks
  /// of `what` and `{awaited}` are filled.
  pub what_awaited: String,
  /// The job's own work in the background a call waited on; `{path}` and `{at}` are filled.
  pub awaited_work: String,
  /// The job's own question a call waited on; `{question}` and `{at}` are filled.
  pub awaited_question: String,
  /// The last activity an ask names for a call that has written nothing.
  pub nothing_written: String,
  /// What an ask says of a command the program left running in its own background and its round rests on; the
  /// marks of `what` and `{log}`, what its own log says.
  pub what_background: String,
  /// What such an ask says where the command's silence counts from the job's own work it waited on; the marks
  /// of `what`, `{awaited}` and `{log}`.
  pub what_background_awaited: String,
  /// The words put into the working send when the supervisor cuts such a call; `{tool}`, `{seconds}` and
  /// `{why}` are filled.
  pub cut: String,
  /// The words put into a program resting on the background command its round waits on when the supervisor
  /// cuts that command; `{tool}`, `{seconds}` and `{why}` are filled.
  pub cut_background: String,
  /// What an ask about a resting command adds of the log its output really reaches; `{log}` and
  /// `{counts}` are filled.
  pub ask_log: String,
  /// The counts a resting command's log line carries; `{passed}` and `{failed}` are filled.
  pub ask_counts: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendClock {
  /// A job send past this clock is cut and its item released.
  pub bound_minutes: u64,
  /// Why a job's send was cut at its bound; `{minutes}` is the bound in minutes.
  pub cut: String,
}

/// A round that waits on a background task's notice that never opens a send wakes its own program with
/// agency's words and then ends it, so a session that will not take its notice up cannot keep a job open
/// (docs/agent-control.md, 「What a round owes, read off the record」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoundClock {
  /// How long the program may rest on a record that writes nothing new with a send still coming before it is
  /// woken with agency's own words.
  pub wake_after_seconds: u64,
  /// How long a woken session may write nothing before it is ended.
  pub kill_after_seconds: u64,
  /// The words put into the resting program at the first moment.
  pub wake_words: String,
  /// What the run log says where those words went in; `{queued}`, `{owed}`, `{ended}` and `{seconds}`.
  pub woke: String,
  /// What the run log says where the session was ended for not answering them; the marks of `woke`.
  pub killed: String,
  /// The words put into a program resting on its background command just before its cache cools.
  pub keep_warm_words: String,
  /// How many times one rest is put them.
  pub keep_warm_times: u32,
  /// The words put into a program resting on a background command whose log keeps reporting failures;
  /// `{command}`, `{minutes}`, `{failed}`, `{passed}`, `{log}` and `{lines}` are filled.
  pub failing_words: String,
}

/// A job's send that has made no progress for its span is told to its item's orderer, never cut
/// (docs/agent-control.md, 「A run's tool calls are held to a clock」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StallClock {
  /// How long a job's send may make no progress before it is told.
  pub after_seconds: u64,
  /// How long a role session's send of no job may make no progress while its program rests or stands on a
  /// question before it is ended.
  pub end_at_rest_seconds: u64,
  /// The same while its program works or waits on its own background work.
  pub end_working_seconds: u64,
  /// Why such a send ended: `{minutes}`.
  pub end_why: String,
  /// How many of the send's own last lines, and of a call's last output lines, a new one is compared with.
  pub recent: usize,
  /// How many last lines of what a call waits on the notice carries.
  pub lines: usize,
  /// How many characters of a call's command and of each of its lines the notice carries.
  pub chars: usize,
  /// The runs that take a turn at the machine, by the words their command line opens with: one alive under a
  /// resting round's command is the round's progress.
  pub turn_runs: Vec<String>,
  /// How many tool calls in a row, each the same call answered the same, before words are put into the send.
  pub repeat_say: usize,
  /// The words put into the send then: `{count}`.
  pub repeat_words: String,
  /// How many such calls in a row end a job's send and stop the job.
  pub repeat_stop: usize,
  /// Why the job stopped then, its end's reason told to its orderer: `{count}`.
  pub repeat_stop_why: String,
}

/// The words put into a chat's working send where the clock acts on its calls, each as the one line the chat page
/// reads under the session tag.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatClock {
  /// A call with no process of its own was cut; `{tool}` and `{seconds}` are filled.
  pub in_process_cut: String,
  /// A silent call was cut on the supervisor's verdict; `{tool}`, `{seconds}` and `{why}` are filled.
  pub cut: String,
  /// The background command a resting round waits on was cut; the marks of `cut`.
  pub cut_background: String,
  /// A call was made again and again; `{count}` is filled.
  pub repeat_words: String,
  /// The notice of the send's background work never went into a send of the session.
  pub wake_words: String,
  /// A background command's own log keeps reporting failures; `{command}`, `{minutes}`, `{failed}`, `{passed}` and
  /// `{log}` are filled.
  pub failing_words: String,
}

crate::part!(pub TOOL_CLOCK: ToolClock = "tool-clock.toml");
