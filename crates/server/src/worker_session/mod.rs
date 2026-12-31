//! One send on a worker's own session (docs/agent-control.md, 「The keepalive ping goes into the same
//! program as the sends」): run on the line a job runs on, in the resident program a job's send goes
//! into, through Claude Code's transcript door. A word said to the worker and the keepalive's ping are
//! the same run with something else said, so the login it goes out on, the session it is judged by, what
//! the record says afterwards, the downgrade heal and the fold are settled here once, and the answer is
//! handed back for the caller to use.

pub mod fold;
pub mod held;
pub mod records;
pub mod told;
pub mod warmth;

use std::collections::BTreeMap;
use std::time::Duration;

use policy::keepalive::KEEPALIVE;

use self::held::{SessionRun, prepare, remember};
use self::records::{
  WorkerSession, fallen_model, heal, launch_model, note_carried, note_keepalive, note_usage, record,
};
use crate::control::claude_accounts::{self, Account, Carrying};
use crate::control::harness::provider_enabled;
use crate::door::execution::Identity;
use crate::door::record::Reply;
use crate::door::resident::{Ending, ResidentRun, Seat, Timings, Watch, pasted_lead, put};
use crate::door::surface::interrupt_of;
use crate::lines::claude::{self, Command, Session};
use crate::lines::place::{Holds, Place, read_settings, write_place_settings};
use crate::lines::standing::{status_root, worker_prefix_digest};
use crate::lines::worker::{LINE, WorkerRun, configured_pinned, worker_run};
use crate::lines::{Trees, fault};
use crate::notice_settings;
use crate::places::{AgentRow, Ground};
use crate::{Refusal, now_ms};

/// The provider a worker's own session stands on.
pub const PROVIDER: &str = "claude-code";

/// The words the program says when it is asked to resume a session it no longer holds.
pub const UNKNOWN_SESSION: &str = "No conversation found with session ID";

/// The words the program says when the session it was asked to resume cannot be continued: the record
/// stands, but the state it ends on is one the program will not take up.
pub const STALE_SESSION: &str = "No deferred tool marker found in the resumed session";

/// Whether an error line says the session the send named is gone or cannot be continued. Either way the
/// record goes and the next send opens a fresh session.
pub fn unknown_session(said: &str) -> bool {
  said.contains(UNKNOWN_SESSION) || said.contains(STALE_SESSION)
}

/// What kept a send from the session: a question a person has to answer, the folder-trust question that
/// would not clear, a prompt that never became a send, a stop, Claude Code switched off, a session the
/// program no longer holds, or a ping with no prefix to warm, which is never put in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missed {
  Person,
  Untrusted,
  Unsubmitted,
  Stopped,
  Disabled,
  Lost,
  Idle,
  /// No login that may carry the send answers now: every one is off, at its limit or waiting for a person.
  Resting,
}

/// What one send on the session left: whether its words reached the session at all, which is not the
/// same as whether anything was answered, and the answer where there was one.
#[derive(Debug)]
pub struct Sent {
  pub reached: bool,
  pub reply: Option<Reply>,
  pub missed: Option<Missed>,
}

impl Sent {
  fn missed(missed: Missed) -> Self {
    Self {
      reached: false,
      reply: None,
      missed: Some(missed),
    }
  }

  fn reached(reply: Option<Reply>) -> Self {
    Self {
      reached: true,
      reply,
      missed: None,
    }
  }
}

/// One send as its caller names it: the worker, the model and session it goes on, what is said, the
/// pane's run name with what a person watching herdr reads above it, the word the machine's log lines
/// call it by, and how long it goes before its caller is asked about it, none where its caller asks nothing.
pub struct Asked<'a> {
  pub worker: &'a AgentRow,
  pub model: String,
  pub session: Option<String>,
  pub prompt: String,
  pub name: String,
  pub title: String,
  pub label: String,
  pub clock: Option<Duration>,
}

/// What a session send stands on: the ground, whose bus a downgrade and the send's usage are published on.
pub struct Side<'a> {
  pub ground: &'a Ground,
}

// The registered account of a login by its id; none for the login this machine already had.
pub async fn account_named(ground: &Ground, id: &str) -> Result<Option<Account>, Refusal> {
  Ok(
    claude_accounts::accounts(&ground.db)
      .await
      .map_err(|refused| fault(refused.error))?
      .into_iter()
      .find(|account| account.id == id),
  )
}

// Whether a send for `user` has no login to go out on: none of theirs answers now, or they hold none at all, which a
// send is never put out on the machine's own login in place of.
async fn no_login_answers(ground: &Ground, user: Carrying) -> Result<bool, Refusal> {
  let open = claude_accounts::walk_for_user(claude_accounts::Judging::of(ground), user, None)
    .await
    .map_err(|refused| fault(refused.error))?;

  Ok(open.is_empty())
}

/// The login a job's walk offers now on the worker line for `user`, whom the send is for.
pub async fn walked_account(ground: &Ground, user: Carrying) -> Result<Option<Account>, Refusal> {
  Ok(
    claude_accounts::walk_for_user(claude_accounts::Judging::of(ground), user, None)
      .await
      .map_err(|refused| fault(refused.error))?
      .into_iter()
      .next(),
  )
}

/// Whom words on a checkout's own session are for: its repository's owner, none where it names none.
pub async fn checkout_carrying(ground: &Ground, checkout: &str) -> Carrying {
  match crate::queue::workers::repository_of(&ground.db, checkout).await {
    Ok(Some(repository)) => Carrying::of_owner(repository.owner_account, repository.owner_unit),
    _ => Carrying::Nobody,
  }
}

/// Whom a job of the checkout is taken for: its repository's owner, on the checkout's node.
async fn checkout_taker(ground: &Ground, checkout: &str) -> crate::role_agents::Taker {
  let account = match crate::queue::workers::repository_of(&ground.db, checkout).await {
    Ok(Some(repository)) => repository.owner_account.map(|owner| owner.to_string()),
    _ => None,
  };
  let node = match crate::queue::workers::worker_row(&ground.db, checkout).await {
    Ok(Some(worker)) => worker.node.filter(|node| !node.trim().is_empty()),
    _ => None,
  };

  crate::role_agents::Taker {
    node,
    ..crate::role_agents::Taker::of_account(account)
  }
}

/// The send put into the worker's resident program: its line as the program's command with the place's
/// settings, on the session it continues or a fresh one it opens, and the pane's environment by name.
pub async fn compose(
  ground: &Ground,
  row: &AgentRow,
  line: &WorkerRun,
  account: Option<&Account>,
  resume: Option<&str>,
  composed: Composed,
) -> Result<ResidentRun, Refusal> {
  let home = ground
    .home_of_row(row)
    .await?
    .ok_or_else(|| fault("this machine names no herdr for the worker's place"))?;

  compose_at(ground, &row.key(), home, line, account, resume, composed).await
}

/// The send on the worker's line put into the resident program of the agent named, standing in the home
/// given: the worker's own, or a standing branch checkout's, which is an agent of its own.
pub async fn compose_at(
  ground: &Ground,
  agent: &str,
  home: crate::places::home::Home,
  line: &WorkerRun,
  account: Option<&Account>,
  resume: Option<&str>,
  composed: Composed,
) -> Result<ResidentRun, Refusal> {
  let trees = Trees::of(ground);
  let place = Place::of(&trees.data, agent);
  let settings = write_place_settings(
    &place.path,
    read_settings(&line.settings),
    &status_root(ground),
    Holds {
      max_subagents: notice_settings::max_subagents(&ground.db).await,
      ..Holds::of_line(LINE)
    },
  )?;
  let session = match resume {
    Some(id) => Session::Resume(id.to_owned()),
    None => Session::Open(uuid::Uuid::new_v4().to_string()),
  };

  send_on(ground, Seat::Standing(home), line, &settings, account, &session, composed)
}

// The send on the worker's line, put where the seat says, with the settings given and on the session named.
fn send_on(
  ground: &Ground,
  seat: Seat,
  line: &WorkerRun,
  settings: &std::path::Path,
  account: Option<&Account>,
  session: &Session,
  composed: Composed,
) -> Result<ResidentRun, Refusal> {
  // A pane of the run's own stands here; a standing program goes out from wherever its place stands.
  let runs = match &seat {
    Seat::Standing(home) => {
      claude::Runs::of_place(&ground.roots.data, &Place::of(&ground.roots.data, &home.agent).path)
    }
    Seat::Own(..) => claude::Runs::here(ground),
  };
  let mut env = claude::command_env(ground.env(), account, &runs, line.thinking, line.thinking_budget)?;
  claude::name_subagent_model(&mut env, line.subagent_model.as_deref());
  let command = Command {
    args: claude::worker_args(line, settings, Some(session))?,
    cwd: line.cwd.clone(),
    env,
  };
  let env: BTreeMap<String, String> = claude::line_environment(&command, &composed.name, account);
  let resident = harness_providers::provider(PROVIDER)
    .and_then(|declared| declared.declared().resident.as_ref())
    .ok_or_else(|| fault("Claude Code stands no resident program"))?;

  Ok(ResidentRun {
    name: composed.name,
    title: composed.title,
    seat,
    cwd: command.cwd.clone(),
    command: command.args,
    env,
    prompt: composed.prompt,
    session: session.id().to_owned(),
    identity: Identity {
      agent: None,
      root: None,
      parent: None,
      role: Some(crate::agent_roles::job_role().to_owned()),
      model: Some(line.model.clone()),
      effort: (!line.effort.is_empty()).then(|| line.effort.clone()),
    },
    line: LINE.to_owned(),
    provider: PROVIDER.to_owned(),
    lead: pasted_lead(),
    // A worker's place is the directory the owner named for it or a branch place the bot made, and a
    // line told to ask no permission there trusts the folder by the same decision.
    trusts_folder: true,
    ends_what_it_starts: true,
    clock: composed.clock,
    interrupt: interrupt_of(resident),
    timings: Timings::default(),
  })
}

// Whether a ping on this run warms anything: Claude Code on and the road the worker's next job would take
// — the road resolution's answer for it (docs/cache-fallback.md, 「One road resolution」) — Claude Code's,
// and the session held, where one is, standing on this run's provider, model and effort.
async fn idle_send_stands(
  ground: &Ground,
  worker: &str,
  held: Option<&held::Held>,
  line: &WorkerRun,
) -> Result<bool, Refusal> {
  let db = &ground.db;

  if !provider_enabled(db, PROVIDER).await.map_err(|refused| fault(refused.error))? {
    return Ok(false);
  }

  let user = checkout_carrying(ground, worker).await;
  let taker = checkout_taker(ground, worker).await;
  let resolution = crate::road::for_job(ground, None, Some(worker), None, &[], None, user, &taker)
    .await
    .map_err(fault)?;

  if resolution.road().is_none_or(|taken| taken.provider != PROVIDER) {
    return Ok(false);
  }

  Ok(
    held.is_none_or(|held| held.mode == PROVIDER && held.model == line.model && held.effort == line.effort),
  )
}

/// What a composed send is beside its line: its run name, its title, its words and its clock.
pub struct Composed {
  pub name: String,
  pub title: String,
  pub prompt: String,
  pub clock: Option<Duration>,
}

/// What an ending that is no answer says: the program's own error, why its program was lost, or the screen
/// it stood at, which a judgement reads and nobody is told.
pub fn evidence(ending: &Ending) -> &str {
  match ending {
    Ending::Errored { error, .. } => error,
    Ending::ProgramLost { why, .. } | Ending::SilentPeer { why, .. } | Ending::Stalled { why, .. } => why,
    Ending::Blocked { screen }
    | Ending::Untrusted { screen, .. }
    | Ending::Vanished { screen, .. }
    | Ending::Overran { screen }
    | Ending::Silent { screen }
    | Ending::Unsubmitted { screen, .. }
    | Ending::Stopped { screen } => screen,
    Ending::Answered { .. } => "",
  }
}

fn failure_line(ending: &Ending) -> String {
  if unknown_session(evidence(ending)) {
    return "the CLI cannot continue the session".to_owned();
  }

  match ending {
    Ending::Overran { .. } => "the run was cut on its caller's verdict".to_owned(),
    Ending::Silent { .. } => "the run wrote no answer to its record".to_owned(),
    Ending::Errored { error, .. } => format!("the CLI answered with an error: {error}"),
    _ => "the pane went away before it answered".to_owned(),
  }
}

/// One send on the worker's own session, on the line a job runs on and in the program a job's send goes
/// into. A send holds open the session it names, so it goes out on the login that session was opened
/// under; one bringing a session up goes out on the login a job's walk offers now, named outright, which
/// is the login the job resuming it goes out on. A session held under a login that cannot answer now is
/// not resumed, since no other login can reach it: the send brings a fresh one up on the login the walk
/// offers, and where the walk offers none, nothing is put.
pub async fn send<W: Watch>(side: &Side<'_>, asked: Asked<'_>, watch: &mut W) -> Result<Sent, Refusal> {
  let ground = side.ground;
  let worker = &asked.worker.name;
  let label = &asked.label;
  let model = &asked.model;
  let cwd = ground.checkout_of(asked.worker);
  let trees = Trees::of(ground);
  let (held, resume) = held_session(ground, &asked).await?;
  let user = checkout_carrying(ground, &asked.worker.name).await;
  let account = match &held {
    None => walked_account(ground, user).await?,
    Some(held) => account_named(ground, &held.account).await?,
  };

  if account.is_none() && no_login_answers(ground, user).await? {
    eprintln!("{label} {worker} {model}: no login answers now, so nothing was put");

    return Ok(Sent::missed(Missed::Resting));
  }

  let (launched, configured_model, held_road) =
    launch_line(ground, &trees, &asked, held.as_ref(), account.as_ref(), &cwd).await?;

  // A ping is worth a send only where it reads a prefix again: not on a road this worker's key is set
  // away from, and not where the session held stands on another road than this run.
  if asked.prompt == KEEPALIVE.prompt
    && !idle_send_stands(ground, worker, held_road.as_ref(), &launched).await?
  {
    return Ok(Sent::missed(Missed::Idle));
  }

  let mut run = prepare(
    ground,
    worker,
    SessionRun {
      mode: held::MODE,
      line: launched,
      prompt: asked.prompt,
      resume: resume.clone(),
      account,
      placement: None,
    },
  )
  .await?;

  if run.resume.is_none() {
    run.line.model.clone_from(&configured_model);
  }

  if !provider_enabled(&ground.db, PROVIDER).await.map_err(|refused| fault(refused.error))? {
    return Ok(Sent::missed(Missed::Disabled));
  }

  let at = Named {
    row: asked.worker,
    label: &asked.label,
    model: &asked.model,
  };
  let composed = compose(
    ground,
    asked.worker,
    &run.line,
    run.account.as_ref(),
    run.resume.as_deref(),
    Composed {
      name: asked.name,
      title: asked.title,
      prompt: run.prompt.clone(),
      clock: asked.clock,
    },
  )
  .await?;
  let ending = put(ground, &composed, watch).await.map_err(fault)?;
  let account = run.recorded_account();

  note_keepalive(&ground.db, worker).await?;

  let reply = match ending {
    Ending::Answered { reply, .. } => *reply,
    other => return unanswered(ground, at, resume.is_some(), &account, other).await,
  };

  let answered = Answered {
    configured_model: &configured_model,
    account: &account,
    reply,
  };

  keep_answered(ground, &trees, at, &run, answered).await
}

// The session the send resumes, where the one asked stands on a login still open.
async fn held_session(
  ground: &Ground,
  asked: &Asked<'_>,
) -> Result<(Option<WorkerSession>, Option<String>), Refusal> {
  let worker = &asked.worker.name;
  let held: Option<WorkerSession> = match &asked.session {
    None => None,
    Some(id) => records::sessions(&ground.db, worker)
      .await?
      .into_iter()
      .find(|one| &one.session_id == id),
  };
  let closed = match &held {
    Some(held) => {
      !claude_accounts::account_open(claude_accounts::Judging::of(ground), &held.account, now_ms())
        .await
        .map_err(|refused| fault(refused.error))?
    }
    None => false,
  };

  Ok(if closed { (None, None) } else { (held, asked.session.clone()) })
}

// The line the send goes out on, with the model its worker's pin configures and the road its key is held on.
async fn launch_line(
  ground: &Ground,
  trees: &Trees,
  asked: &Asked<'_>,
  held: Option<&WorkerSession>,
  account: Option<&Account>,
  cwd: &str,
) -> Result<(WorkerRun, String, Option<held::Held>), Refusal> {
  let worker = &asked.worker.name;
  let model = &asked.model;
  let machine = ground.machine();
  // The model the worker's pin names on Claude Code is the one its send goes out on (docs/model-tiers.md,
  // 「An agent's own model」), the job key's mapping there otherwise.
  let line = configured_pinned(
    ground,
    &machine,
    worker_run(ground, trees, Some(worker), account, model, cwd).await?,
    worker,
    PROVIDER,
  )
  .await?;
  let configured_model = line.model.clone();
  let mut launched = line;

  // A kept session the safeguard refused is turned on the model that answered it; a session the
  // preparation replaced is a fresh one and goes out on its own model (docs/cache-fallback.md).
  let held_road = held::held(ground, &held::scope_of(worker)).await?;

  launched.model =
    launch_model(&ground.db, worker, held.and_then(|held| held.answered_model.as_deref()), launched.model)
      .await?;

  Ok((launched, configured_model, held_road))
}

// The worker a send goes to, as its lines name it.
#[derive(Clone, Copy)]
struct Named<'a> {
  row: &'a AgentRow,
  label: &'a str,
  model: &'a str,
}

// What a send that was not answered came to.
async fn unanswered(
  ground: &Ground,
  at: Named<'_>,
  resumed: bool,
  account: &str,
  ending: Ending,
) -> Result<Sent, Refusal> {
  let worker = &at.row.name;
  let label = at.label;
  let model = at.model;

  Ok(match ending {
    Ending::Blocked { .. } => {
      eprintln!("{label} {worker} {model}: the run is waiting on a person, so nothing was warmed");

      Sent::missed(Missed::Person)
    }
    Ending::Untrusted { folder, config, .. } => {
      eprintln!(
        "{label} {worker} {model}: the program would not get past the folder-trust question in {folder} (trusted in {config}), so nothing was warmed"
      );

      Sent::missed(Missed::Untrusted)
    }
    Ending::Unsubmitted { .. } => {
      eprintln!("{label} {worker} {model}: the prompt never became a send, so nothing was warmed");

      Sent::missed(Missed::Unsubmitted)
    }
    Ending::Stopped { .. } => {
      eprintln!("{label} {worker} {model}: the run was stopped while it ran, so nothing was warmed");

      Sent::missed(Missed::Stopped)
    }
    other => {
      // A session the send could not reach is not one to resume: the record goes, and the next job on
      // this model starts a fresh session.
      if resumed {
        records::forget(&ground.db, worker, model, Some(account)).await?;
      }

      eprintln!("{label} {worker} {model}: {}", failure_line(&other));

      // A session the program no longer holds or cannot continue is one the words never reached; anything
      // else came apart after they went in, and saying them again would repeat the work.
      if unknown_session(evidence(&other)) {
        Sent::missed(Missed::Lost)
      } else {
        Sent::reached(None)
      }
    }
  })
}

// An answered send: its reply, the login it went out on and the model its worker is configured on.
struct Answered<'a> {
  configured_model: &'a str,
  account: &'a str,
  reply: Reply,
}

// What is kept of an answered send, its session folded where it is full.
async fn keep_answered(
  ground: &Ground,
  trees: &Trees,
  at: Named<'_>,
  run: &SessionRun,
  answered: Answered<'_>,
) -> Result<Sent, Refusal> {
  let Answered {
    configured_model,
    account,
    reply,
  } = answered;
  let worker = &at.row.name;
  let label = at.label;
  let model = at.model;
  let cwd = ground.checkout_of(at.row);
  let Some(session_id) = reply.session_id.clone() else {
    eprintln!("{label} {worker} {model}: the run named no session, so there is none to hold open");

    return Ok(Sent::reached(Some(reply)));
  };

  remember(ground, worker, run, &reply).await?;
  note_usage(&ground.db, &ground.windows, &ground.events, worker, &reply).await?;

  let fell = heal(ground, worker, model, &run.line.model, account, &reply.spend, None).await?;

  if fell.dropped {
    println!("{label} {worker} {model}: dropped {session_id}, the next job opens a fresh one");

    return Ok(Sent::reached(Some(reply)));
  }

  let digest = worker_prefix_digest(ground, trees, &cwd, &run.line.model, Some(&run.line.effort)).await?;
  let fallen = fallen_model(configured_model, &run.line.model, &fell.models);

  record(&ground.db, worker, model, account, &session_id, Some(&digest), fallen.as_deref()).await?;
  note_carried(&ground.db, worker, model, account, run.resume.is_none(), &reply).await?;
  println!(
    "{label} {worker} {model}: {} {session_id}",
    if run.resume.is_none() { "brought up" } else { "resumed" }
  );

  let fold_ratio = fold::worker_fold_ratio(ground, &reply.mode, None, Some(&cwd)).await;

  if fold::worker_session_full(reply.context_ratio, fold_ratio) {
    println!("{label} {worker} {model}: {session_id} is full, folding it");
    fold::fold(ground, at.row, model, account, &session_id).await;
  }

  Ok(Sent::reached(Some(reply)))
}
