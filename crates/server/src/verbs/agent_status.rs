//! The status-line command and the hooks of an agent's resident program (docs/agent-control.md, 「What
//! a resident send reads」). Claude Code runs it with what it has to say on standard input: the status
//! line's running totals, or a hook's word that a prompt was submitted, a send ended or failed, or a
//! session started. Each is written into the agent's place with the moment it came, and the status line is
//! answered with the one line the program draws at the foot of its screen. A compaction's start is answered with
//! the words to read again what was cited. Started with the hold flag, a
//! send's end is answered with a block while the send's background work runs; started with the text-call
//! flag, while the send's final answer is a tool call written as text; started with the wording flag,
//! while the send's final answer uses a word `WORDING.md` bans; started with the unrecorded flag, while the
//! turn moved work that nothing records (`work_records`). Started with the typed flag, a
//! person's submitted line is answered with the composition the service hands it. Started with the carry
//! flag, a stop writes the background tasks it names running into the place's background record and a
//! notice's submit is kept as the program's own send (docs/agent-control.md, 「Background work on a line that
//! carries it apart」). Started as the shell hook, with no place needed, it hands a shell call back with its
//! command behind the line that closes the shell's standard input (docs/live-claude-guard.md, 「Agency's shell
//! hook closes every command's standard input」); with its refusal flag it refuses one that starts Claude
//! Code (docs/agents.md, 「No print mode」), and with its job flag whatever the job guard refuses
//! (docs/live-claude-guard.md).
//!
//! It never fails the program: a place it cannot write to costs the record one line, and the status line
//! still says what it can. A hook that ended otherwise would stand in the program's way.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bmo_text::wording::{banned_terms_in, banned_terms_line, read_glossary};
use policy::shell_waits::SHELL_WAITS;
use serde_json::{Value, json};

use super::behind;
use super::command_ended;
use super::pc_news;
use super::work_records::{self, UNRECORDED_EVENT, Unrecorded, Verdict};
use super::{CONTROL_PORT, CONTROL_TOKEN, control_port, talk_guard};
use crate::command_reading::alongside;
use crate::command_reading::job_guard::{
  FILE_WRITERS, JobGround, edit_refusal, file_refusal, job_verdict, supervisor_refusal,
};
use crate::command_reading::records::claude_launch;
use crate::command_reading::testbed::{call_line, is_call_line};
use crate::command_reading::waits::{waited_since, waits_of};
use crate::command_reading::{HookInput, ShellCall, hook_input, hook_refusal};
use crate::command_scope;
pub use crate::door::place_run::typed_submission;
use crate::door::place_run::{
  NEWS_HOLD, OpenHold, STOP_HOLDS, TASK_HOLDS, ends_send, notice_submitted, open_hold, person_submits,
  push_pending, read_hooks, read_run, record_call, record_notice, status_line, stop_hold, write_launches,
};
use crate::door::record::{Notices, answer_since, background_going, read_send, sends_owed};
use crate::door::resident::program_login;
use crate::door::talk_times::{self, HookTime};
use crate::door::written_call::text_tool_call;
use crate::lines::place::{END_KIND, FAILURE_KIND, Place, RECALL_KIND, SHELL_KIND, TOOL_KIND};
use crate::run_pickup::transcript_here;

// How long the warning of an unrecorded turn waits on agency's server, so the stop is never kept by it.
const WARNING_WAIT: Duration = Duration::from_secs(5);

const KINDS: [&str; 10] = [
  "status",
  "stop",
  FAILURE_KIND,
  END_KIND,
  "submit",
  "start",
  SHELL_KIND,
  TOOL_KIND,
  RECALL_KIND,
  behind::KIND,
];

/// What one call of the hook is asked: the kind of call, the place, and what its line asks of it.
#[derive(Clone, Debug, Default)]
pub struct Asked {
  pub kind: String,
  pub place: String,
  pub hold_tasks: bool,
  pub hold_text_tool_call: bool,
  pub hold_wording: bool,
  pub hold_unrecorded: bool,
  pub compose_typed: bool,
  /// Whether the line's words are lines of the chat page's own.
  pub chat_line: bool,
  /// Whether the program's background work is carried apart: a stop writes the tasks it names running into
  /// the place's background record, a notice's submit is kept as the program's own send, and a round reads
  /// its notices apart.
  pub carry_background: bool,
  /// What the shell hook refuses beside closing a shell command's standard input.
  pub refuses: Refuses,
  /// In a live talk's place, the verbs binary the reads its hooks do not wait for go on in.
  pub behind: Option<PathBuf>,
}

/// What the hook stands on beside the place: its own environment, the code tree whose `WORDING.md` it holds
/// an answer to, the machine's Claude configuration home, and the clock.
pub struct Ground<'a> {
  pub env: &'a BTreeMap<String, String>,
  pub code_tree: &'a Path,
  pub machine_config_dir: &'a Path,
  pub now_ms: i64,
}

/// The usage line, said on the error stream where the hook was started without a kind it knows or a place.
pub const USAGE: &str = concat!(
  "usage: bmo-agency agent-status <status|stop|failure|submit|start> --place <dir>, ",
  "or shell [--refuse-claude] [--guard-job], or <tool|recall> --place <dir>"
);

// The session record's lines written since a moment, or none where it cannot be read. A place on a node is read
// in the copy its link brings back.
fn lines_since(place: &Path, payload: &Value, started_at: i64) -> Option<Vec<Value>> {
  let named = payload.get("transcript_path").and_then(Value::as_str)?;
  let session = payload.get("session_id").and_then(Value::as_str).unwrap_or_default();
  let transcript = transcript_here(&Place::at(place), named, session);

  crate::door::place_run::transcript_since(&transcript, started_at)
}

// Whether the record read holds the answer the program reports this end with, which a copy behind its program
// does not yet.
fn caught_up(lines: &[Value], payload: &Value) -> bool {
  let handed = payload.get("last_assistant_message").and_then(Value::as_str).unwrap_or_default().trim();

  !handed.is_empty() && answer_since(lines, 0).trim() == handed
}

// A send's end, a stop or a failure, closes agency's run unless the round still owes a send: a word still
// queued, one taken off the queue that opens a send after this one, or, read with notices joined, work put in
// the background whose notice is still to come and opens a send of its own. The ends are counted by the hooks,
// since the program writes its own end line after this hook may already have run. Read with notices apart,
// a notice owes the round nothing, so only a word handed over, still queued or taken off with its turn not
// yet begun, keeps the run open. A word typed and not yet written down owes a send too; its mark is read
// before the record, since it is taken back only once the record holds the word. A node's record is a copy
// that may be behind: until it holds this end the run stays open, since what the round owes cannot be read
// off it.
fn round_owes_more(place: &Path, kind: &str, payload: &Value, at: i64, notices: Notices) -> bool {
  let Some(run) = read_run(place).filter(|run| ends_send(kind) && !run.person && run.ended_at.is_none())
  else {
    return false;
  };

  if push_pending(place, at) {
    return true;
  }

  let lines = lines_since(place, payload, run.started_at);

  if Place::at(place).node().is_some() && !lines.as_deref().is_some_and(|lines| caught_up(lines, payload)) {
    return true;
  }

  let Some(lines) = lines else { return false };
  let lines = from_its_prompt(place, run.started_at, lines);
  let owed = sends_owed(&lines, notices);

  if notices == Notices::Apart {
    return owed.queued > 0 || owed.turn_unbegun;
  }

  let ends = read_hooks(place, run.started_at).iter().filter(|hook| hook.ends_send()).count() as u64 + 1;

  owed.queued > 0 || ends < owed.owed || background_going(&lines)
}

// The run's record from the prompt it was opened with: what the program took before that prompt — a notice of
// work an earlier life of the session left, handed over as the program came up — belongs to no send of this run,
// and a prompt typed into a send already working joins that send rather than opening one of its own. The prompt
// is the run's first submit, found by its words among the handed lines; where none is found the whole record
// since the run began stands.
fn from_its_prompt(place: &Path, started_at: i64, lines: Vec<Value>) -> Vec<Value> {
  let prompt = read_hooks(place, started_at)
    .into_iter()
    .find(|hook| hook.kind == "submit")
    .and_then(|hook| hook.payload.get("prompt").and_then(Value::as_str).map(|said| said.trim().to_owned()))
    .filter(|said| !said.is_empty());
  let Some(prompt) = prompt else { return lines };
  let said = |line: &Value| -> Option<String> {
    let message = line.get("message")?;

    match message.get("content")? {
      Value::String(text) => Some(text.trim().to_owned()),
      Value::Array(parts) => Some(
        parts
          .iter()
          .filter_map(|part| part.get("text").and_then(Value::as_str))
          .collect::<String>()
          .trim()
          .to_owned(),
      ),
      _ => None,
    }
  };
  let at = lines.iter().position(|line| {
    line.get("type").and_then(Value::as_str) == Some("user")
      && said(line).is_some_and(|text| text == prompt)
  });

  match at {
    Some(at) => lines.into_iter().skip(at).collect(),
    None => lines,
  }
}

// A send's answer so far: the program's own last message where it hands one over, and the send's text
// read off the session record otherwise.
fn answer_so_far(place: &Path, payload: &Value, started_at: i64) -> String {
  let handed = payload.get("last_assistant_message").and_then(Value::as_str).unwrap_or_default();

  if handed.is_empty() {
    lines_since(place, payload, started_at)
      .map(|lines| read_send(&lines, 0).text)
      .unwrap_or_default()
  } else {
    handed.to_owned()
  }
}

// A job's final answer is the report the owner reads, and a tool call written as text is no report: the
// call never ran and the work never happened. A stop whose answer so far is such text is held with what
// to do instead, within the holds a stop is given, so the program makes the call and writes the report in
// the same send.
fn text_tool_call_hold(place: &Path, payload: &Value) -> Option<String> {
  let OpenHold { started_at, .. } = open_hold(place, STOP_HOLDS)?;

  if !text_tool_call(&answer_so_far(place, payload, started_at)) {
    return None;
  }

  Some(
    "Not ended: this send's final answer is a tool call written as text rather than a call made — the call \
     never ran, and the answer would stand as the job's report. Make the call as a native tool call, do the \
     work, and then write the report as ordinary text."
      .to_owned(),
  )
}

// A job's final answer is the report the owner reads, and it is held to the words the owner banned as the
// deployment's own answers are: a stop whose answer so far uses one is held with the terms named, within
// the holds a stop is given.
fn wording_hold(place: &Path, payload: &Value, code_tree: &Path) -> Option<String> {
  let OpenHold {
    started_at, last, ..
  } = open_hold(place, STOP_HOLDS)?;
  let answer = answer_so_far(place, payload, started_at);
  let terms = banned_terms_in(&answer, &read_glossary(code_tree));

  if terms.is_empty() {
    return None;
  }

  let mut said = vec![
    format!(
      "Not ended: this send's final answer is the job's report, and it uses words the owner has banned as purified coinages (WORDING.md): {}.",
      banned_terms_line(&terms)
    ),
    "Write the report again with each of them replaced, choosing among the words given by what the sentence means and fixing the particle after it; a wrong form named on purpose goes inside quotation marks.".to_owned(),
  ];

  if last {
    said.push("This is the last hold; the next stop is let through as it stands.".to_owned());
  }

  Some(said.join(" "))
}

// A typed line as the chat page reads it where the service could not compose it: the line, marked as the owner's own
// typing, with why it goes on as typed kept on the hook's error stream.
fn missing(text: &str, why: &str) -> String {
  eprintln!("agent-status: the typed line was not composed: {why}");

  policy::fill_marks(
    &policy::door_words::DOOR_WORDS.chat.typed,
    &[("time", &crate::door::resident::line_time(crate::now_ms())), ("words", text.trim())],
  )
}

/// What the submit hook prints for a typed line: the composition the service answers with, as the program's
/// added context; or, where the service cannot be asked, refuses the connection or answers an error, a
/// line saying the composition is missing and why. Either way the line goes on. The service's answer is
/// waited for however long the composing takes. `run` is the session token of the run the program works in,
/// where its environment names one (「server_credential」).
pub async fn typed_hook_output(
  text: &str,
  session: &str,
  port: u16,
  token: Option<&str>,
  run: Option<&str>,
  data_root: &Path,
) -> String {
  let context = match token {
    None => missing(text, &format!("the program has no {CONTROL_TOKEN} to ask agency with")),
    Some(token) => {
      let request = reqwest::Client::new()
        .post(format!("http://127.0.0.1:{port}/typed-line-contexts"))
        .json(&json!({ "text": text, "sessionId": session }));
      let asked = super::server_credential_beside(token, run, data_root).send(request).await;

      match asked {
        Err(why) => missing(text, &why.to_string()),
        Ok(answer) => {
          let status = answer.status();
          let body: Value = answer.json().await.unwrap_or(Value::Null);

          match body.get("context").and_then(Value::as_str) {
            Some(context) if status.is_success() => context.to_owned(),
            _ => missing(
              text,
              &format!(
                "agency answered {}{}",
                status.as_u16(),
                body
                  .get("error")
                  .and_then(Value::as_str)
                  .map(|error| format!(": {error}"))
                  .unwrap_or_default()
              ),
            ),
          }
        }
      }
    }
  };

  submit_output(&context)
}

// The start hook's answer to a compaction of the main conversation: the words to read again what it cites, put
// into the context the program goes on with, so no send is opened for them (docs/agent-control.md, 「Words put
// into a working send are kept in the record」).
fn compacted_words(chat: bool, now_ms: i64) -> String {
  let words = &policy::door_words::DOOR_WORDS;

  if chat {
    crate::door::resident::chat_line(&words.chat.compacted, now_ms)
  } else {
    words.notes.compacted.clone()
  }
}

// The start hook's answer adding `context`.
fn start_output(context: &str) -> String {
  json!({ "hookSpecificOutput": { "hookEventName": "SessionStart", "additionalContext": context } })
    .to_string()
}

// The submit hook's answer adding `context` to the send.
fn submit_output(context: &str) -> String {
  json!({ "hookSpecificOutput": { "hookEventName": "UserPromptSubmit", "additionalContext": context } })
    .to_string()
}

// The context a hook's printed answer adds.
fn added_context(said: &str) -> Option<String> {
  let said = serde_json::from_str::<Value>(said).ok()?;

  said.pointer("/hookSpecificOutput/additionalContext")?.as_str().map(str::to_owned)
}

// Tells agency's journal of a turn let go unrecorded; a server that cannot be told costs the warning alone.
async fn warn_unrecorded(place: &Path, let_go: Unrecorded, env: &BTreeMap<String, String>) {
  let agent = read_run(place)
    .and_then(|run| run.env?.remove("BMO_RUN_AGENT"))
    .or_else(|| env.get("BMO_RUN_AGENT").cloned())
    .or_else(|| place.file_name().map(|name| name.to_string_lossy().into_owned()));
  let event = json!({
    "kind": UNRECORDED_EVENT,
    "data": { "agent": agent, "since": let_go.since, "tools": let_go.tools },
  });
  let told = async {
    let asking = Asking::of(env)?;
    let token = asking
      .token
      .as_deref()
      .ok_or_else(|| format!("no {CONTROL_TOKEN} to ask agency with"))?;
    let request = reqwest::Client::new()
      .post(format!("http://127.0.0.1:{}/events", asking.port))
      .json(&event)
      .timeout(WARNING_WAIT);
    let answer = super::server_credential_beside(token, asking.run.as_deref(), &asking.root)
      .send(request)
      .await
      .map_err(|why| why.to_string())?;

    answer.error_for_status().map(drop).map_err(|why| why.to_string())
  };

  if let Err(why) = told.await {
    eprintln!("agent-status: agency was not told of an unrecorded turn: {why}");
  }
}

// What a hook asks agency's server with, read off its environment.
struct Asking {
  port: u16,
  token: Option<String>,
  run: Option<String>,
  root: PathBuf,
}

impl Asking {
  fn of(env: &BTreeMap<String, String>) -> Result<Self, String> {
    let port = match env.get(CONTROL_PORT).filter(|port| !port.trim().is_empty()) {
      Some(port) => port
        .trim()
        .parse::<u16>()
        .map_err(|_| format!("{CONTROL_PORT} names {port}, which is no port")),
      None => control_port(),
    }?;

    Ok(Self {
      port,
      token: crate::places::token_or_file(
        env.get(CONTROL_TOKEN).cloned(),
        env.get(&crate::places::file_variable(CONTROL_TOKEN)).cloned(),
      ),
      run: env.get(crate::lines::token::TOKEN_VARIABLE).cloned(),
      root: super::data_root_in(|name| env.get(name).map(std::ffi::OsString::from))?,
    })
  }
}

/// The submit hook's one answer with `more` behind the context it already adds: the program reads one JSON
/// object of a hook. `more` is sized by the caller to the room that context leaves.
pub fn add_context(printed: &mut Vec<String>, more: &str) {
  let added = printed.pop().and_then(|said| added_context(&said));
  let context = match added {
    Some(added) => format!("{added}\n\n{more}"),
    None => more.to_owned(),
  };

  printed.push(submit_output(&context));
}

/// The line put ahead of every shell command, so the shell's own standard input is empty for everything the
/// command runs (docs/live-claude-guard.md, 「Agency's shell hook closes every command's standard input」).
pub const CLOSED_INPUT: &str = "exec </dev/null";

/// A command as the agent wrote it, without the lines the shell hook put ahead of it: the closing line, the
/// one that moves its shell into a scope of its own, and the one that names a job's call to the testbed.
pub fn as_written(command: &str) -> &str {
  let Some((first, mut rest)) = command.split_once('\n') else { return command };

  if first.trim() != CLOSED_INPUT {
    return command;
  }

  for added in [command_scope::is_line, is_call_line] {
    if let Some((line, body)) = rest.split_once('\n')
      && added(line)
    {
      rest = body;
    }
  }

  rest
}

/// What the shell hook refuses beside closing every shell command's standard input: a supervisor's program
/// asks it, every other program does not.
#[derive(Clone, Copy, Debug, Default)]
pub struct Refuses {
  /// A shell command that starts Claude Code (docs/agents.md, 「No print mode」).
  pub claude: bool,
  /// Whatever the job guard refuses of a job's shell command (docs/live-claude-guard.md).
  pub job: bool,
}

/// The shell hook's answer to a PreToolUse call: where `refuses` asks it, a refusal of a command that starts
/// Claude Code in any form the job guard reads one; otherwise a shell call as it came, its command behind the
/// line that closes the shell's standard input, the line that moves that shell into a scope of its own and, for
/// a job's call, the line that names the call to the testbed, and,
/// where the command is one that runs alongside its send,
/// asked to run in the background; and nothing for any other call. Input it cannot read lets the call through as
/// it is: one hook failing must not stop every call the agent makes.
pub fn shell_guard(input: &str, refuses: Refuses) -> Option<String> {
  guarded(input, refuses, None)
}

// The shell guard's answer, a call it lets through carrying `notice` to the agent beside it.
fn guarded(input: &str, refuses: Refuses, notice: Option<&str>) -> Option<String> {
  let input = hook_input(input).ok()?;
  let call = input.call_id().filter(|_| refuses.job);
  let command = input.command.filter(|_| input.tool == "Bash")?;

  if refuses.claude
    && let Some(refused) = shell_refusal(&command)
  {
    return Some(hook_refusal(&refused));
  }

  Some(rewritten_call(
    input.given,
    &command,
    input.tool_use_id.as_deref(),
    call.as_deref(),
    notice,
  ))
}

/// The shell hook's answer to a PreToolUse call, the job guard first where `refuses` asks it: its refusal of a
/// job's shell command or of a file tool's write, read with what `job` stands on and the paths spelled under
/// `home`, a foreground call that waits read against the session's own record too; otherwise the shell guard's
/// answer, which is nothing for a file tool's call, with what the job guard tells beside a command it lets
/// through. Input it cannot read lets the call through as it is.
pub async fn shell_hook(input: &str, refuses: Refuses, home: &str, job: &impl JobGround) -> Option<String> {
  let mut notice = None;

  if refuses.job
    && let Ok(read) = hook_input(input)
  {
    let verdict = match (read.tool.as_str(), read.command.as_deref(), read.path.as_deref()) {
      ("Bash", Some(command), _) => {
        let call = ShellCall {
          waited: recently_waited(&read, command),
          ..read.call
        };

        job_verdict(command, call, read.call_id().as_deref(), home, read.cwd.as_deref(), job).await
      }
      (tool, _, Some(path)) if FILE_WRITERS.contains(&tool) => file_refusal(path, job)
        .await
        .or_else(|| edit_refusal(tool, &read.given))
        .map_or(Ok(None), Err),
      _ => Ok(None),
    };

    match verdict {
      Ok(told) => notice = told,
      Err(refused) => return Some(hook_refusal(&refused)),
    }
  }

  // A supervisor's program, which refuses Claude Code and holds no job, never writes into a deploy tree
  // (docs/live-claude-guard.md, 「A supervisor never writes into a deploy tree」).
  if refuses.claude
    && !refuses.job
    && let Ok(read) = hook_input(input)
  {
    let refused = match (read.tool.as_str(), read.command.as_deref(), read.path.as_deref()) {
      ("Bash", Some(command), _) => {
        supervisor_refusal(Some(command), None, home, read.cwd.as_deref(), job).await
      }
      (tool, _, Some(path)) if FILE_WRITERS.contains(&tool) => {
        supervisor_refusal(None, Some(path), home, None, job).await
      }
      _ => None,
    };

    if let Some(refused) = refused {
      return Some(hook_refusal(&refused));
    }
  }

  guarded(input, refuses, notice.as_deref())
}

// What the session's calls of the last window waited, read off its record only for a call that waits in the
// foreground; nothing where the record cannot be read or a subagent made the call.
fn recently_waited(read: &HookInput, command: &str) -> Duration {
  let transcript = read.transcript.as_deref().filter(|_| !read.subagent && !read.call.background);
  let Some(transcript) = transcript.filter(|_| waits_of(command).most() > 0.0) else {
    return Duration::ZERO;
  };
  let window = i64::try_from(SHELL_WAITS.recent_window_seconds * 1000).unwrap_or(i64::MAX);
  let since = chrono::Utc::now().timestamp_millis() - window;

  // A call answered inside the window may have been made before it.
  crate::door::place_run::transcript_since(Path::new(transcript), since - window)
    .map_or(Duration::ZERO, |records| waited_since(&records, since))
}

// The call's whole input again, as the program takes a rewritten call: the whole input replaces the one it had.
// Its command stands behind the line that closes the shell's standard input and, for a call the program names,
// the one that moves the shell into its scope, run from this binary, and for a job's call the one naming it to
// the testbed; a command the owner's list names as one
// that runs alongside its send is asked to run in the background at once, whatever the call named
// (docs/agent-control.md, 「A command runs alongside the send」). Lines the command already opens on are not
// put there twice.
fn rewritten_call(
  mut given: serde_json::Map<String, Value>,
  command: &str,
  tool_use_id: Option<&str>,
  call: Option<&str>,
  notice: Option<&str>,
) -> String {
  let scope = tool_use_id.and_then(|id| command_scope::line(&std::env::current_exe().ok()?, id));
  let call = call.map(call_line);
  let lines = [Some(CLOSED_INPUT), scope.as_deref(), call.as_deref(), Some(as_written(command))];

  given.insert(
    "command".to_owned(),
    Value::String(lines.into_iter().flatten().collect::<Vec<_>>().join("\n")),
  );

  if alongside::runs_alongside(command) {
    given.insert("run_in_background".to_owned(), Value::Bool(true));
  }

  let mut answer =
    json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "updatedInput": given } });

  if let Some(notice) = notice {
    answer["hookSpecificOutput"]["additionalContext"] = json!(notice);
  }

  answer.to_string()
}

/// Why a conversational agent's shell may not run this command, or nothing: it starts Claude Code
/// (docs/agents.md, 「No print mode」). Every other command is the agent's to run.
pub fn shell_refusal(command: &str) -> Option<String> {
  if let Some(launch) = claude_launch(command) {
    return Some(format!(
      "refused: {launch}. No agent of this system starts Claude Code itself: file it as an item with file_item and launch it with assign_worker and run_job, and a search or a browse with their own tools (docs/agents.md, 「No print mode」)."
    ));
  }

  None
}

/// Whether a program's environment names its own configuration home, so its status reading needs none of
/// the machine's (`program_login`).
pub fn names_config_dir(env: &BTreeMap<String, String>) -> bool {
  [node_link::bridge::NODE_CONFIG_DIR, "CLAUDE_CONFIG_DIR"]
    .iter()
    .any(|name| env.get(*name).is_some_and(|value| !value.is_empty()))
}

// The time of a hook around a call of a live talk's own session, left for the door with the tool it names.
fn note_call(place: &Path, hook: &str, began: i64, payload: &Value, refused: bool) {
  talk_times::note(
    place,
    &HookTime {
      tool: talk_guard::called(payload),
      refused,
      ..HookTime::new(hook, began)
    },
  );
}

/// One call of the hook: what it writes into the place, and the lines it prints — the status line, a block,
/// or a typed line's composition. What goes wrong is said on the error stream and never ends the call with
/// a fault.
pub async fn agent_status(asked: &Asked, input: &str, ground: &Ground<'_>) -> Vec<String> {
  // The shell hook reads only the call it is handed, so it needs no place; the job guard is `shell_hook`'s,
  // which stands on more than this hook does.
  if asked.kind == SHELL_KIND {
    return shell_guard(input, asked.refuses).into_iter().collect();
  }

  if !KINDS.contains(&asked.kind.as_str()) || asked.place.is_empty() {
    eprintln!("{USAGE}");
    return vec![];
  }

  let place = Path::new(&asked.place);
  let kind = asked.kind.as_str();

  if kind == behind::KIND {
    behind::run(place, input, ground.env).await;

    return vec![];
  }

  if kind == END_KIND {
    let payload = serde_json::from_str::<Value>(input).unwrap_or(Value::Null);

    super::pc_news::ended(place, behind::session_of(&payload));

    return vec![];
  }

  // The tool brief reads the call it is handed, what its own readings left in the place and the session record.
  if kind == TOOL_KIND {
    return before_tool(asked, place, input, ground).await;
  }

  if kind == RECALL_KIND {
    return after_tool(asked, place, input, ground).await;
  }

  // What was handed over is kept as it came where it is not the JSON the program promises.
  let payload = serde_json::from_str::<Value>(input).unwrap_or_else(|_| Value::String(input.to_owned()));
  // A compaction takes what the session was handed out of its context, so it opens a new key.
  let compacted = kind == "start" && payload.get("source").and_then(Value::as_str) == Some("compact");

  if compacted {
    super::session_key::renew(place, &payload, ground.now_ms);
  } else if kind == "start" {
    super::session_key::stand(place, &payload);
  }

  // A person's line, on a line that composes typed lines: asked before the submit is recorded, since
  // recording it opens the person's send.
  let notices = if asked.carry_background { Notices::Apart } else { Notices::Joined };
  let notice = kind == "submit" && notice_submitted(&payload);
  // A background task's notice the program hands itself, on a line that carries its background apart: the
  // program's own send, written down as such.
  if notice && asked.carry_background {
    if let Err(why) = record_notice(place, &payload, ground.now_ms) {
      eprintln!("agent-status: {why}");
    }

    // The notice's words reach the chat as the line `[agency]` tells; only what they call up is added here.
    let ended = command_ended::at_notice(&payload, ground.env).await;
    let beside = ended.as_deref().unwrap_or_default();
    let memories =
      super::step_recall::at_prompt(place, &payload, ground.env, asked.behind.as_deref(), beside).await;
    let context: Vec<String> = ended.into_iter().chain(memories).collect();

    return (!context.is_empty())
      .then(|| submit_output(&context.join("\n\n")))
      .into_iter()
      .collect();
  }
  if notice && asked.carry_background {
    return at_own_notice(asked, place, &payload, ground).await;
  }

  if kind == "stop"
    && asked.carry_background
    && let Err(why) = write_launches(place, &payload, ground.now_ms)
  {
    eprintln!("agent-status: {why}");
  }

  let typed = (kind == "submit" && !notice && asked.compose_typed && person_submits(place))
    .then(|| typed_submission(&payload))
    .flatten();
  let call = Call {
    asked,
    place,
    kind,
    payload: &payload,
  };
  let (held, held_as) = call.hold(ground).await;
  let mut printed = vec![];

  call.write(ground, held, held_as, notices, &mut printed);
  call.say_after(ground, compacted, notice, typed, &mut printed).await;

  printed
}

async fn before_tool(asked: &Asked, place: &Path, input: &str, ground: &Ground<'_>) -> Vec<String> {
  let began = crate::now_ms();
  let payload = serde_json::from_str::<Value>(input).unwrap_or(Value::Null);
  let talk = talk_guard::answers(place, &payload);
  // Settled before the brief, which takes what the session's reads left: a refused call would lose it.
  let refused = talk.then(|| talk_guard::before_call(place, &payload)).flatten();
  let printed = match &refused {
    Some(why) => Some(hook_refusal(why)),
    None => super::tool_brief::brief(place, &payload, ground.env, asked.behind.as_deref()).await,
  };

  if talk {
    note_call(place, talk_times::BEFORE, began, &payload, refused.is_some());
  }

  printed.into_iter().collect()
}

async fn after_tool(asked: &Asked, place: &Path, input: &str, ground: &Ground<'_>) -> Vec<String> {
  let began = crate::now_ms();
  let payload = serde_json::from_str::<Value>(input).unwrap_or(Value::Null);
  let behind = asked.behind.as_deref();

  // Before the recall, which returns early for a call that was interrupted.
  work_records::note_call(place, &payload, ground.now_ms);

  let ended = command_ended::after_call(&payload, ground.env).await;
  let memories = super::step_recall::after_call(place, &payload, ground.env, behind, ended).await;

  if talk_guard::answers(place, &payload) {
    note_call(place, talk_times::CALL, began, &payload, false);
  }

  memories.into_iter().collect()
}

// A background task's notice the program hands itself, on a line that carries its background apart: the
// program's own send, written down as such.
async fn at_own_notice(asked: &Asked, place: &Path, payload: &Value, ground: &Ground<'_>) -> Vec<String> {
  if let Err(why) = record_notice(place, payload, ground.now_ms) {
    eprintln!("agent-status: {why}");
  }

  // The notice's words reach the chat as the line `[agency]` tells; only what they call up is added here.
  let ended = command_ended::at_notice(payload, ground.env).await;
  let beside = ended.as_deref().unwrap_or_default();
  let memories =
    super::step_recall::at_prompt(place, payload, ground.env, asked.behind.as_deref(), beside).await;
  let context: Vec<String> = ended.into_iter().chain(memories).collect();

  (!context.is_empty())
    .then(|| submit_output(&context.join("\n\n")))
    .into_iter()
    .collect()
}

// One event of the session's as the hook reads it.
struct Call<'a> {
  asked: &'a Asked,
  place: &'a Path,
  kind: &'a str,
  payload: &'a Value,
}

impl Call<'_> {
  // Why a stop is held, where one is, with the name the call is recorded under.
  async fn hold(&self, ground: &Ground<'_>) -> (Option<String>, &'static str) {
    let Call {
      asked,
      place,
      kind,
      payload,
    } = *self;
    // A stop the line asks to hold while the send's background work runs is answered with a block and written
    // as a hold: the program goes on in the same send, and the run stays open.
    let tasks_held = (kind == "stop" && asked.hold_tasks)
      .then(|| stop_hold(place, payload, TASK_HOLDS))
      .flatten();
    let mut held = tasks_held
      .or_else(|| {
        (kind == "stop" && asked.hold_text_tool_call)
          .then(|| text_tool_call_hold(place, payload))
          .flatten()
      })
      .or_else(|| {
        (kind == "stop" && asked.hold_wording)
          .then(|| wording_hold(place, payload, ground.code_tree))
          .flatten()
      });

    if held.is_none() && kind == "stop" && asked.hold_unrecorded {
      let answer = |since| answer_so_far(place, payload, since);

      match work_records::judge(place, ground.now_ms, answer) {
        Verdict::Hold(reason) => held = Some(reason),
        Verdict::LetGo(let_go) => warn_unrecorded(place, let_go, ground.env).await,
        Verdict::Free => {}
      }
    }

    let mut held_as = "held";

    // Last, since news asked for is told: only a stop nothing else holds may take it.
    if held.is_none()
      && kind == "stop"
      && let Some(news) = pc_news::at_stop(place, payload, ground.env).await
    {
      held = Some(news);
      held_as = NEWS_HOLD;
    }

    (held, held_as)
  }

  // The call written into the place, or the block it is answered with.
  fn write(
    &self,
    ground: &Ground<'_>,
    held: Option<String>,
    held_as: &str,
    notices: Notices,
    printed: &mut Vec<String>,
  ) {
    let Call {
      place,
      kind,
      payload,
      ..
    } = *self;
    let written = match &held {
      Some(reason) => {
        printed.push(json!({ "decision": "block", "reason": reason }).to_string());
        record_call(place, held_as, payload, ground.now_ms, false, None)
      }
      None => {
        // A status reading carries the login of the program that made it, which is this process's own
        // environment: the program runs its status line with its own, a program on a node through its home
        // bridge, which carries that login over.
        let login = (kind == "status").then(|| program_login(ground.machine_config_dir, ground.env));

        record_call(
          place,
          kind,
          payload,
          ground.now_ms,
          round_owes_more(place, kind, payload, ground.now_ms, notices),
          login.as_ref(),
        )
      }
    };

    if let Err(why) = written {
      eprintln!("agent-status: {why}");
    }

    if held.is_none() {
      work_records::clear(place, kind);
    }

    if talk_guard::answers(place, payload) {
      match kind {
        "submit" => talk_guard::heard(place, payload),
        "stop" | FAILURE_KIND if held.is_none() => talk_guard::ended(place, payload),
        _ => {}
      }
    }
  }

  // What is said back once the call is written.
  async fn say_after(
    &self,
    ground: &Ground<'_>,
    compacted: bool,
    notice: bool,
    typed: Option<(String, String)>,
    printed: &mut Vec<String>,
  ) {
    let Call {
      asked,
      place,
      kind,
      payload,
    } = *self;
    if kind == "status" {
      printed.push(status_line(read_run(place).as_ref()));
    }

    // A subagent's compaction is its own conversation's.
    if compacted && payload.get("agent_id").is_none() {
      let words = compacted_words(asked.chat_line, ground.now_ms);
      let live = asked.behind.is_some();
      let memories = super::step_recall::at_compaction(place, payload, ground.env, live, &words).await;
      let context = match memories {
        Some(memories) => format!("{words}\n\n{memories}"),
        None => words,
      };

      printed.push(start_output(&context));
    }

    if notice {
      // Before the memories, which are sized by what stands here already.
      if let Some(ended) = command_ended::at_notice(payload, ground.env).await {
        add_context(printed, &ended);
      }
    }

    if let Some((text, session)) = typed {
      printed.push(match Asking::of(ground.env) {
        Ok(asking) => {
          let Asking {
            port,
            token,
            run,
            root,
          } = asking;

          typed_hook_output(&text, &session, port, token.as_deref(), run.as_deref(), &root).await
        }
        Err(why) => missing(&text, &why),
      });
    }

    if kind == "submit" {
      let added = printed.last().and_then(|said| added_context(said)).unwrap_or_default();
      let behind = asked.behind.as_deref();

      if let Some(memories) =
        super::step_recall::at_prompt(place, payload, ground.env, behind, &added).await
      {
        add_context(printed, &memories);
      }
    }
  }
}
