//! The work a send left going in the background, read off its record.

use super::*;

/// Whether a call's answer announces a background launch rather than the end of what the call ran.
pub(crate) fn announces_launch(answer: &str) -> bool {
  launch_in(answer).is_some()
}

// A background launch a call's answer announces, and the task it now runs as where the answer names one.
struct Launch<'a> {
  task: Option<&'a str>,
}

// The launch a call's answer announces, read in the words and at the place Claude Code writes it, as this
// repository's reading of that program. A call sent to the background is answered with the launch line alone,
// so that wording counts only as the answer's first line; a shell pushed back after its timeout has its line
// written after the output so far, closing the answer with nothing after it but the program's own notes. An MCP
// tool moved to the background is answered with one line opening on the tool's name, naming its task. The
// same words anywhere else are a command's output quoting them and launch nothing (docs/agent-control.md,
// 「The session record and usage are not squeezed out of the screen」).
fn launch_in(answer: &str) -> Option<Launch<'_>> {
  static OPENING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
      r#"(?i)\A(?:(?:Command )?running in background with ID:?\s*([A-Za-z0-9_-]+)|\w+ launched in background|Async agent launched|MCP tool "[^"\n]*" (?:is still running after [^.\n]+\. It )?was moved to the background as task ([A-Za-z0-9_-]+))"#,
    )
    .expect("a fixed pattern")
  });
  static MOVED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)^Command [^\n]*moved to the background(?: \(ID:\s*([A-Za-z0-9_-]+)\))?[^\n]*$")
      .expect("a fixed pattern")
  });

  static AGENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^agentId:\s*([A-Za-z0-9_-]+)").expect("a fixed pattern"));

  if let Some(found) = OPENING.captures(answer) {
    // A subagent's launch names the task its notices will name on a line of its own; its notices may name
    // that task alone, with no call.
    let task = found
      .get(1)
      .or_else(|| found.get(2))
      .or_else(|| AGENT.captures(answer).and_then(|agent| agent.get(1)));

    return Some(Launch {
      task: task.map(|task| task.as_str()),
    });
  }

  let found = MOVED.captures_iter(answer).last()?;
  let after = &answer[found.get(0).map_or(answer.len(), |line| line.end())..];

  only_program_notes(after).then(|| Launch {
    task: found.get(1).map(|task| task.as_str()),
  })
}

// Whether what follows a launch line holds nothing but what Claude Code itself closes an answer with: blank
// lines, the line saying where the shell's working directory stands, and system reminders.
fn only_program_notes(text: &str) -> bool {
  static REMINDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<system-reminder>.*?</system-reminder>").expect("a fixed pattern"));
  static NOTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A(?:Session|Shell) cwd ").expect("a fixed pattern"));

  REMINDER
    .replace_all(text, "")
    .lines()
    .map(str::trim)
    .all(|line| line.is_empty() || NOTE.is_match(line))
}

fn notification() -> &'static Regex {
  static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<task-notification>(.*?)</task-notification>").expect("a fixed pattern")
  });

  &PATTERN
}

// Each task notification a line carries, handed over as its body. A notification reaches the record as a
// queued prompt, an attachment or the user line it was taken up as, so every text the line holds is looked
// in; the texts are read where they stand, since a line is read on every look of a send and writing it out
// again to search it would cost its whole size each time.
fn each_notification(record: &Value, found: &mut dyn FnMut(&str)) {
  match record {
    Value::String(text) if text.contains("<task-notification>") => {
      for body in notification().captures_iter(text) {
        found(body.get(1).map_or("", |body| body.as_str()));
      }
    }
    Value::Array(values) => values.iter().for_each(|value| each_notification(value, found)),
    Value::Object(_) if is_request_copy(record) => {}
    Value::Object(fields) => fields.values().for_each(|value| each_notification(value, found)),
    _ => {}
  }
}

fn tagged(body: &str, pattern: &Regex) -> Option<String> {
  pattern
    .captures(body)
    .and_then(|found| found.get(1))
    .map(|found| found.as_str().to_owned())
}

fn call_tag() -> &'static Regex {
  static PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<tool-use-id>([^<]+)</tool-use-id>").expect("a fixed pattern"));

  &PATTERN
}

fn status_tag() -> &'static Regex {
  static PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<status>([^<]+)</status>").expect("a fixed pattern"));

  &PATTERN
}

pub(super) fn tag(name: &str) -> Regex {
  Regex::new(&format!(r"(?s)<{name}>(.*?)</{name}>")).expect("a fixed pattern")
}

/// What a background task's notice says, as Claude Code writes the notice it hands the program: the task,
/// the call that launched it, the status it ended on, its one-line summary, what it handed back and the file
/// its whole output stands in. A notice saying a task was resumed names no status.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct TaskNotice {
  pub task: String,
  pub call: Option<String>,
  pub status: Option<String>,
  pub summary: Option<String>,
  pub result: Option<String>,
  pub output: Option<String>,
}

impl TaskNotice {
  /// Whether the notice ends its task: it names the status the task ended on. A notice that the task was
  /// resumed names none.
  pub fn ended(&self) -> bool {
    self.status.is_some()
  }
}

/// Every notice a session record's line carries that names the status its task ended on, however the line
/// carries it: a queued prompt, an attachment or the user line it was taken up as.
pub fn ended_notices(record: &Value) -> Vec<TaskNotice> {
  let mut found = vec![];

  each_notification(record, &mut |body| {
    if let Some(notice) =
      task_notice(&format!("{NOTICE_MARK}{body}</task-notification>")).filter(TaskNotice::ended)
    {
      found.push(notice);
    }
  });

  found
}

/// Whether a line of a session record may carry a notice, read before the line is parsed.
pub fn may_hold_notice(line: &str) -> bool {
  line.contains(NOTICE_MARK)
}

/// Whether a prompt is a background task's notice the program hands itself.
pub fn is_notice(prompt: &str) -> bool {
  prompt.trim_start().starts_with(NOTICE_MARK)
}

/// The notice a prompt carries, or none where it is no notice or names no task. The notice is the program's
/// own wording, read here as this repository's reading of that program.
pub fn task_notice(prompt: &str) -> Option<TaskNotice> {
  static TAGS: LazyLock<[Regex; 6]> =
    LazyLock::new(|| ["task-id", "tool-use-id", "status", "summary", "result", "output-file"].map(tag));

  if !is_notice(prompt) {
    return None;
  }

  let body = notification()
    .captures(prompt)
    .and_then(|found| found.get(1))
    .map_or(prompt, |body| body.as_str());
  let read = |at: usize| {
    tagged(body, &TAGS[at])
      .map(|text| text.trim().to_owned())
      .filter(|text| !text.is_empty())
  };

  Some(TaskNotice {
    task: read(0)?,
    call: read(1),
    status: read(2),
    summary: read(3),
    result: read(4),
    output: read(5),
  })
}

// The work a send walked away from. Background work is launched by a call answered at once, with a
// line saying it now runs in the background, and ends later in a task notification naming the call
// and the status it ended with; so what was still going is a launch this send made with no ending
// after it, and a Claude Workflow is one it walked away from unless its ending said it ran to the end.
// A call that never got an answer was cut off in the middle, which is the same state. Only this send's
// own launches count.
pub(super) fn left_going(records: &[Value], from: usize) -> (Vec<LiveTask>, Vec<RunWorkflow>) {
  let send = records.get(from..).unwrap_or_default();
  let mut asked: IndexMap<String, &Value> = IndexMap::new();
  let mut answers: HashMap<String, String> = HashMap::new();
  let mut calls = CallsByTask::default();
  let mut endings: HashMap<String, String> = HashMap::new();

  for record in send {
    for block in blocks_of(record) {
      if text_of(block, "type") == Some("tool_use")
        && let Some(id) = text_of(block, "id")
      {
        asked.insert(id.to_owned(), block);
      }

      if text_of(block, "type") == Some("tool_result")
        && let Some(id) = text_of(block, "tool_use_id")
      {
        let answer = result_text(block);

        calls.launched(id, &answer);
        answers.insert(id.to_owned(), answer);
      }
    }

    each_notification(record, &mut |body| {
      if let (Some(call), Some(status)) = (calls.named(body), tagged(body, status_tag())) {
        if waits_on_own_work(body) {
          endings.remove(&call);
        } else {
          endings.insert(call, status);
        }
      }
    });
  }

  let mut live = vec![];
  let mut workflows = vec![];

  for (id, block) in asked {
    let answer = answers.get(&id);
    let launched = answer.is_some_and(|answer| launch_in(answer).is_some());
    let name = text_of(block, "name");

    if name == Some("Workflow") {
      if answer.is_none() || launched {
        workflows.push(RunWorkflow {
          name: workflow_name(block),
          status: endings.get(&id).cloned(),
          call: id,
        });
      }

      continue;
    }

    let branch = matches!(name, Some("Task" | "Agent"));

    if (branch && answer.is_none()) || (launched && !endings.contains_key(&id)) {
      live.push(LiveTask {
        description: task_description(block),
        id,
      });
    }
  }

  (live, workflows)
}

/// Whether a subagent, a workflow or an MCP tool the record launched in the background is still going: launched by a call
/// answered at once with the line saying it now runs in the background, and no notice after it of its task or
/// that call with the status it ended on. Its notice opens a send of the program's own once it ends, which a
/// round read with notices joined owes (docs/agent-control.md, 「What a round owes, read off the record」). A
/// shell put in the background is none of them: [`shells_left`] reads those.
pub fn branches_going(records: &[Value]) -> bool {
  let mut launched: Vec<String> = vec![];
  let mut calls = CallsByTask::default();
  let mut ended: HashSet<String> = HashSet::new();
  let mut branches: HashSet<String> = HashSet::new();

  for record in records {
    for block in blocks_of(record) {
      // A task the program stopped itself may end with no notice.
      if text_of(block, "type") == Some("tool_use")
        && text_of(block, "name") == Some("TaskStop")
        && let Some(task) = block.get("input").and_then(|input| text_of(input, "task_id"))
        && let Some(call) = calls.0.get(task.trim())
      {
        ended.insert(call.clone());
      }

      if text_of(block, "type") == Some("tool_use")
        && let Some(id) = text_of(block, "id")
        && let Some(name) = text_of(block, "name")
        && (matches!(name, "Task" | "Agent" | "Workflow") || name.starts_with("mcp__"))
      {
        branches.insert(id.to_owned());
      }

      if text_of(block, "type") == Some("tool_result")
        && let Some(id) = text_of(block, "tool_use_id")
        && branches.contains(id)
        && calls.launched(id, &result_text(block))
      {
        launched.push(id.to_owned());
      }
    }

    // The latest notice of a call says where it stands: a subagent that stopped while work of its own still
    // runs says so and notices again once that work is done.
    each_notification(record, &mut |body| {
      if let Some(call) = calls.named(body) {
        if waits_on_own_work(body) {
          ended.remove(&call);
        } else {
          ended.insert(call);
        }
      }
    });
  }

  launched.iter().any(|id| !ended.contains(id))
}

// The calls a record launched in the background, by the task each launch named, so that a notice finds its
// launch by its task: a resumed subagent's notice names the call that resumed it, and one of a subagent that
// stopped with work of its own may name no call, as Claude Code writes them.
#[derive(Default)]
struct CallsByTask(HashMap<String, String>);

impl CallsByTask {
  // Reads a call's answer, keeping the task the launch it announces names; whether it announces one.
  fn launched(&mut self, call: &str, answer: &str) -> bool {
    let Some(launch) = launch_in(answer) else {
      return false;
    };

    if let Some(task) = launch.task {
      self.0.insert(task.to_owned(), call.to_owned());
    }

    true
  }

  // The call a notice's body belongs to: the one that launched its task, else the one it names.
  fn named(&self, body: &str) -> Option<String> {
    static TASK: LazyLock<Regex> = LazyLock::new(|| tag("task-id"));

    tagged(body, &TASK)
      .and_then(|task| self.0.get(task.trim()).cloned())
      .or_else(|| tagged(body, call_tag()))
  }
}

// Whether a notice says its subagent stopped while background work of its own still runs, in the words Claude
// Code writes that notice with: the subagent notices again once that work is done.
fn waits_on_own_work(body: &str) -> bool {
  static WAITING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<summary>[^<]*is waiting on its own background work[^<]*</summary>")
      .expect("a fixed pattern")
  });

  WAITING.is_match(body)
}

/// Whether any work the record put in the background still goes, a subagent, a workflow or a shell: each one's
/// notice opens a send of the program's own once it ends, which a round read with notices joined owes, so the
/// round is not over while one goes (docs/agent-control.md, 「Words that arrive while a send is working」).
pub fn background_going(records: &[Value]) -> bool {
  branches_going(records) || !shells_left(records).is_empty()
}

/// A shell a record put in its program's background that no notice has ended yet: the task the program named
/// it, its command and when it was called, none where the record names no moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellLeft {
  pub task: String,
  pub command: String,
  pub description: Option<String>,
  pub at: Option<i64>,
}

/// The shells a record put in the background and no notice in it ended, read as a subagent's own record holds
/// them: a shell call answered at once with the task it now runs as, and a notice naming that task with the
/// status it ended on, or the program's own stop of that task, which may end it with no notice.
pub fn shells_left(records: &[Value]) -> Vec<ShellLeft> {
  static TASK: LazyLock<Regex> = LazyLock::new(|| tag("task-id"));
  let mut called: HashMap<String, (String, Option<String>, Option<i64>)> = HashMap::new();
  let mut launched: IndexMap<String, ShellLeft> = IndexMap::new();
  let mut ended: std::collections::HashSet<String> = std::collections::HashSet::new();

  for record in records {
    let at = text_of(record, "timestamp")
      .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
      .map(|stamp| stamp.timestamp_millis());

    for block in blocks_of(record) {
      if text_of(block, "type") == Some("tool_use")
        && text_of(block, "name") == Some("Bash")
        && let (Some(id), Some(command)) =
          (text_of(block, "id"), block.get("input").and_then(|input| text_of(input, "command")))
      {
        let described = block
          .get("input")
          .and_then(|input| text_of(input, "description"))
          .map(str::trim)
          .filter(|said| !said.is_empty())
          .map(str::to_owned);

        called.insert(id.to_owned(), (command.to_owned(), described, at));
      }

      if text_of(block, "type") == Some("tool_use")
        && matches!(text_of(block, "name"), Some("TaskStop" | "KillShell" | "KillBash"))
        && let Some(task) = block.get("input").and_then(|input| {
          text_of(input, "task_id")
            .or_else(|| text_of(input, "shell_id"))
            .or_else(|| text_of(input, "bash_id"))
        })
      {
        ended.insert(task.trim().to_owned());
      }

      if text_of(block, "type") == Some("tool_result")
        && let Some((command, description, at)) =
          text_of(block, "tool_use_id").and_then(|id| called.get(id))
        && let answer = result_text(block)
        && let Some(task) = launch_in(&answer).and_then(|launch| launch.task)
      {
        let task = task.to_owned();

        launched.insert(
          task.clone(),
          ShellLeft {
            task,
            command: command.clone(),
            description: description.clone(),
            at: *at,
          },
        );
      }
    }

    each_notification(record, &mut |body| {
      if let (Some(task), Some(_)) = (tagged(body, &TASK), tagged(body, status_tag())) {
        ended.insert(task.trim().to_owned());
      }
    });
  }

  launched.into_values().filter(|shell| !ended.contains(&shell.task)).collect()
}

fn result_text(block: &Value) -> String {
  match block.get("content") {
    Some(Value::String(text)) => text.clone(),
    Some(Value::Array(parts)) => parts.iter().map(|part| text_of(part, "text").unwrap_or("")).collect(),
    _ => String::new(),
  }
}

fn task_description(block: &Value) -> String {
  let input = block.get("input");
  let said = input.and_then(|input| text_of(input, "description")).filter(|said| !said.is_empty());
  let role = input.and_then(|input| text_of(input, "subagent_type"));

  said.or(role).or_else(|| text_of(block, "name")).unwrap_or("").to_owned()
}

// What a Claude Workflow was launched as: the script names itself in the block every one of them opens
// with, and a script that named itself some other way is reported by its call's own name.
fn workflow_name(block: &Value) -> String {
  static NAMED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"name:\s*['"`]([^'"`]+)['"`]"#).expect("a fixed pattern"));
  let input = block.get("input");
  let script = input.and_then(|input| text_of(input, "script"));

  match script {
    Some(script) => NAMED.captures(script).and_then(|found| found.get(1)).map_or_else(
      || input.and_then(|input| text_of(input, "name")).unwrap_or("").to_owned(),
      |name| name.as_str().to_owned(),
    ),
    None => input.and_then(|input| text_of(input, "name")).unwrap_or("").to_owned(),
  }
}

/// What a line of the record says about a child run: asked for, started, completed, failed or never
/// resolved, with the evidence that said so, and whether its id names a session of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildEvidence {
  pub id: String,
  pub state: &'static str,
  pub evidence: String,
}

/// Claude Code's own evidence of the child runs a send opens — a tool_use block, the structured result
/// beside a tool's return, the system lines a task writes. Plain tool text, an asynchronous launch's
/// acknowledgement included, is not evidence that a child finished: only a structured result or a task
/// notification says that. A task announces itself under a name of its own, and only the tool return
/// that launched it joins the two, so the pairing is kept for as long as the run lasts.
#[derive(Debug, Default)]
pub struct ChildReader {
  tasks: HashMap<String, String>,
}

impl ChildReader {
  pub fn read(&mut self, event: &Value, known: impl Fn(&str) -> bool) -> Vec<ChildEvidence> {
    let mut said = vec![];
    let evidence = |id: &str, state: &'static str, evidence: &str| ChildEvidence {
      id: id.to_owned(),
      state,
      evidence: evidence.to_owned(),
    };

    for block in blocks_of(event) {
      if text_of(block, "type") == Some("tool_use")
        && let Some(id) = text_of(block, "id")
        && matches!(text_of(block, "name"), Some("Agent" | "Task" | "Workflow"))
      {
        said.push(evidence(id, "requested", "claude.tool_use"));
      }

      let Some(called) =
        text_of(block, "tool_use_id").filter(|_| text_of(block, "type") == Some("tool_result"))
      else {
        continue;
      };

      if !known(called) {
        continue;
      }

      if is_true(block, "is_error") {
        said.push(evidence(called, "failed", "claude.tool_result.is_error"));
      }

      let result = event.get("toolUseResult");
      let status = result.and_then(|result| text_of(result, "status"));

      if result.and_then(|result| text_of(result, "agentId")).is_some() && status == Some("completed") {
        said.push(evidence(called, "completed", "claude.toolUseResult.completed"));
      } else if status == Some("async_launched") {
        said.push(evidence(called, "started", "claude.toolUseResult.async_launched"));

        let task =
          result.and_then(|result| text_of(result, "taskId").or_else(|| text_of(result, "agentId")));

        if let Some(task) = task {
          self.tasks.insert(task.to_owned(), called.to_owned());
        }
      }
    }

    if kind(event) != Some("system") {
      return said;
    }

    let task = text_of(event, "task_id");
    let Some(id) = text_of(event, "tool_use_id")
      .map(str::to_owned)
      .or_else(|| task.and_then(|task| self.tasks.get(task).cloned()))
      .filter(|id| !id.is_empty())
    else {
      return said;
    };

    if !known(&id) && !matches!(text_of(event, "task_type"), Some("local_agent" | "local_workflow")) {
      return said;
    }

    if let Some(task) = task {
      self.tasks.insert(task.to_owned(), id.clone());
    }

    if text_of(event, "subtype") == Some("task_started") {
      said.push(evidence(&id, "started", "claude.task_started"));
    }

    if text_of(event, "subtype") == Some("task_notification") {
      let status = event.get("status");
      let state = match status.and_then(Value::as_str) {
        Some("completed") => "completed",
        Some("failed") => "failed",
        _ => "unresolved",
      };
      let word = match status {
        Some(Value::String(word)) => word.clone(),
        None => "undefined".to_owned(),
        Some(other) => other.to_string(),
      };

      said.push(evidence(&id, state, &format!("claude.task_notification:{word}")));
    }

    said
  }
}
