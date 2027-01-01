//! The resident program a send goes into, stood before the send and cut short when it must be
//! (docs/agent-control.md, 「One standing pane per agent」, 「When a program will not come to rest」,
//! 「Stopping, falling back and standing up again」). The launcher writes the program into the agent's
//! place and the head standing in its pane starts what it finds; the two talk through the place's files
//! and neither reaches into the other's process.

use std::time::Duration;

use agent_host::place::RunningProgram;
use herdr::Fault;
use policy::handoff::HANDOFF;
use policy::resident_run::RESIDENT_RUN;
use serde::Deserialize;
use serde_json::json;
use tokio::time::Instant;

use super::looks::{GoneConfirm, Look, pane_listed, send_keys, status_of};
use super::node_take::Unheard;
use super::place_run::{read_run, run_variables};
use super::surface::{Execution, SurfaceSend};
use crate::lines::place::{Place, Program, token_of};
use crate::lines::token;
use crate::now_ms;
use crate::person_nodes::wait_bound_of;
use crate::places::Ground;
use crate::places::home::{Home, Standing};
use crate::supervisor_run::own_rooms::live_place_room;
use crate::verbs::{DATA_ROOT, step_recall};
use crate::watches::links::{HEARD_WITHIN_MS, link_heard, link_since};

// How far back the starts of a place are remembered, and how many within it make a program one in a
// loop.
const RECENT_WINDOW_MS: i64 = 5 * 60_000;
const LOOPING_STARTS: usize = 6;
// How often one place may be rebuilt.
const REBUILD_EVERY_MS: i64 = 60_000;

/// How a working send of the program is cut short: keys its surface reads as an interruption, which
/// leave its session usable, or — where no interrupt has been measured — the program ended, which its
/// loop answers by starting it again on the same session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Interrupt {
  Keys(Vec<String>),
  EndProgram,
}

/// A program standing, and where its words go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stood {
  pub pane: String,
  pub restarted: bool,
}

#[derive(Deserialize)]
struct StartFailure {
  identity: String,
  at: i64,
  reason: String,
}

fn fault(code: &str, message: String) -> Fault {
  Fault {
    code: code.to_owned(),
    message,
  }
}

// Whether the program `identity` names is in a loop or rests after one: its own starts, never those of a
// program it was written in place of.
fn looping(running: Option<&RunningProgram>, identity: &str, now: i64) -> bool {
  running.filter(|running| running.identity == identity).is_some_and(|running| {
    running.resting_since.is_some()
      || running.recent.iter().filter(|at| now - (**at as i64) < RECENT_WINDOW_MS).count() >= LOOPING_STARTS
  })
}

// The place torn down so it stands fresh: the program ended, its pane closed — the head and its loop go
// with it — and its start history cleared, so the pane the next stand makes starts it at once, on the
// command that resumes its session. At most once a minute per place; answers whether it was done.
async fn rebuild(place: &Place, home: &Home, pane: Option<&str>) -> bool {
  let stamp = place.path.join("rebuilt.json");
  let last: Option<serde_json::Value> = agent_host::disk::read_json(&stamp);

  if now_ms() - last.and_then(|last| last.get("at").and_then(serde_json::Value::as_i64)).unwrap_or(0)
    < REBUILD_EVERY_MS
  {
    return false;
  }

  let _ = agent_host::disk::private_dir(&place.path).and_then(|()| {
    agent_host::disk::publish_bytes(&stamp, json!({ "at": now_ms() }).to_string().as_bytes())
  });

  let running = place.running();

  if let Some(up) = place.program_alive() {
    place.end(up.pid).await;
  }

  if let Some(running) = &running {
    let cleared = RunningProgram {
      pid: 0,
      birth: None,
      recent: vec![],
      pending_until: None,
      resting_since: None,
      ..running.clone()
    };
    let _ = agent_host::place::Place(place.path.clone()).record_running(&cleared);
  }

  if let Some(pane) =
    running.as_ref().and_then(|running| running.pane_id.clone()).or(pane.map(str::to_owned))
  {
    let _ = home.herdr.call("pane.close", json!({ "pane_id": pane }), None).await;
  }

  eprintln!(
    "{}: its resident program would not stand ({}); the place was rebuilt",
    home.agent,
    running.as_ref().map_or_else(
      || "never started".to_owned(),
      |running| format!(
        "{} starts in five minutes",
        running.recent.iter().filter(|at| now_ms() - (**at as i64) < RECENT_WINDOW_MS).count()
      )
    )
  );

  true
}

// How long a thrown-away session's place's session token may stand where nothing takes it back first: the
// token is taken back as the session ends, and this is only the tool host's own sweep past that.
const RECORD_BACKSTOP: Duration = Duration::from_secs(24 * 3_600);

/// The program the send needs, standing. A place already running it is left as it is, and so is one
/// running another program while its record says a send of it works. A different program is written and
/// the one standing ended, which the loop answers by starting the new one in the
/// same pane; a pane that is not there is stood up. The send then waits for the program to be up, for
/// its start failure to be written, or for `stop` to say the send was stopped, however long that takes.
/// A program in a start loop has its place rebuilt and is waited on once more; one still in a loop
/// after that is not coming up. A head pane herdr says is gone is stood again once, since nothing in a pane
/// that is not there starts the program; one gone again after that is not coming up. A program about to be
/// written is handed its session token first, and a tool host that does not answer refuses the send before
/// anything is written. The token's record is issued from the program's own environment with the run's
/// variables of `run_env` laid over it: a program's environment holds no send's variables, and the role a run
/// holds and the record its caller named stand among them, so a record
/// issued from the program's environment alone would hold none of its role's bundles. A place on a node whose
/// link drops meanwhile waits for it, within the bound a send waits for its node. `road` names the
/// provider and model the send goes out on, for the record's `reads` label. Before anything, the apps the
/// program's person reaches are resolved again for the send. `first` is the prompt to be put in and its session:
/// where a live talk's program here has to be started, what that prompt calls up is asked beside the start.
#[allow(clippy::too_many_arguments)]
pub async fn stand_resident<F, Fut>(
  ground: &Ground,
  place: &Place,
  home: &Home,
  program: &Program,
  run_env: &std::collections::BTreeMap<String, String>,
  line: &str,
  road: Option<(&str, &str)>,
  first: Option<(&str, &str)>,
  poll: Duration,
  stop: F,
) -> Result<Stood, Fault>
where
  F: Fn() -> Fut,
  Fut: Future<Output = bool>,
{
  resolve_apps(ground, place, home, run_env, line).await;

  let mut standup = Standup {
    place,
    home,
    every: poll,
    stop,
    gap: place.node().map(|node| Unheard::new(&node, wait_bound_of(&home.agent))),
    since: place.node().and_then(|node| link_since(place.data_root(), &node)),
    dropped: false,
  };

  if let Some(stood) = left_working(&mut standup, program).await? {
    return Ok(stood);
  }

  let standing = place.program();
  let mut written = program.clone();

  if standing
    .as_ref()
    .is_none_or(|standing| standing.identity != program.identity || token_of(standing).is_none())
  {
    hand_token(
      ground,
      place,
      &mut written,
      Issue {
        home,
        run_env,
        line,
        road,
      },
    )
    .await?;
  }

  if let Some((prompt, session)) = first
    && live_place_room(&home.agent).is_some()
    && place.node().is_none()
    && !place.program_alive().is_some_and(|up| up.identity == program.identity)
  {
    ask_ahead(ground, place, &written, standing.as_ref(), run_env, (prompt, session)).await;
  }

  let restarted = write_program(ground, place, &written).await?;

  standup.until_up(ground, &written, restarted).await
}

async fn resolve_apps(
  ground: &Ground,
  place: &Place,
  home: &Home,
  run_env: &std::collections::BTreeMap<String, String>,
  line: &str,
) {
  // The apps the program's person reaches, resolved again as each send begins, so a setting changed while the
  // session stands holds from this send; a chat session in a room is told of a change (docs/tools.md, 「The apps
  // a person reaches」).
  let room = run_env.get("BMO_RUN_CHAT").and_then(|chat| chat.trim().parse::<i64>().ok());

  crate::apps::send_begins(
    ground,
    &place.path,
    &home.agent,
    room.filter(|_| line == crate::lines::chat::LINE),
  )
  .await;
}

// The program left standing for a send of it that works.
async fn left_working<F, Fut>(
  standup: &mut Standup<'_, F>,
  program: &Program,
) -> Result<Option<Stood>, Fault>
where
  F: Fn() -> Fut,
  Fut: Future<Output = bool>,
{
  let place = standup.place;
  // A program is stood afresh only between its sends: one whose own record says a send works is left
  // standing, the send asking for it going in as it stands, and the next stand after that send replaces it.
  if let Some(up) = place.program_alive()
    && up.identity != program.identity
    && super::inbox::run_working(&place.path)
  {
    let pane = match up.pane_id {
      Some(pane) => pane,
      None => standup.home().await?.head_pane,
    };

    return Ok(Some(Stood {
      pane,
      restarted: false,
    }));
  }

  Ok(None)
}

// Whose token a program is issued: its home, its run's variables, its line and its road.
struct Issue<'a> {
  home: &'a Home,
  run_env: &'a std::collections::BTreeMap<String, String>,
  line: &'a str,
  road: Option<(&'a str, &'a str)>,
}

// The program about to be written handed its session token.
async fn hand_token(
  ground: &Ground,
  place: &Place,
  written: &mut Program,
  issue: Issue<'_>,
) -> Result<(), Fault> {
  let Issue {
    home,
    run_env,
    line,
    road,
  } = issue;
  let program = written.clone();
  let checkout = token::record_checkout(ground, &place.path, &program.command.cwd.to_string_lossy());
  let deadline = u64::try_from(now_ms()).unwrap_or_default() + RECORD_BACKSTOP.as_millis() as u64;
  // A room's own program is the supervisor's, whose token it holds (docs/supervisors.md, 「A room with a
  // program of its own」).
  let holder = crate::supervisor_run::own_rooms::supervisor_of(&home.agent);
  let issued = token::issue_for_program(
    ground,
    line,
    holder,
    &place.path,
    &checkout,
    &program.command.env,
    run_env,
    road,
    deadline,
  )
  .await
  .map_err(|refused| fault("tool-host-down", refused.detail))?;

  if let Some(issued) = issued {
    for command in std::iter::once(&mut written.command).chain(written.restart.as_mut()) {
      command.env.insert(token::TOKEN_VARIABLE.to_owned(), issued.clone());
    }
  }

  Ok(())
}

// What the prompt calls up asked beside the start of the program.
async fn ask_ahead(
  ground: &Ground,
  place: &Place,
  written: &Program,
  standing: Option<&Program>,
  run_env: &std::collections::BTreeMap<String, String>,
  (prompt, session): (&str, &str),
) {
  let mut env = written.command.env.clone();

  if let Some(token) = token_of(written).or_else(|| standing.and_then(token_of)) {
    env.insert(token::TOKEN_VARIABLE.to_owned(), token.to_owned());
  }

  env.extend(run_variables(run_env));
  env
    .entry(DATA_ROOT.to_owned())
    .or_insert_with(|| ground.roots.data.to_string_lossy().into_owned());

  for name in ["PATH", "HOME"] {
    if let Some(value) = ground.env().get(name) {
      env.entry(name.to_owned()).or_insert_with(|| value.clone());
    }
  }

  let payload = json!({ "session_id": session, "prompt": prompt, "cwd": written.command.cwd });

  crate::on_heap(|| step_recall::ahead(&place.path, &payload, env)).await;
}

// The program written into its place, the token it replaces given up; whether the one standing was ended.
async fn write_program(ground: &Ground, place: &Place, written: &Program) -> Result<bool, Fault> {
  let (before, restarted) = place
    .replace(written)
    .await
    .map_err(|refused| fault("program_not_written", refused.detail))?;

  // A token the place's program no longer carries is given up to the tool host, once no asynchronous call
  // asked under it still runs.
  if let Some(old) = before.as_ref().and_then(token_of)
    && Some(old) != token_of(written)
    && place.program().as_ref().and_then(token_of) != Some(old)
  {
    token::let_go(ground, old, Duration::from_secs(HANDOFF.calls_look_seconds)).await;
  }

  Ok(restarted)
}

// A program being stood, held to its node's link where its place is on one (docs/work-nodes.md, 「When a node
// drops」).
struct Standup<'a, F> {
  place: &'a Place,
  home: &'a Home,
  every: Duration,
  stop: F,
  // The count of the node's link going unheard; none for a place here.
  gap: Option<Unheard>,
  // The connection the link stood on as it was last looked at.
  since: Option<i64>,
  // Whether the link went unheard, or was made again, since the program was last written.
  dropped: bool,
}

impl<F, Fut> Standup<'_, F>
where
  F: Fn() -> Fut,
  Fut: Future<Output = bool>,
{
  // Whether the node's link is heard now, always so for a place here; the send's end once it went unheard past
  // its bound.
  fn heard(&mut self) -> Result<bool, Fault> {
    let Some(gap) = self.gap.as_mut() else { return Ok(true) };
    let heard = link_heard(self.place.data_root(), gap.node());

    if let Some(why) = gap.look(heard, Instant::now()) {
      eprintln!("{}: {why}", self.home.agent);

      return Err(fault("node_unheard", why));
    }

    if !heard && !self.dropped {
      println!("{}: waits for {}, whose link is not heard", self.home.agent, gap.node());
      self.dropped = true;
    }

    // A connection made again between two looks, never seen unheard.
    if heard {
      let since = link_since(self.place.data_root(), gap.node());

      self.dropped |= since != self.since;
      self.since = since;
    }

    Ok(heard)
  }

  async fn go_on(&self) -> Result<(), Fault> {
    if (self.stop)().await {
      return Err(fault(
        "stopped",
        format!("the send on {} was stopped while its program came up", self.home.agent),
      ));
    }

    Ok(())
  }

  // The home stood. A herdr of a node's that gives no answer is waited for while the link is not heard, and,
  // while it is, as long as a link may take to be found unheard.
  async fn home(&mut self) -> Result<Standing, Fault> {
    let mut silent_since = None;

    loop {
      let refused = match self.home.stand().await {
        Ok(stood) => return Ok(stood),
        Err(refused) => refused,
      };

      if self.gap.is_none() || !refused.unanswered() {
        return Err(refused);
      }

      if self.heard()? {
        if silent_since.get_or_insert_with(Instant::now).elapsed()
          >= Duration::from_millis(HEARD_WITHIN_MS as u64)
        {
          return Err(refused);
        }

        self.go_on().await?;
        tokio::time::sleep(self.every).await;
        continue;
      }

      silent_since = None;

      while !self.heard()? {
        self.go_on().await?;
        tokio::time::sleep(self.every).await;
      }
    }
  }

  // The program waited for until it is up, its start has failed or the send is stopped.
  async fn until_up(
    &mut self,
    ground: &Ground,
    program: &Program,
    mut restarted: bool,
  ) -> Result<Stood, Fault> {
    let place = self.place;
    // A start failure written from now on, for this program, is the answer; one written before is a head
    // that may since have been stood again on another environment.
    let asked_at = now_ms();
    let mut rebuilt = looping(place.running().as_ref(), &program.identity, now_ms())
      && rebuild(place, self.home, None).await;
    let mut restood = false;

    loop {
      let stood = self.home().await?;

      loop {
        if !self.heard()? {
          self.go_on().await?;
          tokio::time::sleep(self.every).await;
          continue;
        }

        // The signal that ended the program this one replaces may have gone with the link, so the program is
        // written again once the link is back.
        if std::mem::take(&mut self.dropped) {
          restarted |= write_program(ground, place, program).await?;
          break;
        }

        if let Some(up) = place.program_alive()
          && up.identity == program.identity
        {
          return Ok(Stood {
            pane: up.pane_id.unwrap_or(stood.head_pane),
            restarted,
          });
        }

        let failed: Option<StartFailure> =
          agent_host::disk::read_json(&place.path.join("start-failed.json"));

        if let Some(failed) = failed
          && failed.identity == program.identity
          && failed.at >= asked_at
        {
          return Err(fault(
            "program_not_started",
            format!("the resident program of {} could not be started: {}", self.home.agent, failed.reason),
          ));
        }

        self.go_on().await?;

        // A program in a start loop has its place rebuilt once, as soon as the place may be rebuilt again;
        // one that loops again after that is not coming up.
        if looping(place.running().as_ref(), &program.identity, now_ms()) {
          if rebuilt {
            return Err(fault(
              "program_not_up",
              format!(
                "the resident program of {} keeps ending as it starts, its place rebuilt once already",
                self.home.agent
              ),
            ));
          }

          if rebuild(place, self.home, Some(&stood.head_pane)).await {
            rebuilt = true;
            break;
          }
        }

        // The pane the program was to come up in is gone, on herdr's own word.
        if pane_listed(&self.home.herdr, &stood.head_pane).await == Some(false) {
          if restood {
            return Err(fault(
              "pane_gone",
              format!(
                "the pane {}'s resident program was to come up in went away twice while it was stood",
                self.home.agent
              ),
            ));
          }

          restood = true;
          break;
        }

        tokio::time::sleep(self.every).await;
      }
    }
  }
}

// How often a program coming up is looked at, and the execution whose stop gives it up.
pub(super) struct Waiting<'a> {
  pub(super) every: Duration,
  pub(super) execution: &'a Execution,
}

// The standing program a surface's send goes into, stood where it is not; given up where the send is stopped
// while the program comes up.
pub(super) async fn stand_for_send(
  ground: &Ground,
  place: &Place,
  program: &Program,
  send: &SurfaceSend,
  provider: &str,
  waiting: Waiting<'_>,
) -> Result<Stood, Fault> {
  let Waiting { every, execution } = waiting;
  crate::on_heap(|| {
    stand_resident(
      ground,
      place,
      &send.home,
      program,
      &send.run.env,
      &send.run.line,
      Some((provider, send.run.model.as_str())),
      None,
      every,
      || execution.cancelled(ground, send),
    )
  })
  .await
}

/// A working send of the place's program cut short by its surface's own interrupt. The pane stays
/// either way.
pub async fn interrupt_program(place: &Place, home: &Home, pane: &str, interrupt: &Interrupt) {
  match interrupt {
    Interrupt::Keys(keys) => {
      let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
      let _ = send_keys(&home.herdr, pane, &keys).await;
    }
    Interrupt::EndProgram => {
      end_program(place).await;
    }
  }
}

/// The place's program ended, here or through its node's link, and waited on until its process is gone; its
/// loop stands it again on the same session. Answers whether a program stood to be ended.
pub async fn end_program(place: &Place) -> bool {
  let Some(running) = place.program_alive() else { return false };

  place.end(running.pid).await;
  gone(place, &running).await;
  true
}

// A program just ended, waited on until its process is gone: until then the place still names it and
// reads it alive, and whatever reads the place next would take it for the one standing. A node whose link is
// not heard tells nothing of the process, so nothing is waited on there.
async fn gone(place: &Place, running: &RunningProgram) {
  while place.alive(running.pid, running.birth.as_deref())
    && place.node().is_none_or(|node| link_heard(place.data_root(), &node))
  {
    tokio::time::sleep(Duration::from_millis(RESIDENT_RUN.end_poll_ms)).await;
  }
}

/// When the send a person typed into the place's program began, while the program is still on it
/// (docs/agent-control.md, 「A person's typed send, read」): the record holds that send open, the program the
/// place recorded is alive and still the one recorded, and one look at its pane reads it working or waiting
/// on a question. A pane that reads anything else, is gone or does not answer, a program that ended, and a
/// send whose end was never recorded once its program rests, all answer none, so nothing outlasts the send.
pub async fn typed_run_working(place: &Place, home: &Home) -> Option<i64> {
  let started_at = super::place_run::typed_line(&place.path)?;
  let pane = place.program_alive()?.pane_id?;
  let once = GoneConfirm {
    looks: 1,
    gap: Duration::ZERO,
  };
  let now = status_of(&home.herdr, &pane, once).await;

  (now.is("working") || now.is("blocked")).then_some(started_at)
}

/// A person's send working in the place's program, waited out: while the place names a person's send
/// still open and the pane reads working or waiting on a question, a send of the bot's neither stands,
/// replaces nor resets the program nor puts words in. A person's send cut short by an Escape never has
/// its end recorded, so the pane reading neither working nor waiting on a question ends the wait as well.
/// Answers whether there was one to wait for; `check` refuses the wait where the send was cancelled
/// meanwhile.
pub async fn person_send_done<F, Fut>(
  place: &Place,
  home: &Home,
  every: Duration,
  check: F,
) -> Result<bool, String>
where
  F: Fn() -> Fut,
  Fut: Future<Output = Result<(), String>>,
{
  let mut waited = false;

  loop {
    let run = read_run(&place.path);
    let pane = place.program_alive().and_then(|running| running.pane_id);

    let (Some(run), Some(pane)) = (run, pane) else { return Ok(waited) };

    if !run.person || run.ended_at.is_some() {
      return Ok(waited);
    }

    // A herdr that did not answer has not said the person's send is over.
    let now = status_of(&home.herdr, &pane, GoneConfirm::default()).await;

    if !(now.is("working") || now.is("blocked") || matches!(now, Look::Silent(_))) {
      return Ok(waited);
    }

    check().await?;
    waited = true;
    tokio::time::sleep(every).await;
  }
}
