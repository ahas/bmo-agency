//! What each run's send this process carries waits on, as its watches read it: its own background work, or the
//! shell commands it holds open. Kept in the process alone.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{LazyLock, Mutex, PoisonError};

use bmo_agency_client::{RunWait, RunWaitAnswer, RunWaitCommand, RunWaitCommands, RunWaitLog, RunWaitRest};
use serde_json::Value;

use crate::door::record::shells_left;
use crate::door::tool_clock::tool_uses;

/// The runs whose program has ended its send and rests while the round waits only for its own background work,
/// as each round's watch names them; and the runs whose send waits on shell commands alone, as the send's watch
/// reads its open calls. Kept in the process, since the watches that name them and this one stand in the same
/// server, and a restart picks every send up again with watches of its own.
///
/// Beside the two sets the same watches keep what each wait is made of, so a read of where an item stands says
/// what its job waits on and from when without reading a sentence: the commands a send holds open with their own
/// moments and words, the shells it has left running in the background, what the rest's watch last read of each background command's log, and the question a call
/// was seen waiting on. They stand on their own for a run the sets leave, and every one of them is let go when
/// its send ends.
static PARKED: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(|| Mutex::new(BTreeSet::new()));
static IN_COMMAND: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(|| Mutex::new(BTreeSet::new()));
static COMMANDS: LazyLock<Mutex<BTreeMap<String, CommandRun>>> =
  LazyLock::new(|| Mutex::new(BTreeMap::new()));

static LOGS: LazyLock<Mutex<BTreeMap<String, BTreeMap<String, LogFacts>>>> =
  LazyLock::new(|| Mutex::new(BTreeMap::new()));

static ANSWERS: LazyLock<Mutex<BTreeMap<String, Answer>>> = LazyLock::new(|| Mutex::new(BTreeMap::new()));

static RESTS: LazyLock<Mutex<BTreeMap<String, Vec<RestRun>>>> =
  LazyLock::new(|| Mutex::new(BTreeMap::new()));

static BACKGROUND: LazyLock<Mutex<BTreeMap<String, Vec<RestRun>>>> =
  LazyLock::new(|| Mutex::new(BTreeMap::new()));

static RESTING_SINCE: LazyLock<Mutex<BTreeMap<String, i64>>> =
  LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn note(set: &Mutex<BTreeSet<String>>, run: &str, standing: bool) {
  let mut runs = set.lock().unwrap_or_else(PoisonError::into_inner);

  if standing {
    runs.insert(run.to_owned());
  } else {
    runs.remove(run);
  }
}

/// Says whether the run `run` waits on its own background work alone, its program resting. The moment the rest
/// began is kept from the first call that says so, and it and the commands read for it go with the last that says
/// the run rests no more.
pub fn park(run: &str, parked: bool) {
  note(&PARKED, run, parked);

  let mut since = RESTING_SINCE.lock().unwrap_or_else(PoisonError::into_inner);

  if parked {
    since.entry(run.to_owned()).or_insert_with(crate::now_ms);
  } else {
    since.remove(run);
    RESTS.lock().unwrap_or_else(PoisonError::into_inner).remove(run);
  }
}

/// The moment the run `run`'s present rest began, as this process first read it resting; none where it does not
/// rest.
pub fn resting_since(run: &str) -> Option<i64> {
  RESTING_SINCE.lock().unwrap_or_else(PoisonError::into_inner).get(run).copied()
}

/// The runs waiting on their own background work alone, as they stand now.
pub fn parked() -> BTreeSet<String> {
  PARKED.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// One shell command a send holds open, as its record names it: what it runs, the words its program gave it for
/// what it is, and the moment its call was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
  pub command: String,
  pub description: Option<String>,
  pub at: i64,
}

/// What this process reads of the commands a run's send stands in: the moment the oldest of them was made, which
/// is where the wait they stand for began, and each command beside its own words. No entry where the run stands
/// in nothing, or where its record says no moment for any open call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandRun {
  pub since: i64,
  pub commands: Vec<Command>,
}

/// What the rest's own watch read of one background command's log: the moment it was last seen growing and what
/// the runner counted, where it prints counts. Its path is none of this: what a person reads of a run is how far
/// it has come and when it last wrote, not where on this machine its log stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LogFacts {
  pub wrote_at: i64,
  pub passed: Option<i64>,
  pub failed: Option<i64>,
}

/// One shell command left running in the background, as the send's record names it: the task its program runs it
/// under, its command line, the words its program gave it for what it is, and the moment it was moved into the
/// background.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestRun {
  pub task: String,
  pub command: String,
  pub description: Option<String>,
  pub at: i64,
}

/// The question a run's own send is waiting on, and the moment its call was first seen waiting there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
  pub question: i64,
  pub since: i64,
}

/// Reads the run `run`'s open calls off its send's `records` from `from`: the run stands in a shell command while
/// it has a call open and every one of them names a shell command, a subagent or any other tool it waits on
/// being work on the model. The same reading keeps what each command is and from when it has stood, which is what
/// a wait told of it is made of; a run standing in nothing keeps neither. Every shell the send has left running
/// in the background is kept beside them, whether or not the run stands in a command.
pub fn read_calls(run: &str, records: &[Value], from: usize) {
  let open = tool_uses(records, from);
  let commands: Vec<Command> = open
    .iter()
    .filter_map(|used| {
      let command = used.input.get("command").and_then(Value::as_str)?;

      Some(Command {
        command: command.to_owned(),
        description: used
          .input
          .get("description")
          .and_then(Value::as_str)
          .map(str::trim)
          .filter(|said| !said.is_empty())
          .map(str::to_owned),
        at: used.started_at?,
      })
    })
    .collect();
  let in_command =
    !open.is_empty() && open.iter().all(|used| used.input.get("command").and_then(Value::as_str).is_some());

  note(&IN_COMMAND, run, in_command);

  // A shell whose record names no moment keeps the one it was first read at.
  let before = background(run);

  note_background(
    run,
    shells_left(records.get(from..).unwrap_or_default())
      .into_iter()
      .map(|shell| {
        let at = shell
          .at
          .or_else(|| before.iter().find(|held| held.task == shell.task).map(|held| held.at))
          .unwrap_or_else(crate::now_ms);

        RestRun {
          task: shell.task,
          command: shell.command,
          description: shell.description,
          at,
        }
      })
      .collect(),
  );

  // A command kept of a run the reading leaves is no wait: a send standing in one command beside a subagent
  // works on the model, and only a send whose every open call is a shell command stands in a command.
  let send = match (in_command, commands.iter().map(|command| command.at).min()) {
    (true, Some(since)) => Some(CommandRun { since, commands }),
    _ => None,
  };

  note_run(run, send);
}

/// The run `run`'s send has left the shells `runs` going; an empty reading lets the run's entry go.
fn note_background(run: &str, runs: Vec<RestRun>) {
  let mut read = BACKGROUND.lock().unwrap_or_else(PoisonError::into_inner);

  if runs.is_empty() {
    read.remove(run);
  } else {
    read.insert(run.to_owned(), runs);
  }
}

/// The shells the run `run`'s send has left running in the background, as this process last read them, oldest
/// first.
pub fn background(run: &str) -> Vec<RestRun> {
  let mut runs = BACKGROUND
    .lock()
    .unwrap_or_else(PoisonError::into_inner)
    .get(run)
    .cloned()
    .unwrap_or_default();

  runs.sort_by_key(|shell| shell.at);
  runs
}

/// The run `run`'s send stands in the shell commands `send` reads, or in nothing where it reads none.
fn note_run(run: &str, send: Option<CommandRun>) {
  let mut standing = COMMANDS.lock().unwrap_or_else(PoisonError::into_inner);

  match send {
    Some(send) => standing.insert(run.to_owned(), send),
    None => standing.remove(run),
  };
}

/// The run `run`'s send stands in shell commands, as this process last read them; none where it does not, or
/// where its record has said no moment for the calls it holds open.
pub fn command_run(run: &str) -> Option<CommandRun> {
  COMMANDS.lock().unwrap_or_else(PoisonError::into_inner).get(run).cloned()
}

/// The rest's own watch read the commands the run `run` rests on as `logs`, each under the task its program named
/// it by: what it read stands in place of what it read before, and an empty reading lets the run's whole entry go.
pub fn note_logs(run: &str, logs: BTreeMap<String, LogFacts>) {
  let mut read = LOGS.lock().unwrap_or_else(PoisonError::into_inner);

  if logs.is_empty() {
    read.remove(run);
  } else {
    read.insert(run.to_owned(), logs);
  }
}

/// The rest's own watch read the shell commands the run `run` rests on as `runs`: what it read stands in place of
/// what it read before, and an empty reading lets the run's entry go.
pub fn note_rests(run: &str, runs: Vec<RestRun>) {
  let mut read = RESTS.lock().unwrap_or_else(PoisonError::into_inner);

  if runs.is_empty() {
    read.remove(run);
  } else {
    read.insert(run.to_owned(), runs);
  }
}

/// The shell commands the run `run` rests on, as the rest's own watch last read them off its record, oldest
/// first; none where it reads none, whatever else the round waits on.
pub fn rests(run: &str) -> Vec<RestRun> {
  let mut runs = RESTS
    .lock()
    .unwrap_or_else(PoisonError::into_inner)
    .get(run)
    .cloned()
    .unwrap_or_default();

  runs.sort_by_key(|rest| rest.at);
  runs
}

/// What the rest's own watch last read of the background commands the run `run` rests on, by their task; nothing
/// where it has read none, which is also the answer for a run resting on a place standing on a node.
pub fn logs(run: &str) -> BTreeMap<String, LogFacts> {
  LOGS
    .lock()
    .unwrap_or_else(PoisonError::into_inner)
    .get(run)
    .cloned()
    .unwrap_or_default()
}

/// The run `run`'s call was seen waiting on the answer to its own question `question`, first at `since`.
pub fn note_answer(run: &str, question: i64, since: i64) {
  let held = Answer { question, since };
  let mut waiting = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);

  match waiting.get(run) {
    // The same question seen again: its wait began at the first reading of it, not at this one.
    Some(kept) if kept.question == question => {}
    _ => {
      waiting.insert(run.to_owned(), held);
    }
  }
}

/// What the run `run`'s send was last seen waiting on an answer to: its question and from when.
pub fn answer(run: &str) -> Option<Answer> {
  ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).get(run).copied()
}

/// The runs whose send waits on shell commands alone, as they stand now.
pub fn in_command() -> BTreeSet<String> {
  IN_COMMAND.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The run `run`'s send has ended: it neither rests nor waits on anything until a send of it is read again.
pub fn released(run: &str) {
  park(run, false);
  note(&IN_COMMAND, run, false);
  note_run(run, None);
  note_logs(run, BTreeMap::new());
  note_background(run, vec![]);

  ANSWERS.lock().unwrap_or_else(PoisonError::into_inner).remove(run);
}

/// Which part of the rest holds a run, as the code a line telling it puts words to: its program resting on
/// its own background work, its send waiting on shell commands alone, or, marked with nothing of this process
/// naming it (a send taken up across a restart, or a mark left by one before it), standing resting simply.
pub const HOLDING_WORK: &str = "work";

pub const HOLDING_COMMAND: &str = "command";

pub const HOLDING_MARKED: &str = "marked";

/// Which part of this process's reading holds the run `run`, by its code; none where no part names it. A queue
/// reading a seat's own job asks this beside the job's stored mark, so a seat is told as resting only while a
/// watch of this server names the part that rests.
pub fn holding(run: &str) -> Option<&'static str> {
  let rests =
    |set: &Mutex<BTreeSet<String>>| set.lock().unwrap_or_else(PoisonError::into_inner).contains(run);

  if rests(&PARKED) {
    Some(HOLDING_WORK)
  } else if rests(&IN_COMMAND) {
    Some(HOLDING_COMMAND)
  } else {
    None
  }
}

fn told(shell: RestRun) -> RunWaitRest {
  RunWaitRest {
    task: shell.task,
    command: shell.command,
    description: shell.description,
    at: shell.at,
  }
}

/// Every run something here waits for, as its readers above ask it, told whole in one reading for a reader outside
/// the process.
pub fn snapshot() -> Vec<RunWait> {
  fn keys<V>(held: &Mutex<BTreeMap<String, V>>, into: &mut BTreeSet<String>) {
    into.extend(held.lock().unwrap_or_else(PoisonError::into_inner).keys().cloned());
  }

  let (parked, in_command) = (parked(), in_command());
  let mut runs: BTreeSet<String> = parked.union(&in_command).cloned().collect();

  keys(&COMMANDS, &mut runs);
  keys(&LOGS, &mut runs);
  keys(&ANSWERS, &mut runs);
  keys(&RESTS, &mut runs);
  keys(&BACKGROUND, &mut runs);
  keys(&RESTING_SINCE, &mut runs);

  runs
    .into_iter()
    .map(|run| RunWait {
      holding: holding(&run).map(str::to_owned),
      parked: parked.contains(&run),
      in_command: in_command.contains(&run),
      resting_since: resting_since(&run),
      answer: answer(&run).map(|held| RunWaitAnswer {
        question: held.question,
        since: held.since,
      }),
      logs: logs(&run)
        .into_iter()
        .map(|(task, log)| {
          let log = RunWaitLog {
            wrote_at: log.wrote_at,
            passed: log.passed,
            failed: log.failed,
          };

          (task, log)
        })
        .collect(),
      rests: rests(&run).into_iter().map(told).collect(),
      background: background(&run).into_iter().map(told).collect(),
      command_run: command_run(&run).map(|send| RunWaitCommands {
        since: send.since,
        commands: send
          .commands
          .into_iter()
          .map(|command| RunWaitCommand {
            command: command.command,
            description: command.description,
            at: command.at,
          })
          .collect(),
      }),
      run,
    })
    .collect()
}
