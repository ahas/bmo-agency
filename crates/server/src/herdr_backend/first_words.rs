//! A live talk's first words (docs/supervisors.md, 「A talk's first words」): a small program beside the talk's
//! session, handed the caller's words as its whole system prompt and asked for one sentence, whose text is
//! handed back as soon as it is written. It stands in a place of its own, holds no tools, and leaves the talk's
//! session and the supervisor's records as they are.

use agent_session::GateAsk;
use policy::chat_line::CHAT_LINE;
use policy::first_words::FIRST_WORDS;

use super::sends::answered_line;
use super::*;
use crate::Refusal;
use crate::lines::place::Place;
use crate::road::Road;
use crate::supervisor_run::live_road;
use crate::supervisor_run::own_rooms::first_place_key;
use crate::supervisor_run::run::{Release, take_down_in};
use crate::supervisors::Supervisor;
use crate::watches::links;

/// What the program of a talk's place stands on, and whether a send of it goes.
#[derive(Default)]
pub(super) struct Slot {
  // Names the ask that holds the slot, so one cleared meanwhile knows it was.
  number: u64,
  busy: bool,
  held: Option<Held>,
  // The system prompt composed for the caller's words, kept so an ask reads no persona twice in one talk.
  system: Option<(String, String)>,
}

// The harness session the next ask goes on in, and what it was opened on.
#[derive(Clone)]
struct Held {
  session: String,
  opened_on: String,
}

/// What an ask of a talk's first words came to: their text, or why there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
  pub text: Option<String>,
  pub why: Option<Missed>,
  pub asked_at: i64,
  pub at: i64,
}

/// Why an ask came to no words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missed {
  Late,
  Busy,
  NotStanding,
  Failed,
}

impl Missed {
  pub fn word(self) -> &'static str {
    match self {
      Self::Late => "late",
      Self::Busy => "busy",
      Self::NotStanding => "not-standing",
      Self::Failed => "failed",
    }
  }
}

// One ask's hold on a place's slot, let go as it is dropped.
struct Claim {
  backend: Arc<HerdrSessions>,
  key: String,
  number: u64,
}

impl Claim {
  // Whether the place was not cleared since the ask claimed it.
  fn current(&self) -> bool {
    self.backend.first_slots().get(&self.key).is_some_and(|slot| slot.number == self.number)
  }
}

impl Drop for Claim {
  fn drop(&mut self) {
    if let Some(slot) = self.backend.first_slots().get_mut(&self.key)
      && slot.number == self.number
    {
      slot.busy = false;
    }
  }
}

// One ask as it goes out.
struct Asked {
  agent: String,
  chat_id: i64,
  road: Road,
  system: String,
  prompt: String,
  run: String,
  // The id the send's written text is read under.
  written: SessionId,
}

impl HerdrSessions {
  pub(super) fn first_slots(&self) -> std::sync::MutexGuard<'_, HashMap<String, Slot>> {
    self.first.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  /// One sentence asked of the program beside a live talk's session, on the road that session stands on: its
  /// text as soon as it is written, or why there is none. The send goes on past `within`, and a `within` of
  /// nothing only sends, which readies the program.
  pub async fn first_words(
    self: &Arc<Self>,
    session: &SessionId,
    system: String,
    prompt: String,
    within: Duration,
  ) -> Result<Said, Fault> {
    let (agent, scope) = self.scope_held(session)?;

    self.admitted(&agent, &scope).await?;

    let refused = |why: String| fault(FaultKind::Refused, why);
    let Scope::LiveTalk(room) = &scope else {
      return Err(refused(format!("{session} is no live talk's session, which alone has first words")));
    };
    let chat_id: i64 = room.parse().map_err(|_| refused(format!("{session} names no room")))?;

    if system.trim().is_empty() {
      return Err(refused("first words are asked with their system prompt".to_owned()));
    }

    let asked_at = now_ms();
    let said = |text: Option<String>, why: Option<Missed>| {
      Ok(Said {
        text,
        why,
        asked_at,
        at: now_ms(),
      })
    };
    let lane = Lane::Live {
      agent: &agent,
      chat_id,
    };
    let Some(road) = self.talk_road(lane).await? else {
      return said(None, Some(Missed::NotStanding));
    };
    let key = first_place_key(&agent, room);
    let number = self.numbered.fetch_add(1, Ordering::Relaxed);

    {
      let mut slots = self.first_slots();
      let slot = slots.entry(key.clone()).or_default();

      if slot.busy {
        drop(slots);

        return said(None, Some(Missed::Busy));
      }

      slot.busy = true;
      slot.number = number;
    }

    let claim = Claim {
      backend: self.clone(),
      key,
      number,
    };
    let written = SessionId(format!("{agent}@{}#{number}", claim.key));
    let asked = Asked {
      agent,
      chat_id,
      road,
      system,
      prompt,
      run: format!("first-words-{}", uuid::Uuid::new_v4()),
      written: written.clone(),
    };
    let backend = self.clone();
    let sending = tokio::spawn(async move { backend.say_first(claim, asked).await });

    if within.is_zero() {
      return said(None, Some(Missed::Late));
    }

    match self.first_text(&written, sending, within).await {
      Ok(text) => said(Some(text), None),
      Err(missed) => said(None, Some(missed)),
    }
  }

  // The first text the send writes within the wait, or its answer where it ends sooner.
  async fn first_text(
    &self,
    written: &SessionId,
    mut sending: tokio::task::JoinHandle<Option<String>>,
    within: Duration,
  ) -> Result<String, Missed> {
    let late = tokio::time::sleep(within);
    let mut look = tokio::time::interval(Duration::from_millis(FIRST_WORDS.look_ms));

    tokio::pin!(late);

    loop {
      tokio::select! {
        biased;
        ended = &mut sending => {
          return ended.ok().flatten().filter(|text| !text.trim().is_empty()).ok_or(Missed::Failed);
        }
        _ = look.tick() => {
          if let Some(output) = self.outputs.read(written)
            && !output.text.trim().is_empty()
          {
            return Ok(output.text);
          }
        }
        () = &mut late => return Err(Missed::Late),
      }
    }
  }

  // The ask's send carried whole, apart from the caller that waits on its first text; its answer, where it came
  // to one.
  async fn say_first(self: Arc<Self>, claim: Claim, asked: Asked) -> Option<String> {
    let ground = self.ground();
    let key = claim.key.clone();
    let session = SessionId(format!("{}@{key}", asked.agent));

    if let Err(why) = self.stand_on_node(&asked.agent, &key, &session).await {
      eprintln!("{session}: {} was not placed: {}", asked.run, why.message);
      return None;
    }

    super::rests::withdraw(&ground.roots.place(&key));
    self.first_used(&key);

    let mut full = false;
    let send = Box::pin(self.first_send(&claim, &asked, &mut full));
    let (run, road) = (asked.run.clone(), asked.road.clone());
    let came =
      supplied_send(ground, &asked.agent, Some(asked.chat_id), &key, Some(road), &run, None, send).await;

    self.outputs.forget(&asked.written);
    self.first_used(&key);

    let text = match came {
      Ok(Came::Answered(text, ..)) => Some(text),
      Ok(Came::Failed(why, _) | Came::Closed { reason: why, .. }) => {
        eprintln!("{session}: {run} came to no words: {why}");
        None
      }
      Ok(_) => None,
      Err(why) => {
        eprintln!("{session}: {run} was not sent: {}", why.message);
        None
      }
    };

    // A send that stood the program up again after its talk ended leaves none standing.
    let cleared = !self.first_slots().contains_key(&claim.key);

    if cleared || (full && claim.current()) {
      // Apart from the answer, the slot held until it is done.
      let backend = self.clone();

      tokio::spawn(async move {
        if cleared {
          backend.first_clear(&asked.agent, asked.chat_id).await;
        } else {
          backend.first_renew(&claim.key).await;
        }

        drop(claim);
      });
    }

    text
  }

  // The caller's system prompt with the supervisor's persona behind it, where its layers leave it one.
  async fn first_system(
    &self,
    claim: &Claim,
    asked: &Asked,
    supervisor: &Supervisor,
  ) -> Result<String, Fault> {
    let kept = self.first_slots().get(&claim.key).and_then(|slot| slot.system.clone());

    if let Some((caller, system)) = kept
      && caller == asked.system
    {
      return Ok(system);
    }

    let ground = self.ground();
    let refused = |why: String| fault(FaultKind::Refused, why);
    let (agent, owner) = (asked.agent.as_str(), supervisor.owner_account);
    let service = crate::apps::service(ground);
    let layers =
      crate::prompt_layers::of_supervisor(&ground.db, &service, owner, supervisor.serves_platform)
        .await
        .map_err(refused)?;
    let layers = room_settings::layered(&ground.db, agent, &claim.key, layers)
      .await
      .map_err(|why| refused(why.detail))?;
    let persona = match layers.persona_none {
      true => None,
      false => {
        crate::lines::chat::persona_of(ground, agent, owner, None)
          .await
          .map_err(|why| refused(why.detail))?
          .text
      }
    };
    let system = match persona.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
      Some(persona) => format!("{}\n\n{}\n\n{persona}", asked.system.trim(), CHAT_LINE.persona.header),
      None => asked.system.trim().to_owned(),
    };

    if let Some(slot) = self.first_slots().get_mut(&claim.key) {
      slot.system = Some((asked.system.clone(), system.clone()));
    }

    Ok(system)
  }

  // The run an ask goes out on: the caller's system prompt and the supervisor's persona, on the road's model at
  // its lowest, resuming the session the place holds where that was opened on the same.
  async fn first_run(&self, claim: &Claim, asked: &Asked) -> Result<(GateAsk, ChatRun, String), Fault> {
    let ground = self.ground();
    let refused = |why: Refusal| fault(FaultKind::Refused, why.detail);
    let (agent, key) = (asked.agent.as_str(), claim.key.as_str());
    let Some(pinned) = pinned(ground, agent, key).await? else {
      return Err(fault(FaultKind::Unknown, format!("no agent is named {agent}")));
    };
    let entry = live_road::lowest_entry(ground, &pinned.supervisor, &asked.road).await;
    let system = self.first_system(claim, asked, &pinned.supervisor).await?;
    let gate = GateAsk {
      system: Some(system),
      thinking: Some(false),
      model: Some(entry.model),
      effort: entry.effort,
      answer_tokens: entry.answer_tokens,
    };
    let cwd = ground.roots.deploy.to_string_lossy().into_owned();
    let mut run = gate_run(ground, agent, &gate, &asked.prompt, &cwd).map_err(refused)?;

    run.place = key.to_owned();

    let opened_on = format!("{} {} {} {}", asked.road.provider, run.model, run.effort, run.system_hash);

    run.resume = self
      .first_slots()
      .get(key)
      .and_then(|slot| slot.held.as_ref())
      .filter(|held| held.opened_on == opened_on)
      .map(|held| held.session.clone());

    Ok((gate, run, opened_on))
  }

  // The send on the road the talk stands on, its program standing in the first words' place.
  async fn first_send(&self, claim: &Claim, asked: &Asked, full: &mut bool) -> Result<Came, Fault> {
    let ground = self.ground();
    let agent = asked.agent.as_str();
    let provider = asked.road.provider.as_str();
    let (gate, run, opened_on) = self.first_run(claim, asked).await?;

    if !claim.current() {
      return Ok(Came::Stopped);
    }

    let began = now_ms();
    let mut log = RunLog::new(Target {
      agent: agent.to_owned(),
      kind: AgentKind::Supervisor,
      run: asked.run.clone(),
      chat_id: Some(asked.chat_id),
      job_id: None,
    });
    let shown = OutputWatch {
      outputs: &self.outputs,
      session: &asked.written,
    };

    self.outputs.begun(&asked.written, &asked.run);

    let came = if provider == CHAT_PROVIDER {
      let composed =
        compose_prepared(ground, &ground.machine(), &run, &asked.prompt, &asked.run, &[], began).await;

      match composed {
        Ok(composed) => {
          crate::on_heap(|| {
            run_send(
              ground,
              &run.place,
              crate::lines::chat::LINE,
              CHAT_PROVIDER,
              &composed,
              run.resume.as_deref(),
              &mut log,
              false,
              None,
              Some(Duration::from_secs(FIRST_WORDS.send_bound_seconds)),
              Some(shown),
            )
          })
          .await
        }
        Err(why) => Err(NoAnswer::Failed(why.detail)),
      }
    } else {
      // The stand-in roads take no bound of their own.
      let bound = Duration::from_secs(FIRST_WORDS.send_bound_seconds);
      let send = crate::on_heap(|| {
        crate::chat_stand_in::gate_send_on(ground, &mut log, &run, provider, &[], began, &gate, Some(shown))
      });

      match tokio::time::timeout(bound, send).await {
        Ok(came) => came,
        Err(_) => {
          // Let go as a grown session is: the program may still be at work on the ask.
          *full = true;
          Err(NoAnswer::Failed("the send went past its bound".to_owned()))
        }
      }
    };

    let reply = match came {
      Ok(reply) => reply,
      Err(no) => {
        self.first_held(claim, None);

        let (reason, engine) = failure_of(no);
        let line = Line {
          kind: "end",
          text: reason.clone(),
          state: Some("failed"),
          ..Line::default()
        };

        log.write(&ground.db, line).await;

        return Ok(Came::Failed(reason, engine));
      }
    };

    // The supervisor's spend, with no word of its last answer or road: those are its own sends'.
    let account = slot_account(&reply.mode, reply.account.as_deref());

    if let Some(spent) =
      UsageSpent::of(agent, Some(&asked.run), now_ms() / 1000, &reply.spend, |_| account.clone())
    {
      ground.events.publish(spent);
    }

    answered_line(&mut log, &ground.db).await;

    let tokens = reply.context_tokens.unwrap_or_else(|| {
      reply
        .spend
        .iter()
        .flat_map(|spent| [spent.input_tokens, spent.cache_read_tokens, spent.output_tokens])
        .flatten()
        .sum()
    });
    let held = (!reply.session_id.is_empty()).then(|| Held {
      session: reply.session_id.clone(),
      opened_on,
    });

    self.first_held(claim, held);
    *full = tokens >= FIRST_WORDS.session_tokens;

    Ok(Came::answered(&reply))
  }

  fn first_held(&self, claim: &Claim, held: Option<Held>) {
    if let Some(slot) = self.first_slots().get_mut(&claim.key)
      && slot.number == claim.number
    {
      slot.held = held;
    }
  }

  fn first_used(&self, key: &str) {
    self
      .own_used
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .insert(key.to_owned(), Instant::now());
  }

  /// A talk started again composes its first words' system prompt anew.
  pub(super) fn first_recompose(&self, agent: &str, chat_id: i64) {
    if let Some(slot) = self.first_slots().get_mut(&first_place_key(agent, &chat_id.to_string())) {
      slot.system = None;
    }
  }

  // A session grown past its bound let go: the program ended and the record its place keeps of the session
  // removed, so the next ask opens a fresh one.
  async fn first_renew(&self, key: &str) {
    let ground = self.ground();

    if let Some(slot) = self.first_slots().get_mut(key) {
      slot.held = None;
    }

    take_down_in(ground, key, &Release::Killed, |_| true).await;

    let record = ground.roots.place(key).join("session.json");

    if let Err(why) = std::fs::remove_file(&record)
      && why.kind() != std::io::ErrorKind::NotFound
    {
      eprintln!("{key}: its session was not let go: {why}");
    }
  }

  /// The first words' program of a talk cleared away with its workspace, and its place taken off the node it
  /// stood on. One that would not go leaves the place marked, for the clearing pass to end again.
  pub(super) async fn first_clear(&self, agent: &str, chat_id: i64) {
    let ground = self.ground();
    let key = first_place_key(agent, &chat_id.to_string());

    self.first_slots().remove(&key);

    let standing = Place::of(&ground.roots.data, &key);

    if !standing.path.is_dir() {
      return;
    }

    let taken = take_down_in(ground, &key, &Release::Killed, |_| true).await;

    if !taken && standing.program().is_some() && standing.program_alive().is_some() {
      eprintln!("{key}: its program was not taken down");
      return;
    }

    if !self.close_screen(&key).await {
      return;
    }

    super::rests::withdraw(&standing.path);

    if let Err(why) = self.unmark_place(&key).await {
      eprintln!("{key}: its place was not taken off its node: {}", why.message);
    }
  }

  /// A place taken off the node it stood on, so the node's link lets go of it.
  pub(super) async fn unmark_place(&self, key: &str) -> Result<(), Fault> {
    let ground = self.ground();
    let place = ground.roots.place(key);
    let Some(node) = links::place_node(&place) else { return Ok(()) };

    links::mark_place_on(&place, None, "").map_err(|why| fault(FaultKind::Refused, why))?;

    if let Err(why) =
      links::write_node_spec(&ground.db, ground.peers.machines.as_ref(), &ground.roots, &node).await
    {
      eprintln!("{}: {node}'s link spec was not written again: {why}", place.display());
    }

    Ok(())
  }
}
