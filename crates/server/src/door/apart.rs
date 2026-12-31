//! A run in a pane of its own (docs/agents.md, 「A run in a pane of its own」): one run of a role — a job's
//! send, a worker ask, a search, a translation, a probe, a login's renewal — as the interactive program in
//! a pane of its own, opened for the run and closed with it, on the session its role's setting gives it: a
//! new one, or the valid one the role's last run at the same path on the same provider and model left
//! (docs/sessions.md, 「A role's session」). The run's command is its line's; what it
//! is handed beside that is its own tool token and the variables its line set, and what comes back is the
//! door's reading of the program's record.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use harness_providers::claude_code::ClaudeCode;
use herdr::Herdr;
use policy::door_words::DOOR_WORDS;
use policy::resident_run::RESIDENT_RUN;
use policy::run_lines::RUN_LINES;

use super::execution::{Identity, execution_root, own_unit};
use super::guard::launch_refusal;
use super::place_run::{begin_run, run_variables};
use super::record::{Reply, Tail, compacted_since};
use super::resident::{Ending, OwnPlace, Quiet, ResidentRun, Seat, Timings, Watch, put};
use super::surface::interrupt_of;
use crate::apart_sessions;
use crate::job_run::claude::failure::{Failure, RunEnding, of_errored};
use crate::lines::claude::{Command, line_environment};
use crate::lines::place::{
  Holds, Place, read_settings, resumed_command, write_place_settings, write_status_settings,
};
use crate::lines::standing::status_root;
use crate::lines::token;
use crate::now_ms;
use crate::places::Ground;
use crate::places::trust::{config_file, ready_config};
use crate::worker_session::fold::FOLD_WORD;
use crate::worker_session::told::SessionFolded;
use crate::worker_session::warmth::reopens;
use store::Fault;

// How long a run's tool session may stand if nothing takes its token back.
const TOKEN_BACKSTOP: Duration = Duration::from_secs(24 * 3_600);

/// One run as its caller names it: the name it runs under, the role it holds, the line and provider it goes
/// out on, what a person watching herdr reads it as, the line's command for it — its words opening `session`,
/// a new session the run resumes a kept one in place of where its role keeps sessions — the words it is told,
/// the model, effort and login its execution row and its session's key keep, and the run its execution is a
/// child of and the root it is counted under, where the caller names them rather than this process's own
/// unit. A run carries no clock: it lasts until it ends or is stopped.
pub struct Apart<'a> {
  pub agent: &'a str,
  pub role: &'a str,
  pub line: &'a str,
  pub provider: &'a str,
  pub title: String,
  pub command: Command,
  pub session: String,
  pub prompt: String,
  pub model: String,
  pub effort: String,
  pub account: Option<String>,
  pub parent: Option<String>,
  pub root: Option<String>,
  /// The run the pane's send is, where the caller's send is one of its own — a job's or another role's
  /// work send kept in flight under its run (docs/sessions.md, 「A restart hands the session over」); the
  /// line and the session name it otherwise.
  pub run: Option<String>,
  /// The harness session the caller names for the run to continue, resumed while its record stands in place of
  /// the one its role keeps.
  pub resume: Option<String>,
  /// The words the run goes out with instead where the session `resume` names cannot be resumed.
  pub resume_else: Option<String>,
  /// Why the session `resume` names is not resumed: handed in where the caller knows its cache cannot be read,
  /// and left by [`opens`] only where the run went out on `resume_else` in its place.
  pub passed_over: Option<&'static str>,
  /// Whether a run naming no session opens a new one rather than resuming the session its agent kept.
  pub fresh: bool,
  /// The send's own word about the session it goes on, `auto` where the send names none or its caller is no
  /// role session's send. Where it names a session or asks a fresh one, it wins over `resume` and `fresh`
  /// (docs/sessions.md, 「A role's session」).
  pub asked: agent_session::Resume,
}

/// A new session for a run, which a later run resumes only where the run's role keeps sessions.
pub fn new_session() -> String {
  uuid::Uuid::new_v4().to_string()
}

/// Where the program of a command keeps its record: under the configuration directory its environment
/// names, or the machine's own.
pub fn records_home(ground: &Ground, command: &Command) -> PathBuf {
  command
    .env
    .get("CLAUDE_CONFIG_DIR")
    .cloned()
    .flatten()
    .filter(|dir| !dir.is_empty())
    .map_or_else(|| ClaudeCode::machine_config_dir(&ground.machine()), PathBuf::from)
}

/// The record a run apart writes, by the session it opens.
pub fn record_of(ground: &Ground, command: &Command, session: &str) -> PathBuf {
  ClaudeCode::records_under(&records_home(ground, command), Path::new(&command.cwd), session).swap_remove(0)
}

/// What the pane of a run is handed: what a pane running its line's command is handed by name, and every
/// variable the line set for the run over the launcher's own environment — its login, its thinking, a
/// gateway's road and the run's own settings — and never the rest of that environment.
pub fn pane_environment(
  process: &BTreeMap<String, String>,
  command: &Command,
  name: &str,
) -> BTreeMap<String, String> {
  let mut env = line_environment(command, name, None);

  for (variable, value) in &command.env {
    if let Some(value) = value
      && process.get(variable) != Some(value)
    {
      env.entry(variable.clone()).or_insert_with(|| value.clone());
    }
  }

  env
}

/// One run apart, to its ending: refused before anything stands where the job guard refuses its command,
/// its tool token issued for it and taken back once it ends, its session the one `opens` settles for it, and
/// the send put into a pane of its own on this machine's herdr, its record handed to `watch` as it is
/// written. A run whose role keeps sessions keeps the session it answered on, save one its send asked fresh,
/// which leaves no session a later run of that key resumes.
pub async fn run<W: Watch>(ground: &Ground, mut apart: Apart<'_>, watch: &mut W) -> Result<Ending, String> {
  let herdr = ground
    .herdr
    .clone()
    .ok_or_else(|| format!("{}: this machine names no herdr to open the run's pane on", apart.line))?;
  let kept = opens(ground, &mut apart).await;

  if let (Some(why), Some(named)) = (apart.passed_over, &apart.resume) {
    let note = DOOR_WORDS.notes.passed_over.replace("{session}", named).replace("{why}", why);

    println!("agency: {}: {note}", apart.agent);
    watch.note(&note).await;
  }

  let line = apart.line;
  let session = apart.session.clone();
  let opened_at = now_ms();
  let fold = Folding {
    agent: apart.agent,
    role: apart.role,
    line: apart.line,
    provider: apart.provider,
    command: apart.command.clone(),
    model: apart.model.clone(),
    effort: apart.effort.clone(),
    account: apart.account.clone(),
    parent: apart.parent.clone(),
    root: apart.root.clone(),
  };
  let ended = crate::on_heap(|| run_on(ground, herdr.clone(), apart, watch)).await;

  if let Some(key) = &kept {
    let kept = match &ended {
      Ok(Ending::Answered { reply, .. }) => {
        let answered = apart_sessions::Answered {
          at: now_ms(),
          opened_at,
          context_tokens: reply.context_tokens,
          context_share: reply.context_ratio,
        };

        apart_sessions::keep(&ground.db, key, &session, answered).await
      }
      _ => apart_sessions::give_back(&ground.db, &session).await,
    };

    if let Err(why) = kept {
      eprintln!("{line}: the session it ran on was not kept: {why:?}");
    }

    if let Ok(Ending::Answered { reply, .. }) = &ended {
      let warm = fold.warm(&session);
      let cwd = fold.command.cwd.clone();

      fold.fold(ground, herdr, &session, reply.context_ratio).await;
      remember_warm(ground, warm, &cwd).await;
    }
  }

  ended
}

/// The key a role session's command stands under, with the tools its line shows and its role's bundles as they
/// are now.
pub async fn session_key(
  ground: &Ground,
  line: &str,
  role: &str,
  command: &Command,
) -> Result<String, Fault> {
  let shown = crate::lines::plugged::current(ground).await.shown(line);
  let bundles = crate::role_agents::bundles_at(&ground.db, role, Some(&command.cwd)).await?;

  Ok(apart_sessions::key(line, command, &records_home(ground, command), &shown, &bundles))
}

// Why a named session is not resumed: its record is gone or, where words stand in for it, its cache cannot be
// read or a new session costs less than writing its cooled conversation again.
fn why_not_resumed(
  apart: &Apart<'_>,
  record: &Path,
  stood_in: bool,
  cache_lost: Option<&'static str>,
) -> Option<&'static str> {
  if !record.is_file() {
    return Some(&DOOR_WORDS.notes.record_missing);
  }

  if !stood_in {
    return None;
  }

  cache_lost.or_else(|| {
    reopens(apart.provider, &apart.model, record, now_ms())
      .then_some(DOOR_WORDS.notes.cache_expired.as_str())
  })
}

/// Settle the session a run goes on, written into its command and its `session`, and give back the key its
/// answer would be kept under, where its role keeps sessions at its folder: a session the send named, or the
/// start named where the send asks nothing of its own, while its record stands; the words that answer for a
/// session the start named whose record is gone, whose cache cannot be read or which costs less opened anew;
/// the valid session kept for the key where no session is named and none is refused; and where the send asked fresh, none of these and no key at all, so the run
/// takes no kept session and leaves no session a later run of that key resumes (docs/sessions.md, 「A role's
/// session」).
pub async fn opens(ground: &Ground, apart: &mut Apart<'_>) -> Option<apart_sessions::SessionKey> {
  let goes =
    apart_sessions::goes(&apart.asked, apart.resume.clone(), apart.resume_else.clone(), apart.fresh);
  let keeps = (goes.takes_kept || goes.keeps_after)
    && apart_sessions::setting(&ground.db, apart.role, &apart.command.cwd).await.keeps();
  let kept = match keeps {
    true => match session_key(ground, apart.line, apart.role, &apart.command).await {
      Ok(command) => Some(apart_sessions::SessionKey {
        agent: apart_sessions::agent_at(&ground.db, apart.role, &apart.command.cwd).await,
        role: apart.role.to_owned(),
        path: apart.command.cwd.clone(),
        provider: apart.provider.to_owned(),
        model: apart.model.clone(),
        effort: apart.effort.clone(),
        account: apart.account.clone(),
        command,
      }),
      Err(why) => {
        eprintln!("{}: its session's key could not be read, so it keeps no session: {why:?}", apart.line);
        None
      }
    },
    false => None,
  };

  let cache_lost = apart.passed_over.take();
  let lost = goes.named.as_ref().and_then(|named| {
    let record = record_of(ground, &apart.command, named);

    why_not_resumed(apart, &record, goes.instead.is_some(), cache_lost)
  });
  let named = goes.named.clone().filter(|_| lost.is_none());

  if let Some(named) = named {
    apart.command.args = resumed_command(&apart.command.args, &named);
    apart.session = named;
  } else if goes.named.is_some()
    && let Some(instead) = goes.instead.clone()
  {
    // The named session is not resumed: a new one opens on the words that carry what it held.
    apart.prompt = instead;
    apart.passed_over = lost;
  } else if goes.takes_kept
    && let Some(key) = kept.as_ref()
  {
    match apart_sessions::take(&ground.db, key, now_ms()).await {
      Ok(Some(held)) if record_of(ground, &apart.command, &held).is_file() => {
        apart.command.args = resumed_command(&apart.command.args, &held);
        apart.session = held;
      }
      Ok(_) => {}
      Err(why) => {
        eprintln!("{}: its kept session could not be read, so it opens a new one: {why:?}", apart.line)
      }
    }
  }

  kept
}

// The session a run kept remembered as its agent's warm one, where the agent it was let in on keeps its cache
// warm (docs/keepalive-schedule.md, 「An agent's kept session」): the run still holds its slot at its folder,
// which names the agent. An agent that does not keep its cache warm has nothing remembered of it.
async fn remember_warm(ground: &Ground, warm: crate::keepalive::agents::Warm, cwd: &str) {
  let seat = crate::role_agents::seated_at(&ground.db, Some(&warm.role), Some(cwd)).await;

  match seat {
    Ok(Some(agent)) if agent.keeps_cache => {
      crate::keepalive::agents::remember(crate::keepalive::agents::Warm {
        agent: agent.name,
        ..warm
      });
    }
    Ok(Some(agent)) => {
      crate::keepalive::agents::forget(&agent.name);
    }
    Ok(None) => {}
    Err(why) => eprintln!("{}: the agent its run was let in on could not be read: {why:?}", warm.role),
  }
}

/// One warm ping of an agent's kept session (docs/keepalive-schedule.md, 「An agent's kept session」): one
/// more send into the session on the command its run went out on, the keepalive's word, the session held
/// while it goes. A ping that answered leaves the session valid from that moment; one that did not, or that
/// found the session held, leaves it as it stood. Whether it answered.
pub async fn ping(ground: &Ground, warm: &crate::keepalive::agents::Warm) -> bool {
  let Some(herdr) = ground.herdr.clone() else {
    eprintln!("keepalive {}: this machine names no herdr to open the ping's pane on", warm.agent);

    return false;
  };

  match apart_sessions::take_for_ping(&ground.db, &warm.session).await {
    Ok(true) => {}
    Ok(false) => return false,
    Err(why) => {
      eprintln!("keepalive {}: its session could not be taken: {why:?}", warm.agent);

      return false;
    }
  }

  let mut command = warm.command.clone();

  command.args = resumed_command(&command.args, &warm.session);

  let ping = Apart {
    agent: &warm.run_name,
    role: &warm.role,
    line: &warm.line,
    provider: &warm.provider,
    title: DOOR_WORDS.keepalive_title.clone(),
    command,
    session: warm.session.clone(),
    prompt: policy::keepalive::KEEPALIVE.prompt.clone(),
    model: warm.model.clone(),
    effort: warm.effort.clone(),
    account: warm.account.clone(),
    parent: warm.parent.clone(),
    root: warm.root.clone(),
    run: None,
    resume: None,
    resume_else: None,
    passed_over: None,
    fresh: false,
    asked: agent_session::Resume::Auto,
  };
  let answered = matches!(run_on(ground, herdr, ping, &mut Quiet).await, Ok(Ending::Answered { .. }));
  let given = match answered {
    true => {
      println!("keepalive {} {}: warmed", warm.agent, warm.session);
      apart_sessions::warmed(&ground.db, &warm.session, now_ms()).await
    }
    false => {
      eprintln!(
        "keepalive {} {}: the ping did not answer, the session stands as it was",
        warm.agent, warm.session
      );
      apart_sessions::give_back(&ground.db, &warm.session).await
    }
  };

  if let Err(why) = given {
    eprintln!("keepalive {}: the session it pinged was not given back: {why:?}", warm.agent);
  }

  answered
}

/// What a run's fold goes out with: the run's own line, command, road and login, on the session it kept.
struct Folding<'a> {
  agent: &'a str,
  role: &'a str,
  line: &'a str,
  provider: &'a str,
  command: Command,
  model: String,
  effort: String,
  account: Option<String>,
  parent: Option<String>,
  root: Option<String>,
}

impl Folding<'_> {
  // What a warm ping of the session this run kept would go out on: the run as it went out, under no agent
  // yet.
  fn warm(&self, session: &str) -> crate::keepalive::agents::Warm {
    crate::keepalive::agents::Warm {
      agent: String::new(),
      session: session.to_owned(),
      role: self.role.to_owned(),
      provider: self.provider.to_owned(),
      model: self.model.clone(),
      line: self.line.to_owned(),
      run_name: self.agent.to_owned(),
      effort: self.effort.clone(),
      account: self.account.clone(),
      command: self.command.clone(),
      parent: self.parent.clone(),
      root: self.root.clone(),
    }
  }

  /// The session a run kept folded, where its send left it at or past its role's compaction threshold
  /// (docs/sessions.md, 「Session compaction」): one more send into the same session on the same command, the
  /// fold word, before the run gives its slot back. A fold that compacted leaves the session kept and valid
  /// with its context unread; one that did not leaves it as it stood. Nothing here fails the run.
  async fn fold(self, ground: &Ground, herdr: Herdr, session: &str, share: Option<f64>) {
    let line = self.line;
    let taken = match apart_sessions::take_for_fold(&ground.db, self.role, session, share).await {
      Ok(Some(taken)) => taken,
      Ok(None) => return,
      Err(why) => {
        eprintln!("{line}: whether its session is due a fold could not be read: {why:?}");
        return;
      }
    };
    let mut command = self.command;

    command.args = resumed_command(&command.args, &taken);

    let mut tail = Tail::at_end(record_of(ground, &command, &taken));
    let from = tail.count();
    let fold = Apart {
      agent: self.agent,
      role: self.role,
      line,
      provider: self.provider,
      title: DOOR_WORDS.fold_title.clone(),
      command,
      session: taken.clone(),
      prompt: FOLD_WORD.to_owned(),
      model: self.model,
      effort: self.effort,
      account: self.account,
      parent: self.parent,
      root: self.root,
      run: None,
      resume: None,
      resume_else: None,
      passed_over: None,
      fresh: false,
      asked: agent_session::Resume::Auto,
    };
    let ended = run_on(ground, herdr, fold, &mut Quiet).await;
    let compacted = compacted_since(tail.look(), from);

    // Whatever a consumer sent the session to hold is folded away once the fold reached it, or may have.
    if compacted || ended.is_ok() {
      ground.events.publish(SessionFolded {
        session: taken.clone(),
      });
    }

    let given = if compacted {
      println!("compact {line} {taken}: compacted");
      apart_sessions::folded(&ground.db, &taken, now_ms()).await
    } else {
      eprintln!("compact {line} {taken}: no compacted marker, the session stands as it was");
      apart_sessions::give_back(&ground.db, &taken).await
    };

    if let Err(why) = given {
      eprintln!("{line}: the session it folded was not given back: {why:?}");
    }
  }
}

/// The place of a run's own its hooks write into, where its line holds a send's end (docs/agent-control.md,
/// 「What a resident send reads」): a pane of its own stands in no agent's place, so the stop hook would have no
/// run to hold. Named after the run's agent and session and marked as a thrown-away place, so the sweep as a
/// server starts takes down one its process left behind. The place's settings are the command's own with the
/// status line and hooks over them; the command handed back names them in place of its own. None for a line
/// that holds nothing.
pub fn hooks_place(
  ground: &Ground,
  apart: &Apart<'_>,
  max_subagents: u64,
) -> Result<Option<(String, Vec<String>)>, String> {
  place_ready(ground, apart.line, apart.agent, &apart.session, &apart.command, max_subagents)
}

/// The place a run apart of `line` on `agent`'s `session` goes into, made ready as [`hooks_place`] makes it: its
/// folder and record, and its settings written from `command`'s own; the place's name and the command naming them.
/// A run of a line that holds nothing has a place with the status line alone where it goes out on a token, whose
/// account's windows are read off it. A run put in again makes it ready afresh, since a send of the same session
/// ending before it may have taken the place down as it came up (docs/sessions.md, 「A program gone before it
/// stands is put in again」).
pub fn place_ready(
  ground: &Ground,
  line: &str,
  agent: &str,
  session: &str,
  command: &Command,
  max_subagents: u64,
) -> Result<Option<(String, Vec<String>)>, String> {
  let holds_stops = RUN_LINES.holds_stops(line);
  let on_token = command
    .env
    .get("CLAUDE_CODE_OAUTH_TOKEN")
    .is_some_and(|token| token.as_ref().is_some_and(|t| !t.is_empty()));

  if !holds_stops && !on_token {
    return Ok(None);
  }

  let mut args = command.args.clone();
  let named = args
    .iter()
    .position(|arg| arg == "--settings")
    .map(|at| at + 1)
    .filter(|at| *at < args.len());

  if holds_stops && named.is_none() {
    return Err(format!("{line}: the run's command names no settings to hold its stops by"));
  }

  let session = agent_session::SessionId(format!("{agent}@{session}"));
  let name = crate::apart_places::place_name(&session);

  crate::apart_places::mark(ground, &name, &session, None)?;

  let given = named
    .map(|at| read_settings(&Path::new(&command.cwd).join(&args[at])))
    .unwrap_or_default();
  let place = Place::of(&ground.roots.data, &name);
  let tree = status_root(ground);
  let written = if holds_stops {
    let holds = Holds {
      max_subagents,
      ..Holds::of_line(line)
    };

    write_place_settings(&place.path, given, &tree, holds)
  } else {
    write_status_settings(&place.path, given, &tree)
  };
  let settings = written.map_err(|why| why.detail)?.to_string_lossy().into_owned();

  match named {
    Some(at) => args[at] = settings,
    None => args.extend(["--settings".to_owned(), settings]),
  }

  Ok(Some((name, args)))
}

// The run on the session settled for it.
async fn run_on<W: Watch>(
  ground: &Ground,
  herdr: Herdr,
  apart: Apart<'_>,
  watch: &mut W,
) -> Result<Ending, String> {
  let name = apart
    .run
    .clone()
    .unwrap_or_else(|| format!("{}-{}", apart.line, apart.session.chars().take(8).collect::<String>()));
  let mut env = pane_environment(ground.env(), &apart.command, &name);

  if let Some(why) = launch_refusal(apart.line, &apart.command.args, &env, &ground.machine()) {
    return Err(why);
  }

  // A pane handed a folder that is not there starts its program in the home instead, whose record is not
  // the one the run is read from.
  if !Path::new(&apart.command.cwd).is_dir() {
    return Err(format!("{}: the run's folder {} is not there", apart.line, apart.command.cwd));
  }

  let resident = harness_providers::provider("claude-code")
    .and_then(|declared| declared.declared().resident.as_ref())
    .ok_or_else(|| "Claude Code stands no resident program".to_owned())?;
  let token = run_token(ground, &apart, &env).await?;

  if let Some(token) = &token {
    env.insert(token::TOKEN_VARIABLE.to_owned(), token.clone());
  }

  let max_subagents = crate::notice_settings::max_subagents(&ground.db).await;
  let hooks = match hooks_place(ground, &apart, max_subagents) {
    Ok(hooks) => hooks,
    Err(why) => {
      if let Some(token) = &token {
        token::revoke(ground, token).await;
      }

      return Err(why);
    }
  };
  // What the place is made ready again from where the run is put in again.
  let (line, agent, session, command) =
    (apart.line, apart.agent, apart.session.clone(), apart.command.clone());

  ready_named_config(&apart).await;

  let send = resident_send(ground, herdr, apart, Words { name, env }, &hooks, resident);
  let hooks_place = hooks.as_ref().map(|(name, _)| Place::of(&ground.roots.data, name));

  // The run goes into its hooks' place before its words go in, so the prompt the program takes is the bot's.
  begin_hooks_run(hooks_place.as_ref(), &send);

  let ended = put_until_ready(ground, &send, watch, || {
    // A send of the same session ending as this one came up may have taken its place down, the settings the
    // command names with it: the place is made ready again before the run goes out once more.
    if hooks.is_some()
      && let Err(why) = place_ready(ground, line, agent, &session, &command, max_subagents)
    {
      eprintln!("{}: its place was not made ready again: {why}", send.name);
    }

    begin_hooks_run(hooks_place.as_ref(), &send);
  })
  .await;

  if let Some(token) = &token {
    token::revoke(ground, token).await;
  }

  if let Some((place, _)) = &hooks {
    crate::apart_places::end(ground, place).await;
  }

  ended
}

// The session token the run's program is issued, none where the tool host issues none.
async fn run_token(
  ground: &Ground,
  apart: &Apart<'_>,
  env: &BTreeMap<String, String>,
) -> Result<Option<String>, String> {
  let deadline = u64::try_from(now_ms()).unwrap_or_default() + TOKEN_BACKSTOP.as_millis() as u64;
  crate::on_heap(|| {
    token::issue_for_run(
      ground,
      apart.line,
      apart.agent,
      &apart.command.cwd,
      env,
      Some((apart.provider, apart.model.as_str())),
      deadline,
    )
  })
  .await
  .map_err(|why| why.detail)
}

async fn ready_named_config(apart: &Apart<'_>) {
  // A program brought up on a configuration directory nobody has opened before stops on its first-run
  // screens before it reads a word; the machine's own login keeps its configuration in the home.
  let configured = apart
    .command
    .env
    .get("CLAUDE_CONFIG_DIR")
    .cloned()
    .flatten()
    .filter(|dir| !dir.is_empty());

  if let Some(dir) = configured {
    ready_config(config_file(Path::new(&dir)), None).await;
  }
}

// The name a run goes out under and the variables it is handed.
struct Words {
  name: String,
  env: BTreeMap<String, String>,
}

// The send the run goes out as, in a pane of its own.
fn resident_send(
  ground: &Ground,
  herdr: Herdr,
  apart: Apart<'_>,
  words: Words,
  hooks: &Option<(String, Vec<String>)>,
  resident: &policy::providers::Resident,
) -> ResidentRun {
  let Words { name, env } = words;
  let own = own_unit(ground.env());
  // The place travels on the seat, so the door reads what the program writes into it.
  let own_place = hooks.as_ref().map(|(name, _)| OwnPlace {
    path: Place::of(&ground.roots.data, name).path,
    hooks: RUN_LINES.holds_stops(apart.line),
  });
  let seat = Seat::Own(herdr, own_place);
  ResidentRun {
    name,
    title: apart.title,
    seat,
    cwd: apart.command.cwd.clone(),
    command: hooks.as_ref().map_or_else(|| apart.command.args.clone(), |(_, args)| args.clone()),
    env,
    prompt: apart.prompt,
    session: apart.session,
    identity: Identity {
      agent: None,
      root: apart.root.or_else(|| Some(execution_root(own.as_deref().unwrap_or_default()))),
      parent: apart.parent.or(own),
      role: Some(apart.role.to_owned()),
      model: Some(apart.model),
      effort: (!apart.effort.is_empty()).then_some(apart.effort),
    },
    line: apart.line.to_owned(),
    provider: apart.provider.to_owned(),
    lead: RESIDENT_RUN.apart_lead.clone(),
    // A run apart works in a folder of its line's own or one made for it, and a line told to ask no
    // permission there trusts the folder by the same decision.
    trusts_folder: true,
    ends_what_it_starts: true,
    clock: None,
    interrupt: interrupt_of(resident),
    timings: Timings::default(),
  }
}

fn begin_hooks_run(place: Option<&Place>, send: &ResidentRun) {
  if let Some(place) = place
    && let Err(why) = begin_run(&place.path, &send.name, &send.title, now_ms(), run_variables(&send.env))
  {
    eprintln!("{}: the place its hooks write into: {why}", send.name);
  }
}

// The send put in, and put in again while its pane goes away before its program stands ready: it took no word
// of the send, so it is put in after a wait, unless its caller stops it meanwhile.
async fn put_until_ready<W: Watch>(
  ground: &Ground,
  send: &ResidentRun,
  watch: &mut W,
  make_ready: impl Fn(),
) -> Result<Ending, String> {
  let mut ended = put(ground, send, watch).await;
  let mut tries = 0;

  while let Some(after) = put_again(&ended, tries) {
    if watch.stopping() {
      break;
    }

    tries += 1;
    watch
      .note(&policy::fill_marks(
        &DOOR_WORDS.notes.unready_again,
        &[("seconds", &after.as_secs().to_string())],
      ))
      .await;
    tokio::time::sleep(after).await;

    if watch.stopping() {
      break;
    }

    make_ready();
    ended = put(ground, send, watch).await;
  }

  ended
}

/// How long a run is waited on before it is put in again, where its pane went away before its program stood
/// ready: it took no word of the send, so putting it in again repeats nothing, and the program its session last
/// ran in may still be ending, as one let go after a restart picked its send up (docs/sessions.md, 「A program
/// gone before it stands is put in again」). None for any other ending, and once the policy's waits are spent.
pub fn put_again(ended: &Result<Ending, String>, tries: usize) -> Option<Duration> {
  match ended {
    Ok(Ending::Vanished { unready: true, .. }) => {
      RESIDENT_RUN.unready_again_ms.get(tries).map(|ms| Duration::from_millis(*ms))
    }
    _ => None,
  }
}

/// How a run ended, as its run log's end says it: its answer where it gave one, why its words never became
/// a send where they did not, and otherwise the word its ending goes by or why it never got under way.
pub fn said(ended: &Result<Ending, String>) -> Result<&str, &str> {
  match ended {
    Ok(Ending::Answered { reply, .. }) => Ok(&reply.text),
    Ok(Ending::Errored { error, .. }) => Err(error),
    Ok(Ending::Unsubmitted { why, .. })
    | Ok(Ending::Stalled { why, .. })
    | Ok(Ending::ProgramLost { why, .. })
    | Ok(Ending::SilentPeer { why, .. }) => Err(why),
    Ok(other) => Err(other.word()),
    Err(why) => Err(why),
  }
}

/// A run's ending in the words a walk of logins reads: its reply where it answered, and otherwise what kept
/// it from answering — the program's own error read as a login's failure where it is one, a stop, the pane
/// or the program failing under it, a person's question, or a run that ended with no answer. `key` names the
/// run, which a gone login's failure names.
pub fn answered(ending: Ending, key: &str) -> Result<Reply, Failure> {
  let died = |message: String| Failure::Died {
    ending: RunEnding::Exit { code: 1 },
    said: None,
    message,
  };

  match ending {
    Ending::Answered { reply, .. } => Ok(*reply),
    Ending::Errored { error, kind } => Err(of_errored(&error, kind.as_deref(), key)),
    Ending::Stopped { .. } => Err(Failure::Stopped),
    Ending::Vanished { .. } => Err(Failure::Transport {
      message: format!("{key}: the run's pane went away under it"),
    }),
    // The program the run was put into failed under it, as a pane gone does: the road and the work are
    // not what failed.
    Ending::ProgramLost { why, .. } | Ending::SilentPeer { why, .. } => Err(Failure::Transport {
      message: format!("{key}: {why}"),
    }),
    Ending::Blocked { .. } => Err(Failure::Person),
    Ending::Untrusted { folder, config, .. } => Err(Failure::Untrusted { folder, config }),
    Ending::Overran { .. } => Err(died(format!("{key}: the run was cut on its caller's verdict"))),
    Ending::Stalled { why, .. } => Err(died(format!("{key}: {why}"))),
    Ending::Silent { .. } => {
      Err(died(format!("{key}: the run came back to rest with no answer in its record")))
    }
    Ending::Unsubmitted { why, .. } => {
      Err(died(format!("{key}: the program never took the run's words: {why}")))
    }
  }
}
