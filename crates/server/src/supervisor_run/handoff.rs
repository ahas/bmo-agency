//! The session handed over at the handoff mark (docs/supervisors.md, 「Its limit」): one more send of it, in no
//! round of the room's and on the very run its sends go out as, asking it for its handoff note; and where it
//! wrote one, a new generation holding the note for its first send. An answer of none, an empty one or a
//! failed send leaves the session as it was.

use std::time::Instant;

use indexmap::IndexMap;
use policy::fill_marks;
use policy::handoff::HANDOFF;
use policy::supervisor_runner::SUPERVISOR_RUNNER;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::going::going;
use super::overtaken::{self, ResetHold};
use super::run::{NoAnswer, Reply, run_send};
use super::sessions::{self};
use crate::Refusal;
use crate::door::record::UsageSpent;
use crate::door::resident::chat_line;
use crate::lines::pieces::{ComposedSend, SupervisorSend, compose};
use crate::places::Ground;
use crate::run_log::lines::Line;
use crate::run_log::{AgentKind, RunLog, Target};
use crate::run_pickup::{Came, Carrying, InFlight};
use crate::text::{length, trim};
use crate::worker_session::records::{note_answer, slot_account};

/// The supervisor a handoff is for: its agent name, the label it is shown under, and the model it is pinned
/// to.
#[derive(Clone)]
pub struct Speaker {
  pub name: String,
  pub label: Option<String>,
  pub pinned_model: Option<String>,
}

impl Speaker {
  /// The name it is shown under.
  pub fn shown(&self) -> &str {
    self.label.as_deref().unwrap_or(&self.name)
  }
}

/// Why a session hands over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
  /// The send's context reached the session's handoff mark.
  Limit,
  /// The documents the session's prompt is composed from changed.
  #[default]
  Documents,
  /// The road the session was opened on is no longer the one its supervisor answers on.
  Road,
  /// A reset of the session was asked.
  Reset,
  /// A clean reset of the session was asked: it consolidates and writes no note (docs/session-resets.md).
  CleanReset,
  /// The cache cooled on a session grown long, so a new one costs less; it is not asked for a note.
  Cold,
}

impl Why {
  /// Why the session goes, as the handoff instruction tells the session (policy/handoff.toml, `reasons`).
  pub fn reason(self) -> &'static str {
    let reasons = &HANDOFF.reasons;

    match self {
      Self::Limit => &reasons.full,
      Self::Documents => &reasons.moved,
      Self::Road => &reasons.road,
      Self::Reset | Self::CleanReset => &reasons.reset,
      Self::Cold => &reasons.cold,
    }
  }

  /// The `[session]` line the session is sent at `at`, in milliseconds (policy/handoff.toml, `lines`).
  pub fn instruction(self, at: i64) -> String {
    let lines = &HANDOFF.lines;
    let line = if self == Self::CleanReset { &lines.clean } else { &lines.note };

    chat_line(&fill_marks(line, &[("why", self.reason())]), at)
  }

  /// The cause the receiver's room line names for it.
  pub fn cause(self) -> crate::handoff::Cause {
    match self {
      Self::Limit => crate::handoff::Cause::Full,
      Self::Documents => crate::handoff::Cause::Documents,
      Self::Road => crate::handoff::Cause::Road,
      Self::Reset | Self::CleanReset => crate::handoff::Cause::Reset,
      Self::Cold => crate::handoff::Cause::Cold,
    }
  }
}

/// The receiver told that a room's own session was handed over and its new generation opened, so the room shows
/// its line (docs/sessions.md, 「A restart hands the session over」): the cause, and the account that asked where a
/// reset waiting for the session names one.
pub async fn told(ground: &Ground, agent: &str, chat_id: i64, why: Why) {
  let by = match why {
    Why::Reset | Why::CleanReset => sessions::waiting_reset(&ground.db, agent, Some(chat_id))
      .await
      .ok()
      .flatten()
      .and_then(|reset| reset.by),
    Why::Limit | Why::Documents | Why::Road | Why::Cold => None,
  };
  let reason = match why {
    Why::Limit => "the session's window filled",
    Why::Documents => "the documents the session's prompt is composed from changed",
    Why::Road => "the road its session went out on changed",
    Why::Reset => "a reset of its session was asked",
    Why::CleanReset => "a clean reset of its session was asked",
    Why::Cold => why.reason(),
  };
  let asking = crate::handoff::Asking {
    reason,
    room: Some(chat_id),
    cause: why.cause(),
    clean: why == Why::CleanReset,
    by,
  };

  crate::handoff::tell(ground.vars(), agent, asking).await;
}

/// A send that ended at or past the handoff mark, or a session whose prompt documents moved, whose road moved
/// or whose reset was asked: the session it answered in and what its runs are built from, so the handoff send
/// after it goes out on the very session and prompt.
pub struct Due {
  pub provider: &'static dyn harness_providers::Provider,
  /// The model the send it hands over ran on, which the handoff send goes out on.
  pub model: String,
  pub system: String,
  pub generation: IndexMap<String, Value>,
  pub session: String,
  pub placement: Option<String>,
  /// The share of the window the send's context reached, where the handoff mark is why it hands over.
  pub ratio: f64,
  pub why: Why,
}

// What the handoff send spent is the supervisor's own: its last answer written and its usage published.
async fn record_usage(ground: &Ground, agent: &str, reply: &Reply, run: &str) {
  if let Err(why) =
    note_answer(&ground.db, agent, &reply.mode, Some(&reply.model), reply.effort.as_deref()).await
  {
    eprintln!("supervisor {agent}: its last answer was not written: {}", why.detail);
  }

  let account = slot_account(&reply.mode, reply.account.as_deref());

  if let Some(spent) =
    UsageSpent::of(agent, Some(run), crate::now_ms() / 1000, &reply.spend, |_| account.clone())
  {
    ground.events.publish(spent);
  }
}

/// One handoff, written down as a run of its own, published as going among the supervisor's runs while it
/// runs. One its reset overtakes hands nothing over and takes back what it wrote (docs/supervisors.md, 「What the
/// reset cuts off」). A clean reset's send consolidates and writes no note, and its generation opens on none.
/// Answers whether a new generation opened, which the receiver is then told of.
pub async fn hand_over(
  ground: &Ground,
  hold: &ResetHold,
  supervisor: &Speaker,
  chat_id: i64,
  due: Due,
) -> bool {
  let why = due.why;
  let mut kept = None;
  let opened = handed(ground, hold, supervisor, chat_id, due, &mut kept).await;

  // Let go only once the note is taken in, so a restart before then still takes it.
  if let Some(carrying) = kept {
    crate::run_pickup::forget(&ground.db, carrying.run(), "its handoff came to an end").await;
  }

  if opened {
    told(ground, &supervisor.name, chat_id, why).await;
  }

  opened
}

// The id a room's session goes by: the supervisor's main program's, or the room's own program's.
fn room_session_id(supervisor: &str, place: &str, chat_id: i64) -> String {
  if place == supervisor {
    format!("{supervisor}@{chat_id}")
  } else {
    super::own_rooms::session_id(supervisor, &chat_id.to_string())
  }
}

async fn handed(
  ground: &Ground,
  hold: &ResetHold,
  supervisor: &Speaker,
  chat_id: i64,
  due: Due,
  kept: &mut Option<Carrying>,
) -> bool {
  let began = crate::now_ms();
  let now = crate::now_ms() / 1000;
  let log = RunLog::new(Target {
    agent: supervisor.name.clone(),
    kind: AgentKind::Supervisor,
    run: fill_marks(
      &SUPERVISOR_RUNNER.runs.handoff,
      &[("chat", &chat_id.to_string()), ("at", &now.to_string())],
    ),
    chat_id: Some(chat_id),
    job_id: None,
  })
  .keeping_launch();
  let percent = (due.ratio * 100.0).round().to_string();
  let took = Instant::now();
  let instruction = due.why.instruction(began);
  let model = due.model.clone();
  let run_name = log.run().to_owned();
  let mut handing = Handing {
    ground,
    hold,
    supervisor,
    chat_id,
    due: &due,
    began,
    run_name,
    model,
    log,
  };
  // A registration whose engine the card master stands is asked a card for the handoff's send, as every send on
  // it is (docs/own-llm.md, 「An engine the card master stands」).
  let card = match crate::cards::hold_for_model(
    ground,
    due.provider.name(),
    &handing.model,
    &supervisor.name,
    Some(&due.session),
    &mut handing.log,
    None,
  )
  .await
  {
    Ok(card) => card,
    Err(refused) => {
      handing.failed(&refused.detail).await;
      return false;
    }
  };
  let (place, composed) = handing.composed(&instruction, card.as_ref()).await;

  handing.say_start(&percent).await;

  let composed = match composed {
    Ok(composed) => composed,
    Err(refused) => {
      handing.refused_compose(card.as_ref(), &refused.detail).await;
      return false;
    }
  };

  handing.log.launched(&ground.db, Some(&composed.system_path), &instruction, &[]).await;
  println!(
    "supervisor {} in chat {chat_id}: its context reached {percent}% of the window, the session hands itself over",
    supervisor.name
  );

  let _going = going(&ground.events, &supervisor.name, &handing.run_name, chat_id);

  *kept = Some(handing.kept_in_flight(&place).await);

  let replied = run_send(
    ground,
    &place,
    crate::lines::chat::LINE,
    due.provider.name(),
    &composed,
    Some(&due.session),
    &mut handing.log,
    true,
    None,
    None,
    None,
  )
  .await;

  if let Some(card) = &card {
    crate::cards::give_back(ground, card).await;
  }

  // What the handoff came to is kept under the hold its reset waits on, the point read again under it, as a send's is.
  let keeping = hold.keeping().await;
  let replied = match replied {
    Ok(_) | Err(NoAnswer::Cut(_) | NoAnswer::Failed(_))
      if overtaken::overtaken(&ground.db, &supervisor.name, began).await =>
    {
      Err(NoAnswer::Overtaken)
    }
    replied => replied,
  };
  let reply = match replied {
    Ok(reply) => reply,
    Err(NoAnswer::Overtaken) => {
      drop(keeping);
      handing.overtaken(&composed.session).await;
      return false;
    }
    Err(
      NoAnswer::Cut(reason)
      | NoAnswer::Stopped(reason)
      | NoAnswer::Failed(reason)
      | NoAnswer::Unsubmitted(reason)
      | NoAnswer::Stalled(reason)
      | NoAnswer::Errored { error: reason, .. },
    ) => {
      handing.failed(&reason).await;
      return false;
    }
  };
  // What the handoff spent is the supervisor's own, and the send is the last of the generation it closes.
  record_usage(ground, &supervisor.name, &reply, &handing.run_name).await;

  let taken = Taken {
    agent: &supervisor.name,
    chat_id,
    why: due.why,
    seconds: took.elapsed().as_secs(),
  };

  taken.in_(&ground.db, &mut handing.log, trim(&reply.text)).await
}

// A handoff send under way: whose it is, what it is made from and the run it is written down as.
struct Handing<'a> {
  ground: &'a Ground,
  hold: &'a ResetHold,
  supervisor: &'a Speaker,
  chat_id: i64,
  due: &'a Due,
  began: i64,
  run_name: String,
  model: String,
  log: RunLog,
}

impl Handing<'_> {
  async fn failed(&mut self, detail: &str) {
    let line = Line {
      kind: "end",
      text: detail.to_owned(),
      state: Some("failed"),
      ..Line::default()
    };

    self.log.write(&self.ground.db, line).await;
    eprintln!(
      "supervisor {} in chat {}: the handoff failed: {detail}",
      self.supervisor.name, self.chat_id
    );
  }

  // The place the room's program stands in and the send composed for it. The handoff goes into the program the
  // room's sends go into: the main one, or the room's own.
  async fn composed(
    &self,
    instruction: &str,
    card: Option<&crate::cards::Held>,
  ) -> (String, Result<ComposedSend, Refusal>) {
    let (supervisor, chat_id, due) = (self.supervisor, self.chat_id, self.due);
    let machine = harness_providers::Machine::of_process(self.ground.roots.data.clone());
    let place = match super::own_rooms::room_place(&self.ground.db, &supervisor.name, chat_id).await {
      Ok(place) => place,
      Err(why) => {
        eprintln!(
          "supervisor {} in chat {chat_id}: where its program stands: {}",
          supervisor.name, why.detail
        );
        supervisor.name.clone()
      }
    };
    let session = room_session_id(&supervisor.name, &place, chat_id);
    let composed = compose(
      self.ground,
      &machine,
      &SupervisorSend {
        agent: &supervisor.name,
        place: &place,
        session: &session,
        chat_id,
        provider: due.provider.name(),
        model: &self.model,
        system: &due.system,
        prompt: instruction,
        resume: Some((&due.session, due.placement.as_deref())),
        opens: None,
        card,
        run: &self.run_name,
        answers: &[],
        generation: &due.generation,
        began: self.began,
        talk: None,
      },
    )
    .await;

    (place, composed)
  }

  async fn say_start(&mut self, percent: &str) {
    let name = self.supervisor.shown();
    let opening = match self.due.why {
      Why::Limit => {
        fill_marks(&SUPERVISOR_RUNNER.log.handoff_start, &[("name", name), ("percent", percent)])
      }
      Why::Documents => fill_marks(&SUPERVISOR_RUNNER.log.handoff_documents, &[("name", name)]),
      Why::Road => fill_marks(&SUPERVISOR_RUNNER.log.handoff_road, &[("name", name)]),
      Why::Reset => fill_marks(&SUPERVISOR_RUNNER.log.handoff_reset, &[("name", name)]),
      Why::CleanReset => fill_marks(&SUPERVISOR_RUNNER.log.handoff_clean, &[("name", name)]),
      Why::Cold => SUPERVISOR_RUNNER.log.handoff_cold.clone(),
    };

    self
      .log
      .write(
        &self.ground.db,
        Line {
          kind: "start",
          text: opening,
          ..Line::default()
        },
      )
      .await;
  }

  async fn refused_compose(&mut self, card: Option<&crate::cards::Held>, detail: &str) {
    if let Some(card) = card {
      crate::cards::give_back(self.ground, card).await;
    }

    let _keeping = self.hold.keeping().await;

    if overtaken::overtaken(&self.ground.db, &self.supervisor.name, self.began).await {
      overtaken::take_back(&self.ground.db, &self.run_name).await;
      return;
    }

    self.failed(detail).await;
  }

  // The send kept while it goes, so a server started after this one goes down takes it up.
  async fn kept_in_flight(&self, place: &str) -> Carrying {
    crate::run_pickup::keep(
      &self.ground.db,
      &InFlight {
        session: room_session_id(&self.supervisor.name, place, self.chat_id),
        run: self.run_name.clone(),
        key: None,
        agent: self.supervisor.name.clone(),
        chat_id: Some(self.chat_id),
        ledger: None,
        job: None,
        seat: None,
        handoff: Some(self.due.why),
        started_at: self.began,
      },
    )
    .await;

    Carrying::of(&self.run_name)
  }

  async fn overtaken(&self, session: &str) {
    overtaken::take_back(&self.ground.db, &self.run_name).await;
    super::run::let_go_overtaken(
      self.ground,
      &self.supervisor.name,
      self.due.provider,
      &self.model,
      session,
    )
    .await;
    println!(
      "supervisor {} in chat {}: its reset overtook the handoff",
      self.supervisor.name, self.chat_id
    );
  }
}

// A handoff send that ended answered, whose note a next generation opens on.
struct Taken<'a> {
  agent: &'a str,
  chat_id: i64,
  why: Why,
  seconds: u64,
}

impl Taken<'_> {
  // The next generation opened on `note`, a clean reset's on none; a send that wrote none leaves the session as it
  // was. Answers whether a generation opened.
  async fn in_(&self, db: &sea_orm::DatabaseConnection, log: &mut RunLog, note: &str) -> bool {
    let (agent, chat_id) = (self.agent, self.chat_id);
    let end = |text: String, state: &'static str| Line {
      kind: "end",
      text,
      state: Some(state),
      ..Line::default()
    };
    let clean = self.why == Why::CleanReset;

    if let Ok(Some(closing)) = sessions::session(db, agent, chat_id).await {
      let _ = sessions::record_answer(db, &closing, None, None).await;
    }

    if !clean && (note.is_empty() || note.to_lowercase() == SUPERVISOR_RUNNER.no_note) {
      log.write(db, end(SUPERVISOR_RUNNER.log.no_handoff.clone(), "failed")).await;
      eprintln!(
        "supervisor {agent} in chat {chat_id}: the session wrote no handoff note, it goes on as it was"
      );
      return false;
    }

    // A clean reset opens its generation on no note, whatever the send answered.
    let opened = if clean {
      sessions::open_generation(db, agent, chat_id).await
    } else {
      sessions::hand_over(db, agent, chat_id, note).await
    };

    match opened {
      Ok(opened) => {
        let seconds = self.seconds.to_string();
        let generation = opened.generation.to_string();
        let text = if clean {
          fill_marks(
            &SUPERVISOR_RUNNER.log.started_clean,
            &[("seconds", &seconds), ("generation", &generation)],
          )
        } else {
          let chars = length(note).to_string();
          let marks = [("chars", chars.as_str()), ("seconds", &seconds), ("generation", &generation)];

          fill_marks(&SUPERVISOR_RUNNER.log.handed_over, &marks)
        };

        log.write(db, end(text, "succeeded")).await;
        true
      }
      Err(why) => {
        let what = if clean { "clean reset" } else { "handoff" };

        log.write(db, end(why.detail.clone(), "failed")).await;
        eprintln!("supervisor {agent} in chat {chat_id}: the {what} failed: {}", why.detail);
        false
      }
    }
  }
}

/// The next generation opened without the note the room's session was owed, the loss written down and the
/// receiver told.
pub async fn opened_without_note(ground: &Ground, agent: &str, chat_id: i64, why: Why, cold: bool) {
  let db = &ground.db;

  if let Err(why) = sessions::open_generation(db, agent, chat_id).await {
    eprintln!(
      "supervisor {agent} in chat {chat_id}: the next generation did not open after the handover: {}",
      why.detail
    );
  }

  // The generation opened without the note it was owed: the receiver opens its first send on what it keeps of
  // the room's answers (docs/sessions.md, 「A restart hands the session over」), unless the reset it carries out
  // is clean, whose generation opens on nothing.
  // The state is read by the id the room's sends go by, which a program of the room's own names apart.
  let own = super::own_rooms::place_key(agent, &chat_id.to_string());
  let id = match super::own_rooms::room_place(db, agent, chat_id).await {
    Ok(place) if place == own => super::own_rooms::session_id(agent, &chat_id.to_string()),
    _ => sessions::room_session_id(agent, chat_id),
  };
  let marked = match why {
    Why::CleanReset => Ok(()),
    _ if cold => super::replacement::skip(db, &id, crate::now_ms()).await,
    _ => super::replacement::lose(db, &id).await,
  };

  if let Err(lost) = marked {
    eprintln!(
      "supervisor {agent} in chat {chat_id}: the handoff it lost was not written down: {}",
      lost.detail
    );
  }

  told(ground, agent, chat_id, why).await;
}

/// What a room's owed handover leaves once its generation opened: the program that stood on `session` let go, the
/// reset it carried out settled and the debt with it.
pub async fn carried_out(ground: &Ground, agent: &str, chat_id: i64, session: &str) {
  let db = &ground.db;

  super::run::let_go(ground, agent, &[session.to_owned()]).await;

  if sessions::reset_waiting(db, agent, chat_id).await.unwrap_or(false)
    && let Err(why) = sessions::settle_reset(db, agent, chat_id).await
  {
    eprintln!(
      "supervisor {agent} in chat {chat_id}: the reset its handover carried out was not settled: {}",
      why.detail
    );
  }

  if let Err(why) = super::replacement::settle_room(db, agent, chat_id).await {
    eprintln!("supervisor {agent} in chat {chat_id}: the handover owed was not let go: {}", why.detail);
  }
}

// The harness session the room holds, where its handover is the one owed.
async fn owed_session(ground: &Ground, agent: &str, chat_id: i64) -> Option<String> {
  let db = &ground.db;
  let owed = super::replacement::room_owed(db, agent, chat_id).await.ok().flatten()?;
  let held = sessions::session(db, agent, chat_id).await.ok().flatten()?.harness?;

  (held.id == owed.session).then_some(owed.session)
}

/// A handoff send a server before this one left in flight, come to its end: only one that ended answered hands its
/// note over, and the receiver is told of the generation it opened. One the restart cut before it `reached` its
/// program asked the session nothing, so a handover owed stays owed.
pub async fn taken_up(
  ground: &Ground,
  flight: &InFlight,
  why: Why,
  came: &Came,
  reached: bool,
  log: &mut RunLog,
) {
  let (db, agent) = (&ground.db, flight.agent.as_str());
  let Some(chat_id) = flight.chat_id else { return };

  if overtaken::overtaken(db, agent, flight.started_at).await {
    overtaken::take_back(db, &flight.run).await;
    println!("supervisor {agent} in chat {chat_id}: its reset overtook the handoff");

    return;
  }

  // Read before anything opens the next generation.
  let owed = owed_session(ground, agent, chat_id).await;
  let Came::Answered(reply) = came else {
    let text = format!("the handoff's send did not end answered: {came:?}");

    log
      .write(
        db,
        Line {
          kind: "end",
          text: text.clone(),
          state: Some("failed"),
          ..Line::default()
        },
      )
      .await;
    eprintln!("supervisor {agent} in chat {chat_id}: {text}");

    // The session was asked once, so the next generation opens without the note, as after a send made here.
    if let Some(session) = owed.filter(|_| reached) {
      opened_without_note(ground, agent, chat_id, why, false).await;
      carried_out(ground, agent, chat_id, &session).await;
    }

    return;
  };
  let taken = Taken {
    agent,
    chat_id,
    why,
    seconds: u64::try_from((crate::now_ms() - flight.started_at) / 1000).unwrap_or_default(),
  };

  if taken.in_(db, log, trim(&reply.text)).await {
    told(ground, agent, chat_id, why).await;
  } else if owed.is_some() {
    opened_without_note(ground, agent, chat_id, why, false).await;
  }

  if let Some(session) = owed {
    carried_out(ground, agent, chat_id, &session).await;
  }
}
