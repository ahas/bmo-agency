//! A pane opened and a send watched in it to its end.

use std::ops::ControlFlow;

use super::*;
use crate::door::cache_rewrite;
use crate::door::place_run::StatusAround;
use crate::door::stall::{self, StallClock};
use crate::door::tool_clock::{self, ToolClock};

mod answer;
mod calls;
mod closing;
mod round;
mod stopping;
mod submit;
mod watching;

// A program gone before it stands leaves no screen to read; the paths its command names that stand nowhere,
// its folder among them, are said with it, so such an ending names a missing file where one is its cause.
async fn gone_unready<W: Watch>(door: &mut Door<'_, W>, screen: String) -> Ending {
  let missing = missing_paths(&door.send.command, &door.send.cwd);
  let why = if missing.is_empty() {
    DOOR_WORDS.screens.vanished.clone()
  } else {
    fill_marks(&DOOR_WORDS.screens.vanished_missing, &[("paths", &missing.join(", "))])
  };
  let screen = door.kept_screen(&why, screen).await;

  Ending::Vanished {
    screen,
    unready: true,
  }
}

// The workspace made and the run laid out alone in its tab, so no shell is left standing beside it to keep
// the workspace up after the run; a workspace that ends up with nothing running in it, and a pane that
// cannot be named, are closed rather than left behind with nobody to close them.
pub(super) async fn open_pane(
  herdr: &Herdr,
  name: &str,
  label: &str,
  command: &[String],
  send: &ResidentRun,
) -> Result<String, Fault> {
  let made = herdr
    .call("workspace.create", json!({ "label": label, "cwd": send.cwd, "env": send.env }), None)
    .await?;
  let (Some(workspace), Some(tab)) = (
    made.pointer("/workspace/workspace_id").and_then(Value::as_str),
    made.pointer("/tab/tab_id").and_then(Value::as_str),
  ) else {
    return Err(Fault {
      code: "unreadable".to_owned(),
      message: "workspace.create named no workspace and tab".to_owned(),
    });
  };
  let root = json!({ "type": "pane", "command": command, "cwd": send.cwd, "env": send.env });
  let applied = herdr.call("layout.apply", json!({ "tab_id": tab, "root": root }), None).await;
  let pane = applied
    .as_ref()
    .ok()
    .and_then(|applied| applied.pointer("/layout/root/pane_id"))
    .and_then(Value::as_str)
    .map(str::to_owned);
  let Some(pane) = pane else {
    let _ = herdr.call("workspace.close", json!({ "workspace_id": workspace }), None).await;

    return Err(applied.err().unwrap_or_else(|| Fault {
      code: "unreadable".to_owned(),
      message: "layout.apply named no pane".to_owned(),
    }));
  };
  let named = herdr
    .call(
      "pane.report_metadata",
      json!({ "pane_id": pane, "source": METADATA_SOURCE, "tokens": { RUN_TOKEN: name } }),
      None,
    )
    .await;

  if let Err(fault) = named {
    let _ = herdr.call("pane.close", json!({ "pane_id": pane }), None).await;

    return Err(fault);
  }

  Ok(pane)
}

// How many compaction boundaries the record holds: the program's own marker that it folded its session.
fn compact_boundaries(records: &[serde_json::Value]) -> usize {
  records
    .iter()
    .filter(|event| {
      event.get("type").and_then(serde_json::Value::as_str) == Some("system")
        && event.get("subtype").and_then(serde_json::Value::as_str) == Some("compact_boundary")
    })
    .count()
}

// Whether the provider's standing program takes words put in while a send works into that send.
/// The paths a command names that stand nowhere: its working folder, and each word of it that is an absolute path or
/// carries one after its `=`, each once, in the order the command names them.
pub fn missing_paths(command: &[String], cwd: &str) -> Vec<String> {
  let mut missing: Vec<String> = Vec::new();
  let named = std::iter::once(cwd).chain(
    command
      .iter()
      .map(|word| word.split_once('=').map_or(word.as_str(), |(_, value)| value)),
  );

  for path in named {
    if path.starts_with('/') && !Path::new(path).exists() && !missing.iter().any(|one| one == path) {
      missing.push(path.to_owned());
    }
  }

  missing
}

pub fn takes_words_mid_send(provider: &str) -> bool {
  harness_providers::provider(provider)
    .and_then(|declared| declared.declared().resident.as_ref())
    .is_some_and(|resident| resident.words_mid_send)
}

/// The keys that have the provider's program read at once a word waiting in its queue; none where it declares
/// none.
pub fn send_now_keys(provider: &str) -> Vec<&'static str> {
  harness_providers::provider(provider)
    .and_then(|declared| declared.declared().resident.as_ref())
    .map(|resident| resident.send_now.iter().map(String::as_str).collect())
    .unwrap_or_default()
}

// The time between two looks at a working program, cut short by words offered to it.
pub(crate) async fn between_looks(listening: Option<&aside::Listening>, every: Duration) {
  match listening {
    Some(listening) => listening.wait(every).await,
    None => tokio::time::sleep(every).await,
  }
}

// The line a send's first answer leaves where its request wrote much of the session's cache again; whether
// that answer has come.
async fn tell_rewrite<W: Watch>(door: &mut Door<'_, W>, from: usize) -> bool {
  let send = door.send;
  let path = door.tail.path().to_path_buf();
  let Some(found) = cache_rewrite::judge(door.lines(), from, &path, &send.provider) else {
    return false;
  };

  if let Some(rewrite) = found {
    let line = rewrite.line(&send.session, &send.name);

    println!("agency: {line}");
    door.watch.note(&line).await;
  }

  true
}

// The send interrupted for the reason said: overran where the watch gave that reason, else stopped.
async fn stopped_over<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  said: &str,
  overran: bool,
  ending: &mut End,
) -> Ending {
  door.say(said).await;
  door.interrupt(pane, &door.send.interrupt).await;
  *ending = End::Cancelled;

  let shown = door.screen(pane).await;
  let screen = door.kept_screen(said, shown).await;

  if overran { Ending::Overran { screen } } else { Ending::Stopped { screen } }
}

// A send that stood still for its span, interrupted and ended as stalled.
async fn stalled_over<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  why: String,
  ending: &mut End,
) -> Ending {
  let said = format!("{}: {why}", door.send.name);

  door.say(&said).await;
  door.interrupt(pane, &door.send.interrupt).await;
  *ending = End::Cancelled;

  let shown = door.screen(pane).await;
  let screen = door.kept_screen(&said, shown).await;

  if door.notices == Notices::Apart {
    door.end_background().await;
  }

  Ending::Stalled { screen, why }
}

// Whether a send stands still past its span at this look, `working` where its program works, waits on its own
// background work, or could not be looked at.
fn stands_still(
  standstill: &mut Option<Standstill>,
  clock: &crate::door::stall::StallClock,
  tools: Option<&crate::door::tool_clock::Watch>,
  resting: Option<&RestClock>,
  records: &[Value],
  now: &Look,
) -> Option<String> {
  let working = matches!(now, Look::Silent(_)) || now.is("working") || background_going(records);
  let moved_at = tools
    .and_then(crate::door::tool_clock::Watch::moved_at)
    .max(resting.and_then(RestClock::moved_at));

  standstill.as_mut()?.ended(clock, moved_at, now_ms(), working)
}

// Whether a send has finished its answer: its prompt taken, an answer with a send's end after it, and nothing of
// its round still going or still to come. A prompt put behind the program's own work is asked about only once
// the record shows it taken.
fn answer_finished(
  records: &[Value],
  from: usize,
  answer_from: usize,
  behind: bool,
  notices: Notices,
) -> bool {
  (behind || prompted_since(records, from))
    && answer_written(records, answer_from)
    && read_round(records.get(from..).unwrap_or_default(), notices).state == RoundState::Ended
}

// The end of a send stopped once its answer was read from `at`: that answer with no price, or stopped where
// nothing was written there, its handoff then coming from the run log.
async fn answered_at_stop<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  records: &[Value],
  read: &SendRead,
  at: usize,
  ending: &mut End,
) -> Ending {
  let round = read_round(records.get(at..).unwrap_or_default(), door.notices);

  if round.text.is_empty() {
    return stopped_after_end(door, pane, ending).await;
  }

  let mut reply = read.reply(&door.send.session, read.spend.clone());

  reply.text = round.text;
  reply.answers = round.answers;
  door.close(ending.word()).await;

  Ending::Answered {
    reply: Box::new(reply),
    records: records.len(),
  }
}

// Whether a send whose closing line never came has its answer all the same: no call of it is open, nothing of
// it still goes, and its model's last line is words alone.
fn answer_in_hand(records: &[Value], from: usize) -> bool {
  let lines = records.get(from..).unwrap_or_default();
  let words =
    last_said(lines)
      .and_then(|line| line["message"]["content"].as_array())
      .is_some_and(|blocks| {
        blocks.iter().any(|block| block["type"] == "text")
          && blocks.iter().all(|block| block["type"] != "tool_use")
      });

  words && crate::door::tool_clock::tool_uses(records, from).is_empty() && !background_going(lines)
}

// Whether that answer's turn is closed too, as a send still watched at work needs it: words written before a
// call read the same until the call's line comes.
fn answer_closed(records: &[Value], from: usize) -> bool {
  answer_in_hand(records, from)
    && last_said(&records[from..]).is_some_and(|line| line["message"]["stop_reason"] == "end_turn")
}

fn last_said(lines: &[Value]) -> Option<&Value> {
  lines
    .iter()
    .rev()
    .find(|line| line["type"] == "assistant" && line["isSidechain"] != true)
}

// The record and the processes of its open calls read for the stall clock, in a wait that holds no call to the
// call clock.
fn read_progress<W: Watch>(
  door: &mut Door<'_, W>,
  tools: &mut Option<crate::door::tool_clock::Watch>,
  from: usize,
) {
  let program = door.program.as_ref().map(|program| program.pid);

  if let Some(watching) = tools.as_mut() {
    watching.subagent_records(door.tail.path(), now_ms());
    watching.read(door.lines(), from, program, now_ms());
  }
}

// The line a resident program's send is typed behind, none where the send has no lead.
fn typed_lead(send: &ResidentRun, prompted_at: i64) -> String {
  if send.lead.is_empty() {
    String::new()
  } else {
    format!("{} {}", run_header(&send.name, &send.title, prompted_at), send.lead)
  }
}

// What a step of the watching leaves its loop to do.
enum Turn {
  /// Look again.
  Again,
  /// The loop is done with, and the record is read on from here.
  Read,
  /// The send is over, as this says.
  Over(Result<Ending, String>),
}

const AGAIN: ControlFlow<Turn> = ControlFlow::Break(Turn::Again);
const READ: ControlFlow<Turn> = ControlFlow::Break(Turn::Read);

fn done<T>(ending: Ending) -> ControlFlow<Turn, T> {
  ControlFlow::Break(Turn::Over(Ok(ending)))
}

fn fail<T>(why: String) -> ControlFlow<Turn, T> {
  ControlFlow::Break(Turn::Over(Err(why)))
}

fn tried<T>(read: Result<T, String>) -> ControlFlow<Turn, T> {
  match read {
    Ok(value) => ControlFlow::Continue(value),
    Err(why) => fail(why),
  }
}

// One send as it is put in and watched to its end.
struct Working<'w, 'a, W: Watch> {
  door: &'w mut Door<'a, W>,
  send: &'a ResidentRun,
  pane: &'w str,
  // Where the pane was opened in the record.
  opened_from: usize,
  attempted: &'w mut bool,
  ending: &'w mut End,
  every: Duration,
  // The clock the caller keeps on the send: the run's own, else the bound its caller sets. A job's send
  // carries the bound that cuts it and releases its item; every other send's clock only asks.
  clock: Option<Duration>,
  stop_bound_ms: Option<i64>,
  in_process_grace_ms: i64,
  stall_clock: StallClock,
  // Followed through every wait of a send its caller ends for standing still.
  standstill: Option<Standstill>,
  tools: Option<tool_clock::Watch>,
  // The same numbers as the send's calls are held to, kept for the commands the round may come to rest on
  // after this send's own calls are all answered (docs/agent-control.md, 「A command the round rests on is
  // held to the same clock」).
  rest_clock: Option<ToolClock>,
  // Words offered to the run from outside it, taken while its send works, where its provider takes them.
  listening: Option<aside::Listening>,
  confirming: Spaced,
  // Where this send's own lines begin in the record, read again as the prompt goes in: a program
  // started again for this send writes lines of its own on the way up.
  from: usize,
  prompted_at: i64,
  typed: String,
  // One reset and one retry per send, never a loop.
  reset: bool,
  // Whether the prompt went in behind work the program was already at.
  behind: bool,
  worked: bool,
  // When the caller's overtime policy is asked next; none once it asks nothing.
  ask_at: Option<i64>,
  // A command of the program's own writes no answer and closes no send: its own words in the record are its
  // end, and one that writes none is over at rest, its record still between two looks.
  command: bool,
  rested_at: Option<usize>,
  answer_from: usize,
  // Where a prompt standing in the program's queue behind its own work was typed, until the record shows it
  // taken: nothing the program writes before then is this send's answer or its end. `own_from` is where the
  // send's own answer is read from.
  queued: Option<usize>,
  own_from: usize,
  // The moment since which a failed request's end is this send's, moved with the words owed after a
  // refusal.
  failed_from: i64,
  stop_asked: bool,
  stop_seen_at: Option<i64>,
  stop_cut: bool,
  in_process_cut: Option<tool_clock::InProcessCut>,
  // How many compaction boundaries of the record have been answered with words.
  compact_said: usize,
  silent_since: Option<i64>,
  // The answers typed to a plugin offer while the send is watched.
  offers: OwnAnswers,
  // Where the answer a stopped send hands back is read from: the record's length at the moment a stop's words
  // woke a resting program for a send of their own, never an answer written before them, or the send's own
  // beginning where it had finished its answer before a stop that cuts it.
  stop_from: Option<usize>,
  // Whether the send's first answer was judged for a cache rewrite, from where the pane opened: a program coming
  // up can answer a notice left to it before the prompt goes in.
  rewrite_judged: bool,
}

pub(super) async fn watch_run<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  opened_from: usize,
  attempted: &mut bool,
  ending: &mut End,
) -> Result<Ending, String> {
  let mut working = Working::before(door, pane, opened_from, attempted, ending).await;

  match working.run().await {
    ControlFlow::Break(Turn::Over(over)) => over,
    _ => working.answer().await,
  }
}

impl<'w, 'a, W: Watch> Working<'w, 'a, W> {
  async fn before(
    door: &'w mut Door<'a, W>,
    pane: &'w str,
    opened_from: usize,
    attempted: &'w mut bool,
    ending: &'w mut End,
  ) -> Self {
    let send = door.send;
    let timings = &send.timings;
    let clock = send.clock.or_else(|| door.watch.send_clock());
    let tool_policy = door.watch.tool_clock();
    let stop_bound_ms = tool_policy.as_ref().map(|clock| clock.stop_bound_ms);
    let in_process_grace_ms = tool_policy.as_ref().map_or(i64::MAX, |clock| clock.in_process_grace_ms);
    let stall_clock = door.watch.stall_clock();
    let standstill = door.watch.ends_stalled().then(Standstill::default);
    // The alike-call run the job's last send left, so a loop counted over one send is not begun again.
    let carried = door.watch.carried_calls().await;
    let rest_clock = tool_policy.clone();
    let tools = tool_policy.map(|clock| {
      tool_clock::Watch::stalling(clock, stall::Progress::carried(stall_clock.clone(), carried))
    });
    let listening = takes_words_mid_send(&send.provider).then(|| aside::listen(&send.name));

    door.save().await;

    Self {
      send,
      pane,
      opened_from,
      attempted,
      ending,
      every: timings.poll,
      clock,
      stop_bound_ms,
      in_process_grace_ms,
      stall_clock,
      standstill,
      tools,
      rest_clock,
      listening,
      confirming: Spaced::new(timings.settle),
      from: opened_from,
      prompted_at: 0,
      typed: send.prompt.clone(),
      reset: false,
      behind: false,
      worked: false,
      ask_at: None,
      command: send.prompt.starts_with('/'),
      rested_at: None,
      answer_from: opened_from,
      queued: None,
      own_from: opened_from,
      failed_from: 0,
      stop_asked: false,
      stop_seen_at: None,
      stop_cut: false,
      in_process_cut: None,
      compact_said: 0,
      silent_since: None,
      offers: OwnAnswers::new(timings.redraw),
      stop_from: None,
      rewrite_judged: false,
      door,
    }
  }

  // The send put in, watched to its end, its closing line waited for and its round's background work with it.
  async fn run(&mut self) -> ControlFlow<Turn> {
    let taken = self.submit().await?;

    self.begin_watching(taken).await;
    self.watch_to_end().await?;
    self.await_record_end().await?;
    self.await_round().await
  }

  // Why the send stands still past its span at this look, over the lines it has written since it went in.
  fn standing_still(&mut self, resting: Option<&RestClock>, now: &Look) -> Option<String> {
    let records = self.door.lines().get(self.from..).unwrap_or_default();

    stands_still(&mut self.standstill, &self.stall_clock, self.tools.as_ref(), resting, records, now)
  }

  // A word standing for the run put into the program, or why the send was cancelled.
  async fn take_word(&mut self) -> ControlFlow<Turn, bool> {
    tried(self.door.take_word(self.pane, self.from, self.listening.as_ref()).await)
  }

  // Whoever offered a word is told now why it cannot go in.
  fn answer_standing(&self, blocked: bool) {
    if let Some(listening) = &self.listening {
      listening.answer_standing(standing_outcome(blocked));
    }
  }

  async fn stopped_screen(&mut self) -> String {
    let shown = self.door.screen(self.pane).await;

    self.door.kept_screen(&DOOR_WORDS.screens.stopped, shown).await
  }
}
