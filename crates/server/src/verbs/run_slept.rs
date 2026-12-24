//! `bmo-agency run slept`: how long the jobs of a span of time waited inside their shell calls, read off the
//! session records their programs kept (docs/api.md, 「The command」). It only reads.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use clap::Parser;
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use policy::fill_marks;
use policy::verb_words::VERB_WORDS;
use serde::Serialize;
use serde_json::Value;

use super::{Answer, VerbError};
use crate::command_reading::waits::{PastCall, past_calls, waits_of};
use crate::control::claude_accounts::{accounts, named_machine_config_dir};
use crate::door::record::{each_line, ended_notices};

/// What `bmo-agency run slept` is asked.
#[derive(Parser, Debug)]
pub struct SleptArgs {
  /// The first moment whose calls are counted, as RFC 3339 with seconds.
  #[arg(long)]
  pub from: DateTime<Utc>,
  /// The moment the counting ends, as RFC 3339 with seconds.
  #[arg(long)]
  pub to: DateTime<Utc>,
  /// The same figures as structure.
  #[arg(long)]
  pub json: bool,
}

#[derive(Debug, Default, Serialize)]
struct Figure {
  calls: u64,
  seconds: f64,
}

impl Figure {
  fn add(&mut self, seconds: f64) {
    self.calls += 1;
    self.seconds += seconds;
  }
}

/// The figures of a span: a waiting call counts under one of the first three, a `bmo wait` before a loop and
/// a loop before a plain sleep.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Slept {
  plain_sleep: Figure,
  condition_loop: Figure,
  waiting_verb: Figure,
  background_timer: Figure,
  after_the_run_ended: Figure,
  foreground_bash: Figure,
}

// A background run a session started: when its call was made and when its notice said it ended.
struct Task {
  id: String,
  started_ms: i64,
  ended_ms: i64,
}

// The runs of a record that ended, each at the first moment a notice of it stands in the record.
fn ended_tasks(records: &[Value], calls: &[PastCall]) -> Vec<Task> {
  let called: HashMap<&str, i64> = calls.iter().map(|call| (call.id.as_str(), call.called_ms)).collect();
  let mut tasks: BTreeMap<String, Task> = BTreeMap::new();

  for record in records {
    let Some(at) = record
      .get("timestamp")
      .and_then(Value::as_str)
      .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
      .map(|at| at.timestamp_millis())
    else {
      continue;
    };

    for notice in ended_notices(record) {
      let Some(&started_ms) = notice.call.as_deref().and_then(|call| called.get(call)) else {
        continue;
      };
      let task = tasks.entry(notice.task.clone()).or_insert(Task {
        id: notice.task,
        started_ms,
        ended_ms: at,
      });

      task.ended_ms = task.ended_ms.min(at);
    }
  }

  tasks.into_values().collect()
}

// How long a waiting call went on after what it waited for had ended: the runs whose output it names, else
// every run going as it was made.
fn after_the_end(call: &PastCall, tasks: &[Task]) -> Option<f64> {
  let named: Vec<&Task> = tasks
    .iter()
    .filter(|task| call.command.contains(&format!("{}.output", task.id)))
    .collect();
  let waited_for = if named.is_empty() {
    tasks
      .iter()
      .filter(|task| task.started_ms < call.called_ms && task.ended_ms > call.called_ms)
      .collect()
  } else {
    named
  };
  let ended = waited_for.iter().map(|task| task.ended_ms).max()?;

  (ended < call.answered_ms).then(|| {
    let after = (call.answered_ms - ended.max(call.called_ms)) as f64 / 1000.0;

    after.min(call.waited().as_secs_f64())
  })
}

fn count(slept: &mut Slept, call: &PastCall, tasks: &[Task]) {
  let waits = waits_of(&call.command);

  if call.background {
    if waits.slept > 0.0 && waits.slept.is_finite() {
      slept.background_timer.add(waits.slept);
    }

    return;
  }

  slept.foreground_bash.add((call.answered_ms - call.called_ms).max(0) as f64 / 1000.0);

  let kind = if waits.verb > 0.0 {
    &mut slept.waiting_verb
  } else if waits.watched > 0.0 {
    &mut slept.condition_loop
  } else if waits.slept > 0.0 {
    &mut slept.plain_sleep
  } else {
    return;
  };

  kind.add(call.waited().as_secs_f64());

  if let Some(after) = after_the_end(call, tasks) {
    slept.after_the_run_ended.add(after);
  }
}

// The session records under a project folder written at or after `since`: each session's own and its
// subagents'.
fn record_files(folder: &Path, since: SystemTime) -> Vec<PathBuf> {
  let listed = |folder: &Path| -> Vec<PathBuf> {
    std::fs::read_dir(folder)
      .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
      .unwrap_or_default()
  };
  let mut files = listed(folder);
  let subagents: Vec<PathBuf> =
    files.iter().flat_map(|session| listed(&session.join("subagents"))).collect();

  files.extend(subagents);
  files.retain(|file| {
    file.extension().is_some_and(|extension| extension == "jsonl")
      && file.metadata().and_then(|found| found.modified()).is_ok_and(|written| written >= since)
  });
  files
}

// The project folders of the workbench checkouts under every configuration directory.
fn workbench_folders(data_root: &Path, config_dirs: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
  let mut folders = BTreeSet::new();

  for config in config_dirs {
    let workbench = ClaudeCode::project_folder(config, &data_root.join("workbench"));
    let (Some(projects), Some(name)) = (workbench.parent(), workbench.file_name()) else {
      continue;
    };
    let prefix = format!("{}-", name.to_string_lossy());
    let Ok(entries) = std::fs::read_dir(projects) else {
      continue;
    };

    folders.extend(
      entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        // A folder two configuration directories link to is read once.
        .filter_map(|entry| std::fs::canonicalize(entry.path()).ok()),
    );
  }

  folders
}

fn read(folders: &BTreeSet<PathBuf>, asked: &SleptArgs) -> Slept {
  let span = asked.from.timestamp_millis()..asked.to.timestamp_millis();
  let mut slept = Slept::default();
  // A resumed or forked session carries its earlier calls into a record of its own.
  let mut counted = BTreeSet::new();

  for file in folders.iter().flat_map(|folder| record_files(folder, asked.from.into())) {
    let mut records = vec![];

    each_line(&file, |_, record| records.push(record));

    let calls = past_calls(&records);
    let tasks = ended_tasks(&records, &calls);

    for call in &calls {
      if span.contains(&call.called_ms) && counted.insert(call.id.clone()) {
        count(&mut slept, call, &tasks);
      }
    }
  }

  slept
}

fn text(slept: &Slept) -> Vec<String> {
  let words = &VERB_WORDS.run_slept;

  [
    (&words.plain_sleep, &slept.plain_sleep),
    (&words.condition_loop, &slept.condition_loop),
    (&words.waiting_verb, &slept.waiting_verb),
    (&words.background_timer, &slept.background_timer),
    (&words.after_the_run_ended, &slept.after_the_run_ended),
    (&words.foreground_bash, &slept.foreground_bash),
  ]
  .map(|(name, figure)| {
    fill_marks(
      &words.figure,
      &[
        ("name", name),
        ("calls", &figure.calls.to_string()),
        ("seconds", &format!("{:.0}", figure.seconds)),
        ("hours", &format!("{:.1}", figure.seconds / 3600.0)),
      ],
    )
  })
  .to_vec()
}

pub async fn run_slept(data_root: &Path, asked: &SleptArgs) -> Result<Answer, VerbError> {
  let ground = super::ground(data_root).await?;
  let machine = Machine::of_process(data_root);
  let held = accounts(&ground.db).await.map_err(|why| VerbError::Refused(why.error))?;
  let mut config_dirs: BTreeSet<PathBuf> =
    held.iter().map(|account| account.records_dir(&machine)).collect();

  config_dirs.insert(named_machine_config_dir(&machine).map_err(VerbError::Refused)?);

  let slept = read(&workbench_folders(data_root, &config_dirs), asked);
  let lines = if asked.json {
    vec![serde_json::to_string_pretty(&slept).unwrap_or_default()]
  } else {
    text(&slept)
  };

  Ok(Answer { lines, code: 0 })
}
