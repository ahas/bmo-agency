//! Words offered to a run's working send from outside it (docs/agent-control.md, 「Words that arrive while a
//! send is working」): a session's push offers them under the run its send carries, the door takes them at its
//! next look at the working program while it listens for them, and the push is answered with what became of
//! them. Words offered to a send that holds them while it is prepared are answered delivered at once, and the
//! door puts them behind the send's prompt. The words a run took
//! are kept for any later run of the same send until its session lets the run go. The offers stand for as long
//! as the process does, under the run's name. Each word typed into the program is noted with where its record
//! stood, so what the program has queued and not read is told by place.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::{Notify, oneshot};
use tokio::time::Instant;

use super::record::{lines_since, word_queue};
use super::resident::AsideOutcome;

/// Words offered to a run, and where what became of them is answered.
pub struct Offered {
  pub words: String,
  /// The numbers of the room messages the words carry.
  pub answers: Vec<i64>,
  /// Whether the working program is to read the words at once.
  pub now: bool,
  /// When the offer was made.
  pub at: Instant,
  answer: oneshot::Sender<AsideOutcome>,
}

/// A word typed into the run's program: the room messages it carries, the program's record and how long that
/// stood before the keys went.
#[derive(Clone)]
struct Typed {
  id: u64,
  answers: Vec<i64>,
  record: PathBuf,
  from: u64,
}

/// A word's note, held while its keys go.
pub struct Typing(u64);

#[derive(Default)]
struct Run {
  listening: bool,
  holding: bool,
  // Whether the send's prompt has yet to go in, so what is offered goes in with it.
  gathering: bool,
  gathered: Vec<Gathered>,
  offered: VecDeque<Offered>,
  took: Vec<String>,
  typed: Vec<Typed>,
  arrived: Arc<Notify>,
}

#[derive(Default)]
struct Asides {
  runs: HashMap<String, Run>,
  words_typed: u64,
}

impl Run {
  fn refuse_offered(&mut self) {
    for offered in self.offered.drain(..) {
      let _ = offered.answer.send(AsideOutcome::Refused);
    }
  }
}

impl Asides {
  fn drop_idle(&mut self, name: &str) {
    if self
      .runs
      .get(name)
      .is_some_and(|run| !run.listening && !run.holding && run.took.is_empty())
    {
      self.runs.remove(name);
    }
  }
}

static ASIDES: LazyLock<Mutex<Asides>> = LazyLock::new(Mutex::default);

fn asides() -> MutexGuard<'static, Asides> {
  ASIDES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Words that came for a run before its prompt went in, and the room messages they carry.
pub struct Gathered {
  pub words: String,
  pub answers: Vec<i64>,
}

/// A run's send holding offers while it is prepared, before its door listens; what still stands as it lets go
/// with no door listening is answered refused.
pub struct Holding {
  run: String,
}

/// The send of a run starting to hold offers for its door.
pub fn hold(run: &str) -> Holding {
  let mut asides = asides();
  let held = asides.runs.entry(run.to_owned()).or_default();

  held.holding = true;
  held.gathering = true;

  Holding {
    run: run.to_owned(),
  }
}

impl Drop for Holding {
  fn drop(&mut self) {
    let mut asides = asides();
    let Some(run) = asides.runs.get_mut(&self.run) else { return };

    run.holding = false;
    run.gathering = false;
    run.gathered.clear();

    if !run.listening {
      run.refuse_offered();
      asides.drop_idle(&self.run);
    }
  }
}

/// A run's door listening for offers while its send works; every offer it did not take is answered refused
/// as it stops.
pub struct Listening {
  run: String,
  arrived: Arc<Notify>,
}

/// The door of a run starting to listen for offers.
pub fn listen(run: &str) -> Listening {
  let mut asides = asides();
  let held = asides.runs.entry(run.to_owned()).or_default();

  held.listening = true;
  // A run started again carries what it took in its prompt, so no word of the run before stands queued.
  held.typed.clear();

  Listening {
    run: run.to_owned(),
    arrived: held.arrived.clone(),
  }
}

/// Whether a door of the run listens for offers now. An offer made while none listens is kept where it belongs
/// and offered again to the next look that can take it, which the minute pass sees to.
pub fn listens(run: &str) -> bool {
  asides().runs.get(run).is_some_and(|held| held.listening)
}

impl Listening {
  /// The run this door listens for.
  pub fn run(&self) -> &str {
    &self.run
  }

  /// Every word that came for the run before its prompt went in, kept for a later run of the send; what is
  /// offered from now on is the door's to type.
  pub fn gather(&self) -> Vec<Gathered> {
    let mut asides = asides();
    let Some(run) = asides.runs.get_mut(&self.run) else { return Vec::new() };

    run.gathering = false;

    let gathered = std::mem::take(&mut run.gathered);

    run.took.extend(gathered.iter().map(|one| one.words.clone()));
    gathered
  }

  /// The offer standing first for the run, taken.
  pub fn take(&self) -> Option<Offered> {
    let mut asides = asides();
    let run = asides.runs.get_mut(&self.run)?;
    let offered = run.offered.pop_front();

    if !run.offered.is_empty() {
      self.arrived.notify_one();
    }

    offered
  }

  /// Waits out the time between two looks, cut short by an offer made since the last wait.
  pub async fn wait(&self, between: Duration) {
    let _ = tokio::time::timeout(between, self.arrived.notified()).await;
  }

  /// The offer standing first for the run answered without going in, where this look cannot put it in: what
  /// is not taken stays where it belongs — a job's word kept on the job, a room's batch back in its buffer —
  /// and is offered again to the next look that can take it, so whoever said it is answered now rather than at
  /// the send's end.
  pub fn answer_standing(&self, outcome: AsideOutcome) {
    if let Some(offered) = self.take() {
      self.said(offered, outcome);
    }
  }

  /// Notes a word about to be typed into the program whose record stands at `record`.
  pub fn typing(&self, answers: &[i64], record: &Path) -> Typing {
    let from = std::fs::metadata(record).map_or(0, |meta| meta.len());
    let mut asides = asides();

    asides.words_typed += 1;

    let id = asides.words_typed;

    if let Some(run) = asides.runs.get_mut(&self.run) {
      run.typed.push(Typed {
        id,
        answers: answers.to_vec(),
        record: record.to_owned(),
        from,
      });
    }

    Typing(id)
  }

  /// The note of a word let go where its keys did not put it in.
  pub fn typed(&self, typing: Typing, went_in: bool) {
    if !went_in && let Some(run) = asides().runs.get_mut(&self.run) {
      run.typed.retain(|word| word.id != typing.0);
    }
  }

  /// What became of an offer taken answered, and its words kept for a later run of the send where they went
  /// in.
  pub fn said(&self, offered: Offered, outcome: AsideOutcome) {
    if outcome == AsideOutcome::Delivered
      && let Some(run) = asides().runs.get_mut(&self.run)
    {
      run.took.push(offered.words);
    }

    let _ = offered.answer.send(outcome);
  }
}

impl Drop for Listening {
  fn drop(&mut self) {
    let mut asides = asides();
    let Some(run) = asides.runs.get_mut(&self.run) else { return };

    run.listening = false;
    run.refuse_offered();
    asides.drop_idle(&self.run);
  }
}

/// An offer standing for a run's door, until a look takes it, the door stops or the send lets go of it.
pub struct Offer {
  pub answer: oneshot::Receiver<AsideOutcome>,
}

/// Words offered to the run, where its door listens or its send holds them; none where neither does, so they
/// did not go in.
pub fn offer(run: &str, words: &str, answers: Vec<i64>, now: bool) -> Option<Offer> {
  let mut asides = asides();
  let held = asides.runs.get_mut(run).filter(|held| held.listening || held.holding)?;
  let (answer, answered) = oneshot::channel();

  if held.gathering {
    held.gathered.push(Gathered {
      words: words.to_owned(),
      answers,
    });
    let _ = answer.send(AsideOutcome::Delivered);

    return Some(Offer { answer: answered });
  }

  held.offered.push_back(Offered {
    words: words.to_owned(),
    answers,
    now,
    at: Instant::now(),
    answer,
  });
  held.arrived.notify_one();

  Some(Offer { answer: answered })
}

/// The room messages of the words typed into the run's program that still stand in its queue. A word's queue
/// line is the first one written between its own keys and the next word's; a word with none went straight in,
/// or has not been written down yet.
pub fn unread(run: &str) -> Vec<i64> {
  let typed = asides().runs.get(run).map(|run| run.typed.clone()).unwrap_or_default();
  // An earlier record than the last word's belongs to a program since started again.
  let Some(record) = typed.last().map(|word| word.record.clone()) else {
    return Vec::new();
  };
  let words: Vec<&Typed> = typed.iter().filter(|word| word.record == record).collect();
  let lines = lines_since(&record, words[0].from);
  let queue = word_queue(lines.iter().map(|(at, line)| (*at, line)));
  let mut unread = Vec::new();
  let mut kept = Vec::new();

  for (index, word) in words.iter().enumerate() {
    let next = words.get(index + 1).map(|next| next.from);
    let own = word.from..next.unwrap_or(u64::MAX);

    match queue.queued.iter().find(|at| own.contains(at)) {
      Some(at) if queue.standing.contains(at) => {
        unread.extend(&word.answers);
        kept.push(word.id);
      }
      None if next.is_none() => kept.push(word.id),
      _ => {}
    }
  }

  // What the program has read is let go, so the next reading starts later; a word typed meanwhile stays.
  let seen = typed.last().map_or(0, |word| word.id);

  if let Some(run) = asides().runs.get_mut(run) {
    run.typed.retain(|word| word.id > seen || kept.contains(&word.id));
  }

  unread
}

/// The prompt a later run of the same send goes in with: the send's own, and behind it every word the send
/// took so far.
pub fn carried(run: &str, prompt: &str) -> String {
  let took = asides().runs.get(run).map(|run| run.took.clone()).unwrap_or_default();

  std::iter::once(prompt.to_owned()).chain(took).collect::<Vec<_>>().join("\n\n")
}

/// What the run's send took let go, as its session lets the run go.
pub fn forget(run: &str) {
  let mut asides = asides();

  if asides.runs.get(run).is_some_and(|run| !run.listening && !run.holding) {
    asides.runs.remove(run);
  }
}
