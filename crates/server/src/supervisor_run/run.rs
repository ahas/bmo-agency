//! One run of a supervisor's send, put into the resident program standing in the supervisor's own pane
//! (docs/agents.md, 「Conversational agents」; docs/supervisors.md, 「What a send is given」, 「A send that goes
//! nowhere」): the program stood on the command its send composed — started again in the same pane where the
//! send goes on in another room's session — the send's words put in, the record the program writes fed into
//! the send's log as it comes, the send guard watching each call and its tally kept on the room's session as
//! it goes, and the answer read back out of that record. One send runs at a time in an agent's one program. A
//! run its guard reads as going nowhere, or one past its send's time bound, is stopped and ends as a cut. A program left
//! standing on a session that ended is taken down.

use std::time::{Duration, Instant};

use harness_providers::claude_code::ClaudeCode;
use policy::fill_marks;
use policy::handoff::HANDOFF;
use policy::providers::{Resident, Sends};
use policy::resident_run::RESIDENT_RUN;
use policy::supervisor_runner::SUPERVISOR_RUNNER;
use serde_json::{Value, json};
use store::all;

use super::guard::{Guard, Spent, past_bound};
use super::sessions::mark_spent;
use crate::Refusal;
use crate::door::execution::{Identity, execution_root, own_unit};
use crate::door::record::{ModelSpend, Reply as Recorded};
use crate::door::resident::{Ending, ResidentRun, Seat, Timings, Watch, pasted_lead, put};
use crate::door::surface::{Run, SurfaceEnding, SurfaceSend, interrupt_of};
use crate::lines::pieces::ComposedSend;
use crate::lines::place::{Place, Program, token_of};
use crate::lines::token;
use crate::person_nodes::{NodeWait, Placement, Waited};
use crate::places::home::Home;
use crate::places::locks::{agent_lock_path, hold, try_hold};
use crate::places::{AgentRow, Ground};
use crate::queue::running::EXECUTION_CANCEL_PREFIX;
use crate::queue::settings;
use crate::run_log::RunLog;
use crate::run_log::lines::Line;
use crate::session_output::OutputWatch;

/// What a run answered.
#[derive(Clone, Debug)]
pub struct Reply {
  pub text: String,
  pub session_id: String,
  /// The provider every row of it is filed under, the model and effort it went out on.
  pub mode: String,
  pub model: String,
  pub effort: Option<String>,
  pub spend: Vec<ModelSpend>,
  /// How full the session's context stands after it, against its window, where that can be read.
  pub context_ratio: Option<f64>,
  /// The tokens that context carries, where they can be read.
  pub context_tokens: Option<i64>,
  /// The Claude login it went out on, where it went out on one of agency's.
  pub account: Option<String>,
  /// The answer of each send of the program the run spanned, which `text` was built from.
  pub answers: Vec<agent_session::SpannedAnswer>,
  /// Whether the program compacted the session while the run went.
  pub compacted: bool,
}

/// A run's answer as the session contract carries it (docs/api.md, 「sessions」, a send's end): its text, the
/// harness session it answered on, the road's model and effort it read, and what it spent. A road that read
/// no session names none; what its record does not report is none or empty, as the contract says of it.
pub fn contract_of(reply: &Reply) -> agent_session::Reply {
  agent_session::Reply {
    mode: reply.mode.clone(),
    model: (!reply.model.is_empty()).then(|| reply.model.clone()),
    effort: reply.effort.clone(),
    text: reply.text.clone(),
    session_id: (!reply.session_id.is_empty()).then(|| reply.session_id.clone()),
    account: reply.account.clone(),
    context_ratio: reply.context_ratio,
    context_tokens: reply.context_tokens,
    session_usage: None,
    spend: reply.spend.iter().map(contract_spend).collect(),
    live_tasks: Vec::new(),
    workflows: Vec::new(),
    upstream: None,
    request_usages: None,
  }
}

/// What one model of a send spent, as the session contract carries it.
fn contract_spend(spent: &ModelSpend) -> agent_session::Spend {
  agent_session::Spend {
    mode: (!spent.mode.is_empty()).then(|| spent.mode.clone()),
    model: spent.model.clone(),
    tokens: spent.tokens,
    input_tokens: spent.input_tokens,
    output_tokens: spent.output_tokens,
    cache_read_tokens: spent.cache_read_tokens,
    cache_write_tokens: spent.cache_write_tokens,
    cost: Some(spent.cost),
  }
}

/// Why a run gave no answer: its guard cut it, with why, it failed, with the harness's own words, its engine
/// ended it with an error, with the program's words and the error's kind where it names one, the pane left the
/// send's words unsubmitted in a dialog somebody opened, with why, or the supervisor's reset overtook it, and
/// nothing of it is kept (docs/supervisors.md, 「What the reset cuts off」).
#[derive(Debug)]
pub enum NoAnswer {
  Cut(String),
  /// A stop standing over the run ended it before its program was put to work.
  Stopped(String),
  Failed(String),
  Errored {
    error: String,
    kind: Option<String>,
  },
  Unsubmitted(String),
  /// It made no progress for its span and was ended, with why.
  Stalled(String),
  Overtaken,
}

/// Where a run's tally goes as it spends: the room's session of the agent, and what the runs before it spent.
pub struct Tally<'a> {
  pub agent: &'a str,
  pub chat_id: i64,
  pub carried: Spent,
}

/// The reader of the program's record: the send's log, its lines labelled by the provider the send went out on,
/// its guard and its tally; and the run it stops by the run's own cancellation once its guard cuts it.
pub struct Watched<'a> {
  pub ground: &'a Ground,
  pub log: &'a mut RunLog,
  pub source: &'a str,
  pub run: String,
  pub guard: Option<Guard<'static>>,
  pub tally: Option<&'a Tally<'a>>,
  pub started: Instant,
  pub last_tally: Instant,
  /// The send's time bound and what the runs before it on the same words ran, where the run is held to one.
  pub bound: Option<(Duration, i64)>,
  /// Why its guard or its bound cut the run, once one has.
  pub cut: Option<String>,
  /// Where the answer's text goes while the send runs, for a reader of the session.
  pub shown: Option<OutputWatch<'a>>,
  /// Whether the send is a role session's that no job holds, which is ended where it stands still.
  pub stalls: bool,
}

impl<'a> Watched<'a> {
  fn spent(&self) -> Option<(Spent, &'a str, i64)> {
    let (guard, tally) = (self.guard.as_ref()?, self.tally?);
    let ms = tally.carried.ms + self.started.elapsed().as_millis() as i64;

    Some((
      Spent {
        calls: guard.made(),
        ms,
      },
      tally.agent,
      tally.chat_id,
    ))
  }

  async fn record_tally(&mut self) {
    self.last_tally = Instant::now();

    if let Some((spent, agent, chat_id)) = self.spent()
      && let Err(why) = mark_spent(&self.ground.db, agent, chat_id, spent).await
    {
      eprintln!("supervisor {agent}: the send's tally was not written: {}", why.detail);
    }
  }

  // The run cut where its guard says so: its own cancellation stood over its name, which the door reads on
  // its next look and stops the send by.
  async fn cut(&mut self, reason: String) {
    if self.cut.is_some() {
      return;
    }

    self.cut = Some(reason);

    let key = format!("{EXECUTION_CANCEL_PREFIX}{}", self.run);

    if let Err(why) = settings::set(&self.ground.db, &key, &crate::now_ms().to_string()).await {
      eprintln!("supervisor run {}: the cut was not stood over it: {}", self.run, why.detail);
    }
  }

  /// Why the run is past its send's time bound, or nothing where it has time left or holds none.
  fn past_bound(&self) -> Option<String> {
    let (bound, carried) = self.bound?;

    past_bound(bound, carried + self.started.elapsed().as_millis() as i64)
  }

  /// The lines the program wrote, into the send's log under the provider that wrote them.
  pub async fn feed(&mut self, lines: &[String]) -> Vec<Line> {
    let db = self.ground.db.clone();

    self.log.feed(&db, lines, self.source).await
  }
}

impl Watch for Watched<'_> {
  // A supervisor's send holds every room it answers while it works, so each of its tool calls is held to
  // the call clock as a job's are; it asks nothing about a silent call, and the send itself is held to its time
  // bound (docs/supervisors.md, 「A supervisor's long work」, 「A send's time bound」).
  fn stopping(&mut self) -> bool {
    if self.cut.is_none() {
      self.cut = self.past_bound();
    }

    self.cut.is_some()
  }

  fn ends_stalled(&self) -> bool {
    self.stalls
  }

  fn tool_clock(&self) -> Option<crate::door::tool_clock::ToolClock> {
    Some(crate::door::tool_clock::ToolClock::from(&policy::tool_clock::TOOL_CLOCK.call))
  }

  // Kept as the send's waiting for its read and published as `session.changed`, as a card's wait is.
  async fn waiting(&mut self, waiting: Option<agent_session::Waiting>) {
    let Some(shown) = &self.shown else { return };

    shown.waiting(waiting.clone());
    self.ground.events.publish(crate::herdr_backend::SessionChanged {
      session: shown.session.0.clone(),
      run: self.run.clone(),
      at: crate::now_ms(),
      waiting,
      end: None,
    });
  }

  async fn note(&mut self, text: &str) {
    let db = self.ground.db.clone();

    self.log.write(&db, Line::note(text)).await;
  }

  // In the text, since a line that is no job's keeps no metadata of its own.
  async fn timed(&mut self, line: &str) {
    let db = self.ground.db.clone();
    let line = Line {
      kind: "time",
      text: line.to_owned(),
      ..Line::default()
    };

    self.log.write(&db, line).await;
  }

  async fn record(&mut self, lines: &[String]) {
    let written = self.feed(lines).await;

    if let Some(shown) = &self.shown {
      let texts: Vec<String> = written
        .iter()
        .filter(|line| line.kind == "text")
        .map(|line| line.text.clone())
        .collect();

      if !texts.is_empty() {
        shown.wrote(&texts);
      }
    }

    let mut counted = false;
    let mut reason = None;

    for line in &written {
      if let Some(guard) = self.guard.as_mut()
        && let Some(why) = guard.see(line)
      {
        reason.get_or_insert(why);
      }

      counted |= matches!(line.kind, "tool" | "tool-result");
    }

    if let Some(reason) = reason.or_else(|| self.past_bound()) {
      self.cut(reason).await;
    }

    if counted || self.last_tally.elapsed() >= Duration::from_millis(SUPERVISOR_RUNNER.tally_every_ms) {
      self.record_tally().await;
    }
  }
}

// The lock a program of an agent is held under while a send of it runs, by the key of the place it stands in.
fn agent_lock(ground: &Ground, agent: &str) -> std::path::PathBuf {
  agent_lock_path(&ground.roots.data, agent)
}

/// The agent's resident program, in whichever of its places it stands (docs/supervisors.md, 「A room with a program of
/// its own」), taken down where it stands on one of the sessions named, which its rooms no
/// longer go on in (docs/supervisors.md, 「The program on an ended session」): its place left holding none and the
/// session token it carried taken back, so the next send stands it on that send's own session. A send holding the
/// agent's lock has stood the program on its own session and is never cut, so the lock is only tried. Answers
/// whether it was taken down.
pub async fn let_go(ground: &Ground, agent: &str, ended: &[String]) -> bool {
  take_down(ground, agent, Release::Asked, |program| {
    ended.iter().any(|session| program.resumes(session))
  })
  .await
}

/// The agent's resident program taken down whatever session it stands on, as `let_go` takes it: after a reset of
/// its conversation every session it may stand on is one the reset took, a session no room ever recorded among them.
/// It is killed, since it holds what the reset takes and would write its session's record again as it ended.
pub async fn let_go_any(ground: &Ground, agent: &str) -> bool {
  take_down(ground, agent, Release::Killed, |_| true).await
}

/// What an overtaken send stood goes as it ends (docs/supervisors.md, 「What the reset cuts off」), where no room of
/// the agent's goes on in the session it stood the program on any more, as after a reset of its conversation: the
/// program, where it still stands on that session, killed so it writes nothing more, and then the records its harness
/// keeps of the session and the prompts its history kept of it.
pub async fn let_go_overtaken(
  ground: &Ground,
  agent: &str,
  provider: &dyn harness_providers::Provider,
  model: &str,
  session: &str,
) {
  let held = all(
    &ground.db,
    r#"SELECT 1 FROM "room_sessions" WHERE "agent" = $1 AND "harness_session" = $2"#,
    vec![agent.into(), session.into()],
  )
  .await;

  // A room still going on in it keeps it, as one the archive could not be asked about does.
  if !held.is_ok_and(|rows| rows.is_empty()) {
    return;
  }

  take_down(ground, agent, Release::Killed, |program| program.resumes(session)).await;

  let roots = harness_machine::supervisor_prompt::Roots {
    assets: ground.code_root(),
    data: ground.roots.data.clone(),
  };
  let machine = harness_providers::Machine::of_process(ground.roots.data.clone());
  let cwd = harness_machine::supervisor_prompt::folder(&roots, agent);

  // The session may have gone out on any login, whose home keeps its records; where the logins cannot be
  // read, the machine's own configuration is still looked in.
  let logins =
    crate::control::claude_accounts::login_homes(&ground.db, &machine)
      .await
      .unwrap_or_else(|why| {
        eprintln!(
          "supervisor {agent}: the logins its overtaken send may have run under were not read: {}",
          why.error
        );
        vec![]
      });

  for path in provider.session_records(&machine, &logins, &cwd, session, model) {
    let removed = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };

    if let Err(why) = removed.or_else(|why| if path.exists() { Err(why) } else { Ok(()) }) {
      eprintln!(
        "supervisor {agent}: the record {} of its overtaken send was not removed: {why}",
        path.display()
      );
    }
  }

  // Its prompt history holds what the send was given, as the record did.
  if let Err(why) = provider.forget_prompts(&machine, &logins, &cwd, Some(session)) {
    eprintln!("supervisor {agent}: the prompts of its overtaken send were not forgotten: {why}");
  }

  // So does its place, which its program went on writing into after the reset emptied it.
  for key in super::own_rooms::places_of(&ground.roots.data, agent) {
    let place = crate::lines::place::place_of(&ground.roots.data, &key);

    if let Err(why) = crate::door::place_run::forget_records(&place, Some(session)) {
      eprintln!("supervisor {agent}: its place's records of its overtaken send were not taken out: {why}");
    }
  }
}

// How a program is taken down: asked to end, or killed where it must write nothing more.
pub(crate) enum Release {
  Asked,
  Killed,
}

// Every place of the agent tried in turn, its main one first; answers whether any program was taken down.
async fn take_down(
  ground: &Ground,
  agent: &str,
  release: Release,
  ended: impl Fn(&Program) -> bool,
) -> bool {
  let mut taken = false;

  for key in super::own_rooms::places_of(&ground.roots.data, agent) {
    taken |= take_down_in(ground, &key, &release, &ended).await;
  }

  taken
}

/// The program standing in one place taken down where it stands on a session `ended` names, under the place's
/// lock taken without waiting, so a send holding it is never cut. Answers whether it was taken down.
pub(crate) async fn take_down_in(
  ground: &Ground,
  key: &str,
  release: &Release,
  ended: impl Fn(&Program) -> bool,
) -> bool {
  let agent = key;
  let Some(_held) = try_hold(&agent_lock(ground, agent)) else {
    return false;
  };
  let place = Place::of(&ground.roots.data, agent);

  if !place.program().is_some_and(|program| ended(&program)) {
    return false;
  }

  let released = match release {
    Release::Asked => place.release().await,
    Release::Killed => place.release_now().await,
  };

  if let Some(old) = released.as_ref().and_then(token_of) {
    token::let_go(ground, old, Duration::from_secs(HANDOFF.calls_look_seconds)).await;
  }

  println!("supervisor {agent}: its program stood on a session that ended, and was taken down");

  true
}

/// What a session's record says its last request held: the input of the last request it kept usage for.
pub(crate) fn last_request_tokens(path: &std::path::Path) -> Option<i64> {
  let mut last = None;

  crate::door::record::each_line(path, |_, entry| {
    let Some(usage) = entry.get("message").and_then(|message| message.get("usage")) else {
      return;
    };
    let count = |name: &str| usage.get(name).and_then(Value::as_f64).unwrap_or(0.0) as i64;
    let tokens =
      count("input_tokens") + count("cache_creation_input_tokens") + count("cache_read_input_tokens");

    if tokens > 0 {
      last = Some(tokens);
    }
  });

  last
}

// The words an ending that is neither an answer nor the program's own error is told by.
fn failed(ending: &Ending) -> String {
  format!(
    "Claude Code's send ended {} with no answer",
    serde_json::to_value(ending)
      .ok()
      .and_then(|value| value.get("outcome").and_then(|outcome| outcome.as_str().map(str::to_owned)))
      .unwrap_or_default()
  )
}

/// The label an agent's place is shown by and the node it stands on, as the store and its place say now; none
/// where no agent of the name stands. A gate place and a thrown-away session's place stand under no agent's row
/// (docs/agent-control.md, 「A gate's places」; docs/api.md, 「sessions」): a gate place and a thrown-away place
/// of a run that works for no job by their own names, and a thrown-away place where a job's run works by that
/// job. A thrown-away session's place of an account is placed by that account's present record.
pub async fn placed(ground: &Ground, agent: &str) -> Result<Option<(String, Option<String>)>, Refusal> {
  if let Some(row) = AgentRow::supervisor_named(&ground.db, agent).await? {
    return Ok(Some((row.shown().to_owned(), row.node)));
  }

  // A room's own program stands where its supervisor does, shown by the supervisor's label and the room
  // (docs/supervisors.md, 「A room with a program of its own」).
  if let Some((supervisor, room)) = super::own_rooms::place_named(agent)
    && let Some(row) = AgentRow::supervisor_named(&ground.db, supervisor).await?
  {
    return Ok(Some((format!("{} #{room}", row.shown()), row.node)));
  }

  if crate::places::gate_places::recorded_place(&ground.roots.data, agent) {
    return Ok(Some((agent.to_owned(), None)));
  }

  if crate::apart_places::is_apart_place(&ground.roots.data, agent) {
    let shown = crate::apart_places::label(ground, agent).await;

    return Ok(Some((shown, crate::apart_places::placed_now(ground, agent).await?)));
  }

  Ok(None)
}

// A run's wait for its node as the server keeps it (docs/person-nodes.md, 「Which node is a person's」): the link's
// state the link writes under the data root, the run's placement read by `present`, a stop standing over the run,
// and the wait told on the send's read, as `session.changed` and beside the send's kept record.
struct NodeWaiting<'a, Read> {
  ground: &'a Ground,
  run: &'a str,
  present: Read,
  shown: Option<OutputWatch<'a>>,
}

impl<Read, Reading> NodeWait for NodeWaiting<'_, Read>
where
  Read: FnMut() -> Reading + Send,
  Reading: Future<Output = Result<Placement, Refusal>> + Send,
{
  fn heard(&self, node: &str) -> bool {
    crate::watches::links::link_heard(&self.ground.roots.data, node)
  }

  async fn present(&mut self) -> Result<Placement, Refusal> {
    (self.present)().await
  }

  async fn stopped(&mut self) -> bool {
    crate::door::execution::cancelled(&self.ground.db, &[self.run]).await.unwrap_or(false)
  }

  async fn told(&mut self, waiting: Option<(&str, i64)>) {
    let waiting = waiting.map(|(node, since)| agent_session::Waiting {
      kind: agent_session::WaitKind::NodeLink,
      service: node.to_owned(),
      reason: format!("the link of {node} is not heard"),
      since,
    });

    crate::run_pickup::mark_node_wait(
      &self.ground.db,
      self.run,
      waiting.as_ref().map(|waiting| waiting.service.as_str()),
    )
    .await;

    let Some(shown) = self.shown else { return };

    shown.waiting(waiting.clone());
    self.ground.events.publish(crate::herdr_backend::SessionChanged {
      session: shown.session.0.clone(),
      run: self.run.to_owned(),
      at: crate::now_ms(),
      waiting,
      end: None,
    });
  }
}

#[allow(clippy::too_many_arguments)]
/// One run of a supervisor's send in its resident program, under its guard where `guarded`, its tally written
/// where `tally` names the room's session, and cut once its words have run past `bound` where it names one. A run
/// the supervisor's reset overtook, its send having begun at or before the reset point, answers nothing whatever
/// it came to.
pub async fn run_send(
  ground: &Ground,
  agent: &str,
  line: &str,
  provider: &str,
  composed: &ComposedSend,
  resumed: Option<&str>,
  log: &mut RunLog,
  guarded: bool,
  tally: Option<&Tally<'_>>,
  bound: Option<Duration>,
  shown: Option<OutputWatch<'_>>,
) -> Result<Reply, NoAnswer> {
  let failure = |why: String| NoAnswer::Failed(why);
  let run = log.run().to_owned();
  let gone = || failure(format!("{agent} no longer stands, so its send ends with it"));
  let (label, node) = place_waited(ground, agent, &run, shown).await?;
  let home = ground
    .home_on(agent, &label, node.as_deref())
    .await
    .map_err(|why| failure(why.detail))?
    .ok_or_else(|| failure(format!("this machine names no herdr for {agent}'s place")))?;
  // The agent's one program takes one send at a time, whichever room it is for; a send queued behind another
  // whose agent was removed meanwhile ends without standing it again.
  let _held = hold(agent_lock(ground, agent)).await.map_err(|why| failure(why.to_string()))?;

  if placed(ground, agent).await.map_err(|why| failure(why.detail))?.is_none() {
    return Err(gone());
  }

  let limits = &SUPERVISOR_RUNNER.limits;
  let carried = tally.map_or(Spent::default(), |tally| tally.carried);
  let title = fill_marks(&SUPERVISOR_RUNNER.log.title, &[("agent", agent)]);
  let own = own_unit(ground.env());
  let root = Some(execution_root(own.as_deref().unwrap_or_default()));
  let stalls = log.job().is_none()
    && line != crate::lines::chat::LINE
    && crate::apart_places::is_apart_place(&ground.roots.data, agent);
  let mut watched = Watched {
    ground,
    log,
    source: provider,
    run: run.clone(),
    guard: guarded.then(|| Guard::new(limits, carried.calls)),
    tally: tally.filter(|_| guarded),
    started: Instant::now(),
    last_tally: Instant::now(),
    bound: bound.map(|bound| (bound, carried.ms)),
    cut: None,
    shown,
    stalls,
  };
  let resident = harness_providers::provider(provider)
    .and_then(|declared| declared.declared().resident.as_ref())
    .ok_or_else(|| failure(format!("{provider} stands no resident program")))?;
  let sent = Sending {
    ground,
    agent,
    line,
    provider,
    composed,
    run: run.clone(),
    title,
    root,
    own,
    shown,
  };
  let ended = if resident.sends == Sends::Transcript {
    sent.into_pane(home, resident, &mut watched).await
  } else {
    sent.through_surface(home, resumed, &mut watched).await
  };

  watched.record_tally().await;

  // A cut stood over the run is the run's alone: once it has ended, nothing is left standing over its name.
  if watched.cut.is_some() {
    let _ = settings::forget(&ground.db, &format!("{EXECUTION_CANCEL_PREFIX}{run}")).await;
  }

  if super::overtaken::overtaken(&ground.db, super::own_rooms::supervisor_of(agent), composed.began).await {
    return Err(NoAnswer::Overtaken);
  }

  // A stopped run may end in whatever way its door reads a stop; the cut is what it ended for.
  if let Some(reason) = watched.cut {
    return Err(NoAnswer::Cut(reason));
  }

  let reply = ended.map_err(failure)??;
  // The windows the send's answer read are kept under the login that answered, as a job's are, so a person's login on
  // their node, whose usage is read off its sends' answers alone, has its windows too (docs/usage-windows.md, 「Where
  // readings come from」).
  crate::usage_windows::keep_reply(&ground.windows, &ground.events, &reply, crate::now_ms() / 1000).await;

  Ok(reply_of(composed, provider, reply))
}

// The node the agent's place stands on once it is heard, with the agent's label.
async fn place_waited(
  ground: &Ground,
  agent: &str,
  run: &str,
  shown: Option<OutputWatch<'_>>,
) -> Result<(String, Option<String>), NoAnswer> {
  let failure = |why: String| NoAnswer::Failed(why);
  let gone = || failure(format!("{agent} no longer stands, so its send ends with it"));
  let Some((label, node)) = placed(ground, agent).await.map_err(|why| failure(why.detail))? else {
    return Err(failure(format!("no agent is named {agent}")));
  };
  // A supervisor of an account with a node stands there, and so does a role run of such an account, whose place
  // is marked with it; either waits while the node's link is not heard, placed again by the present record on
  // every ask, and a supervisor removed meanwhile ends its send (docs/person-nodes.md; docs/supervisors.md).
  let present = || async {
    Ok(match placed(ground, agent).await? {
      Some((_, node)) => Placement::On(node),
      None => Placement::Gone,
    })
  };
  let mut waiting = NodeWaiting {
    ground,
    run,
    present,
    shown,
  };
  let nodes = &policy::person_nodes::PERSON_NODES;
  let waited = crate::person_nodes::until_placed(
    run,
    node,
    &mut waiting,
    Duration::from_secs(nodes.wait_seconds),
    crate::person_nodes::wait_bound_of(agent),
  )
  .await;
  let node = match waited {
    Waited::On(node) => node,
    Waited::Gone => return Err(gone()),
    Waited::Stopped => {
      return Err(NoAnswer::Stopped(format!("a stop ended {agent}'s send while it waited")));
    }
    Waited::Overdue(why) => return Err(failure(why)),
  };

  Ok((label, node))
}

// A send on its way into the supervisor's program.
struct Sending<'a> {
  ground: &'a Ground,
  agent: &'a str,
  line: &'a str,
  provider: &'a str,
  composed: &'a ComposedSend,
  run: String,
  title: String,
  root: Option<String>,
  own: Option<String>,
  shown: Option<OutputWatch<'a>>,
}

// What the program's door came to, or why it could not be put.
type Put = Result<Result<Recorded, NoAnswer>, String>;

impl Sending<'_> {
  // Put into a program that reads the send's transcript.
  async fn into_pane(self, home: Home, resident: &Resident, watched: &mut Watched<'_>) -> Put {
    let Sending {
      ground,
      agent,
      line,
      provider,
      composed,
      run,
      title,
      root,
      own,
      shown,
    } = self;
    let failure = |why: String| NoAnswer::Failed(why);
    let timings = match crate::supervisor_run::own_rooms::talk_place_room(&home.agent) {
      Some(_) => Timings::live_talk(),
      None => Timings::default(),
    };
    let send = ResidentRun {
      name: run.clone(),
      title: title.clone(),
      seat: Seat::Standing(home),
      cwd: composed.command.cwd.to_string_lossy().into_owned(),
      command: composed.command.args.clone(),
      env: composed.command.env.clone(),
      prompt: composed.prompt.clone(),
      session: composed.session.clone(),
      identity: Identity {
        agent: Some(agent.to_owned()),
        root: root.clone(),
        parent: own.clone(),
        role: None,
        model: Some(composed.model.clone()),
        effort: composed.effort.clone(),
      },
      line: line.to_owned(),
      provider: provider.to_owned(),
      lead: if line == crate::lines::chat::LINE {
        RESIDENT_RUN.round_lead.clone()
      } else {
        pasted_lead()
      },
      trusts_folder: true,
      ends_what_it_starts: false,
      clock: None,
      interrupt: interrupt_of(resident),
      timings,
    };

    let concurrency = crate::streaming::concurrency_watch(ground, &composed.session, &run, shown);
    let put = put(ground, &send, watched);

    tokio::pin!(concurrency, put);

    let ended = tokio::select! {
      ended = &mut put => ended,
      () = &mut concurrency => unreachable!("the concurrency watch never ends by itself"),
    };

    ended.map(|ending| match ending {
      Ending::Answered { reply, .. } => Ok(*reply),
      Ending::Errored { error, kind } => Err(NoAnswer::Errored { error, kind }),
      Ending::Unsubmitted { why, .. } => Err(NoAnswer::Unsubmitted(why)),
      Ending::Stalled { why, .. } => Err(NoAnswer::Stalled(why)),
      other => Err(failure(failed(&other))),
    })
  }

  // Put through the surface of a provider that carries its own sends.
  async fn through_surface(self, home: Home, resumed: Option<&str>, watched: &mut Watched<'_>) -> Put {
    let Sending {
      ground,
      agent,
      line,
      provider,
      composed,
      run,
      title,
      root,
      own,
      ..
    } = self;
    let failure = |why: String| NoAnswer::Failed(why);
    let send = SurfaceSend {
      run: Run {
        line: line.to_owned(),
        model: composed.model.clone(),
        effort: composed.effort.clone().unwrap_or_default(),
        tier: None,
        prompt: composed.prompt.clone(),
        cwd: composed.command.cwd.to_string_lossy().into_owned(),
        env: composed.run_env.clone().unwrap_or_else(|| composed.command.env.clone()),
        resume_session_id: resumed.map(str::to_owned),
      },
      given: composed.given.clone().unwrap_or_else(|| json!({ "agent": agent, "line": line })),
      home,
      name: run.clone(),
      title,
      root,
      parent: own,
      command: composed.command.clone(),
      clocks: Default::default(),
    };

    crate::door::surface::send(ground, provider, &send, watched)
      .await
      .map(|ending| match ending {
        SurfaceEnding::Reply(reply) => Ok(*reply),
        SurfaceEnding::Errored { error, kind } => Err(NoAnswer::Errored { error, kind }),
        SurfaceEnding::Unsubmitted(why) => Err(NoAnswer::Unsubmitted(why)),
        SurfaceEnding::Stalled(why) => Err(NoAnswer::Stalled(why)),
        SurfaceEnding::Error(why) | SurfaceEnding::Stopped(why) => Err(failure(why)),
      })
  }
}

// What the send answered as its caller keeps it.
fn reply_of(composed: &ComposedSend, provider: &str, reply: Recorded) -> Reply {
  let session_id = reply.session_id.clone().unwrap_or_else(|| composed.session.clone());

  // On a registration the run is the registry's: every row filed under it and costing nothing, and its
  // context read off the record the program keeps under the registration's home against the window the
  // registration was sized to.
  let Some(window) = &composed.window else {
    return Reply {
      text: reply.text,
      session_id,
      mode: provider.to_owned(),
      model: composed.model.clone(),
      effort: composed.effort.clone(),
      spend: reply.spend,
      context_ratio: reply.context_ratio,
      context_tokens: reply.context_tokens,
      account: composed.account.clone(),
      answers: reply.answers,
      compacted: reply.compacted,
    };
  };
  let record = ClaudeCode::records_under(&window.home, &composed.command.cwd, &session_id)
    .into_iter()
    .next()
    .and_then(|path| last_request_tokens(&path));

  Reply {
    text: reply.text,
    session_id,
    mode: provider.to_owned(),
    model: composed.model.clone(),
    effort: composed.effort.clone(),
    spend: reply
      .spend
      .into_iter()
      .map(|row| ModelSpend {
        mode: provider.to_owned(),
        cost: 0.0,
        ..row
      })
      .collect(),
    context_ratio: record
      .map(|tokens| tokens as f64 / window.context_tokens as f64)
      .or(reply.context_ratio),
    context_tokens: record.or(reply.context_tokens),
    account: composed.account.clone(),
    answers: reply.answers,
    compacted: reply.compacted,
  }
}
