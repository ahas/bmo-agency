//! A turn of a live voice talk answered as its supervisor (docs/supervisors.md, 「The live talk」): one streamed
//! request through the model gateway on the registration or member the supervisor's `liveModel` names, its words
//! told as they are written; a request that needs records or work handed back to the caller, and so are words
//! that were not meant for the supervisor, a speaker's claim of their voice and a correction of a misheard word.
//! Where `liveModel` names none, the whole of what was said is handed back without asking any model. A caller
//! that lets go cuts the request and gives back what it held.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use bmo_agency_client::{LiveAnswerAsk, LiveLine};
use futures_util::StreamExt;
use harness_machine::members::Member;
use policy::control_words::CONTROL_WORDS;
use policy::fill_marks;
use policy::supervisors::SUPERVISORS;
use serde::Deserialize;
use serde_json::{Value, json};
use sse_stream::SseStream;
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout_at};

use crate::cards;
use crate::control::Refused;
use crate::control::registry::{self, Registration};
use crate::control::supervisor_settings::{Settings, live_members};
use crate::lines::{Trees, read_required};
use crate::places::Ground;
use crate::run_ledger;
use crate::run_log::lines::Line;
use crate::run_log::{AgentKind, RunLog, Target};
use crate::supervisors::Supervisor;

/// What a live answer's work units open with.
pub const KEY: &str = "live";

// The agent folder the live talk's instructions stand in.
const AGENT: &str = "live";

// The tools a turn may call.
const HAND_OVER: &str = "hand_over";
const LET_PASS: &str = "let_pass";
const CLAIM_VOICE: &str = "claim_voice";
const CORRECT_HEARING: &str = "correct_hearing";

/// How long the model is waited for: its first word, and then each piece after the one before.
#[derive(Clone, Copy, Debug)]
pub struct Patience {
  pub first: Duration,
  pub stall: Duration,
}

impl Patience {
  /// The policy's.
  pub fn standing() -> Self {
    Self {
      first: Duration::from_millis(SUPERVISORS.live_first_word_ms),
      stall: Duration::from_millis(SUPERVISORS.live_stall_ms),
    }
  }
}

/// Why a turn has no whole answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
  /// The model's road refused the request, could not be reached, or broke off.
  Refused,
  /// The model has no room for one request more.
  Full,
  /// The model did not answer soon enough.
  Slow,
}

impl Failure {
  pub fn code(self) -> &'static str {
    match self {
      Self::Refused => "refused",
      Self::Full => "full",
      Self::Slow => "slow",
    }
  }
}

/// What a turn tells its caller, in the order it happens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
  Words(String),
  Handed(String),
  /// What was said was not meant for the supervisor.
  Passed,
  /// The speaker claimed the voice as theirs: under the name given, or as the account's owner.
  Claimed(Option<String>),
  /// The speaker corrected a word of the talk that was heard wrong.
  Misheard {
    heard: String,
    meant: String,
  },
  Ended {
    first_word_ms: Option<i64>,
    total_ms: i64,
  },
  Failed(Failure),
}

impl Told {
  /// The frame's name and data.
  pub fn frame(&self) -> (&'static str, Value) {
    match self {
      Self::Words(text) => ("words", json!({ "text": text })),
      Self::Handed(request) => ("handed", json!({ "request": request })),
      Self::Passed => ("passed", json!({})),
      Self::Claimed(name) => ("claimed", json!({ "name": name })),
      Self::Misheard { heard, meant } => ("misheard", json!({ "heard": heard, "meant": meant })),
      Self::Ended {
        first_word_ms,
        total_ms,
      } => ("ended", json!({ "firstWordMs": first_word_ms, "totalMs": total_ms })),
      Self::Failed(why) => ("failed", json!({ "code": why.code() })),
    }
  }
}

// The work units of the answers this process has going.
static GOING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

struct Going(String);

impl Drop for Going {
  fn drop(&mut self) {
    GOING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&self.0);
  }
}

/// Whether the run of a work unit is a live answer's that nothing in this process carries any more.
pub fn left_behind(unit: &str) -> bool {
  unit.strip_prefix(KEY).is_some_and(|rest| rest.starts_with(':'))
    && !GOING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(unit)
}

// The card the answers out at once on a registration share.
static ANSWERING: LazyLock<Arc<cards::Sharing>> = LazyLock::new(Arc::default);

// What tells two answers begun in the same millisecond apart.
static RECORDED: AtomicU64 = AtomicU64::new(0);

/// One turn of a supervisor's live talk, told as it is answered; refused before anything is asked where the
/// supervisor is none or its live talk is off, as it is for a model to ask where the supervisor is of no account.
pub async fn answer(
  ground: Arc<Ground>,
  supervisor: &str,
  asked: LiveAnswerAsk,
  patience: Patience,
) -> Result<mpsc::Receiver<Told>, Refused> {
  if asked.said.trim().is_empty() {
    return Err(
      Refused::new(StatusCode::BAD_REQUEST, CONTROL_WORDS.supervisors.live_said.as_str())
        .with_code("bad-request"),
    );
  }

  let held = crate::supervisors::named(&ground.db, supervisor).await?.ok_or_else(|| {
    Refused::new(
      StatusCode::NOT_FOUND,
      fill_marks(&CONTROL_WORDS.supervisors.not_supervisor, &[("agent", supervisor)]),
    )
    .with_code("not-found")
  })?;
  let settings = Settings::of(&ground.db, supervisor).await?;
  let off = || {
    Refused::new(StatusCode::CONFLICT, CONTROL_WORDS.supervisors.live_off.as_str()).with_code("live-off")
  };

  if !settings.live_on {
    return Err(off());
  }

  let Some(named) = &settings.live_model else {
    return Ok(alone(asked.said));
  };
  let speaker = match registry::registration(&ground.db, named).await?.filter(Registration::offered) {
    Some(registration) => Some(Speaker::Registration(Box::new(registration))),
    None => live_members(&ground.roots.data, &held)
      .into_iter()
      .find(|member| member.name == *named)
      .map(|member| Speaker::Member(Box::new(member))),
  };
  // A turn goes out on the owner's call key, so a supervisor of no account has none to ask under.
  let Some((speaker, owner)) = speaker.zip(held.owner_account) else {
    return Err(off());
  };
  let recent = match settings.live_recent_on {
    true => asked.recent.as_slice(),
    false => &[],
  };
  let system = system_prompt(&ground, &held).await?;
  let request = speaker.request(&system, &asked.talk, recent, &asked.said);
  let (tell, told) = mpsc::channel(32);
  let turn = Turn {
    ground,
    supervisor: held.name,
    owner,
    speaker,
    request,
    said: asked.said,
    patience,
  };

  tokio::spawn(turn.run(tell));

  Ok(told)
}

// A supervisor answering alone: what was said handed back, with no model asked and nothing recorded.
fn alone(said: String) -> mpsc::Receiver<Told> {
  let (tell, told) = mpsc::channel(2);
  let ended = Told::Ended {
    first_word_ms: None,
    total_ms: 0,
  };

  for one in [Told::Handed(said), ended] {
    tell.try_send(one).expect("the channel holds both");
  }

  told
}

// What answers a turn first.
enum Speaker {
  Registration(Box<Registration>),
  Member(Box<Member>),
}

impl Speaker {
  fn name(&self) -> &str {
    match self {
      Self::Registration(registration) => &registration.name,
      Self::Member(member) => &member.name,
    }
  }

  // The provider its run is filed under.
  fn source(&self) -> &str {
    match self {
      Self::Registration(_) => registry::PROVIDER,
      Self::Member(member) => member.road.as_deref().unwrap_or(&member.provider),
    }
  }

  fn request(&self, system: &str, talk: &[LiveLine], recent: &[LiveLine], said: &str) -> Value {
    let mut request = gateway_request(self.name(), system, talk, recent, said);

    // A member is a provider's API, which refuses a local engine's template keys, and it thinks by default, which
    // would spend a live answer's few tokens before its first word.
    if let Self::Member(_) = self {
      if let Some(fields) = request.as_object_mut() {
        fields.remove("chat_template_kwargs");
      }

      request["thinking"] = json!({ "type": "disabled" });
    }

    request
  }
}

// The persona, where the delegation chain has not chosen none, then the live talk's instructions: the part of the
// request no turn changes.
async fn system_prompt(ground: &Ground, held: &Supervisor) -> Result<String, Refused> {
  let service = crate::apps::service(ground);
  let (persona, layers) = tokio::join!(
    crate::lines::persona::base_persona(
      ground.peers.brain.as_ref(),
      &held.name,
      ground.config.persona_values.as_deref(),
      None,
    ),
    crate::prompt_layers::of(&ground.db, &service, held.owner_account, held.serves_platform),
  );
  // A turn carries none of the organisation's instructions, so an unread chain does not refuse it.
  let persona_none = layers
    .map_err(|why| eprintln!("{}: the live talk's persona choice was not read: {why}", held.name))
    .is_ok_and(|layers| layers.persona_none);
  let page = read_required(&Trees::of(ground).agent_dir(AGENT).join("system.md"))
    .map_err(|why| Refused::new(StatusCode::INTERNAL_SERVER_ERROR, why.detail))?;

  if persona_none {
    return Ok(page);
  }

  if let Some(why) = &persona.unused {
    eprintln!("{}: the live talk's persona: {why}", held.name);
  }

  Ok(match persona.text {
    Some(persona) => format!("{}\n\n{page}", persona.trim()),
    None => page,
  })
}

/// The request a turn is: the system prompt, the talk so far, then what changes turn by turn — the room's recent
/// messages where any go, and what was just said — streamed, with thinking off and its four tools: the hand-over,
/// letting words pass, claiming a voice and correcting a misheard word.
pub fn gateway_request(
  model: &str,
  system: &str,
  talk: &[LiveLine],
  recent: &[LiveLine],
  said: &str,
) -> Value {
  let mut turns: Vec<(&str, String)> = vec![];
  let mut add = |role, text: &str| match turns.last_mut() {
    Some((last, held)) if *last == role => {
      held.push('\n');
      held.push_str(text);
    }
    _ => turns.push((role, text.to_owned())),
  };

  for line in talk {
    add(if line.own { "assistant" } else { "user" }, &line.text);
  }

  if recent.is_empty() {
    add("user", said);
  } else {
    let lines: Vec<String> = recent
      .iter()
      .map(|line| format!("{}: {}", if line.own { "you" } else { "them" }, line.text))
      .collect();

    add(
      "user",
      &format!("Recent messages of the room:\n{}\n\nSaid now:\n{said}", lines.join("\n")),
    );
  }

  let mut messages = vec![json!({ "role": "system", "content": system })];

  messages.extend(turns.into_iter().map(|(role, content)| json!({ "role": role, "content": content })));

  json!({
    "model": model,
    "messages": messages,
    "stream": true,
    "stream_options": { "include_usage": true },
    "max_tokens": SUPERVISORS.live_answer_tokens,
    "chat_template_kwargs": { "enable_thinking": false },
    "tools": [
      tool(
        HAND_OVER,
        "Hand what was asked to the one who has the records, the tools and the time.",
        json!({ "request": { "type": "string" } }),
        &["request"],
      ),
      tool(LET_PASS, "What was just said was not said to you: say nothing.", json!({}), &[]),
      tool(
        CLAIM_VOICE,
        "The speaker said that the voice just heard is theirs.",
        json!({ "name": {
          "type": "string",
          "description": "The speaker's name, only where they are not the account's owner.",
        } }),
        &[],
      ),
      tool(
        CORRECT_HEARING,
        "The speaker corrected a word of this talk that was heard wrong.",
        json!({
          "heard": {
            "type": "string",
            "description": "The misheard word as written in an earlier line of the talk, without its particle.",
          },
          "meant": { "type": "string", "description": "The word the speaker said." },
        }),
        &["heard", "meant"],
      ),
    ],
  })
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
  json!({
    "type": "function",
    "function": {
      "name": name,
      "description": description,
      "parameters": { "type": "object", "properties": properties, "required": required },
    },
  })
}

// One tool call, gathered from the pieces the stream gives it in.
#[derive(Default)]
struct Call {
  name: String,
  arguments: String,
}

#[derive(Deserialize)]
struct Claim {
  name: Option<String>,
}

// Whose voice a claim names. Arguments that cannot be read are no claim: one read as naming nobody would give the
// voice to the account's owner.
fn claim(arguments: &str) -> Option<Option<String>> {
  if arguments.trim().is_empty() {
    return Some(None);
  }

  let claim: Claim = serde_json::from_str(arguments).ok()?;

  Some(claim.name.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()))
}

#[derive(Deserialize)]
struct Correction {
  heard: String,
  meant: String,
}

// The misheard word and what was said, none where either is missing or they are the same.
fn correction(arguments: &str) -> Option<(String, String)> {
  let correction: Correction = serde_json::from_str(arguments).ok()?;
  let (heard, meant) = (correction.heard.trim(), correction.meant.trim());

  (!heard.is_empty() && !meant.is_empty() && heard != meant).then(|| (heard.to_owned(), meant.to_owned()))
}

struct Turn {
  ground: Arc<Ground>,
  supervisor: String,
  owner: i64,
  speaker: Speaker,
  request: Value,
  said: String,
  patience: Patience,
}

// What a turn heard, kept as it goes so a cut turn is recorded with it.
#[derive(Default)]
struct Heard {
  first_word_ms: Option<i64>,
  characters: usize,
  handed: Option<String>,
  passed: bool,
  claimed: Option<Option<String>>,
  corrected: bool,
  spent: Option<run_ledger::Spent>,
}

impl Turn {
  // The turn answered and recorded (docs/run-records.md, 「The run ledger」), none of its words written down; a
  // caller gone drops the asking, which closes the request and gives back the card.
  async fn run(mut self, tell: mpsc::Sender<Told>) {
    let ground = self.ground.clone();
    let db = &ground.db;
    let started = Instant::now();
    let at = crate::now_ms();
    let unit = format!("{KEY}:{at}:{}", RECORDED.fetch_add(1, Ordering::Relaxed));
    let _going = Going(unit.clone());

    GOING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(unit.clone());

    let ledger = run_ledger::start(
      &ground,
      &run_ledger::Opening {
        agent: self.supervisor.clone(),
        kind: AgentKind::Supervisor,
        chat_id: None,
        work_unit: unit.clone(),
        depth: 0,
        cap_ms: None,
        started_at: at,
        started_by: None,
        search_id: None,
        round: None,
        message_id: None,
        title: None,
        stage: None,
        carried: false,
      },
    )
    .await
    .map_err(|why| eprintln!("{unit}: the live answer could not be written to the ledger: {}", why.detail))
    .ok();
    let mut log = RunLog::new(Target {
      agent: self.supervisor.clone(),
      kind: AgentKind::Supervisor,
      run: unit.clone(),
      chat_id: None,
      job_id: None,
    });

    log.apart_started(db, self.speaker.source(), self.speaker.name()).await;

    let mut heard = Heard::default();
    let answered = tokio::select! {
      answered = self.converse(started, &mut heard, &tell) => Some(answered),
      () = tell.closed() => None,
    };
    let (outcome, ended) = match answered {
      Some(Ok(())) => ("answered", Ok("")),
      Some(Err(why)) => ("failed", Err(why.code())),
      None => ("cut", Ok("the caller let go")),
    };
    let called: String = [
      (heard.handed.is_some(), ", handed over"),
      (heard.passed, ", passed"),
      (heard.claimed.is_some(), ", voice claimed"),
      (heard.corrected, ", hearing corrected"),
    ]
    .into_iter()
    .filter_map(|(made, note)| made.then_some(note))
    .collect();

    log
      .write(db, Line::note(format!("live talk · {} characters back{called}", heard.characters)))
      .await;
    log.apart_ended(db, self.speaker.source(), ended).await;

    if let Some(id) = ledger {
      let closing = run_ledger::Closing {
        finished_at: crate::now_ms(),
        outcome: outcome.to_owned(),
        context_tokens: None,
        spent: heard.spent,
      };

      if let Err(run_ledger::NotClosed::Store(why)) = run_ledger::end(&ground, id, &closing).await {
        eprintln!("{unit}: the live answer could not be closed in the ledger: {}", why.detail);
      }
    }

    let last = match answered {
      Some(Ok(())) => Told::Ended {
        first_word_ms: heard.first_word_ms,
        total_ms: started.elapsed().as_millis() as i64,
      },
      Some(Err(why)) => Told::Failed(why),
      None => return,
    };
    // A caller that went meanwhile is told nothing.
    let _ = tell.send(last).await;
  }

  async fn converse(
    &mut self,
    started: Instant,
    heard: &mut Heard,
    tell: &mpsc::Sender<Told>,
  ) -> Result<(), Failure> {
    let ground = self.ground.clone();
    let first = started + self.patience.first;
    // A member stands on no card of the deployment's.
    let card = match &self.speaker {
      Speaker::Member(_) => None,
      Speaker::Registration(registration) => {
        let card =
          timeout_at(first, cards::hold_shared(&ground, &ANSWERING, registration, &self.supervisor))
            .await
            .map_err(|_| Failure::Slow)?
            .map_err(|why| {
              eprintln!("{}: the live talk's card was refused: {}", self.supervisor, why.detail);
              Failure::Full
            })?;

        if let Some(card) = &card {
          self.request["model"] = format!("{}@{}", registration.name, card.held.node).into();
        }

        card
      }
    };

    let answered = self.asked(started, heard, tell).await;

    if let Some(card) = card {
      card.leave().await;
    }

    answered
  }

  // The owner's call key.
  async fn key(&self) -> Result<String, Failure> {
    let unread = |why: String| {
      eprintln!("{}: the live talk's key was not read: {why}", self.supervisor);
      Failure::Refused
    };
    let file = crate::call_keys::ensure(&self.ground.db, &self.ground.roots.data, self.owner)
      .await
      .map_err(|why| unread(format!("{why:?}")))?;

    std::fs::read_to_string(file)
      .map(|key| key.trim().to_owned())
      .map_err(|why| unread(why.to_string()))
  }

  async fn asked(
    &self,
    started: Instant,
    heard: &mut Heard,
    tell: &mpsc::Sender<Told>,
  ) -> Result<(), Failure> {
    let first = started + self.patience.first;
    let url = harness_machine::gateway::url(self.ground.machine().var("BMO_LLM_GATEWAY_URL"));
    let key = self.key().await?;
    let asking = crate::transport_road::client(&url)
      .post(format!("{url}/v1/chat/completions"))
      .bearer_auth(key)
      .json(&self.request)
      .send();
    let answer = timeout_at(first, asking).await.map_err(|_| Failure::Slow)?.map_err(|why| {
      eprintln!("{}: the live talk's model was not reached: {why}", self.supervisor);
      Failure::Refused
    })?;

    match answer.status() {
      status if status.is_success() => {}
      StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => return Err(Failure::Full),
      status => {
        eprintln!("{}: the live talk's model answered {}", self.supervisor, status.as_u16());
        return Err(Failure::Refused);
      }
    }

    let mut events = std::pin::pin!(SseStream::from_bytes_stream(answer.bytes_stream()));
    let mut calls: BTreeMap<u64, Call> = BTreeMap::new();
    let mut deadline = first;
    let mut finished = false;

    loop {
      let Some(event) = timeout_at(deadline, events.next()).await.map_err(|_| Failure::Slow)? else {
        break;
      };
      let event = event.map_err(|_| Failure::Refused)?;
      let Some(data) = event.data.as_deref().map(str::trim) else { continue };

      if data == "[DONE]" {
        finished = true;
        break;
      }

      let Ok(chunk) = serde_json::from_str::<Value>(data) else { continue };

      if chunk.get("error").is_some() {
        return Err(Failure::Refused);
      }

      if let Some(spent) = crate::translate::spent_of(&chunk) {
        heard.spent = Some(spent);
      }

      let Some(choice) = chunk.pointer("/choices/0") else { continue };
      let words = choice.pointer("/delta/content").and_then(Value::as_str).filter(|text| !text.is_empty());
      let pieces = choice.pointer("/delta/tool_calls").and_then(Value::as_array);
      let reasoning = ["/delta/reasoning_content", "/delta/reasoning"]
        .iter()
        .any(|at| choice.pointer(at).and_then(Value::as_str).is_some_and(|text| !text.is_empty()));

      if let Some(text) = words {
        heard.first_word_ms.get_or_insert_with(|| started.elapsed().as_millis() as i64);
        heard.characters += text.chars().count();
        // A caller gone is seen by the turn's own watch.
        let _ = tell.send(Told::Words(text.to_owned())).await;
      }

      for piece in pieces.into_iter().flatten() {
        let index = piece.get("index").and_then(Value::as_u64).unwrap_or_default();
        let call = calls.entry(index).or_default();

        if let Some(name) = piece.pointer("/function/name").and_then(Value::as_str) {
          call.name.push_str(name);
        }

        if let Some(arguments) = piece.pointer("/function/arguments").and_then(Value::as_str) {
          call.arguments.push_str(arguments);
        }
      }

      if words.is_some() || pieces.is_some() || reasoning {
        deadline = Instant::now() + self.patience.stall;
      }

      finished |= choice.get("finish_reason").is_some_and(|reason| !reason.is_null());
    }

    if !finished {
      return Err(Failure::Refused);
    }

    for call in calls.into_values() {
      match call.name.as_str() {
        HAND_OVER => {
          let request = serde_json::from_str::<Value>(&call.arguments)
            .ok()
            .and_then(|arguments| arguments["request"].as_str().map(str::trim).map(str::to_owned))
            .filter(|request| !request.is_empty())
            .unwrap_or_else(|| self.said.clone());

          heard.handed = Some(request.clone());
          let _ = tell.send(Told::Handed(request)).await;
        }
        LET_PASS => {
          heard.passed = true;
          let _ = tell.send(Told::Passed).await;
        }
        CLAIM_VOICE => {
          if let Some(name) = claim(&call.arguments) {
            heard.claimed = Some(name.clone());
            let _ = tell.send(Told::Claimed(name)).await;
          } else {
            eprintln!("{}: the live talk's voice claim was not read", self.supervisor);
          }
        }
        CORRECT_HEARING => {
          if let Some((said_wrong, meant)) = correction(&call.arguments) {
            heard.corrected = true;
            let _ = tell
              .send(Told::Misheard {
                heard: said_wrong,
                meant,
              })
              .await;
          } else {
            eprintln!("{}: the live talk's hearing correction was not read", self.supervisor);
          }
        }
        other => eprintln!("{}: the live talk's model called an unknown tool: {other:?}", self.supervisor),
      }
    }

    let called = heard.handed.is_some() || heard.passed || heard.claimed.is_some() || heard.corrected;

    if heard.characters == 0 && !called {
      let request = self.said.clone();

      heard.handed = Some(request.clone());
      let _ = tell.send(Told::Handed(request)).await;
    }

    Ok(())
  }
}
