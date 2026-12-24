//! Session ids and scopes: run stamps, apart places, conversations and rooms.

use super::*;

/// The millisecond a chat send's run name carries, never handed out twice in this process: everything a run
/// keeps is keyed by that name.
pub fn run_stamp() -> i64 {
  static LAST: AtomicI64 = AtomicI64::new(0);

  let now = now_ms();
  let next = |last: i64| now.max(last + 1);

  next(
    LAST
      .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |last| Some(next(last)))
      .unwrap_or_else(|last| last),
  )
}

/// A session's id: its agent and its scope. A thrown-away session has none to name here, since its id
/// carries the number the backend gives it as it starts (`apart_id`).
pub fn id_of(agent: &str, scope: &Scope) -> Option<SessionId> {
  let id = match scope {
    Scope::Agent => agent.to_owned(),
    Scope::Room(room) => format!("{agent}@{room}"),
    Scope::OwnRoom(room) => crate::supervisor_run::own_rooms::session_id(agent, room),
    Scope::LiveTalk(room) => crate::supervisor_run::own_rooms::live_session_id(agent, room),
    Scope::Worker => format!("{agent}@{WORKER}"),
    Scope::Apart(_) | Scope::Conversation(_) => return None,
  };

  Some(SessionId(id))
}

// A session the list names, where its scope gives it an id.
pub(super) fn listed(agent: String, scope: Scope) -> Option<Session> {
  id_of(&agent, &scope).map(|id| Session { id, agent, scope })
}

/// The key of the place a supervisor's send of `scope` goes on in: a room's own place for a room with a program
/// of its own, the supervisor's main place for every other.
pub fn program_place(agent: &str, scope: &Scope) -> String {
  match scope {
    Scope::OwnRoom(room) => crate::supervisor_run::own_rooms::place_key(agent, room),
    Scope::LiveTalk(room) => crate::supervisor_run::own_rooms::live_place_key(agent, room),
    _ => agent.to_owned(),
  }
}

// The room an own room's session is of, whichever room its send is spoken in.
pub(super) fn own_room_of(session: &SessionId) -> Option<i64> {
  match scope_of(session).1 {
    Scope::OwnRoom(room) => room.parse().ok(),
    _ => None,
  }
}

/// The agent and scope a session's id names. The scope marker stands after the last `@`, since a node
/// checkout's agent name holds one of its own and a room's id never does.
pub fn scope_of(id: &SessionId) -> (String, Scope) {
  match id.0.rsplit_once('@') {
    None => (id.0.clone(), Scope::Agent),
    Some((agent, WORKER)) => (agent.to_owned(), Scope::Worker),
    Some((agent, marker)) => {
      use crate::supervisor_run::own_rooms::{live_room_marked, room_marked};

      let scope = match (room_marked(marker), live_room_marked(marker)) {
        (Some(room), _) => Scope::OwnRoom(room.to_owned()),
        (None, Some(room)) => Scope::LiveTalk(room.to_owned()),
        (None, None) => Scope::Room(marker.to_owned()),
      };

      (agent.to_owned(), scope)
    }
  }
}

/// The context a worker's session record kept of its last answered send: the tokens it carried, against
/// the window they filled at the share they filled it; none where its record keeps neither, or its share
/// reads as nothing.
pub fn carried_of(tokens: Option<i64>, ratio: Option<f64>) -> Option<Context> {
  let (tokens, ratio) = (tokens?, ratio?);
  let carried = u64::try_from(tokens).ok()?;

  (ratio > 0.0).then(|| Context {
    carried,
    window: (carried as f64 / ratio).round() as u64,
  })
}

// What a session's job send shows of itself to a reading of the session while it goes.
pub(super) struct Showing<'s> {
  pub(super) sessions: &'s HerdrSessions,
  pub(super) session: &'s SessionId,
}

impl Shows for Showing<'_> {
  fn went_out(&self, went_out: &WentOut) {
    self.sessions.showing().insert(self.session.clone(), went_out.clone());
    self.sessions.outputs.attempted(self.session);
  }

  fn wrote(&self, texts: &[String]) {
    self.sessions.outputs.wrote(self.session, texts);
  }
}

/// Whether words pushed into a session reach the send it carries: a job's send says so in its work parts,
/// and every other send hears them.
pub fn hears_words(work: Option<&WorkParts>) -> bool {
  work.is_none_or(|work| work.hears_words)
}

/// The id a thrown-away session is started under: its agent and the number the backend gave it.
pub fn apart_id(agent: &str, number: u64) -> SessionId {
  SessionId(format!("{agent}@{APART}:{number}"))
}

/// Whether a session's id names a thrown-away session.
pub fn is_apart(id: &SessionId) -> bool {
  numbered_scope(id, APART)
}

/// The id a conversation the caller opened is started under: its agent and the number the backend gave
/// it.
pub fn conversation_id(agent: &str, number: u64) -> SessionId {
  SessionId(format!("{agent}@{CONVERSATION}:{number}"))
}

/// Whether a session's id names a conversation the caller opened.
pub fn is_conversation(id: &SessionId) -> bool {
  numbered_scope(id, CONVERSATION)
}

// The number a thrown-away session's or a conversation's id was given: read after the id's last `@`, where
// the marker stands even when the agent is a node checkout's `base@node`.
pub(super) fn session_number(id: &str) -> Option<i64> {
  let (_, scope) = id.rsplit_once('@')?;
  let number = scope
    .strip_prefix(APART)
    .or_else(|| scope.strip_prefix(CONVERSATION))?
    .strip_prefix(':')?;

  number.parse().ok()
}

// Whether a session's id names a numbered session of the scope word given, its marker read after the last `@`.
fn numbered_scope(id: &SessionId, word: &str) -> bool {
  id.0
    .rsplit_once('@')
    .and_then(|(_, scope)| scope.strip_prefix(word))
    .is_some_and(|rest| rest.strip_prefix(':').is_some_and(|number| number.parse::<u64>().is_ok()))
}

// Whether a role's session's sends go into a place of its own: every road but Claude Code's own, whose runs
// each stand in a pane of their own (docs/api.md, 「sessions」).
pub(super) fn in_places(apart: &Apart) -> bool {
  apart.provider != worker_session::PROVIDER
}

// A thrown-away session asked of what is no thrown-away session's to answer.
pub(super) fn apart_refused(agent: &str) -> Fault {
  fault(FaultKind::Refused, format!("{agent}: a thrown-away session keeps no agent's row"))
}

/// Where a role's run in a place of its own goes, as `apart_opens` settles it for one send.
pub struct ApartOpens {
  /// The session the send goes on, where a caller named one or the key's kept one stands; none goes on a
  /// session of its own.
  pub resume: Option<String>,
  /// The words the send goes out with where the session `resume` names stands on no record its road can
  /// read. They answer for the session the start named, never for one a send named in its place.
  pub instead: Option<String>,
  /// The key the run's answer is kept under, where its role keeps sessions and its send's word lets a
  /// session be kept.
  pub key: Option<crate::apart_sessions::SessionKey>,
}

/// Settle one send of a role's run in a place of its own: the session it goes on and the key its answer is
/// kept under (docs/sessions.md, 「A role's session」). The send's own word about its session wins over the
/// start's naming: a send asked `fresh` takes no kept session and is given no key, so it leaves no session a
/// later run of that key resumes; a send naming a session goes on that one alone, taking none of the keeps;
/// `auto`, or none, goes on the session the start named, else the valid one kept for the role at its folder
/// on this provider and model, unless the start opened fresh — a job's first send, which the job's later
/// sends continue.
pub async fn apart_opens(
  ground: &Ground,
  session: &SessionId,
  role: &str,
  apart: &Apart,
  work: &WorkParts,
  composed: &crate::lines::role::RoleLine,
) -> ApartOpens {
  let goes =
    crate::apart_sessions::goes(&work.resume, apart.resume.clone(), apart.resume_else.clone(), apart.fresh);
  let key = if (goes.takes_kept || goes.keeps_after)
    && crate::apart_sessions::setting(&ground.db, role, &composed.cwd).await.keeps()
  {
    Some(crate::apart_sessions::SessionKey {
      agent: crate::apart_sessions::agent_at(&ground.db, role, &composed.cwd).await,
      role: role.to_owned(),
      path: composed.cwd.clone(),
      provider: apart.provider.clone(),
      model: apart.model.clone(),
      effort: composed.effort.clone(),
      account: None,
      command: crate::apart_sessions::key_of(
        composed.line,
        &composed.cwd,
        &composed.system_path,
        &composed.mcp_config,
        &composed.tools_allowed,
      ),
    })
  } else {
    None
  };
  let resume = match (&goes.named, &key) {
    (Some(named), _) => Some(named.clone()),
    (None, Some(key)) if goes.takes_kept => {
      crate::apart_sessions::take(&ground.db, key, now_ms()).await.unwrap_or_else(|why| {
        eprintln!("{session}: its kept session could not be read, so it opens a new one: {why:?}");
        None
      })
    }
    (None, _) => None,
  };

  ApartOpens {
    resume,
    instead: goes.instead,
    key,
  }
}

// A room's id as the store keeps it.
pub(super) fn room_number(room: &str) -> Result<i64, Fault> {
  room
    .parse()
    .map_err(|_| fault(FaultKind::Refused, format!("{room} is not a room's id")))
}
