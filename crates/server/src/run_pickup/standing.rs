//! Where a kept run stands now: its pane, its hooks and its record.

use super::*;

/// How a picked-up send came out: what the record holds of its end, or why it has none.
#[derive(Clone, Debug, PartialEq)]
pub enum Came {
  Answered(Box<Reply>),
  Failed(String),
  /// A send whose program went away, or that no record names, so nothing of it is left to wait on.
  Lost(String),
  /// A send of no job ended for making no progress for its span.
  Stalled(String),
  /// A send its program's own failed request ended, with the error's words and the kind the program named.
  Errored {
    error: String,
    kind: Option<String>,
  },
  /// A job's send stopped from outside with no finished answer, handed back at once without waiting on its
  /// program's record.
  Stopped,
}

/// Where a kept send stands in its agent's pane program's record.
#[derive(Clone, Debug, PartialEq)]
pub enum Standing {
  /// Its end is in the record.
  Ended(Came),
  /// The program is working on it, or has it waiting in its inbox.
  Going,
  /// No record names it.
  Lost,
  /// Its round is still open while the program that carried it no longer runs.
  Gone,
}

/// The name of the place whose program carries a kept send: the thrown-away session's own place where the
/// send went on one, a job's send among them (docs/api.md, 「sessions」), the agent's otherwise. A run whose hooks
/// write into a place of its own, named after the program's own session, as a job's send after its first stage
/// does, is found by the run its place's record names (docs/sessions.md, 「A restart hands the session over」).
pub fn place_name_of(data: &std::path::Path, flight: &InFlight) -> String {
  let session = SessionId(flight.session.clone());

  // A room's own program and a live talk's stand in places of their own, which their sessions' ids name.
  if let (agent, scope @ (agent_session::Scope::OwnRoom(_) | agent_session::Scope::LiveTalk(_))) =
    crate::herdr_backend::scope_of(&session)
  {
    return crate::herdr_backend::program_place(&agent, &scope);
  }

  if !crate::herdr_backend::is_apart(&session) {
    return flight.agent.clone();
  }

  let named = crate::apart_places::place_name(&session);
  let runs = |name: &str| {
    crate::door::place_run::read_run(&Place::of(data, name).path)
      .filter(|run| run.name.as_deref() == Some(flight.run.as_str()))
  };

  if runs(&named).is_some() {
    return named;
  }

  let agent: String = flight
    .agent
    .chars()
    .map(|one| if one.is_ascii_alphanumeric() || one == '-' { one } else { '-' })
    .collect();
  let prefix = format!("apart-{agent}-");
  let places = crate::lines::place::places_dir(data);
  let held = std::fs::read_dir(&places).into_iter().flatten().flatten().filter_map(|entry| {
    let name = entry.file_name().to_string_lossy().into_owned();

    if !name.starts_with(&prefix) {
      return None;
    }

    runs(&name).map(|run| (run.started_at, name))
  });

  held.max().map_or(named, |(_, name)| name)
}

/// Where a kept send stands, read from the place its program carries it in, as that program writes its
/// sends down: a dsh pane's in its record and its inbox, a Claude Code pane's in the place's run and the
/// hooks' calls (docs/sessions.md, 「A restart hands the session over」).
pub fn standing(place: &Place, flight: &InFlight) -> Standing {
  standing_with(place, flight, || standing_on_hooks(place, flight))
}

// Where a kept send stands as its place's record or inbox say it, else as its hooks do.
pub(super) fn standing_with(
  place: &Place,
  flight: &InFlight,
  on_hooks: impl FnOnce() -> Standing,
) -> Standing {
  let records = record_of(&place.path).1;
  let Some(span) = span_named(&records, &flight.run) else {
    if waiting_in_inbox(&place.path, &flight.run) {
      return Standing::Going;
    }

    return on_hooks();
  };

  standing_in(&records[span])
}

// Where a send of a Claude Code pane stands, which keeps no record of agency's but the place's run, its
// hooks' calls and the session's own transcript: going while the place's run is the send's, the program
// took it — a submit since the run began — and no end has closed it; ended once the hooks have closed the
// run, its answer or its error read from the transcript the hooks name, from the run's start; lost where
// the run is another's or the program never took it.
pub(super) fn standing_on_hooks(place: &Place, flight: &InFlight) -> Standing {
  let Some(run) = run_of(place, flight) else {
    return Standing::Lost;
  };
  let hooks = read_hooks(&place.path, run.started_at);
  let closed_at = match closed_on_hooks(&run, &hooks) {
    Ok(closed_at) => closed_at,
    Err(standing) => return standing,
  };
  let (lines, session, _) = hooks_round(place, &hooks, run.started_at);

  ended_on_hooks(place, &hooks, closed_at, &lines, &session)
}

// The place's run, where it is the send's.
pub(super) fn run_of(place: &Place, flight: &InFlight) -> Option<PlaceRun> {
  read_run(&place.path).filter(|run| !run.person && run.name.as_deref() == Some(flight.run.as_str()))
}

// When the hooks closed the send's run, else where the send stands without that.
pub(super) fn closed_on_hooks(run: &PlaceRun, hooks: &[HookRecord]) -> Result<i64, Standing> {
  if !hooks.iter().any(|hook| hook.kind == "submit") {
    return Err(Standing::Lost);
  }

  run.ended_at.ok_or(Standing::Going)
}

// Where a send whose run the hooks closed stands, its transcript's lines from the run's start in hand.
pub(super) fn ended_on_hooks(
  place: &Place,
  hooks: &[HookRecord],
  closed_at: i64,
  lines: &[Value],
  session: &str,
) -> Standing {
  let failure = failure_among(hooks).map(HookRecord::failure);

  // The hooks close the run as the send ends, and the program's last lines can reach its transcript after them:
  // until the transcript ends on the send's end the round is done with, or the program reported the failure that
  // ended it, the answer read would be the one before — a notice taken up at that end opens a send of its own,
  // whose lines are still to come. A transcript that never gets that line is read as it stands once the bound
  // is past.
  let written = at_round_end(lines, notices_of(place)) || failure.is_some();

  if !written && now_ms() - closed_at < RESIDENT_RUN.hooks_end_wait_ms as i64 {
    return Standing::Going;
  }

  Standing::Ended(came_of(lines, session, failure, notices_of(place)))
}

// The session a place's hooks name and the transcript they name for it, the latest naming each.
pub(super) fn named_transcript(place: &Place, hooks: &[HookRecord]) -> (String, Option<PathBuf>) {
  let named = |key: &str| hooks.iter().rev().find_map(|hook| hook.payload.get(key).and_then(Value::as_str));
  let session = named("session_id").unwrap_or_default().to_owned();
  let transcript = named("transcript_path").map(|named| transcript_here(place, named, &session));

  (session, transcript)
}

// The round a Claude Code pane's run holds, read from the transcript its hooks name from the run's start, the
// latest naming it the one the round is in, the session they name and that transcript.
pub(super) fn hooks_round(
  place: &Place,
  hooks: &[HookRecord],
  started_at: i64,
) -> (Vec<Value>, String, Option<PathBuf>) {
  let (session, transcript) = named_transcript(place, hooks);
  let lines = transcript
    .as_deref()
    .and_then(|transcript| transcript_since(transcript, started_at))
    .unwrap_or_default();

  (lines, session, transcript)
}

// A file's inode, length and time of writing; none where there is no file.
type FileStamp = Option<(u64, u64, Option<SystemTime>)>;

// What a round's lines were judged at: the reader's revision and how the program's notices come back.
pub(super) type RoundAt = ((u64, u64, usize), Notices);

// A place's hook calls since a moment, read again only where their file is not as it was read.
#[derive(Default)]
pub(super) struct HookCalls {
  // The file as it stood before the read, and the moment read from.
  read: Option<(FileStamp, i64)>,
  calls: Arc<Vec<HookRecord>>,
}

impl HookCalls {
  pub(super) fn since(&mut self, place: &Place, since: i64) -> Arc<Vec<HookRecord>> {
    let file = std::fs::metadata(hooks_file(&place.path))
      .ok()
      .map(|meta| (meta.ino(), meta.len(), meta.modified().ok()));

    if self.read != Some((file, since)) {
      self.calls = Arc::new(read_hooks(&place.path, since));
      self.read = Some((file, since));
    }

    self.calls.clone()
  }
}

// How the line a place's program stands on reads its background work's notices.
pub(super) fn notices_of(place: &Place) -> Notices {
  if crate::lines::place::carries_background(&place.path) {
    Notices::Apart
  } else {
    Notices::Joined
  }
}

/// How a picked-up send's round came to an end on its program's rest, with the line its run log carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HookEnd {
  /// The round is read as ended on a send's end its record is done with.
  Round(String),
  /// The session wrote nothing to the notice put to it and is ended: its send is handed back as one that did
  /// not end.
  Session(String),
}

impl HookEnd {
  /// The line the run log carries.
  pub fn line(&self) -> &str {
    match self {
      HookEnd::Round(line) | HookEnd::Session(line) => line,
    }
  }
}

/// How a picked-up send read off its place's hooks is over though their stop left the place's run open, in the
/// words its run log carries (docs/sessions.md, 「A restart hands the session over」, docs/agent-control.md,
/// 「What a round owes, read off the record」): the stop keeps the run open while the round's count still expects
/// a send, and the count can expect one none is coming for, so the door's own rest rule reads it, look after
/// look — the program at rest (`at_rest`, herdr's reading of its pane) on a send's end over a record unchanged
/// since the last look, with no background work of the round's still going, or on such a rest with a send still
/// coming past its bound, or, for a place on a node, on a stop its record never caught up with. None where the
/// send is not such a round's: a place whose run is not the send's, is closed, or is a dsh pane's record.
pub fn hook_round_end(
  place: &Place,
  flight: &InFlight,
  round: Option<&HookedRound>,
  at_rest: bool,
  rest: &mut RoundRest,
  every: Duration,
) -> Option<HookEnd> {
  let Some(HookedRound { failed, read, .. }) =
    round.filter(|_| span_named(&record_of(&place.path).1, &flight.run).is_none())
  else {
    *rest = RoundRest::default();
    crate::run_waits::park(&flight.run, false);

    return None;
  };
  let going = read.work_going;

  // A program resting while the round waits only for its own background work is no work of its agent's, on a
  // picked-up send as on a live one (docs/role-agents.md, 「When an agent is busy」).
  crate::run_waits::park(&flight.run, going && at_rest);

  // A node's record comes back over its link, so the end its program reported may never show in it.
  let ended_on_node = place.node().is_some()
    && read.owed.queued == 0
    && last_bound(&place.path).is_some_and(|hook| hook.ends_send());

  // This wait reads the place's hooks with no door standing: it holds no road to the program, so it waits no
  // wake out — the silence bound ends the round, or the session where one can be ended.
  let step = rest.step(RoundLook {
    lines: read.lines,
    at_rest,
    at_end: read.at_end,
    failure_reported: *failed,
    work_going: going,
    send_coming: read.send_coming,
    wake_after: None,
    kill_after: kill_looks(every),
    unwritten_after: ended_on_node.then(|| unwritten_looks(every)),
  });

  match step {
    RestStep::Over => Some(HookEnd::Round(rest_end_line(&read.owed, read.ends))),
    RestStep::Kill => Some(HookEnd::Session(kill_line(&read.owed, read.ends))),
    RestStep::Wake | RestStep::Waiting => None,
  }
}

/// The round a picked-up send stands in, read off its place's hooks once a look and handed to every reading of
/// that look: when its run opened, the transcript its lines were read from, how its notices come back, whether
/// the program reported a failure and what the lines say.
#[derive(Clone, Debug)]
pub struct HookedRound {
  pub started_at: i64,
  pub transcript: Option<PathBuf>,
  pub notices: Notices,
  pub failed: bool,
  pub read: RoundRead,
}

/// What the lines a round holds say of it.
#[derive(Clone, Debug)]
pub struct RoundRead {
  /// How many lines the round holds.
  pub lines: usize,
  pub at_end: bool,
  /// Whether the round waits on background work of its own that still goes: the program resting on that stands
  /// in an open round rather than at its end, and a word for the job goes into it then (docs/agent-control.md,
  /// 「Words for a running job」).
  pub work_going: bool,
  pub send_coming: bool,
  pub answered: bool,
  pub shells: Vec<ShellLeft>,
  pub owed: Owed,
  /// How many sends of the round wrote their duration line.
  pub ends: usize,
  /// Whether the round's latest words are the program's own error, which ends a send that writes no closing line.
  pub rests_on_error: bool,
}

impl RoundRead {
  // `lines` are a round's, a null among them standing for a line the round does not hold.
  pub(super) fn of(lines: &[Value], notices: Notices) -> Self {
    Self {
      lines: lines.iter().filter(|line| !line.is_null()).count(),
      at_end: at_round_end(lines, notices),
      work_going: notices == Notices::Joined && background_going(lines),
      send_coming: send_coming(lines, notices),
      answered: answer_written(lines, 0),
      shells: shells_left(lines),
      owed: sends_owed(lines, notices),
      ends: duration_ends(lines),
      rests_on_error: rests_on_error(lines, 0),
    }
  }
}

// The place's run, where it is the send's and still open.
pub(super) fn open_run(place: &Place, flight: &InFlight) -> Option<PlaceRun> {
  run_of(place, flight).filter(|run| run.ended_at.is_none())
}

/// The round a picked-up send stands in, read off its place's hooks and the transcript they name, read whole.
/// None where the place holds no open run of this send.
pub fn hooked_round(place: &Place, flight: &InFlight) -> Option<HookedRound> {
  let run = open_run(place, flight)?;
  let hooks = read_hooks(&place.path, run.started_at);
  let (lines, _, transcript) = hooks_round(place, &hooks, run.started_at);
  let notices = notices_of(place);

  Some(HookedRound {
    started_at: run.started_at,
    transcript,
    notices,
    failed: failure_among(&hooks).is_some(),
    read: RoundRead::of(&lines, notices),
  })
}

/// The transcript a Claude Code pane in a place writes its send into, as this machine holds it: the one its hooks
/// name, where the place stands here; and for a place on a node, whose hooks name the node's path, that session's
/// record under the configuration directory and folder of the place's program as this machine reads them, where
/// the link brings the node's transcript back (docs/sessions.md, 「A restart hands the session over」).
pub fn transcript_here(place: &Place, named: &str, session: &str) -> PathBuf {
  let on_node = place.node().is_some() && !session.is_empty();
  let mirrored = on_node.then(|| place.program()).flatten().and_then(|program| {
    let config = program.command.env.get("CLAUDE_CONFIG_DIR").filter(|dir| !dir.is_empty())?;

    harness_providers::claude_code::ClaudeCode::records_under(
      Path::new(config),
      &program.command.cwd,
      session,
    )
    .into_iter()
    .next()
  });

  mirrored.unwrap_or_else(|| PathBuf::from(named))
}

// How a Claude Code send came out, read from its transcript's lines since it went in: its error, the
// failure its place recorded, no answer, or its round's answer. The failure its place recorded stands unless a
// send of the round wrote its end after an answer: the steps a send took before its failed request are no answer,
// and the program can write them and its error to the transcript only after its hook reported the failure.
pub(super) fn came_of(
  lines: &[Value],
  session: &str,
  failure: Option<(String, Option<String>)>,
  notices: Notices,
) -> Came {
  let read = read_send(lines, 0);
  let answered = answered_since(lines, 0);

  if let Some((error, kind)) = send_error(&read, answer_written(lines, 0), failure) {
    return Came::Errored { error, kind };
  }

  if !answered {
    return Came::Failed(NO_ANSWER.to_owned());
  }

  let mut reply = read.reply(session, read.spend.clone());
  let round = read_round(lines, notices);

  if !round.text.is_empty() {
    reply.text = round.text;
  }

  reply.answers = round.answers;

  Came::Answered(Box::new(reply))
}

/// A send's pane of its own, which no place stands for — a role's send on Claude Code's own provider, a
/// job's among them: the execution its run opened, the pane and the program its liveness row names, the
/// session's transcript it reads, when the execution began, and the road and folder the row names.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnPane {
  pub execution: String,
  pub pane: Option<String>,
  pub transcript: std::path::PathBuf,
  pub session: String,
  pub program: Option<crate::door::liveness::Program>,
  pub started_at: i64,
  pub provider: String,
  pub model: String,
  pub effort: Option<String>,
  pub role: Option<String>,
  pub line: Option<String>,
  pub cwd: Option<String>,
}

/// The pane of its own a kept send went out in, found through the open execution its run opened and that
/// execution's liveness row; none where the run opened no such execution. The program is the one the row
/// names, else the process whose command line carries the session. A row that cannot be read is an error naming
/// the run.
pub async fn own_pane(db: &sea_orm::DatabaseConnection, run: &str) -> Result<Option<OwnPane>, String> {
  let row = one(
    db,
    r#"SELECT l."execution", l."pane", l."session", l."records", l."program_pid", l."program_birth",
              e."body"
       FROM "run_liveness" l JOIN "agent_executions" e ON e."id" = l."execution"
       WHERE l."run" = $1 AND (e."body"::jsonb)->>'endedAt' IS NULL
         AND COALESCE((e."body"::jsonb)->'resident', 'null'::jsonb) = 'null'::jsonb
       ORDER BY l."opened_at" DESC LIMIT 1"#,
    vec![run.into()],
  )
  .await
  .map_err(|why| format!("run {run}: its pane could not be read: {}", why.detail))?;
  let Some(row) = row else {
    return Ok(None);
  };
  let fault =
    |what: &str, why: &dyn std::fmt::Display| format!("run {run}: its {what} could not be read: {why}");
  let text = |column: &str| row.try_get::<Option<String>>("", column).map_err(|why| fault(column, &why));
  let Some(records) = text("records")? else {
    return Ok(None);
  };
  let records: Vec<String> = serde_json::from_str(&records).map_err(|why| fault("records", &why))?;
  let Some(body) = text("body")? else {
    return Ok(None);
  };
  let body: Value = serde_json::from_str(&body).map_err(|why| fault("body", &why))?;
  let session = text("session")?.unwrap_or_default();
  let pid = row
    .try_get::<Option<i64>>("", "program_pid")
    .map_err(|why| fault("program_pid", &why))?;
  let program = match pid.and_then(|pid| i32::try_from(pid).ok()) {
    Some(pid) => Some(crate::door::liveness::Program {
      pid,
      birth: text("program_birth")?,
    }),
    None => crate::door::liveness::program_of_session(&session),
  };

  let named = |key: &str| body.get(key).and_then(Value::as_str).map(str::to_owned);

  let (Some(execution), Some(transcript)) =
    (text("execution")?, records.first().map(std::path::PathBuf::from))
  else {
    return Ok(None);
  };

  Ok(Some(OwnPane {
    execution,
    pane: text("pane")?,
    transcript,
    session,
    program: program.clone(),
    started_at: body.get("startedAt").and_then(Value::as_i64).unwrap_or_default(),
    provider: named("provider").unwrap_or_default(),
    model: named("model").unwrap_or_default(),
    effort: named("effort"),
    role: named("role"),
    line: named("line"),
    cwd: program.and_then(|program| program_cwd(program.pid)),
  }))
}

// The folder a program stands in, as its own process names it.
fn program_cwd(pid: i32) -> Option<String> {
  std::fs::read_link(format!("/proc/{pid}/cwd"))
    .ok()
    .map(|path| path.to_string_lossy().into_owned())
}

// A thrown-away session's scope, remembered so its state answers by id while its picked-up send goes on
// (docs/sessions.md, 「A restart hands the session over」): the provider, model and folder its execution row
// names, and the role, line and folder the row and its program hold.
pub(super) async fn carried_apart(
  ground: &Ground,
  flight: &InFlight,
  place: &Place,
  pane: Option<&OwnPane>,
) {
  let session = SessionId(flight.session.clone());

  if !crate::herdr_backend::is_apart(&session) {
    return;
  }

  let scope = match pane {
    Some(pane) => Some(Apart {
      provider: pane.provider.clone(),
      model: pane.model.clone(),
      effort: pane.effort.clone(),
      cwd: pane.cwd.clone().unwrap_or_default(),
      role: pane.role.clone(),
      line: pane.line.clone(),
      seat: flight.seat.clone(),
      ..Apart::default()
    }),
    None => {
      let cwd = place.running().and_then(|running| program_cwd(running.pid));
      let row = open_rows(ground, &flight.run).await.into_iter().next();

      row.map(|row| Apart {
        provider: row.text("provider").unwrap_or_default().to_owned(),
        model: row.text("model").unwrap_or_default().to_owned(),
        effort: row.text("effort").map(str::to_owned),
        cwd: cwd.unwrap_or_default(),
        role: row.text("role").map(str::to_owned),
        line: row.text("line").map(str::to_owned),
        seat: flight.seat.clone(),
        ..Apart::default()
      })
    }
  };

  if let Some(scope) = scope {
    crate::herdr_backend::remember_carried(ground, session, flight.agent.clone(), scope);
  }
}

/// Where a send in a pane of its own stands, read from its session's transcript since its execution began:
/// lost where the program never took it, no words handed over standing there, whatever the program is doing;
/// going while the round there is still working and its program stands; ended once the round has ended, its
/// answer or its error read from it; ended failed where the program is gone with the round open.
pub fn standing_in_pane(pane: &OwnPane) -> Standing {
  let lines = transcript_since(&pane.transcript, pane.started_at).unwrap_or_default();

  standing_in_lines(pane, &lines)
}

// Where a kept send in a pane of its own stands, read off its transcript's lines from the send's beginning.
pub(super) fn standing_in_lines(pane: &OwnPane, lines: &[Value]) -> Standing {
  if !prompted_since(lines, 0) {
    return Standing::Lost;
  }

  // A pane of its own carries a role's send, whose line never carries its background apart.
  let round = read_round(lines, Notices::Joined);

  match round.state {
    RoundState::Interrupted => Standing::Ended(Came::Failed("the send was interrupted".to_owned())),
    RoundState::Ended if send_closed_since(lines, 0) => {
      Standing::Ended(came_of(lines, &pane.session, None, Notices::Joined))
    }
    // A send its failed request ended writes its error in the answer's place and no closing line, and its program
    // stands at rest on it: the send is over.
    _ if rests_on_error(lines, 0) => Standing::Ended(came_of(lines, &pane.session, None, Notices::Joined)),
    _ if pane.program.as_ref().is_some_and(crate::door::liveness::alive_here) => Standing::Going,
    _ => Standing::Gone,
  }
}

/// Whether the program a picked-up send stands on still runs: the process its pane of its own names, where it
/// has one and its place is on this machine, whatever place the send is read in, since a place a job's hooks
/// write into records no program of its own; the program its place records otherwise.
pub fn program_stands(place: &Place, own: Option<&OwnPane>) -> bool {
  match own {
    Some(own) if place.node().is_none() => {
      own.program.as_ref().is_some_and(crate::door::liveness::alive_here)
    }
    _ => place.program_alive().is_some(),
  }
}

// Why a send whose end its program wrote with no answer ended.
const NO_ANSWER: &str = "the pane program wrote no answer";

/// Where a send put into a place under a name stands, the sends put in under that name before it being
/// `before`: read from the place's record where the program took it, going where it waits in the inbox, and
/// lost where neither holds it.
pub fn standing_after(place: &Place, name: &str, before: usize) -> Standing {
  let records = record_of(&place.path).1;
  let Some(span) = span_named_after(&records, name, before) else {
    let taken = (0..).take_while(|count| span_named_after(&records, name, *count).is_some()).count();

    return if taken == before && waiting_in_inbox(&place.path, name) {
      Standing::Going
    } else {
      Standing::Lost
    };
  };

  standing_in(&records[span])
}

// Where a send stands, read from its lines of the record.
fn standing_in(lines: &[Value]) -> Standing {
  let provider = provider_named(lines).unwrap_or_default();
  let (state, error, reply) = read_run_on(lines, "", &provider);

  match state {
    State::Working => Standing::Going,
    State::Interrupted => Standing::Ended(Came::Failed("the send was interrupted".to_owned())),
    State::Ended => Standing::Ended(match error {
      Some(error) => Came::Failed(error),
      None if reply.text.is_empty() => Came::Failed(NO_ANSWER.to_owned()),
      None => Came::Answered(Box::new(reply)),
    }),
  }
}
