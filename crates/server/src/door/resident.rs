//! One send put into an agent's standing Claude Code program and read back out of its record
//! (docs/agent-control.md, 「The order for putting in one send and waiting for it to end」). A run that is
//! nobody's standing session takes its send the same way in a pane of its own, opened for the send and
//! closed with it: nothing of it outlives the send, so nothing is waited out, stood again or interrupted,
//! and what it cost is read off the account line its program writes as it ends.
//!
//! The order is the measured one and every step of it is there for a reason. The program is stood
//! first, because a run told its work on the command line cannot be told a second thing; it is waited
//! for until it is ready, because a prompt pushed at an agent that is not ready is refused; the prompt
//! goes in without a wait attached, because a wait would hold the call for the whole of the send; and
//! the send is over when the agent has been seen working and has stopped, because the idle it starts
//! in looks exactly like the idle it ends in. What replaces a print-mode stream is the record the
//! program writes for itself, named on the way in, and the status line's readings either side of the
//! send; nothing is scraped off the screen, and a screen is kept only as evidence.

mod door;
mod ending;
mod resting;
mod watch;
mod working;

use door::*;
pub use ending::*;
use resting::*;
pub use watch::*;
pub use working::*;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{FixedOffset, TimeZone};
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use herdr::{AGENT_BLOCKED, Fault, Herdr, RUN_TOKEN, TOO_LARGE};
use policy::door_words::DOOR_WORDS;
use policy::fill_marks;
use policy::resident_run::RESIDENT_RUN;
use policy::tool_clock::TOOL_CLOCK;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::aside;
use super::background_keep;
use super::confirm::{Asking, Confirmation, Questions};
use super::execution::{Children, Identity, Row, cancelled, publish_envelope};
use super::guard::{send_refusal, socket_refusal};
use super::liveness::{
  Judge, Liveness, Lost, Peer, Phase, Program, Signals, own_peer, program_of_session, signals_of,
  standing_peer,
};
use super::local_take::LocalTake;
use super::looks::{
  GoneConfirm, InputBox, Look, api_key_keys, folder_trust_keys, input_box, is_blocked, pane_listed, paste,
  pastes, plugin_offer_keys, prompt, prompt_with_lead, resume_keys, screen_of, send_keys, status_of,
  typing_refusal,
};
use super::node_take::{NodeTake, Take, Unheard};
use super::place_run::{
  HookRecord, ProgramLogin, begin_run, end_run, foreground_rests, hand_run, hooks_file, last_stop_tasks,
  latest_failure, note_pushed, program_drawn, push_run, read_hooks, read_run, run_variables,
  status_after_send, status_file,
};
use super::record::{
  COST_STATE, ChildReader, ModelSpend, Notices, Owed, Reply, ReplyWindow, RoundState, SendRead, Tail,
  answer_written, answered_since, at_round_end, background_going, command_closing_since, command_words,
  compacted_since, duration_ends, ended_on_error, last_activity, last_answered_ms, prompted_since,
  read_round, read_send, rests_on_error, send_closed_since, send_coming, send_ended_since, send_error,
  sends_owed, shells_left, status_figures, taken_in, word_written_down, words_handed_over,
};
use super::stall::Standstill;
use super::stand::{Interrupt, end_program, interrupt_program, person_send_done, stand_resident};
use super::tool_clock::{RestCall, RestClock, tool_uses};
use super::word_timing::{self, WordTiming};
use crate::control::claude_accounts;
use crate::door::talk_times::TalkTimes;
use crate::job_run::claude::failure::{Failure, of_errored};
use crate::lines::claude::ACCOUNT_VARIABLE;
use crate::lines::place::{Place, resident_of, servers_fingerprint};
use crate::now_ms;
use crate::person_nodes::wait_bound_of;
use crate::places::Ground;
use crate::places::home::{Home, METADATA_SOURCE, short_title};
use crate::places::trust::{Trust, approve_key, config_file, mark_onboarded, trust_folder};
use crate::supervisor_run::own_rooms::talk_place_room;
use crate::usage_windows::{TokenReadings, account_on_token};
use crate::verbs::talk_guard;
use crate::watches::links;
use crate::worker_session::fold::FOLD_WORD;
use crate::worker_session::warmth;

/// What the typed lead says about the words pasted after it, where the caller says nothing else: a
/// job's and an upkeep send's are the owner's own words.
pub fn pasted_lead() -> String {
  RESIDENT_RUN.pasted_lead.clone()
}

// The work key a pushed word's guard names: the job worker's.
const JOB_WORK_KEY: &str = "job-worker";

/// The paces a send keeps, as the shared policy declares them; a test shortens them. None of them ends
/// the send or a wait in it: each says when to look again.
#[derive(Clone, Debug)]
pub struct Timings {
  /// How often the agent is asked what it is doing.
  pub poll: Duration,
  /// The least time between two looks that together take a send as over or lost; none where every look counts.
  pub settle: Duration,
  /// How long a question just answered may still stand on the screen before it is answered again.
  pub redraw: Duration,
  /// How long after the words went in, and between presses after that, `enter` is pressed again while
  /// the prompt is not seen submitted.
  pub submit: Duration,
  pub gone: GoneConfirm,
}

impl Default for Timings {
  fn default() -> Self {
    let declared = &*RESIDENT_RUN;

    Self {
      poll: Duration::from_millis(declared.poll_ms),
      settle: Duration::ZERO,
      redraw: Duration::from_millis(declared.redraw_ms),
      submit: Duration::from_millis(declared.submit_ms),
      gone: GoneConfirm::default(),
    }
  }
}

impl Timings {
  /// A live talk's paces: the program is looked at as often as a word in it, and an end is still taken from
  /// looks as far apart as any other send's.
  pub fn live_talk() -> Self {
    let base = Self::default();

    Self {
      poll: Duration::from_millis(RESIDENT_RUN.word_look_ms),
      settle: base.poll,
      ..base
    }
  }
}

/// Where a send is put: the program standing in an agent's place, which outlives the send, or a pane of
/// the run's own, opened for the send in a workspace of its own on the herdr given and closed with it, for
/// a run that is nobody's standing session (docs/agent-control.md, 「One standing pane per agent」).
#[derive(Clone, Debug)]
pub enum Seat {
  Standing(Home),
  /// The herdr the pane is opened on, and the place of the run's own its program's calls write into, where
  /// it has one (docs/agent-control.md, 「What a resident send reads」).
  Own(Herdr, Option<OwnPlace>),
}

/// The place of a send in a pane of its own.
#[derive(Clone, Debug)]
pub struct OwnPlace {
  pub path: PathBuf,
  /// Whether the program's hooks write there, where its line holds the send's end, beside its status line: the
  /// door reads the failure a send ended on from such a place, as it does from a standing program's.
  pub hooks: bool,
}

impl Seat {
  /// The herdr the send's pane is on.
  pub fn herdr(&self) -> &Herdr {
    match self {
      Self::Standing(home) => &home.herdr,
      Self::Own(herdr, _) => herdr,
    }
  }
}

/// What a word put into a working send is, as the typed lead it goes in behind says it (docs/agent-control.md,
/// 「Words put into a working send are kept in the record」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Put {
  /// A notice of agency's own, which asks for no work of its own.
  Notice,
  /// Words that add to the work under way.
  Joined,
}

impl Put {
  /// The lead the word goes in behind: none for a chat's, whose words are lines of the chat page's own.
  pub fn lead(self, on_chat: bool) -> &'static str {
    match self {
      _ if on_chat => "",
      Self::Notice => &RESIDENT_RUN.notice_lead,
      Self::Joined => &RESIDENT_RUN.joined_lead,
    }
  }
}

/// One send as its caller names it.
#[derive(Clone, Debug)]
pub struct ResidentRun {
  /// The run's name, which its place names it by and its execution row is a child of.
  pub name: String,
  /// What the send is, for a person watching herdr.
  pub title: String,
  /// Where the send is put.
  pub seat: Seat,
  pub cwd: String,
  /// The command the program is stood on where it must be started for this send.
  pub command: Vec<String>,
  pub env: BTreeMap<String, String>,
  pub prompt: String,
  /// The session the command opens or resumes, whose record the send is read out of.
  pub session: String,
  pub identity: Identity,
  /// The line the send runs on, whose session token the program is handed.
  pub line: String,
  /// The provider the send goes out on, for its execution row.
  pub provider: String,
  /// What is typed before the words pasted after it: a job's and an upkeep send's vouch for the words,
  /// and a room's round names nothing, since its words are pasted behind the head line alone.
  pub lead: String,
  /// Whether the run trusts the directory it works in, which a caller says of its place.
  pub trusts_folder: bool,
  /// Whether what the send starts in a standing program is the run's, taken down at its end
  /// (docs/run-groups.md, 「A run in a standing program」), which its caller says: a worker's and a co-work
  /// branch checkout's sends are, a supervisor's own are not. A pane of the send's own ends whatever the
  /// run started either way.
  pub ends_what_it_starts: bool,
  /// How long the send goes before its caller's overtime policy is asked about it; none for a send
  /// whose caller asks nothing. The clock ends nothing by itself.
  pub clock: Option<Duration>,
  /// How the program's working send is cut short.
  pub interrupt: Interrupt,
  pub timings: Timings,
}

/// The first line of a prompt put into a resident program: which run it is, what it is and when it
/// went in, on the deployment's clock (UTC+9).
pub fn run_header(name: &str, title: &str, at: i64) -> String {
  let seoul = FixedOffset::east_opt(9 * 3600).expect("a fixed offset");
  let clock = seoul
    .timestamp_millis_opt(at)
    .single()
    .map_or_else(String::new, |at| at.format("%H:%M").to_string());

  format!("[{name} · {title} · {clock}]")
}

/// A moment as the line grammar shows it: month-day and hour-minute on the deployment's clock (UTC+9).
pub fn line_time(at: i64) -> String {
  let seoul = FixedOffset::east_opt(9 * 3600).expect("a fixed offset");

  seoul
    .timestamp_millis_opt(at)
    .single()
    .map_or_else(String::new, |at| at.format("%m-%d %H:%M").to_string())
}

/// Words put into a chat's working send as the one line the chat page reads, which goes in at `at`: words that
/// stand on several lines are joined into one.
pub fn chat_line(words: &str, at: i64) -> String {
  let one = words
    .lines()
    .map(str::trim)
    .filter(|line| !line.is_empty())
    .collect::<Vec<_>>()
    .join(" ");

  fill_marks(&DOOR_WORDS.chat.line, &[("time", &line_time(at)), ("words", &one)])
}

impl ResidentRun {
  /// Whether the send is the chat line's, whose words the door puts in as lines of the chat page's grammar.
  pub fn on_chat(&self) -> bool {
    self.line == crate::lines::chat::LINE
  }

  /// The words the door puts into this working send: the job's own where the send is no chat's, else the chat's
  /// one line, `chat` standing for the words of the chat's keys.
  pub fn spoken(&self, job: &str, chat: &str) -> String {
    if self.on_chat() { chat_line(chat, now_ms()) } else { job.to_owned() }
  }

  /// Words already worded for this send, in the chat's line where the send is a chat's.
  pub fn wrapped(&self, words: &str) -> String {
    if self.on_chat() { chat_line(words, now_ms()) } else { words.to_owned() }
  }
}

/// The login a program runs under, as its environment names it: the configuration home it reads its
/// login from, and a fingerprint of a token it was handed instead — a digest cut short, from which no
/// token can be made back. A call a program on a node made through its home bridge names the node's login:
/// the configuration home the bridge carried, read as this machine's, and the node the bridge named, whose
/// login alone that names (agency's `docs/usage-windows.md`, 「Where readings come from」).
pub fn program_login(machine_config_dir: &Path, env: &BTreeMap<String, String>) -> ProgramLogin {
  let named = |name: &str| env.get(name).filter(|value| !value.is_empty()).cloned();
  let bridged = named(node_link::bridge::NODE_CONFIG_DIR);
  let node = bridged.as_ref().and_then(|_| named("BMO_NODE"));

  ProgramLogin {
    config_dir: bridged
      .or_else(|| named("CLAUDE_CONFIG_DIR"))
      .unwrap_or_else(|| machine_config_dir.to_string_lossy().into_owned()),
    token: env
      .get("CLAUDE_CODE_OAUTH_TOKEN")
      .filter(|token| !token.trim().is_empty())
      .map(|token| fingerprint(token)),
    node,
    account: named(ACCOUNT_VARIABLE),
  }
}

// The API key a run's environment hands its program, where it hands one: the key of an api-key account, which
// agency put there for the program to use.
fn handed_key(env: &BTreeMap<String, String>) -> Option<&str> {
  env.get("ANTHROPIC_API_KEY").map(|key| key.trim()).filter(|key| !key.is_empty())
}

fn fingerprint(token: &str) -> String {
  format!("{:x}", Sha256::digest(token.trim().as_bytes()))[..16].to_owned()
}

/// The registered account a program's login belongs to: a token account by its token alone, a directory
/// or endpoint account by the configuration home of its own it holds, and where it was handed a token
/// beside it — a program on a work node — only where that token is the account's token for the nodes,
/// kept under the data root named, which an endpoint account has none of. A login a node's bridge named
/// belongs to an account of that node alone. Where several accounts hold the home, the account the login names
/// by its id is the one, and a login naming none belongs to none of them.
pub fn account_of_login(
  accounts: &[claude_accounts::Account],
  login: &ProgramLogin,
  data_root: &Path,
) -> Option<String> {
  let held = |path: &Path| std::fs::read_to_string(path).ok().map(|held| fingerprint(&held));

  if let Some(token) = &login.token
    && let Some(account) = accounts.iter().find(|account| {
      account.credential.token_file().is_some_and(|file| held(file).as_ref() == Some(token))
    })
  {
    return Some(account.id.clone());
  }

  let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
  let home = absolute(Path::new(&login.config_dir));

  // A home a node's bridge carried is the node's word, so it names that node's login or none: it never reaches a
  // login of this machine's or of another node.
  let mut matches = accounts.iter().filter(|account| {
    account.credential.own_home().is_some_and(|own| absolute(own) == home)
      && login.node.as_ref().is_none_or(|node| account.node.as_ref() == Some(node))
      && login.token.as_ref().is_none_or(|token| {
        account
          .node_token_file(data_root)
          .is_some_and(|file| held(&file).as_ref() == Some(token))
      })
  });
  let found = match &login.account {
    Some(named) => matches.find(|account| &account.id == named),
    None => matches.next().filter(|_| matches.next().is_none()),
  };

  found.map(|account| account.id.clone())
}

// Whether a prompt put in was seen submitted.
enum Submit {
  Working,
  Seen,
  Unsent,
}

// Whether the place is one a room's live talk stands in, its first words' among them.
fn holds_talk(place: &Place) -> bool {
  place
    .path
    .file_name()
    .and_then(|name| name.to_str())
    .and_then(talk_place_room)
    .is_some()
}

/// One send, start to finish, in the agent's standing program or in a pane of its own opened for it. An
/// error is a send that never got under way or was thrown out of — cancelled before it went in, refused by
/// the guard, a pane herdr would not take — and its row says so.
pub async fn put<W: Watch>(ground: &Ground, send: &ResidentRun, watch: &mut W) -> Result<Ending, String> {
  let received_at = now_ms();
  let herdr = send.seat.herdr();
  let machine = ground.machine();

  if let Some(why) = socket_refusal(herdr.socket(), &machine) {
    return Err(why);
  }

  let mut door = open_door(ground, send, watch, &machine).await?;
  let from = door.observed;

  bound_take(&mut door, received_at);

  // Begun before the window opens, so a reading of this send is none counted already.
  let mut readings = door
    .reading_place()
    .map(|place| TokenReadings::new(place.to_path_buf(), Some(send.session.clone()), now_ms()));
  let pane = open_window(&mut door).await?;

  door.row.set("paneId", json!(pane));
  door.liveness.pane(&pane);
  door.liveness.write(&ground.db).await;
  name_standing_row(&mut door, from);

  let mut attempted = false;
  let mut ending = End::Exited;
  // Held on the heap: the wait is the deepest future of a send.
  let watching = Box::pin(watch_run(&mut door, &pane, from, &mut attempted, &mut ending));
  let watched = match readings.as_mut() {
    Some(readings) => readings.look_beside(ground, watching).await,
    None => watching.await,
  };

  // The last look comes before the pane is closed and a place of the send's own is deleted.
  if let Some(readings) = readings.as_mut() {
    await_limit_reading(&mut door, &watched, received_at, from).await;
    readings.look(ground).await;
  }

  // The asks opened on the send's calls close with it, and so does a wait it told.
  door.watch.call_ended(None).await;
  door.take_settled().await;

  if watched.is_err() {
    ending = End::Cancelled;
  }

  close_liveness(&mut door, &watched).await;

  match &send.seat {
    Seat::Standing(home) => end_standing(&mut door, home, &pane, attempted, ending).await,
    Seat::Own(..) => end_own(&mut door, &pane, attempted, ending).await,
  }

  watched
}

// The send's row and liveness kept, and the state the watch reads it through.
async fn open_door<'a, W: Watch>(
  ground: &'a Ground,
  send: &'a ResidentRun,
  watch: &'a mut W,
  machine: &Machine,
) -> Result<Door<'a, W>, String> {
  let (record, trust_config) = record_and_trust(send, machine);
  let mut tail = Tail::at_end(&record);
  let from = tail.count();
  // A send of a standing program is for the agent whose program it is, where the caller names none.
  let identity = Identity {
    agent: send.identity.agent.clone().or_else(|| match &send.seat {
      Seat::Standing(home) => Some(home.agent.clone()),
      Seat::Own(..) => None,
    }),
    ..send.identity.clone()
  };
  let row = Row::begin(
    &ground.db,
    &send.provider,
    &send.line,
    &send.name,
    Some(&send.session),
    &send.command,
    &identity,
  )
  .await
  .map_err(|why| why.detail)?;

  publish_envelope(&ground.roots.data, row.id(), None);
  watch.opened(row.id()).await;

  let standing = match &send.seat {
    Seat::Standing(home) => Some((Place::of(&ground.roots.data, &home.agent), home)),
    Seat::Own(..) => None,
  };
  let place = standing.as_ref().map(|(place, _)| place);
  let liveness = keep_liveness(ground, send, place, row.id(), &record).await;

  Ok(Door {
    ground,
    send,
    record,
    watch,
    herdr: send.seat.herdr(),
    standing,
    tail,
    row,
    children: Children::default(),
    reader: ChildReader::default(),
    observed: from,
    fed: None,
    questions: Questions::new(send.timings.redraw),
    trust_config,
    liveness,
    program: None,
    judge: Judge::default(),
    node_take: None,
    node_gap: None,
    local_take: None,
    notices: Notices::of_line(&send.line),
    began: 0,
    sent_from: None,
    timed: vec![],
    talk: None,
  })
}

// The session's record and the file the program's folder trust is written in.
fn record_and_trust(send: &ResidentRun, machine: &Machine) -> (PathBuf, PathBuf) {
  let machine_config = ClaudeCode::machine_config_dir(machine);
  let records_dir = send
    .env
    .get("CLAUDE_CONFIG_DIR")
    .filter(|dir| !dir.is_empty())
    .map_or_else(|| machine_config.clone(), PathBuf::from);
  let record = ClaudeCode::records_under(&records_dir, Path::new(&send.cwd), &send.session).swap_remove(0);
  let trust_config = config_file(
    &send
      .env
      .get("CLAUDE_CONFIG_DIR")
      .filter(|dir| !dir.is_empty())
      .map_or_else(|| machine.home().to_path_buf(), PathBuf::from),
  );

  (record, trust_config)
}

async fn keep_liveness(
  ground: &Ground,
  send: &ResidentRun,
  standing: Option<&Place>,
  id: &str,
  record: &Path,
) -> Liveness {
  // The send's liveness row names every record its wait reads: the session's, and the status line and
  // hooks of the place the program answers to — a standing program's own, or the place a pane of the
  // send's own was stood with its hooks on.
  let mut read = vec![record.to_path_buf()];

  if let Some(place) = standing {
    read.extend([status_file(&place.path), hooks_file(&place.path)]);
  }

  if let Seat::Own(_, Some(place)) = &send.seat {
    read.push(status_file(&place.path));

    if place.hooks {
      read.push(hooks_file(&place.path));
    }
  }

  let mut liveness = Liveness::new(id, &send.name, &send.line, &send.session, read);

  if let Err(why) = super::liveness::prune(&ground.db, now_ms()).await {
    eprintln!("{}: the liveness rows past their week: {why:?}", send.name);
  }

  liveness.write(&ground.db).await;

  liveness
}

// A live talk's times begun, and the bound the program is held to until it takes the send.
fn bound_take<W: Watch>(door: &mut Door<'_, W>, received_at: i64) {
  let send = door.send;

  let talking = door.standing.as_ref().is_some_and(|(place, _)| holds_talk(place));

  if talking {
    let mut talk = TalkTimes::default();
    let messages = send
      .env
      .get("BMO_RUN_MESSAGES")
      .map_or(Vec::new(), |named| named.split(',').filter_map(|number| number.parse().ok()).collect());

    talk.word(messages, received_at, None);
    door.talk = Some(talk);
  }

  let on_node = door.standing.as_ref().and_then(|(place, home)| Some((place.node()?, *home)));

  door.node_gap = on_node.as_ref().map(|(node, home)| Unheard::new(node, wait_bound_of(&home.agent)));
  door.node_take =
    on_node.map(|(node, _)| if talking { NodeTake::of_talk(&node) } else { NodeTake::of_policy(&node) });

  if door.node_take.is_none() {
    door.local_take = Some(match talking {
      true => LocalTake::new(Duration::from_millis(RESIDENT_RUN.live_take_bound_ms)),
      false => door.watch.local_take(),
    });
  }
}

// The window the send goes into: the standing program's pane, or one opened for the send alone.
async fn open_window<W: Watch>(door: &mut Door<'_, W>) -> Result<String, String> {
  let send = door.send;
  let opened = match &send.seat {
    Seat::Standing(home) => stand(door, home).await,
    Seat::Own(..) => open_own(door).await,
  };
  // Whatever the run starts once its program stands is the run's (docs/run-groups.md, 「A run in a standing
  // program」); a person's send waited out before it is not.
  door.began = crate::run_groups::ticks_now();

  if let Err(why) = &opened {
    door.take_settled().await;
    door.close("launch-error").await;
    door.liveness.close(&door.ground.db, "failed", why).await;
  }

  opened
}

// A send of a standing program says so on its row, with where its record is read from and which process
// the program was, since the pane outlives the send and cannot be what closes it.
fn name_standing_row<W: Watch>(door: &mut Door<'_, W>, from: usize) {
  if let Some((place, _)) = &door.standing {
    let running = place.running();
    let resident = json!({
      "place": place.path,
      "record": door.record,
      "from": from,
      "pid": running.as_ref().map(|running| running.pid),
      "birth": running.as_ref().and_then(|running| running.birth.clone()),
    });

    door.row.set("resident", resident);
  }
}

// The token's reading waited for where the send ended on a limit, whose error names no reset.
async fn await_limit_reading<W: Watch>(
  door: &mut Door<'_, W>,
  watched: &Result<Ending, String>,
  received_at: i64,
  from: usize,
) {
  if let Ok(Ending::Errored { error, kind }) = watched
    && matches!(of_errored(error, kind.as_deref(), &door.send.name), Failure::Limit { .. })
  {
    let bound = door.ground.status_after();

    await_token_reading(door, received_at, from, bound).await;
  }
}

// What the send came to kept on its liveness row, its question withdrawn and its shells kept.
async fn close_liveness<W: Watch>(door: &mut Door<'_, W>, watched: &Result<Ending, String>) {
  door.feed().await;
  // A question still being put is about a pane that is going away.
  door.questions.withdraw();

  match watched {
    Ok(ended) => {
      super::liveness::kept_ending(ended.word());
      door.liveness.close(&door.ground.db, ended.word(), &ended.detail()).await
    }
    Err(why) => door.liveness.close(&door.ground.db, "failed", why).await,
  }

  door.keep_shells().await;
}

// The program and its pane stay for the next send; the run it was ends here, and the place says so
// to the program's status line.
async fn end_standing<W: Watch>(
  door: &mut Door<'_, W>,
  home: &Home,
  pane: &str,
  attempted: bool,
  ending: End,
) {
  if let Some((place, _)) = &door.standing {
    let _ = end_run(&place.path, now_ms());
  }

  if !door.row.ended() {
    door.close(if attempted { ending.word() } else { "launch-error" }).await;
  }

  door.finish_children().await;

  // A supervisor's program keeps what its sends start; a worker's and a co-work branch checkout's
  // run ends what it started.
  if let Some(place) = door.ends_here() {
    let program = place.running().map(|running| running.pid);
    let ended = crate::run_groups::end_of_standing_run(
      &door.ground.roots.data,
      door.row.id(),
      &door.send.name,
      &place.path,
      door.began,
      program,
    )
    .await;

    if let Some(line) = ended {
      println!("{line}");
    }
  }

  // A label that named the run goes back to what the agent is, once the row is closed.
  home.rest(pane).await;
}

async fn end_own<W: Watch>(door: &mut Door<'_, W>, pane: &str, attempted: bool, ending: End) {
  // Closed before the archive's writes, so a broken archive never strands the program.
  let _ = door.herdr.call("pane.close", json!({ "pane_id": pane }), None).await;

  if !door.row.ended() {
    door.settle_own(pane, attempted, ending).await;
  }

  door.finish_children().await;

  // Whatever the run started ends with it before the send is handed back (docs/run-groups.md).
  if let Some(line) = crate::run_groups::end_of_run(&door.ground.roots.data, door.row.id()).await {
    println!("{line}");
  }
}

// A send on a token waited out, no longer than `bound`, for the reading the program makes after its end: the
// account's windows stand in it alone, and the full one rests the account where a limit's error names no reset.
async fn await_token_reading<W: Watch>(door: &mut Door<'_, W>, since: i64, from: usize, bound: Duration) {
  let ground = door.ground;
  let send = door.send;
  let Some(place) = door.reading_place().map(Path::to_path_buf) else { return };
  let login = program_login(&ClaudeCode::machine_config_dir(&ground.machine()), &send.env);

  match account_on_token(ground, &login).await {
    Ok(Some(_)) => {}
    Ok(None) => return,
    Err(why) => {
      eprintln!("{}: the reading after its end is not waited for: {why}", send.name);

      return;
    }
  }

  let hooked = read_hooks(&place, since).iter().rev().find(|hook| hook.ends_send()).map(|hook| hook.at);
  let ended_at = hooked.or_else(|| last_activity(door.lines(), from).at).unwrap_or_else(now_ms);
  let asked: &Door<'_, W> = door;

  status_after_send(
    &place,
    since,
    ended_at,
    Some(&send.session),
    send.timings.poll,
    bound,
    || match &asked.standing {
      Some((standing, _)) => standing.program_alive().is_some(),
      None => matches!(own_peer(asked.program.as_ref()), Peer::Alive(_)),
    },
    || asked.cancelled(),
  )
  .await;
}

// Where a standing program is stood for the send: a person's send working in it waited out first, before
// anything is stood, replaced or reset; then the program the send needs, whose pane is answered.
async fn stand<W: Watch>(door: &mut Door<'_, W>, home: &Home) -> Result<String, String> {
  let ground = door.ground;
  let send = door.send;
  let place = Place::of(&ground.roots.data, &home.agent);
  let program =
    resident_of(&ground.machine(), &place.path, &send.cwd, &send.command, &send.env, &send.session);

  door.check_launch().await?;
  door.trust_here().await;

  let waited = {
    let door = &*door;

    person_send_done(&place, home, send.timings.poll, || door.check_launch()).await?
  };

  if waited {
    door.watch.note(&DOOR_WORDS.notes.person_send).await;
  }

  let servers = servers_fingerprint(&program.command).filter(|_| place.node().is_none());
  let before = place.program_alive();

  if let (Some(servers), Some(up)) = (&servers, &before)
    && up.identity == program.identity
    && !place.runs_servers(up, servers)
    && last_stop_tasks(&place.path).is_empty()
    && session_cold(send, &door.record)
  {
    place.end_and_wait(up).await;
  }

  let names = [send.name.clone(), door.row.id().to_owned(), door.row.root().to_owned()];
  let every = Duration::from_millis(250);
  let road = send.identity.model.as_deref().map(|model| (send.provider.as_str(), model));
  let first = Some((send.prompt.as_str(), send.session.as_str()));
  let mut standing = crate::on_heap(|| {
    stand_resident(ground, &place, home, &program, &send.env, &send.line, road, first, every, || async {
      let names: Vec<&str> = names.iter().map(String::as_str).collect();

      cancelled(&ground.db, &names).await.unwrap_or(false)
    })
  });

  // A program on a node that does not come up is held to the bound it is held to until it takes the send.
  let stood = loop {
    tokio::select! {
      stood = &mut standing => break stood,
      () = tokio::time::sleep(send.timings.poll) => {
        if let Some(why) = door.take_overdue().await {
          return Err(why);
        }
      }
    }
  };

  let pane = stood
    .map(|stood| stood.pane)
    .map_err(|fault| format!("herdr would not take {}: {}: {}", send.name, fault.code, fault.message))?;

  // A road that keeps records of its own is pulled off a node only once the program names them, which the link's
  // next pass is too late for under a talk's bound.
  if door.talk.is_some()
    && let Some(node) = place.node()
    && let Err(why) =
      links::write_node_spec(&ground.db, ground.peers.machines.as_ref(), &ground.roots, &node).await
  {
    eprintln!("{}: {node}'s link spec was not written again: {why}", send.name);
  }

  let started = place
    .program_alive()
    .filter(|up| before.as_ref().is_none_or(|before| (before.pid, &before.birth) != (up.pid, &up.birth)));

  if let (Some(servers), Some(up)) = (servers, started)
    && let Err(why) = place.record_servers(&up, &servers)
  {
    eprintln!("{}: the servers its program started on were not recorded: {why}", place.path.display());
  }

  Ok(pane)
}

// Whether the session's cache is past its lifetime, so a program started again on it costs no warm session. A
// record holding no answer has no cache.
fn session_cold(send: &ResidentRun, record: &Path) -> bool {
  let model = send.identity.model.as_deref().unwrap_or_default();
  let lifetime = warmth::set_aside_lifetime_ms(&send.provider, model);

  last_answered_ms(record).is_none_or(|at| !warmth::warm(at, now_ms(), lifetime))
}

// A pane of the send's own, in a workspace of its own labelled with what the run is, on what model and on
// which attempt, its pane named with the run's execution as its token.
async fn open_own<W: Watch>(door: &mut Door<'_, W>) -> Result<String, String> {
  door.check_launch().await?;
  door.trust_here().await;

  let send = door.send;
  let model = door.row.text("model").unwrap_or("claude-code").to_owned();
  let attempt = door.row.body.get("attempt").and_then(Value::as_i64).unwrap_or(1);
  let label = short_title(
    &fill_marks(
      &DOOR_WORDS.notes.title,
      &[("title", &send.title), ("model", &model), ("attempt", &attempt.to_string())],
    ),
    TITLE_WIDTH,
  );

  // The program started through the run-group launcher where the code tree holds it, so whatever the run
  // starts ends with it (docs/run-groups.md).
  let binary = door.ground.verbs_binary();
  let command = if binary.exists() {
    crate::run_groups::launch_line(
      &binary,
      &door.ground.roots.data,
      &send.name,
      door.row.id(),
      &send.command,
    )
  } else {
    send.command.clone()
  };

  open_pane(door.herdr, door.row.id(), &label, &command, send)
    .await
    .map_err(|fault| format!("herdr would not take {}: {}: {}", send.name, fault.code, fault.message))
}

/// What a run spent since `from`, by the record's account lines: the last one after it less the last one
/// before it, model by model, each kind never below nought; none where no account line follows `from` or
/// nothing moved.
pub fn spend_since(records: &[Value], from: usize) -> Option<Vec<ModelSpend>> {
  let usage_at = |records: &mut dyn Iterator<Item = &Value>| {
    records
      .filter(|record| record.get("type").and_then(Value::as_str) == Some(COST_STATE))
      .last()
      .map(|record| record.get("modelUsage").cloned().unwrap_or(Value::Null))
  };
  let after = usage_at(&mut records.iter().skip(from))?;
  let before = usage_at(&mut records.iter().take(from)).unwrap_or(Value::Null);
  let number = |usage: Option<&Value>, name: &str| {
    usage.and_then(|usage| usage.get(name)).and_then(Value::as_f64).unwrap_or(0.0)
  };
  let moved: Vec<ModelSpend> = after
    .as_object()
    .into_iter()
    .flatten()
    .filter_map(|(model, total)| {
      let earlier = before.get(model);
      let less = |name: &str| (number(Some(total), name) - number(earlier, name)).max(0.0);
      // A kind the status line does not name for the model stays none.
      let kind = |name: &str| total.get(name).is_some().then(|| less(name) as i64);
      let (input, output) = (kind("inputTokens"), kind("outputTokens"));
      let (read, write) = (kind("cacheReadInputTokens"), kind("cacheCreationInputTokens"));
      let cost = less("costUSD");
      let tokens = [input, output, read, write].into_iter().flatten().sum::<i64>();

      (tokens > 0 || cost > 0.0).then(|| ModelSpend {
        mode: "claude-code".to_owned(),
        model: model.clone(),
        tokens,
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: read,
        cache_write_tokens: write,
        cost,
      })
    })
    .collect();

  (!moved.is_empty()).then_some(moved)
}

// How wide a workspace's label is kept, as a sidebar can show it.
const TITLE_WIDTH: usize = 48;
