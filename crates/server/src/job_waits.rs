//! What a job under way waits for, as one kind and its facts (docs/api.md, 「assignments and jobs」 and
//! 「item states」). The readings that tell a wait apart — the hold written on a job's row, the machine's turn,
//! the question a call was seen standing on — are gathered here into the one answer every read of a job and every
//! read of where an item stands gives, so a job's read, an item's place and the screen that shows them cannot say
//! different things about what one job stands on.
//!
//! The answer is never a sentence. A hold's `heldFor` stays what it always was, the line the job's log and its
//! orderer's notice carry, and the kind and the facts are written beside it by the reader that opened the hold,
//! each naming its own wait. Each kind's value stands under the key that names the thing it names, as an item's
//! wait parts do, and nothing beside it: a seat names the agent or the role behind it, a checkout names the
//! repository, a card names its service. The machine's turn is read of this server's own watches, so a wait held
//! of a place standing on a node, or of a mark no watch of this server names, is told as holding no facts rather
//! than as holding no wait.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use sea_orm::DatabaseConnection;
use serde_json::{Value, json};
use store::all;

use crate::door::place_run::Launch;
use crate::lines::place::Place;
use crate::watches::background_work::running_tasks;
use crate::watches::machine_turn;

/// Its round rests on background work its own program left running: a test run, a subagent, a workflow, a wait.
pub const BACKGROUND_WORK: &str = "background-work";
/// Its turn holds nothing open but shell commands, and the oldest of them has stood past the span this reading
/// waits out before it calls a command a wait (`policy/machine-turn.toml`).
pub const COMMAND: &str = "command";
/// Its own question still waits for an answer, or the owner's word holds its review.
pub const ANSWER: &str = "answer";
/// The line has not let its turn in at a seat yet.
pub const SEAT: &str = "seat";
/// No road of its walk answers, or the one it runs on answered that it cannot serve it now.
pub const ROAD: &str = "road";
/// The card its run was asked for has not been granted.
pub const CARD: &str = "card";
/// No supply is left for the run its person's login signs.
pub const SUPPLY: &str = "supply";
/// Its item's work order could not be read, so the plan its turn works is not in hand.
pub const WORK_ORDER: &str = "work-order";
/// A checkout of a repository the item lends has none to give yet.
pub const CHECKOUT: &str = "checkout";

/// Every kind the answer gives out, each named by the reader that opens the wait it stands for.
pub const KINDS: [&str; 9] =
  [BACKGROUND_WORK, COMMAND, ANSWER, SEAT, ROAD, CARD, SUPPLY, WORK_ORDER, CHECKOUT];

/// A hold one of the waiters puts on a job's row: which wait it is, the one thing that kind names where it names
/// one, and the sentence the job's log and its orderer's notice carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
  pub kind: &'static str,
  pub of: Option<String>,
  pub why: String,
}

impl Hold {
  /// A hold whose kind names nothing beside itself.
  pub fn bare(kind: &'static str, why: impl Into<String>) -> Self {
    Self {
      kind,
      of: None,
      why: why.into(),
    }
  }

  /// A hold naming the one thing its kind names.
  pub fn naming(kind: &'static str, of: impl Into<String>, why: impl Into<String>) -> Self {
    Self {
      kind,
      of: Some(of.into()),
      why: why.into(),
    }
  }
}

/// What a hold on a row says, read back off it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
  pub kind: String,
  pub of: Option<String>,
  pub since: Option<i64>,
}

/// One thing a job's turn or its round stands on, as the record of the program that made it says: what was run,
/// the words its program gave it for what it is, how far it has come and when it last wrote anything. The last
/// three are told where the run says them and null where it says nothing: a runner that prints no counts is no
/// run with nothing failing, and a command whose log this machine cannot see is no command that has written
/// nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wait {
  pub id: Option<String>,
  pub kind: String,
  pub description: Option<String>,
  pub command: Option<String>,
  pub since: i64,
  pub wrote_at: Option<i64>,
  pub passed: Option<i64>,
  pub failed: Option<i64>,
}

impl Wait {
  fn carried(&self) -> Value {
    json!({
      "id": self.id,
      "kind": self.kind,
      "description": self.description,
      "command": self.command,
      "since": self.since,
      "lastWroteAt": self.wrote_at,
      "passed": self.passed,
      "failed": self.failed,
    })
  }
}

/// What a job under way waits on: its kind, from when it has stood there, and the facts of that kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Waiting {
  pub kind: &'static str,
  pub since: Option<i64>,
  /// Whether its round rests on work its program left in its own background (`true`) or its turn holds the
  /// commands open itself (`false`). Told for the two kinds the machine's turn holds, and null for the rest.
  pub resting: Option<bool>,
  /// The agent, or the role where none was named, whose seat holds a `seat` wait.
  pub seat: Option<String>,
  /// The repository whose checkout holds a `checkout` wait.
  pub checkout: Option<String>,
  /// The card service a `card` wait waits on.
  pub service: Option<String>,
  /// The question an `answer` wait waits on.
  pub question: Option<i64>,
  /// Whether the job gave its checkout up while that question waits.
  pub parked: Option<bool>,
  /// What it stands on, item by item; empty where the kind names no items, or where none of them could be read.
  pub waits: Vec<Wait>,
}

impl Waiting {
  /// The answer as a read carries it: every key present, each null where the kind names nothing beside it, so a
  /// consumer reads one shape of every wait. Each wait sets its kind's value under the key that names it and
  /// under no other, as an item's wait parts do.
  pub fn carried(&self) -> Value {
    json!({
      "for": self.kind,
      "since": self.since,
      "resting": self.resting,
      "seat": self.seat,
      "checkout": self.checkout,
      "service": self.service,
      "question": self.question,
      "parked": self.parked,
      "waits": self.waits.iter().map(Wait::carried).collect::<Vec<_>>(),
    })
  }
}

/// What one reading holds of a job under way before its wait is judged: the row's own marks, and the run and the
/// agent whose place this server reads its background work in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Job {
  pub state: String,
  pub run: Option<String>,
  pub agent: Option<String>,
  pub held: Option<Held>,
  /// Whether the job gave its checkout up while the owner's question waits, and that question.
  pub parked: bool,
  pub question: Option<i64>,
}

/// Where the job `job` stands waiting, and on what; none where nothing holds it back. A job whose turn goes out on
/// the model, one under review with nothing owed it, and one whose commands are all younger than the span a
/// command must stand for before it is called a wait all answer none. Where more than one wait stands, the answer
/// is the one that holds its turn back most: a hold written before a turn goes out, then the answer a person
/// owes, then the machine's turn.
pub fn read(job: &Job, tasks: &[Launch]) -> Option<Waiting> {
  if let Some(held) = &job.held {
    return held_wait(held);
  }

  if let Some(answer) = answer_wait(job) {
    return Some(answer);
  }

  let run = job.run.as_deref().unwrap_or_default();

  match machine_turn::holding(run) {
    Some(machine_turn::HOLDING_WORK) => {
      let waits = rests(tasks, run);
      let since = waits.iter().map(|wait| wait.since).min();

      Some(Waiting {
        kind: BACKGROUND_WORK,
        since,
        resting: Some(true),
        waits,
        ..Waiting::default()
      })
    }
    Some(machine_turn::HOLDING_COMMAND) => command_wait(run),
    _ => None,
  }
}

/// Where the job `job` waits, reading the background tasks of its agent's own place as it goes. A read of one job
/// takes this; a page takes [`carry`], which reads each agent's record once.
pub fn read_of(data_root: &Path, job: &Job) -> Option<Waiting> {
  read(job, &launched(data_root, job.agent.as_deref()))
}

/// A hold's wait: its kind, from when it began, and the one thing it names under the key of its kind. A hold whose
/// kind the answer has no code for answers no wait, as an unknown place code says no state.
fn held_wait(held: &Held) -> Option<Waiting> {
  let kind = KINDS.into_iter().find(|kind| *kind == held.kind)?;
  let named = held.of.clone();
  let mut waiting = Waiting {
    kind,
    since: held.since,
    ..Waiting::default()
  };

  match kind {
    SEAT => waiting.seat = named,
    CHECKOUT => waiting.checkout = named,
    CARD => waiting.service = named,
    _ => {}
  }

  Some(waiting)
}

/// A wait on an answer: the question the owner's word is owed to, read off the row where a job under review gave
/// its checkout up for one, and off the call clock where a turn's own command is seen standing there. The clock
/// reads its questions of the job service, so a question the clock never reached is no answer this tells; the
/// moment it tells is where this server first read the call waiting there.
fn answer_wait(job: &Job) -> Option<Waiting> {
  if let Some(question) = job.question.filter(|_| job.parked) {
    return Some(Waiting {
      kind: ANSWER,
      question: Some(question),
      parked: Some(true),
      ..Waiting::default()
    });
  }

  if job.state != "running" {
    return None;
  }

  let answer = machine_turn::answer(job.run.as_deref().unwrap_or_default())?;

  Some(Waiting {
    kind: ANSWER,
    since: Some(answer.since),
    question: Some(answer.question),
    parked: Some(false),
    ..Waiting::default()
  })
}

/// What the run `run` rests on, out of the tasks its agent's place still runs: each one its own run named it by,
/// beside what the rest's own watch last read of its log. A task of another run, and a run the watch has read
/// nothing of, stand here with their own words and no counts.
fn rests(tasks: &[Launch], run: &str) -> Vec<Wait> {
  let facts = machine_turn::logs(run);

  tasks
    .iter()
    .filter(|task| task.run.as_deref() == Some(run))
    .map(|task| {
      let read = facts.get(&task.task);

      Wait {
        id: Some(task.task.clone()),
        kind: task.kind.clone(),
        description: Some(task.description.clone()).filter(|said| !said.trim().is_empty()),
        command: task.command.clone(),
        since: task.at,
        wrote_at: read.map(|log| log.wrote_at),
        passed: read.and_then(|log| log.passed),
        failed: read.and_then(|log| log.failed),
      }
    })
    .collect()
}

/// A turn standing in shell commands: the oldest of them is where the wait began, and one younger than the span
/// a command must stand for before it is called a wait is a step of the work going on and is told as no wait at
/// all. A mark this server cannot name the commands of answers no wait either, since its span cannot be counted.
fn command_wait(run: &str) -> Option<Waiting> {
  let turn = machine_turn::command_turn(run)?;
  let span = policy::machine_turn::MACHINE_TURN.command_wait_seconds as i64 * 1000;

  if crate::now_ms() - turn.since < span {
    return None;
  }

  let waits: Vec<Wait> = turn
    .commands
    .iter()
    .map(|command| Wait {
      kind: "shell".to_owned(),
      description: command.description.clone(),
      command: Some(command.command.clone()),
      since: command.at,
      ..Wait::default()
    })
    .collect();

  Some(Waiting {
    kind: COMMAND,
    since: Some(turn.since),
    resting: Some(false),
    waits,
    ..Waiting::default()
  })
}

/// The tasks the program of the agent `agent` still runs in its own background, oldest first. None where the job
/// names no agent, where its place stands on a node this machine does not run, or where it runs nothing in the
/// background.
pub fn launched(data_root: &Path, agent: Option<&str>) -> Vec<Launch> {
  let Some(agent) = agent.filter(|agent| !agent.is_empty()) else { return vec![] };
  let mut launched: Vec<Launch> = running_tasks(&Place::of(data_root, agent))
    .into_iter()
    .map(|task| task.launch)
    .collect();

  launched.sort_by_key(|task| task.at);
  launched
}

/// The marks of every job named, as the wait's reading wants them. A read that failed answers none, which leaves
/// every one of them saying nothing of its wait rather than standing as waiting on nothing.
pub async fn marks(db: &DatabaseConnection, ids: &[i64]) -> Option<BTreeMap<i64, Job>> {
  if ids.is_empty() {
    return Some(BTreeMap::new());
  }

  let asked = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");

  let rows = match all(
    db,
    r#"SELECT "id", "state", "run_name", "item_agent", "held_kind", "held_of", "wait_since",
              "review_parked", "review_question"
       FROM "jobs" WHERE "id" IN (SELECT jsonb_array_elements($1::jsonb)::bigint)"#,
    vec![format!("[{asked}]").into()],
  )
  .await
  {
    Ok(rows) => rows,
    Err(why) => {
      eprintln!("the waits of {} jobs were not read: {why}", ids.len());
      return None;
    }
  };

  Some(
    rows
      .iter()
      .filter_map(|row| {
        let kind: Option<String> = row.try_get("", "held_kind").ok().flatten();
        let held = kind.map(|kind| Held {
          kind,
          of: row.try_get("", "held_of").ok().flatten(),
          since: row.try_get("", "wait_since").ok().flatten(),
        });

        Some((
          row.try_get::<i64>("", "id").ok()?,
          Job {
            state: row.try_get("", "state").ok()?,
            run: row.try_get("", "run_name").ok().flatten(),
            agent: row.try_get("", "item_agent").ok().flatten(),
            held,
            parked: row.try_get("", "review_parked").ok().unwrap_or(false),
            question: row.try_get("", "review_question").ok().flatten(),
          },
        ))
      })
      .collect(),
  )
}

/// What each of `members` waits on, filled in as `jobWaiting` beside the `heldFor` sentence it has always
/// carried: null where the job waits on nothing, or where its row was not read at all. The marks come from
/// [`marks`], one query for the whole page, and each agent's background record is read once however many of its
/// jobs the page holds.
pub fn carry(data_root: &Path, marks: &BTreeMap<i64, Job>, members: &mut [Value]) {
  let tasks: BTreeMap<String, Vec<Launch>> = marks
    .values()
    .filter_map(|job| job.agent.clone())
    .collect::<BTreeSet<_>>()
    .into_iter()
    .map(|agent| {
      let tasks = launched(data_root, Some(&agent));

      (agent, tasks)
    })
    .collect();

  for member in members.iter_mut() {
    let id = member["id"].as_i64().unwrap_or_default();
    let waiting = marks.get(&id).map(|job| {
      let rests = job.agent.as_deref().and_then(|agent| tasks.get(agent)).map_or(&[][..], Vec::as_slice);

      read(job, rests)
    });

    member["jobWaiting"] = waiting.flatten().map(|waiting| waiting.carried()).unwrap_or(Value::Null);
  }
}
