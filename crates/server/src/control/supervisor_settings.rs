//! The supervisors' settings as a caller reads and changes them: what each one's system prompt is made of,
//! its persona, whether its sends are given their reference, how its answers are generated and the
//! registration it is pinned to, a save checked whole before anything is written and overwriting what it
//! changes. The prompt its next send carries is composed by the harness-machine crate
//! (docs/harness-machine.md, 「A supervisor's system prompt」), its persona read from the prompt folder its
//! row names.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::LiveRoad;
use harness_machine::supervisor_prompt::{self, Base, Composition, Roots, Supervisor};
use policy::chat_line::TalkDuty;
use policy::control_words::CONTROL_WORDS;
use policy::fill_marks;
use policy::reasoning::REASONING;
use policy::roles::ROLES;
use policy::supervisors::{GENERATION, GenerationSetting, SUPERVISORS};
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, QueryResult, TransactionTrait};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tool_call::account_service::AccountService;

use super::fault::{Fault, refused, said};
use super::models::{entries, latest_uses};
use super::registry::registration_health;
use super::registry::{PROVIDER, registration, registrations};
use super::sessions::{agent_row, ask_agent_resets, asked_by, carry_out_waiting, last_done, waiting};
use super::{Call, Refused, Route, answer};
use crate::conversational::{Settings as Conversation, Shape, prompt_folder};
use crate::hooks::Hooks;
use crate::lines::plugged::Lines;
use crate::now_ms;
use crate::places::Ground;
use crate::places::RoomTitle;
use crate::supervisor_run::live_road;
use crate::supervisor_run::own_rooms::is_live_place;
use crate::text::{grouped, length};
use harness_machine::app_guidance::Guidance;
use store::{all, one, run};

/// Who answers a live talk where the settings name nobody, and the other answer.
const SEPARATE: &str = "separate";
const WORKING: &str = "working";

/// How forward a supervisor is in a talk of several where its settings name nothing, and the other answers.
const ASKED: &str = "asked";
const PAUSES: &str = "pauses";
const FREE: &str = "free";

/// The settings fields a save may change, by the names a save marks as saved.
const FIELDS: [&str; 20] = [
  "referenceOn",
  "brainOn",
  "loopRecallOn",
  "toolsAllowed",
  "persona",
  "liveOn",
  "liveAnswer",
  "liveRoad",
  "liveExchange",
  "liveHearing",
  "liveVoice",
  "liveSilenceMs",
  "livePatienceMs",
  "liveForwardness",
  "liveEffort",
  "liveThinking",
  "liveAdvisor",
  "messageLanguage",
  "voiceLanguage",
  "briefingLanguage",
];

/// The settings fields whose change alters what a session is handed at its start, so a save that changes one
/// starts every room afresh.
const STARTING_FIELDS: [&str; 4] = ["referenceOn", "brainOn", "loopRecallOn", "toolsAllowed"];

/// Every field a save's body may name: the supervisor, who saves, its settings, its pin and its thinking.
const BODY_FIELDS: [&str; 25] = [
  "agent",
  "by",
  "referenceOn",
  "brainOn",
  "loopRecallOn",
  "toolsAllowed",
  "persona",
  "liveOn",
  "liveAnswer",
  "liveRoad",
  "liveExchange",
  "liveHearing",
  "liveVoice",
  "liveSilenceMs",
  "livePatienceMs",
  "liveForwardness",
  "liveEffort",
  "liveThinking",
  "liveAdvisor",
  "messageLanguage",
  "voiceLanguage",
  "briefingLanguage",
  "registration",
  "generation",
  "thinking",
];

/// One supervisor's settings as its row holds them, every default where it holds none.
#[derive(Clone, Debug)]
pub struct Settings {
  agent: String,
  /// Whether the gate's reading of the supervisor's brain reaches its sends (docs/supervisors.md, 「Its
  /// settings」).
  pub reference_on: bool,
  /// Whether the supervisor's brain reaches its sends (docs/supervisors.md, 「Its settings」).
  pub brain_on: bool,
  /// Whether the supervisor's brain is asked again after each step of its sends (docs/supervisors.md, 「Its
  /// settings」).
  pub loop_recall_on: bool,
  /// The capabilities its sessions keep, or none for everything they are given.
  pub tools_allowed: Option<Vec<String>>,
  /// Whether its live talk is on (docs/supervisors.md, 「Its settings」).
  pub live_on: bool,
  // Who answers its live talk, on what road and whether the two sessions pass words, as the row holds them;
  // `answers_live` and `live_exchange` fill in the defaults.
  live_answer: Option<String>,
  /// The provider and model its separate live talk session takes, none to follow the supervisor's.
  pub live_road: Option<LiveRoad>,
  live_exchange: Option<bool>,
  /// The speech-service registrations its live talk hears and speaks with, none for the default of each.
  pub live_hearing: Option<i64>,
  pub live_voice: Option<i64>,
  // The waits as the row holds them; `silence_ms` and `patience_ms` fill in the defaults.
  live_silence_ms: Option<i64>,
  live_patience_ms: Option<i64>,
  // How forward it is in a talk of several, as the row holds it; `live_forwardness` fills in the default.
  live_forwardness: Option<String>,
  /// The effort, thinking and advisor its separate live talk session runs with, none for the default of each
  /// (`supervisor_run::live_road`).
  pub live_effort: Option<String>,
  pub live_thinking: Option<bool>,
  pub live_advisor: Option<String>,
  /// The languages its messages, voice messages and briefings are held to, none for no one language
  /// (docs/supervisors.md, 「Its settings」).
  pub message_language: Option<String>,
  pub voice_language: Option<String>,
  pub briefing_language: Option<String>,
  pub(crate) persona: Option<String>,
  generation: Map<String, Value>,
  // The names of every setting a save or the seed has ever written on the row.
  saved: Vec<String>,
  updated_at: Option<i64>,
  updated_by: Option<String>,
}

// A JSON text a column holds, read as JSON where it is JSON: anything else is none.
fn parsed(text: Option<String>) -> Option<Value> {
  serde_json::from_str(&text?).ok()
}

impl Settings {
  pub async fn of<C: ConnectionTrait>(db: &C, agent: &str) -> Result<Self, Refused> {
    let Some(row) =
      one(db, "SELECT * FROM supervisor_settings WHERE agent = $1", vec![agent.into()]).await?
    else {
      return Ok(Self {
        agent: agent.to_owned(),
        reference_on: SUPERVISORS.reference_on,
        brain_on: true,
        loop_recall_on: true,
        tools_allowed: None,
        live_on: false,
        live_answer: None,
        live_road: None,
        live_exchange: None,
        live_hearing: None,
        live_voice: None,
        live_silence_ms: None,
        live_patience_ms: None,
        live_forwardness: None,
        live_effort: None,
        live_thinking: None,
        live_advisor: None,
        message_language: None,
        voice_language: None,
        briefing_language: None,
        persona: None,
        generation: Map::new(),
        saved: vec![],
        updated_at: None,
        updated_by: None,
      });
    };
    let text = |column: &str| row.try_get::<Option<String>>("", column);
    let object = |read: Option<Value>, keep: fn(&Value) -> bool| -> Map<String, Value> {
      match read {
        Some(Value::Object(read)) => read.into_iter().filter(|(_, value)| keep(value)).collect(),
        _ => Map::new(),
      }
    };

    Ok(Self {
      agent: row.try_get("", "agent")?,
      reference_on: row
        .try_get::<Option<i64>>("", "reference_on")?
        .map_or(SUPERVISORS.reference_on, |on| on != 0),
      brain_on: row.try_get::<Option<i64>>("", "brain_on")?.is_none_or(|on| on != 0),
      loop_recall_on: row.try_get::<Option<i64>>("", "loop_recall_on")?.is_none_or(|on| on != 0),
      tools_allowed: parsed(text("tools_allowed")?).and_then(|read| serde_json::from_value(read).ok()),
      live_on: row.try_get::<Option<i64>>("", "live_on")?.is_some_and(|on| on != 0),
      live_answer: text("live_answer")?,
      live_road: parsed(text("live_road")?).and_then(|read| serde_json::from_value(read).ok()),
      live_exchange: row.try_get::<Option<i64>>("", "live_exchange")?.map(|on| on != 0),
      live_hearing: row.try_get("", "live_hearing")?,
      live_voice: row.try_get("", "live_voice")?,
      live_silence_ms: row.try_get("", "live_silence_ms")?,
      live_patience_ms: row.try_get("", "live_patience_ms")?,
      live_forwardness: text("live_forwardness")?,
      live_effort: text("live_effort")?,
      live_thinking: row.try_get::<Option<i64>>("", "live_thinking")?.map(|on| on != 0),
      live_advisor: text("live_advisor")?,
      message_language: text("message_language")?,
      voice_language: text("voice_language")?,
      briefing_language: text("briefing_language")?,
      persona: text("persona")?,
      generation: object(parsed(text("generation")?), |value| value.is_number() || value.is_boolean()),
      saved: parsed(text("saved_settings")?)
        .and_then(|read| serde_json::from_value(read).ok())
        .unwrap_or_default(),
      updated_at: row.try_get("", "updated_at")?,
      updated_by: text("updated_by")?,
    })
  }

  fn shown(&self) -> Value {
    json!({
      "agent": self.agent,
      "referenceOn": self.reference_on,
      "brainOn": self.brain_on,
      "loopRecallOn": self.loop_recall_on,
      "toolsAllowed": self.tools_allowed,
      "persona": self.persona,
      "liveOn": self.live_on,
      "liveAnswer": self.live_answer,
      "liveRoad": self.live_road,
      "liveExchange": self.live_exchange,
      "liveHearing": self.live_hearing,
      "liveVoice": self.live_voice,
      "liveSilenceMs": self.live_silence_ms,
      "livePatienceMs": self.live_patience_ms,
      "liveForwardness": self.live_forwardness,
      "liveEffort": self.live_effort,
      "liveThinking": self.live_thinking,
      "liveAdvisor": self.live_advisor,
      "messageLanguage": self.message_language,
      "voiceLanguage": self.voice_language,
      "briefingLanguage": self.briefing_language,
      "generation": self.generation,
      "updatedAt": self.updated_at,
      "updatedBy": self.updated_by,
    })
  }

  /// Which session answers its live talk: `separate`, one of its own, or `working`, the supervisor's.
  pub fn answers_live(&self) -> &str {
    self.live_answer.as_deref().unwrap_or(SEPARATE)
  }

  /// How forward it is in a talk of several: `asked`, `pauses` or `free`.
  pub fn live_forwardness(&self) -> &str {
    self.live_forwardness.as_deref().unwrap_or(ASKED)
  }

  /// Whether the two sessions of a separate live talk pass words to each other.
  pub fn live_exchange(&self) -> bool {
    self.live_exchange.unwrap_or(true)
  }

  /// How long its live talk waits after a line judged finished.
  pub fn silence_ms(&self) -> i64 {
    self.live_silence_ms.unwrap_or(SUPERVISORS.live_silence_ms.default)
  }

  /// How long it waits after a line judged unfinished.
  pub fn patience_ms(&self) -> i64 {
    self.live_patience_ms.unwrap_or(SUPERVISORS.live_patience_ms.default)
  }

  // One field as a save reads it.
  fn field(&self, name: &str) -> Value {
    self.shown()[name].clone()
  }

  /// The generation settings the row holds, in the order they were saved.
  pub fn generation(&self) -> &Map<String, Value> {
    &self.generation
  }

  /// The part the session standing at `place` takes in the live talk.
  pub fn talk_duty(&self, place: &str) -> TalkDuty {
    if is_live_place(place) {
      TalkDuty::Apart
    } else if self.answers_live() == WORKING {
      TalkDuty::Working
    } else {
      TalkDuty::Beside
    }
  }

  /// What composing the prompt of the session at `place` reads of the settings, with the owner's user numbers
  /// as the caller read them.
  pub fn composition(
    &self,
    place: &str,
    owner: Option<Vec<i64>>,
    chosen_persona: Option<String>,
  ) -> Composition {
    Composition {
      persona: chosen_persona.or_else(|| self.persona.clone()),
      owner,
      talk: self.talk_duty(place),
      guidance: Guidance::default(),
    }
  }
}

// A setting's value as a save compares it.
fn compared(value: &Value) -> Option<String> {
  (!value.is_null()).then(|| value.to_string())
}

/// A supervisor's row, refused 404 where the store holds none of the name.
async fn supervisor_row<C: ConnectionTrait>(db: &C, agent: &str) -> Result<QueryResult, Fault> {
  match agent_row(db, agent).await? {
    Some(row) => Ok(row),
    None => Err(Fault::Failed(Refused::new(
      StatusCode::NOT_FOUND,
      fill_marks(&CONTROL_WORDS.supervisors.not_supervisor, &[("agent", agent)]),
    ))),
  }
}

// Whether a supervisor's sends are of the pieces shape, the one whose system prompt its settings compose.
fn pieces(row: &QueryResult) -> bool {
  Conversation::of(row)
    .is_ok_and(|settings| settings.is_some_and(|settings| settings.shape == Shape::Pieces))
}

// A supervisor's one road as its row holds it, where it names one.
fn road_of(row: &QueryResult) -> Result<Option<crate::order::Entry>, Fault> {
  Ok(crate::supervisors::Supervisor::of(row)?.road)
}

/// The registration a supervisor's road runs on, where its road stands on the registry's provider.
fn pinned_registration(row: &QueryResult) -> Result<Option<String>, Fault> {
  Ok(road_of(row)?.filter(|road| road.provider == PROVIDER).map(|road| road.model))
}

fn thinking_of(row: &QueryResult) -> Result<Option<bool>, Fault> {
  Ok(road_of(row)?.as_ref().and_then(crate::order::Entry::thinks))
}

// A number as a sentence writes it: whole numbers grouped by thousands.
fn figure(number: f64) -> String {
  if number.fract() == 0.0 && number.abs() < 1e15 {
    let grouped = grouped(number.abs() as usize);

    if number < 0.0 { format!("-{grouped}") } else { grouped }
  } else {
    number.to_string()
  }
}

/// Why a value is not one the setting takes, or none where it takes it. The window is the
/// registration's, which `max_tokens` stays under.
pub fn generation_refusal(
  setting: &GenerationSetting,
  value: &Value,
  window: Option<i64>,
) -> Option<String> {
  let Some(bounds) = &setting.bounds else {
    return (!value.is_boolean())
      .then(|| fill_marks(&CONTROL_WORDS.generation.switch, &[("name", &setting.name)]));
  };
  let max = bounds.max.or_else(|| window.map(|window| (window - 1) as f64));
  let name = &setting.name;
  let least = if bounds.above_min {
    fill_marks(&CONTROL_WORDS.generation.above, &[("min", &bounds.min.to_string())])
  } else {
    fill_marks(&CONTROL_WORDS.generation.least, &[("min", &figure(bounds.min))])
  };
  let span = match max {
    Some(max) => fill_marks(&CONTROL_WORDS.generation.most, &[("least", &least), ("max", &figure(max))]),
    None => least,
  };
  let Some(number) = value.as_f64().filter(|number| number.is_finite()) else {
    return Some(fill_marks(&CONTROL_WORDS.generation.number, &[("name", name)]));
  };

  if bounds.whole && number.fract() != 0.0 {
    return Some(fill_marks(&CONTROL_WORDS.generation.whole, &[("name", name)]));
  }

  if number < bounds.min
    || (bounds.above_min && number == bounds.min)
    || max.is_some_and(|max| number > max)
  {
    return Some(fill_marks(&CONTROL_WORDS.generation.range, &[("name", name), ("span", &span)]));
  }

  None
}

/// Every supervisor's generation settings with their bounds, `max_tokens` held under the window.
pub fn generation_settings(window: Option<i64>) -> Vec<Value> {
  GENERATION
    .settings
    .iter()
    .map(|setting| {
      let mut shown = json!({ "name": setting.name });

      if setting.template {
        shown["template"] = true.into();
      }

      let Some(bounds) = &setting.bounds else {
        shown["switch"] = true.into();
        return shown;
      };

      shown["min"] = bounds.min.into();
      shown["max"] = bounds.max.or_else(|| window.map(|window| (window - 1) as f64)).into();

      if bounds.above_min {
        shown["aboveMin"] = true.into();
      }

      if bounds.whole {
        shown["whole"] = true.into();
      }

      shown
    })
    .collect()
}

/// The roots a supervisor's prompt is composed out of on the front: agency's assets and its data root.
pub fn roots(call: &Call) -> Roots {
  Roots {
    assets: call.asset_root(),
    data: call.data_root(),
  }
}

/// The system prompt composed for a supervisor's next send on the provider and model named, or an empty one where it
/// cannot be composed: its persona read out of the prompt folder its row names, never by its name, and its layers
/// as its account's standing and the delegation chain give them (docs/prompt-layers.md).
async fn system<C: ConnectionTrait>(
  db: &C,
  (roots, service): (&Roots, &AccountService),
  (supervisor, owner, serves_platform): (Supervisor<'_>, Option<i64>, bool),
  settings: &Settings,
  (provider, model): (&str, &str),
  deployment_owner: Option<Vec<i64>>,
  guidance: Result<Guidance, String>,
) -> Result<String, Refused> {
  let chosen = one(
    db,
    "SELECT p.text FROM agent_base_prompts c JOIN base_prompts p ON p.name = c.prompt WHERE c.agent = $1",
    vec![supervisor.name.into()],
  )
  .await?
  .map(|row| row.try_get::<String>("", "text"))
  .transpose()?;
  let base = chosen.map(|text| Base {
    text,
    model: model.to_owned(),
  });

  let harnessed = crate::lines::pieces::takes_harness(provider);
  let Ok(layers) = crate::prompt_layers::of_supervisor(db, service, owner, serves_platform).await else {
    return Ok(String::new());
  };

  let persona = crate::supervisor_choices::persona(db, supervisor.name, owner).await?;

  let mut composition = settings.composition(supervisor.name, deployment_owner, persona);

  // The screen shows why no prompt composes, in the prompt's place.
  composition.guidance = match guidance {
    Ok(guidance) => guidance,
    Err(why) => return Ok(why),
  };

  Ok(
    supervisor_prompt::system(roots, supervisor, &composition, base.as_ref(), harnessed, &layers)
      .unwrap_or_default(),
  )
}

// The provider and model of a supervisor's road.
async fn route_of(db: &DatabaseConnection, agent: &str) -> Option<(String, String)> {
  let road = crate::supervisors::named(db, agent).await.ok()??.road?;

  Some((road.provider, road.model))
}

/// One supervisor as a screen shows it, each room by the title the room's owner answers.
async fn view(
  db: &DatabaseConnection,
  hooks: &Hooks,
  (roots, service): (&Roots, &AccountService),
  agent: &str,
  deployment_owner: Option<Vec<i64>>,
  guidance: Result<Guidance, String>,
) -> Result<Value, Fault> {
  let row = supervisor_row(db, agent).await?;
  let prompts = prompt_folder(db, agent).await?;
  let registration_name = pinned_registration(&row)?;
  let route = route_of(db, agent).await;
  let behind = behind_registration(db, roots, registration_name.as_deref()).await?;
  let settings = Settings::of(db, agent).await?;
  let window = match &registration_name {
    Some(name) => registration(db, name).await?.and_then(|held| held.context_tokens),
    None => None,
  };
  let text = if pieces(&row) {
    let held = crate::supervisors::Supervisor::of(&row)?;
    let call_names = held.call_names();
    let supervisor = Supervisor {
      name: agent,
      label: held.label.as_deref(),
      call_names: &call_names,
      prompts: prompts.as_deref(),
    };
    let (provider, model) = route.clone().unwrap_or_default();

    Some(
      system(
        db,
        (roots, service),
        (supervisor, held.owner_account, held.serves_platform),
        &settings,
        (&provider, &model),
        deployment_owner,
        guidance,
      )
      .await?,
    )
  } else {
    None
  };
  let sessions = rooms(db, hooks, agent).await?;
  let (base_prompt, base_prompts) = base_prompts(db, agent).await?;
  let offered: Vec<Value> = registrations(db)
    .await?
    .into_iter()
    .filter(|one| one.offered())
    .map(|one| json!({ "name": one.name, "label": one.label }))
    .collect();
  let label: Option<String> = row.try_get("", "label")?;

  Ok(json!({
    "agent": agent,
    "label": label.unwrap_or_else(|| agent.to_owned()),
    "icon": ROLES.icon("chat").map(str::to_owned).or(row.try_get::<Option<String>>("", "icon")?),
    "builtin": row.try_get::<i64>("", "builtin")? == 1,
    "method": "route",
    "provider": route.as_ref().map(|(provider, _)| provider.as_str()),
    "model": route.as_ref().map(|(_, model)| model.as_str()),
    "registration": registration_name,
    "registrations": offered,
    "entries": behind.entries,
    "serving": behind.serving,
    "modelUse": behind.model_use,
    "settings": settings.shown(),
    "generationSettings": generation_settings(window),
    "liveWaits": {
      "liveSilenceMs": SUPERVISORS.live_silence_ms,
      "livePatienceMs": SUPERVISORS.live_patience_ms,
    },
    "outputLanguages": SUPERVISORS.output_languages,
    "thinking": thinking_of(&row)?,
    "personaFile": roots.persona(prompts.as_deref(), None).unwrap_or_default(),
    "basePrompt": base_prompt,
    "basePrompts": base_prompts,
    "promptShape": if pieces(&row) { Shape::Pieces.word() } else { Shape::Window.word() },
    "system": text.map(|text| json!({
      "characters": length(&text),
      "hash": format!("{:x}", Sha256::digest(text.as_bytes())),
      "text": text,
    })),
    "sessions": sessions,
  }))
}

// What stands behind a supervisor's registration: the model it serves, the entries on it and how much their
// engine was last used.
struct Behind {
  serving: Option<String>,
  entries: Vec<Value>,
  model_use: Option<Value>,
}

async fn behind_registration(
  db: &DatabaseConnection,
  roots: &Roots,
  name: Option<&str>,
) -> Result<Behind, Fault> {
  let health = match name {
    Some(name) => registration_health(db, &roots.data, name).await?,
    None => None,
  };
  let listed = entries(db).await?;
  let serving = health
    .and_then(|health| health.model)
    .and_then(|model| listed.iter().find(|one| one.file == model).map(|one| one.name.clone()));
  let behind: Vec<_> = match name {
    Some(name) => listed.iter().filter(|one| one.registration.as_deref() == Some(name)).collect(),
    None => vec![],
  };
  let engine = behind.iter().find_map(|one| one.engine.clone());
  let model_use = match &engine {
    Some(engine) => latest_uses(db)
      .await?
      .into_iter()
      .map(|one| one.shown)
      .find(|shown| shown["engine"] == *engine),
    None => None,
  };
  let entries = behind
    .iter()
    .map(|one| {
      json!({
        "name": one.name,
        "label": one.shown["label"],
        "file": one.file,
        "engine": one.engine,
      })
    })
    .collect();

  Ok(Behind {
    serving,
    entries,
    model_use,
  })
}

// The sessions a supervisor keeps in its rooms.
async fn rooms(db: &DatabaseConnection, hooks: &Hooks, agent: &str) -> Result<Vec<Value>, Fault> {
  let mut sessions = vec![];

  for session in
    all(db, "SELECT * FROM room_sessions WHERE agent = $1 ORDER BY chat_id", vec![agent.into()]).await?
  {
    let chat_id: i64 = session.try_get("", "chat_id")?;
    let title = hooks.ask::<RoomTitle>(chat_id).await;

    sessions.push(json!({
      "chatId": chat_id,
      "title": title,
      "generation": session.try_get::<i64>("", "generation")?,
      "systemResetAt": session.try_get::<Option<i64>>("", "system_reset_at")?,
      "resetWaiting": waiting(db, agent, Some(chat_id)).await?.is_some(),
      "lastResetAt": last_done(db, agent, Some(chat_id)).await?.and_then(|done| done.done_at),
    }));
  }

  Ok(sessions)
}

// The base prompt the agent's row holds, and those there are to choose from.
async fn base_prompts(db: &DatabaseConnection, agent: &str) -> Result<(Option<String>, Vec<Value>), Fault> {
  let held = one(db, "SELECT prompt FROM agent_base_prompts WHERE agent = $1", vec![agent.into()])
    .await?
    .map(|row| row.try_get::<String>("", "prompt"))
    .transpose()?;
  let offered = all(db, "SELECT name, label FROM base_prompts ORDER BY name", vec![])
    .await?
    .iter()
    .map(|row| {
      Ok(
        json!({ "name": row.try_get::<String>("", "name")?, "label": row.try_get::<String>("", "label")? }),
      )
    })
    .collect::<Result<_, sea_orm::DbErr>>()?;

  Ok((held, offered))
}

/// The registration a body names, where it has an address; none otherwise.
async fn offered<C: ConnectionTrait>(db: &C, named: &Value) -> Result<Option<String>, Refused> {
  let Some(name) = named.as_str() else {
    return Ok(None);
  };

  Ok(registration(db, name).await?.filter(|held| held.offered()).map(|held| held.name))
}

// The road a body names for the separate live talk session: none to follow the supervisor's, or a provider and a
// model and nothing else; nothing where it reads as neither.
fn live_road_named(named: &Value) -> Option<Option<LiveRoad>> {
  if named.is_null() {
    return Some(None);
  }

  let road: LiveRoad = serde_json::from_value(named.clone()).ok()?;
  let (provider, model) = (road.provider.trim(), road.model.trim());

  (!provider.is_empty() && !model.is_empty()).then(|| {
    Some(LiveRoad {
      provider: provider.to_owned(),
      model: model.to_owned(),
    })
  })
}

/// What a save changes of the settings row, each field it names.
#[derive(Default)]
struct Change {
  fields: Map<String, Value>,
}

impl Change {
  fn set(&mut self, field: &str, value: Value) {
    self.fields.insert(field.to_owned(), value);
  }

  fn get(&self, field: &str) -> Option<&Value> {
    self.fields.get(field)
  }
}

/// The generation settings a save names, laid over the held ones and each checked against its bounds.
fn generation_change(
  body: &Value,
  held: &Map<String, Value>,
  window: Option<i64>,
) -> Result<Map<String, Value>, Fault> {
  let Some(named) = body.as_object() else {
    return refused("generation", CONTROL_WORDS.supervisors.generation_pairs.as_str());
  };
  let mut next = held.clone();

  for (name, value) in named {
    let Some(setting) = GENERATION.setting(name) else {
      return refused(name, fill_marks(&CONTROL_WORDS.supervisors.not_generation, &[("name", name)]));
    };

    if value.is_null() {
      next.remove(name);
      continue;
    }

    if let Some(refusal) = generation_refusal(setting, value, window) {
      return refused(name, refusal);
    }

    next.insert(name.clone(), value.clone());
  }

  Ok(next)
}

// The live talk's settings a save names, each checked for its shape.
fn live_change(body: &Value, change: &mut Change) -> Result<(), Fault> {
  if let Some(on) = body.get("liveOn") {
    if !on.is_boolean() {
      return refused("liveOn", CONTROL_WORDS.supervisors.live_on.as_str());
    }

    change.set("liveOn", on.clone());
  }

  if let Some(answer) = body.get("liveAnswer") {
    if !matches!(answer.as_str(), Some(SEPARATE | WORKING)) && !answer.is_null() {
      return refused("liveAnswer", CONTROL_WORDS.supervisors.live_answer.as_str());
    }

    change.set("liveAnswer", answer.clone());
  }

  if let Some(named) = body.get("liveRoad") {
    let Some(road) = live_road_named(named) else {
      return refused("liveRoad", CONTROL_WORDS.supervisors.live_road.as_str());
    };

    change.set("liveRoad", json!(road));
  }

  if let Some(exchange) = body.get("liveExchange") {
    if !exchange.is_boolean() && !exchange.is_null() {
      return refused("liveExchange", CONTROL_WORDS.supervisors.live_exchange.as_str());
    }

    change.set("liveExchange", exchange.clone());
  }

  for (field, refusal) in [
    ("liveHearing", &CONTROL_WORDS.supervisors.live_hearing),
    ("liveVoice", &CONTROL_WORDS.supervisors.live_voice),
  ] {
    if let Some(number) = body.get(field) {
      if !number.is_null() && number.as_i64().is_none_or(|number| number < 1) {
        return refused(field, refusal.as_str());
      }

      change.set(field, number.clone());
    }
  }

  for (field, wait, refusal) in [
    ("liveSilenceMs", SUPERVISORS.live_silence_ms, &CONTROL_WORDS.supervisors.live_silence),
    ("livePatienceMs", SUPERVISORS.live_patience_ms, &CONTROL_WORDS.supervisors.live_patience),
  ] {
    if let Some(named) = body.get(field) {
      if !named.is_null() && !named.as_i64().is_some_and(|ms| (wait.min..=wait.max).contains(&ms)) {
        let (min, max) = (wait.min.to_string(), wait.max.to_string());

        return refused(field, fill_marks(refusal, &[("min", &min), ("max", &max)]));
      }

      change.set(field, named.clone());
    }
  }

  if let Some(forwardness) = body.get("liveForwardness") {
    if !matches!(forwardness.as_str(), Some(ASKED | PAUSES | FREE)) && !forwardness.is_null() {
      return refused("liveForwardness", CONTROL_WORDS.supervisors.live_forwardness.as_str());
    }

    change.set("liveForwardness", forwardness.clone());
  }

  if let Some(effort) = body.get("liveEffort") {
    if !effort.is_null()
      && !effort.as_str().is_some_and(|named| REASONING.levels.iter().any(|one| one == named))
    {
      let levels = REASONING.levels.join(", ");

      return refused(
        "liveEffort",
        fill_marks(&CONTROL_WORDS.supervisors.live_effort, &[("levels", &levels)]),
      );
    }

    change.set("liveEffort", effort.clone());
  }

  if let Some(thinking) = body.get("liveThinking") {
    if !thinking.is_boolean() && !thinking.is_null() {
      return refused("liveThinking", CONTROL_WORDS.supervisors.live_thinking.as_str());
    }

    change.set("liveThinking", thinking.clone());
  }

  if let Some(advisor) = body.get("liveAdvisor") {
    if !advisor.is_null() && !advisor.is_string() {
      return refused("liveAdvisor", CONTROL_WORDS.supervisors.live_advisor.as_str());
    }

    let named = advisor.as_str().map(str::trim).filter(|named| !named.is_empty());

    change.set("liveAdvisor", json!(named));
  }

  Ok(())
}

/// A save checked whole: the change of the settings row, the registration it pins and the thinking it
/// sets. Nothing is written until every part has passed.
struct Checked {
  change: Change,
  /// What the save does to the pin: kept where it names none, cleared by a null, set by a registration.
  pin: Option<Option<String>>,
  thinking: Option<bool>,
}

fn language_change(body: &Value, change: &mut Change) -> Result<(), Fault> {
  for (field, offered) in &SUPERVISORS.output_languages {
    let Some(language) = body.get(field) else { continue };

    if !language.is_null() && !language.as_str().is_some_and(|named| offered.iter().any(|one| one == named)) {
      let offered = offered.join(", ");

      return refused(
        field,
        fill_marks(
          &CONTROL_WORDS.supervisors.output_language,
          &[("field", field), ("offered", &offered)],
        ),
      );
    }

    change.set(field, language.clone());
  }

  Ok(())
}

fn tools_change(body: &Value, change: &mut Change, lines: &Lines) -> Result<(), Fault> {
  let Some(tools) = body.get("toolsAllowed") else { return Ok(()) };
  let offered = crate::supervisor_limits::offered(lines);
  let named = |tools: &Vec<Value>| {
    tools
      .iter()
      .all(|tool| tool.as_str().is_some_and(|tool| offered.iter().any(|one| one == tool)))
  };

  match tools {
    Value::Null => change.set("toolsAllowed", Value::Null),
    Value::Array(listed) if named(listed) => change.set("toolsAllowed", tools.clone()),
    _ => {
      return refused(
        "toolsAllowed",
        fill_marks(&CONTROL_WORDS.supervisors.tools, &[("offered", &offered.join(", "))]),
      );
    }
  }

  Ok(())
}

// The two waits are judged as they would stand: what the body names over what the row holds, defaults filled.
fn waits_judged(body: &Value, change: &Change, held: &Settings) -> Result<(), Fault> {
  let named_wait = ["livePatienceMs", "liveSilenceMs"].into_iter().find(|field| body.get(field).is_some());
  let Some(field) = named_wait else { return Ok(()) };
  let mut next = held.clone();

  if let Some(ms) = change.get("liveSilenceMs") {
    next.live_silence_ms = ms.as_i64();
  }

  if let Some(ms) = change.get("livePatienceMs") {
    next.live_patience_ms = ms.as_i64();
  }

  if next.patience_ms() < next.silence_ms() {
    let (patience, silence) = (next.patience_ms().to_string(), next.silence_ms().to_string());

    return refused(
      field,
      fill_marks(
        &CONTROL_WORDS.supervisors.live_waits,
        &[("patience", &patience), ("silence", &silence)],
      ),
    );
  }

  Ok(())
}

fn persona_change(body: &Value, change: &mut Change) -> Result<(), Fault> {
  let Some(persona) = body.get("persona") else { return Ok(()) };

  match persona {
    Value::Null => change.set("persona", Value::Null),
    Value::String(text) if length(text) <= SUPERVISORS.persona_most => {
      change.set("persona", if text.trim().is_empty() { Value::Null } else { persona.clone() });
    }
    _ => {
      return refused(
        "persona",
        fill_marks(&CONTROL_WORDS.supervisors.persona, &[("most", &grouped(SUPERVISORS.persona_most))]),
      );
    }
  }

  Ok(())
}

async fn checked<C: ConnectionTrait>(
  db: &C,
  row: &QueryResult,
  body: &Value,
  agent: &str,
  lines: &Lines,
) -> Result<Checked, Fault> {
  let mut change = Change::default();

  if let Some(field) = body
    .as_object()
    .and_then(|named| named.keys().find(|key| !BODY_FIELDS.contains(&key.as_str())))
  {
    return refused(field, fill_marks(&CONTROL_WORDS.supervisors.not_field, &[("field", field)]));
  }

  for (field, refusal) in [
    ("referenceOn", &CONTROL_WORDS.supervisors.reference),
    ("brainOn", &CONTROL_WORDS.supervisors.brain),
    ("loopRecallOn", &CONTROL_WORDS.supervisors.loop_recall),
  ] {
    if let Some(switch) = body.get(field) {
      if !switch.is_boolean() {
        return refused(field, refusal.as_str());
      }

      change.set(field, switch.clone());
    }
  }

  live_change(body, &mut change)?;

  language_change(body, &mut change)?;
  tools_change(body, &mut change, lines)?;

  let held = Settings::of(db, agent).await?;

  waits_judged(body, &change, &held)?;
  persona_change(body, &mut change)?;

  let mut pinned = pinned_registration(row)?;
  let mut pin: Option<Option<String>> = None;

  if let Some(named) = body.get("registration") {
    if named.is_null() {
      pinned = None;
      pin = Some(None);
    } else {
      let Some(name) = offered(db, named).await? else {
        return refused("registration", CONTROL_WORDS.supervisors.registration.as_str());
      };

      pinned = Some(name.clone());
      pin = Some(Some(name));
    }
  }

  if let Some(generation) = body.get("generation") {
    let window = match &pinned {
      Some(name) => registration(db, name).await?.and_then(|held| held.context_tokens),
      None => None,
    };

    change.set("generation", Value::Object(generation_change(generation, &held.generation, window)?));
  }

  let thinking = match body.get("thinking") {
    None => thinking_of(row)?,
    Some(Value::Null) => None,
    Some(Value::Bool(thinking)) => Some(*thinking),
    Some(_) => return refused("thinking", CONTROL_WORDS.supervisors.thinking.as_str()),
  };

  Ok(Checked {
    change,
    pin,
    thinking,
  })
}

/// What a save asks of agency once it is written: the resets it asked to carry out, and whether it moved the
/// supervisor's road, whose sessions are then replaced through their handoff.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Saved {
  pub resets: bool,
  pub road_moved: bool,
}

// The settings row's values as a save writes them, in the order of the upsert's columns.
fn row_values(
  agent: &str,
  next: &impl Fn(&str) -> Value,
  generation: &Map<String, Value>,
  marked: &[String],
  (at, by): (i64, &str),
) -> Vec<sea_orm::Value> {
  vec![
    agent.into(),
    i64::from(next("referenceOn") != Value::Bool(false)).into(),
    i64::from(next("brainOn") != Value::Bool(false)).into(),
    match next("toolsAllowed") {
      Value::Null => Option::<String>::None,
      listed => Some(listed.to_string()),
    }
    .into(),
    Option::<String>::None.into(),
    "{}".to_owned().into(),
    next("persona").as_str().map(str::to_owned).into(),
    Value::Object(generation.clone()).to_string().into(),
    json!(marked).to_string().into(),
    at.into(),
    by.into(),
    i64::from(next("loopRecallOn") != Value::Bool(false)).into(),
    i64::from(next("liveOn") == Value::Bool(true)).into(),
    next("liveHearing").as_i64().into(),
    next("liveVoice").as_i64().into(),
    next("liveSilenceMs").as_i64().into(),
    next("livePatienceMs").as_i64().into(),
    next("messageLanguage").as_str().map(str::to_owned).into(),
    next("voiceLanguage").as_str().map(str::to_owned).into(),
    next("briefingLanguage").as_str().map(str::to_owned).into(),
    next("liveAnswer").as_str().map(str::to_owned).into(),
    match next("liveRoad") {
      Value::Null => Option::<String>::None,
      road => Some(road.to_string()),
    }
    .into(),
    next("liveExchange").as_bool().map(i64::from).into(),
    next("liveForwardness").as_str().map(str::to_owned).into(),
    next("liveEffort").as_str().map(str::to_owned).into(),
    next("liveThinking").as_bool().map(i64::from).into(),
    next("liveAdvisor").as_str().map(str::to_owned).into(),
  ]
}

/// A checked save written in one transaction: the pin, the thinking, and the settings, each overwriting the
/// value it held with the names of those it changed marked as saved, and a reset of every room where it
/// changed how answers are generated. A pin or a thinking it moves moves the road, as the row's route moves it
/// (docs/supervisors.md, 「Where a supervisor's send runs」).
async fn write(
  db: &DatabaseTransaction,
  row: &QueryResult,
  agent: &str,
  saved: Checked,
  by: &str,
) -> Result<Saved, Fault> {
  let at = now_ms() / 1000;
  let mut fields_changed = vec![];
  let was = crate::supervisors::Supervisor::of(row)?;
  let mut road = was.road.clone();
  let held_registration = pinned_registration(row)?;

  // A registration named moves the supervisor's road to it on the registry's provider; none leaves the road as it
  // stands, since a supervisor always names a road.
  if let Some(Some(registration)) = &saved.pin
    && held_registration.as_ref() != Some(registration)
  {
    road = Some(crate::order::Entry {
      provider: PROVIDER.to_owned(),
      account: None,
      model: registration.clone(),
      effort: None,
      thinking: None,
      thinking_budget: None,
      answer_tokens: None,
      advisor: None,
      subagent_model: None,
    });
  }

  if saved.thinking != thinking_of(row)?
    && let Some(road) = road.as_mut()
  {
    road.thinking = saved.thinking.map(|on| if on { "on" } else { "off" }.to_owned());
  }

  let written = crate::supervisors::Supervisor {
    road: road.clone(),
    ..was.clone()
  };
  let road_moved = written.road() != was.road();

  run(
    db,
    r#"UPDATE "supervisors" SET "provider" = $1, "model" = $2, "effort" = $3, "thinking" = $4,
         "thinking_budget" = $9, "answer_tokens" = $5, "advisor" = $7, "account" = $8
       WHERE "name" = $6"#,
    vec![
      road.as_ref().map(|road| road.provider.clone()).into(),
      road.as_ref().map(|road| road.model.clone()).into(),
      road.as_ref().and_then(|road| road.effort.clone()).into(),
      road.as_ref().and_then(|road| road.thinking.clone()).into(),
      road.as_ref().and_then(|road| road.answer_tokens).into(),
      row.try_get::<String>("", "name")?.into(),
      road.as_ref().and_then(|road| road.advisor.clone()).into(),
      road.as_ref().and_then(|road| road.account.clone()).into(),
      road.as_ref().and_then(|road| road.thinking_budget).into(),
    ],
  )
  .await?;

  let held = Settings::of(db, agent).await?;
  let next = |field: &str| saved.change.get(field).cloned().unwrap_or_else(|| held.field(field));
  let changed: Vec<&str> = FIELDS
    .iter()
    .copied()
    .filter(|field| compared(&held.field(field)) != compared(&next(field)))
    .collect();
  let next_generation = match next("generation") {
    Value::Object(generation) => generation,
    _ => Map::new(),
  };
  let mut names: Vec<&String> = held.generation.keys().collect();

  names.extend(next_generation.keys().filter(|name| !held.generation.contains_key(*name)));

  let generation: Vec<String> = names
    .into_iter()
    .filter(|name| held.generation.get(*name) != next_generation.get(*name))
    .cloned()
    .collect();

  if !changed.is_empty() || !generation.is_empty() {
    let mut marked: Vec<String> = held.saved.clone();

    marked.extend(changed.iter().map(|field| (*field).to_owned()));
    marked.extend(generation.iter().cloned());
    marked.sort();
    marked.dedup();
    run(
      db,
      "INSERT INTO supervisor_settings (agent, reference_on, brain_on, tools_allowed, pieces, own_pieces, persona,
       generation, saved_settings, updated_at, updated_by, loop_recall_on, live_on,
       live_hearing, live_voice, live_silence_ms, live_patience_ms, message_language, voice_language,
       briefing_language, live_answer, live_road, live_exchange,
       live_forwardness, live_effort, live_thinking, live_advisor)
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27)
       ON CONFLICT (agent) DO UPDATE SET reference_on = excluded.reference_on, brain_on = excluded.brain_on,
       loop_recall_on = excluded.loop_recall_on, live_on = excluded.live_on,
       live_hearing = excluded.live_hearing, live_voice = excluded.live_voice,
       live_silence_ms = excluded.live_silence_ms, live_patience_ms = excluded.live_patience_ms,
       message_language = excluded.message_language, voice_language = excluded.voice_language,
       briefing_language = excluded.briefing_language, live_answer = excluded.live_answer,
       live_road = excluded.live_road, live_exchange = excluded.live_exchange,
       live_forwardness = excluded.live_forwardness,
       live_effort = excluded.live_effort, live_thinking = excluded.live_thinking,
       live_advisor = excluded.live_advisor,
       tools_allowed = excluded.tools_allowed, pieces = excluded.pieces,
       own_pieces = excluded.own_pieces, persona = excluded.persona, generation = excluded.generation,
       saved_settings = excluded.saved_settings, updated_at = excluded.updated_at, updated_by = excluded.updated_by",
      row_values(agent, &next, &next_generation, &marked, (at, by)),
    )
    .await?;

    fields_changed.extend(generation);
    fields_changed.extend(
      changed
        .iter()
        .filter(|field| STARTING_FIELDS.contains(field))
        .map(|field| (*field).to_owned()),
    );
  }

  // A change to how its answers are generated starts every room afresh, so no conversation goes on
  // under settings it was not begun with.
  let resets = !fields_changed.is_empty()
    && ask_agent_resets(db, agent, by, &CONTROL_WORDS.supervisors.reset_reason).await?;

  Ok(Saved { resets, road_moved })
}

/// One supervisor as its screen shows it, read by a verb outside a route; the sentence of what stopped it
/// otherwise.
pub async fn shown(
  db: &DatabaseConnection,
  hooks: &Hooks,
  roots: &Roots,
  agent: &str,
  deployment_owner: Option<Vec<i64>>,
) -> Result<Value, String> {
  let mode = tool_call::account_service::Mode::read(&roots.data);
  let service = AccountService::read(&roots.data, mode, |name| std::env::var(name).ok());

  let guidance = Ok(crate::app_guidance::kept(&roots.data).unwrap_or_default().chat.for_role(None));

  view(db, hooks, (roots, &service), agent, deployment_owner, guidance)
    .await
    .map_err(said)
}

/// A save of one supervisor's settings, read as a route's body is read and written whole or refused, by a
/// verb outside a route: whether agency is to carry out the resets it asked, or the sentence of what
/// stopped it.
pub async fn saved(db: &DatabaseConnection, lines: &Lines, body: &Value, by: &str) -> Result<bool, String> {
  let written = db.begin().await.map_err(|why| why.to_string())?;
  let made = written_in(&written, lines, body, by).await.map_err(said)?;

  written.commit().await.map_err(|why| why.to_string())?;

  Ok(made.resets)
}

/// A save of one supervisor's settings, its body naming it under `agent`, judged and written in the caller's
/// transaction.
pub(super) async fn written_in(
  written: &DatabaseTransaction,
  lines: &Lines,
  body: &Value,
  by: &str,
) -> Result<Saved, Fault> {
  let agent = body.get("agent").and_then(Value::as_str).unwrap_or_default();
  let row = supervisor_row(written, agent).await?;
  let checked = checked(written, &row, body, agent, lines).await?;

  write(written, &row, agent, checked, by).await
}

// The settings screen's answer with what its live talk's next session takes.
async fn with_live_taken(ground: &Ground, agent: &str, mut shown: Value) -> Result<Value, Refused> {
  let supervisor = crate::supervisors::named(&ground.db, agent).await?;

  if let Some(supervisor) = supervisor {
    let settings = Settings::of(&ground.db, agent).await?;

    if let Some(taken) = live_road::taken(ground, &supervisor, &settings).await {
      shown["liveTaken"] = json!(taken);
    }
  }

  Ok(shown)
}

// The apps' pieces the screen's prompt is composed with, or why none can be.
async fn screen_guidance(ground: &Ground) -> Result<Guidance, String> {
  match crate::app_guidance::read(ground).await {
    Ok(read) => Ok(read.chat.for_role(None)),
    Err(why) => Err(why.detail),
  }
}

/// `GET /supervisors/{supervisorName}/settings`: one supervisor as its settings page shows it.
pub struct SupervisorSettingsRead;

impl Route for SupervisorSettingsRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}/settings";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let agent = call.param("supervisorName").unwrap_or_default().to_owned();

    let service = crate::apps::service(call.ground());

    let owner = crate::outbox::Receiver::owner_for_prompt(call.ground().env()).await;

    let guidance = screen_guidance(call.ground()).await;

    match view(call.store(), &call.ground().hooks, (&roots(&call), &service), &agent, owner, guidance).await
    {
      Ok(shown) => Ok(answer(StatusCode::OK, with_live_taken(call.ground(), &agent, shown).await?)),
      Err(fault) => fault.answer(),
    }
  }
}

crate::moved!(SupervisorSettingsRead {
  id: "getSupervisorSettings",
  summary: "A supervisor's settings, its system prompt and its room sessions.",
  params: [SUPERVISOR_NAME_IN_PATH],
  answers: [200: SupervisorSettings],
  codes: ["not-found"],
});

/// A save of one supervisor's settings, answered with the supervisor as it then stands.
pub struct SupervisorSettingsChange;

impl Route for SupervisorSettingsChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/supervisors/{supervisorName}/settings";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let mut body = call.body().await?;

    if !body.is_object() && !body.is_array() {
      return Err(Refused::new(StatusCode::BAD_REQUEST, CONTROL_WORDS.request.action.as_str()));
    }

    let roots = roots(&call);
    let db = call.store();
    if body.get("agent").is_none() {
      body["agent"] = json!(call.param("supervisorName").unwrap_or_default());
    }
    let agent = body.get("agent").and_then(Value::as_str).unwrap_or_default().to_owned();
    let by = asked_by(&body);
    // Taken out of the call first: its body is not shared between threads, so no await may hold the call.
    let ground = call.ground();
    let written = db.begin().await?;
    let made = async {
      let row = supervisor_row(&written, &agent).await?;
      let lines = crate::lines::plugged::current(ground).await;
      let saved = checked(&written, &row, &body, &agent, &lines).await?;

      if let Some(road) = saved.change.get("liveRoad").filter(|road| !road.is_null()) {
        let owner = crate::supervisors::Supervisor::of(&row)?.owner_account;

        super::supervisor_routes::live_road_judged(ground, road, owner)
          .await
          .map_err(Fault::Failed)?;
      }

      let talk = ["liveRoad", "liveEffort", "liveThinking", "liveAdvisor"];
      let talk_named = talk.iter().any(|field| saved.change.get(field).is_some());
      let made = write(&written, &row, &agent, saved, &by).await?;

      // Judged as the save leaves them, a registration it pins included; a refusal writes nothing.
      if talk_named {
        let supervisor = crate::supervisors::Supervisor::of(&supervisor_row(&written, &agent).await?)?;
        let settings = Settings::of(&written, &agent).await?;

        super::supervisor_routes::live_talk_judged(ground, &supervisor, &settings)
          .await
          .map_err(Fault::Failed)?;
      }

      Ok::<_, Fault>(made)
    }
    .await;
    let made = match made {
      Ok(made) => made,
      Err(fault) => return fault.answer(),
    };

    written.commit().await?;

    // A pin or a thinking moved replaces what the supervisor's sessions held through their handoff, made while
    // it is quiet, so the next send stands the road the row names now (docs/supervisors.md, 「Where a
    // supervisor's send runs」).
    if made.road_moved
      && let Some(sessions) = call.sessions()
    {
      // Made behind the answer: a handoff takes as long as a session's note does, and the save waits on none.
      let agent = agent.clone();

      tokio::spawn(async move { sessions.road_moved(&agent).await });
    }

    if made.resets {
      carry_out_waiting(&call).await;
    }

    let service = crate::apps::service(call.ground());

    let owner = crate::outbox::Receiver::owner_for_prompt(call.ground().env()).await;

    let guidance = screen_guidance(call.ground()).await;

    match view(db, &call.ground().hooks, (&roots, &service), &agent, owner, guidance).await {
      Ok(shown) => Ok(answer(StatusCode::OK, with_live_taken(call.ground(), &agent, shown).await?)),
      Err(fault) => fault.answer(),
    }
  }
}

crate::moved!(SupervisorSettingsChange {
  id: "changeSupervisorSettings",
  summary: "Change a supervisor's reference switch, persona, generation settings, registration or thinking.",
  params: [SUPERVISOR_NAME_IN_PATH],
  body: SupervisorSettingsChange,
  answers: [200: SupervisorSettings],
  codes: ["bad-request", "not-found"],
});
