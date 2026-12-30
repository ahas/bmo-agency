//! The translate runner (docs/launch-lines.md, 「Translate runner」): one text translated on the road the road
//! resolution answers for the `translate` key — one request through the model gateway on the registry's
//! provider, a run apart on Claude Code — under the translator role's prompt and the instructions of the
//! purpose asked. A text asked `aloud` goes out on the same road under the narrator role's prompt alone. A
//! shared app's review and a new supervisor's greeting are runs on the same line under no role.

use policy::chat_line::CHAT_LINE;
use policy::roles::ROLES;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use bmo_agency_client::TranslationTerm;
use harness_providers::registered::Registered;
use serde_json::{Value, json};

use crate::cards;
use crate::control::claude_accounts::{Account, Carrying};
use crate::door::apart::{self, Apart, answered, new_session};
use crate::door::resident::{Ending, Watch};
use crate::job_run::claude::failure::{Failure, failure_text, request_refused};
use crate::job_run::claude::renewal::Renewing;
use crate::job_run::claude::walk::{Attempt, Walking, on_accounts};
use crate::lines::claude::{ApartRun, Command, Runs, apart_args, command_env};
use crate::lines::worker::{effort_of, rulebook, system_prompt_file};
use crate::lines::{Trees, read_required, role_prompt};
use crate::order::{Entry, Order};
use crate::places::Ground;
use crate::road::{self, Ask};
use crate::run_ledger;
use crate::run_log::lines::Line;
use crate::run_log::{AgentKind, RunLog, Target};

/// The work key a translation goes out on.
pub const KEY: &str = "translate";

/// The line a translation runs on.
pub const LINE: &str = "translate";

// The agent folder the purposes' instructions stand in, and the folder a run apart works in.
const AGENT: &str = "translator";

// The work units of the translations this process has going: a run it opened stands here until its translation
// ends, or until the request carrying it is let go, which drops what holds it.
static GOING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

// One translation's place among those going, given up when it is dropped.
struct Going(String);

impl Going {
  fn new(unit: &str) -> Self {
    GOING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(unit.to_owned());

    Self(unit.to_owned())
  }
}

impl Drop for Going {
  fn drop(&mut self) {
    GOING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&self.0);
  }
}

/// Whether the run of a work unit is a translation's that nothing in this process carries any more, so nothing would
/// close it (docs/run-records.md, 「The run ledger」).
pub fn left_behind(unit: &str) -> bool {
  unit.strip_prefix(KEY).is_some_and(|rest| rest.starts_with(':'))
    && !GOING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(unit)
}

// The card the translations out at once on a registration share.
static TRANSLATING: LazyLock<Arc<cards::Sharing>> = LazyLock::new(Arc::default);

// What tells two translations begun in the same millisecond apart in their runs' names.
static RECORDED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What a translation is for, each with its own instructions; `Aloud` asks for the words a text is said in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
  /// A part of a document a person reads in the console's viewer.
  Document,
  /// A text a job worker reads.
  Worker,
  /// A worker's record the owner reads.
  Record,
  /// A text to be said aloud.
  Aloud,
}

impl Purpose {
  /// The purpose a caller names, where it is one.
  pub fn read(word: &str) -> Option<Self> {
    match word {
      "document" => Some(Self::Document),
      "worker" => Some(Self::Worker),
      "record" => Some(Self::Record),
      "aloud" => Some(Self::Aloud),
      _ => None,
    }
  }

  /// The role its runs hold.
  pub fn role(self) -> &'static str {
    match self {
      Self::Aloud => ROLES.aloud.as_str(),
      Self::Document | Self::Worker | Self::Record => ROLES.translate.as_str(),
    }
  }

  // The instructions standing after the role's prompt, none where that prompt is the whole.
  fn instructions(self, trees: &Trees) -> Result<Option<String>, String> {
    let read = |name: &str| read_required(&trees.agent_dir(AGENT).join(name)).map_err(|why| why.detail);

    Ok(match self {
      Self::Document => Some(read("instructions.md")?),
      Self::Worker => Some(read("worker.md")?),
      Self::Record => Some(format!(
        "{}\n\n{}",
        rulebook(trees, "plain-writing").map_err(|why| why.detail)?,
        read("record.md")?
      )),
      Self::Aloud => None,
    })
  }

  fn word(self) -> &'static str {
    match self {
      Self::Document => "document",
      Self::Worker => "worker",
      Self::Record => "record",
      Self::Aloud => "aloud",
    }
  }
}

/// What a run on the translate runner is for: a translation for its purpose under its role, or, under none, a
/// shared app's review (docs/launch-lines.md, 「The app review」) or a new supervisor's greeting (「The greeting」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Work {
  Translation(Purpose),
  Review,
  /// An agent's answer to one question (`crate::agent_answers`).
  Answer,
  Greeting,
}

impl Work {
  pub(crate) fn word(self) -> &'static str {
    match self {
      Self::Translation(purpose) => purpose.word(),
      Self::Review => "app-review",
      Self::Answer => ANSWER,
      Self::Greeting => GREETING,
    }
  }

  // The role a run of the work holds: its purpose's for a translation; none for a review or a greeting, which go
  // out under a name no store holds, so each opens a fresh session and is seated on no agent, and an answer does
  // the same.
  pub(crate) fn role(self) -> &'static str {
    match self {
      Self::Translation(purpose) => purpose.role(),
      Self::Review => REVIEW,
      Self::Answer => ANSWER,
      Self::Greeting => GREETING,
    }
  }

  // The agent a run apart is filed under: a translation's role, and the translator's folder's for the others.
  fn agent(self) -> &'static str {
    match self {
      Self::Translation(purpose) => purpose.role(),
      Self::Review | Self::Answer | Self::Greeting => AGENT,
    }
  }
}

/// The name a review's run holds in place of a role, which no store holds.
const REVIEW: &str = "app-review";

// The name an agent's answer runs apart under, which no store holds either.
const ANSWER: &str = "agent-answer";

/// The review's system prompt, a file of the platform's prompts.
const REVIEW_PROMPT: &str = "prompts/platform/app-review.md";

/// The name a greeting's run holds in place of a role, which no store holds.
const GREETING: &str = "greeting";

/// The greeting's system prompt, a file of the platform's prompts.
const GREETING_PROMPT: &str = "prompts/platform/greeting.md";

/// Who a shared item's review goes out as.
#[derive(Debug, PartialEq)]
pub enum Reviewer {
  Supervisor(String),
  /// A road named for it where no registered supervisor can review, walked on the maker's logins.
  Road(Entry, Option<i64>),
}

/// The reviewer of a shared item (docs/launch-lines.md, 「The app review」): the maker's own supervisor, the first of
/// theirs by name, else the research supervisor in force for them. `road` stands in only where neither is
/// registered; an error where nothing can be asked.
pub async fn reviewer(
  ground: &Ground,
  maker: Option<i64>,
  road: Option<&Entry>,
) -> Result<Reviewer, String> {
  if let Some(maker) = maker {
    let mut own: Vec<String> = crate::supervisors::unbound(&ground.db)
      .await
      .map_err(|why| why.detail)?
      .into_iter()
      .filter(|held| held.owner_account == Some(maker))
      .map(|held| held.name)
      .collect();

    own.sort();

    if let Some(name) = own.into_iter().next() {
      return Ok(Reviewer::Supervisor(name));
    }
  }

  let named = crate::lines::token::research_supervisor(ground, maker)
    .await
    .map_err(|why| why.detail)?;

  let Some(road) = road else {
    return named
      .map(Reviewer::Supervisor)
      .ok_or_else(|| "no supervisor stands to review the item".to_owned());
  };

  if let Some(name) = named
    && crate::supervisors::named(&ground.db, &name).await.map_err(|why| why.detail)?.is_some()
  {
    return Ok(Reviewer::Supervisor(name));
  }

  Ok(Reviewer::Road(road.clone(), maker))
}

/// A shared app's review (docs/launch-lines.md, 「The app review」): one send on the translate runner, on the first
/// road of the reviewer that can answer, its system prompt the platform's review prompt and its input the app's
/// manifest, permissions and source; answers the report. Nothing is kept of a road named for the review alone.
pub async fn review_app(ground: &Ground, reviewer: &Reviewer, input: &str) -> Result<String, String> {
  let (order, row, carrying) = match reviewer {
    Reviewer::Supervisor(name) => {
      let held = crate::supervisors::named(&ground.db, name)
        .await
        .map_err(|why| why.detail)?
        .ok_or_else(|| format!("no supervisor named {name} is held"))?;
      // A supervisor's send walks the logins its supply took, its owner's otherwise.
      let carrying = crate::supply::carrying(
        crate::supply::chosen_for(&ground.roots.data, &held.name).as_ref(),
        Carrying::of_owner(held.owner_account, None),
      );

      (held.order(), road::Row::Supervisor(name), carrying)
    }
    Reviewer::Road(entry, maker) => {
      let order = Order {
        entries: vec![entry.clone()],
        forced: None,
      };

      (order, road::Row::Role(REVIEW), Carrying::from(*maker))
    }
  };
  let kept = matches!(reviewer, Reviewer::Supervisor(_));
  let ask = Ask::of(row, LINE, &order).carrying(carrying);
  let resolution = road::resolve(ground, &ask).await?;
  let Some(taken) = resolution.road().cloned() else {
    if kept {
      road::went(ground, &resolution, None, &[]).await;
    }

    return Err(resolution.sentence());
  };

  if kept {
    road::went(ground, &resolution, Some(&taken), &[]).await;
  }

  let trees = Trees::of(ground);
  let prompt = read_required(&trees.code.join(REVIEW_PROMPT)).map_err(|why| why.detail)?;
  let system = composed(&trees, Some(&prompt), None)?;

  let answer = if on_the_gateway(&taken.provider) {
    recorded(ground, (Work::Review, "English"), &taken, &system, input).await
  } else if taken.provider == crate::lines::runner::PROVIDER {
    let entry = order.entries.iter().find(|entry| {
      entry.provider == taken.provider
        && entry.model == taken.model
        && (taken.account.is_none() || entry.account == taken.account)
    });

    let walked = resolution.walked_accounts();

    apart_on_claude(
      ground,
      &trees,
      Work::Review,
      (&taken.model, entry),
      (carrying, &walked),
      (&system, false),
      (input, None),
    )
    .await
    .map_err(|failure| failure.message())
  } else {
    Err(format!("{} carries no review", taken.provider))
  };

  if kept && answer.is_ok() {
    road::answered(ground, &resolution, &taken).await;
  }

  answer
}

/// What a greeting is said with.
pub struct Greeting<'a> {
  pub label: &'a str,
  pub language: &'a str,
  pub persona: Option<&'a str>,
}

/// A greeting's system prompt: the platform's greeting prompt, then the persona under the header a supervisor's
/// prompt carries it under, where there is one.
pub fn greeting_prompt(trees: &Trees, persona: Option<&str>) -> Result<String, String> {
  let prompt = read_required(&trees.code.join(GREETING_PROMPT)).map_err(|why| why.detail)?;

  Ok(match persona {
    Some(persona) => format!("{}\n\n{}\n\n{persona}", prompt.trim(), CHAT_LINE.persona.header),
    None => prompt.trim().to_owned(),
  })
}

/// One sentence greeting `user` on the road named (docs/launch-lines.md, 「The greeting」): no supervisor stands
/// behind it, so nothing is kept of its road and no fact is told of it.
pub async fn greet(
  ground: &Ground,
  user: Carrying,
  greeting: Greeting<'_>,
  road: Entry,
) -> Result<Translated, Refused> {
  let order = Order {
    entries: vec![road],
    forced: None,
  };
  let resolution = road::resolve(ground, &Ask::of(road::Row::Role(GREETING), LINE, &order).carrying(user))
    .await
    .map_err(Refused::NoAnswer)?;
  let Some(taken) = resolution.road().cloned() else {
    return Err(Refused::Closed(resolution.sentence()));
  };
  let trees = Trees::of(ground);
  let system = greeting_prompt(&trees, greeting.persona).map_err(Refused::NoAnswer)?;
  let input = format!("Your name: {}\nLanguage: {}", greeting.label, greeting.language);
  let answer = if on_the_gateway(&taken.provider) {
    recorded(ground, (Work::Greeting, greeting.language), &taken, &system, &input).await
  } else if taken.provider == crate::lines::runner::PROVIDER {
    let entry = resolution.taken().map(|step| &step.entry);
    let walked = resolution.walked_accounts();

    // Its system prompt carries this one persona, so it reads a file of its own.
    apart_on_claude(
      ground,
      &trees,
      Work::Greeting,
      (&taken.model, entry),
      (user, &walked),
      (&system, true),
      (&input, None),
    )
    .await
    .map_err(|failure| failure.message())
  } else {
    Err(format!("{} carries no greeting", taken.provider))
  }
  .map_err(Refused::NoAnswer)?;

  Ok(Translated {
    text: answer,
    provider: taken.provider,
    model: taken.model,
  })
}

/// A translation's system prompt: the translator role's prompt, where the store's role carries one, then the
/// purpose's instructions, as the translate line's carries order them.
pub fn system_prompt(trees: &Trees, role: Option<&str>, purpose: Purpose) -> Result<String, String> {
  composed(trees, role, Some(purpose))
}

/// A system prompt of the translate line, its carries' pieces in order (docs/launch-lines.md, 「What a line
/// carries」): the role's prompt where it names `role` and the role carries one, and the purpose's instructions
/// where it names `purpose` and the work has one — a translation has, an app's review has none. A piece the line
/// cannot fill is refused rather than left out.
pub fn composed(trees: &Trees, role: Option<&str>, purpose: Option<Purpose>) -> Result<String, String> {
  let mut parts = Vec::new();

  for piece in &policy::run_lines::RUN_LINES.carries(LINE).prompt {
    match piece.as_str() {
      "role" => parts.extend(role.map(|role| role.trim().to_owned())),
      "purpose" => {
        if let Some(purpose) = purpose {
          parts.extend(purpose.instructions(trees)?);
        }
      }
      other => return Err(format!("the translate line's system prompt holds no piece named {other}")),
    }
  }

  Ok(parts.join("\n\n"))
}

/// What a run is asked with: the language's line, then the text; a translation's terms, where the caller names
/// any, instead in the translation model's own terminology form — the reference translations, one line for
/// each term, then the instruction to answer with the translation alone, then the text. A text asked aloud
/// takes no terms. A caller's note never stands in the input: a translation model renders every line of its
/// input, a note among them, so the note is carried in the system prompt instead (`noted_system`).
pub fn input(purpose: Purpose, language: &str, text: &str, terms: &[TranslationTerm]) -> String {
  let language = language.trim();

  if purpose == Purpose::Aloud {
    return format!("Say it in {language}.\n\n{text}");
  }

  let terms: Vec<String> = terms
    .iter()
    .filter(|term| !term.source.trim().is_empty())
    .map(|term| {
      let source = term.source.trim();
      let target = term.target.as_deref().map(str::trim).filter(|target| !target.is_empty());
      format!("{source} translates to {}", target.unwrap_or(source))
    })
    .collect();

  if terms.is_empty() {
    return format!("Translate into {language}.\n\n{text}");
  }

  format!(
    "Reference the following translations:\n{}\n\nTranslate the following text into {language}. Note that you \
     must ONLY output the translated result without any additional explanation:\n\n{text}",
    terms.join("\n")
  )
}

/// The system prompt a part is translated under: the translator's, and the caller's note on this one part
/// after it where the caller gives one, as an instruction the model reads and does not render.
pub fn noted_system(system: &str, note: Option<&str>) -> String {
  match note.map(str::trim).filter(|note| !note.is_empty()) {
    Some(note) => {
      format!("{}\n\nA note on the part that follows, for you alone: {note}", system.trim_end())
    }
    None => system.to_owned(),
  }
}

/// Whether a model's refusal says the part is longer than its window takes.
pub fn too_large(why: &str) -> bool {
  let why = why.to_lowercase();

  ["context length", "context window", "maximum context", "too long", "too large"]
    .iter()
    .any(|said| why.contains(said))
}

/// A translation as it came back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translated {
  pub text: String,
  pub provider: String,
  pub model: String,
}

/// Why a translation has none.
#[derive(Debug)]
pub enum Refused {
  Ask(String),
  Closed(String),
  /// The model refused the part as longer than its window takes.
  TooLarge(String),
  NoAnswer(String),
}

/// One text translated on the `translate` road, for `user`, whose logins a road holding logins walks.
pub async fn translate(
  ground: &Ground,
  user: crate::control::claude_accounts::Carrying,
  purpose: &str,
  language: &str,
  (note, terms): (Option<&str>, &[TranslationTerm]),
  text: &str,
) -> Result<Translated, Refused> {
  let purpose = Purpose::read(purpose)
    .ok_or_else(|| Refused::Ask(format!("{purpose} is no purpose: document, worker, record or aloud")))?;

  if language.trim().is_empty() || text.trim().is_empty() {
    return Err(Refused::Ask("a translation names its language and its text".to_owned()));
  }

  let held = crate::agent_roles::named(&ground.db, purpose.role())
    .await
    .map_err(|why| Refused::NoAnswer(why.detail))?
    .ok_or_else(|| Refused::NoAnswer(crate::agent_roles::unknown(purpose.role())))?;
  // A translation names no agent, so it takes no road of one kept for the runs that name it.
  let order = held.order_unnamed(crate::queue::GLOBAL_PLACE);
  let resolution =
    road::resolve(ground, &Ask::of(road::Row::Role(&held.name), &held.line, &order).carrying(user))
      .await
      .map_err(Refused::NoAnswer)?;
  let Some(taken) = resolution.road().cloned() else {
    road::went(ground, &resolution, None, &[]).await;

    return Err(Refused::Closed(resolution.sentence()));
  };

  road::went(ground, &resolution, Some(&taken), &[]).await;

  let trees = Trees::of(ground);
  let role = role_prompt(&ground.db, purpose.role(), None).await;
  let system =
    noted_system(&system_prompt(&trees, role.as_deref(), purpose).map_err(Refused::NoAnswer)?, note);
  let input = input(purpose, language, text, terms);
  let answer = if on_the_gateway(&taken.provider) {
    recorded(ground, (Work::Translation(purpose), language), &taken, &system, &input).await
  } else if taken.provider == crate::lines::runner::PROVIDER {
    let entry = resolution.taken().map(|step| &step.entry);

    let walked = resolution.walked_accounts();
    let road = (&taken.model[..], entry);
    let noted = note.is_some_and(|note| !note.trim().is_empty());

    apart_on_claude(
      ground,
      &trees,
      Work::Translation(purpose),
      road,
      (user, &walked),
      (&system, noted),
      (&input, None),
    )
    .await
    .map_err(|failure| failure.message())
  } else {
    Err(format!("{} carries no translation", taken.provider))
  }
  .map_err(|why| if too_large(&why) { Refused::TooLarge(why) } else { Refused::NoAnswer(why) })?;

  road::answered(ground, &resolution, &taken).await;

  Ok(Translated {
    text: answer,
    provider: taken.provider,
    model: taken.model,
  })
}

/// The request a translation is on the registry's provider: its system prompt, the input, thinking off and the
/// profile's sampling.
pub fn gateway_request(registration: &str, system: &str, input: &str) -> Value {
  let mut request = json!({
    "model": registration,
    "messages": [
      { "role": "system", "content": system },
      { "role": "user", "content": input },
    ],
    "chat_template_kwargs": { "enable_thinking": false },
  });
  let profile = policy::work_keys::WORK_KEYS.profile(KEY);

  if let Some(tokens) = profile.and_then(|profile| profile.gate_answer_tokens) {
    request["max_tokens"] = tokens.into();
  }

  for (name, value) in profile.and_then(|profile| profile.gate_sampling.as_ref()).into_iter().flatten() {
    request[name] = (*value).into();
  }

  request
}

// One translation through the gateway with its record kept: a note of the purpose, the language and the
// characters in and back. None of the text is written down.
async fn recorded(
  ground: &Ground,
  (work, language): (Work, &str),
  taken: &road::Road,
  system: &str,
  input: &str,
) -> Result<String, String> {
  let record = Record::open(ground, work.role(), taken).await;
  let answered = match taken.provider == crate::control::registry::PROVIDER {
    true => on_registry(ground, &taken.model, system, input).await,
    false => on_gateway(ground, &taken.model, system, input).await,
  };
  let back = answered.as_ref().map_or(0, |(text, _)| text.chars().count());
  let note = format!(
    "{} · {} · {} characters in, {back} back",
    work.word(),
    language.trim(),
    input.chars().count()
  );

  record
    .close(
      ground,
      &taken.provider,
      note,
      answered.as_ref().map(|(_, spent)| *spent).map_err(String::as_str),
    )
    .await;

  answered.map(|(text, _)| text)
}

/// The record of one request on the translate line through the gateway (docs/run-records.md, 「The run ledger」): a
/// run opened as the request goes out and closed as it ends, with what the gateway counted, and its log lines —
/// the start, a note and the end. A record that cannot be kept is said and never fails the request, and a run
/// whose record is let go unclosed is closed by the sweep.
pub(crate) struct Record {
  unit: String,
  ledger: Option<i64>,
  log: RunLog,
  _going: Going,
}

impl Record {
  pub(crate) async fn open(ground: &Ground, agent: &str, taken: &road::Road) -> Self {
    let at = crate::now_ms();
    let unit = format!("{KEY}:{at}:{}", RECORDED.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let going = Going::new(&unit);
    let ledger = run_ledger::start(
      ground,
      &run_ledger::Opening {
        agent: agent.to_owned(),
        kind: AgentKind::Role,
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
    .map_err(|why| eprintln!("{unit}: the run could not be written to the ledger: {}", why.detail))
    .ok();
    let mut log = RunLog::new(Target {
      agent: agent.to_owned(),
      kind: AgentKind::Role,
      run: unit.clone(),
      chat_id: None,
      job_id: None,
    });

    log.apart_started(&ground.db, &taken.provider, &taken.model).await;

    Self {
      unit,
      ledger,
      log,
      _going: going,
    }
  }

  pub(crate) async fn close(
    mut self,
    ground: &Ground,
    provider: &str,
    note: String,
    outcome: Result<Option<run_ledger::Spent>, &str>,
  ) {
    let db = &ground.db;

    self.log.write(db, Line::note(note)).await;
    self.log.apart_ended(db, provider, outcome.map(|_| "")).await;

    if let Some(id) = self.ledger {
      let closing = run_ledger::Closing {
        finished_at: crate::now_ms(),
        outcome: if outcome.is_ok() { "answered" } else { "failed" }.to_owned(),
        context_tokens: None,
        spent: outcome.ok().flatten(),
      };

      if let Err(run_ledger::NotClosed::Store(why)) = run_ledger::end(ground, id, &closing).await {
        eprintln!("{}: the run could not be closed in the ledger: {}", self.unit, why.detail);
      }
    }
  }
}

// One translation on the registry's provider: on a registration naming a card service, the card every
// translation out on it at once shares, asked by the first and given back once the last is answered or
// has failed, and the request naming the card's entry (docs/own-llm.md, 「An engine the card master stands」).
/// Whether a road's provider serves its models on agency's model gateway, the registry's and every member road's
/// alike, so a request with no tools goes out there by the model's name (docs/providers.md, 「Where it is
/// changed」: every line stands on every provider).
pub(crate) fn on_the_gateway(provider: &str) -> bool {
  provider == crate::control::registry::PROVIDER
    || harness_providers::provider(provider).is_some_and(|found| found.models_on_gateway())
}

async fn on_registry(
  ground: &Ground,
  registration: &str,
  system: &str,
  input: &str,
) -> Result<(String, Option<run_ledger::Spent>), String> {
  let card = match crate::control::registry::registration(&ground.db, registration).await {
    Ok(Some(one)) => cards::hold_shared(ground, &TRANSLATING, &one, AGENT)
      .await
      .map_err(|refused| refused.detail)?,
    Ok(None) => None,
    Err(why) => return Err(why.error),
  };
  let entry = match &card {
    Some(card) => format!("{registration}@{}", card.held.node),
    None => registration.to_owned(),
  };
  let answered = on_gateway(ground, &entry, system, input).await;

  if let Some(card) = card {
    card.leave().await;
  }

  answered
}

// One request through the model gateway, answering the model's words and the tokens its answer counts: it
// names no wait, so the gateway's entry decides, and on a card service's engine that is however long the engine
// takes (docs/own-llm.md, 「The gateway」).
async fn on_gateway(
  ground: &Ground,
  registration: &str,
  system: &str,
  input: &str,
) -> Result<(String, Option<run_ledger::Spent>), String> {
  let key = std::fs::read_to_string(Registered::key_file(&ground.machine())).unwrap_or_default();
  let (status, body) =
    completion(ground, &key, false, &gateway_request(registration, system, input)).await?;

  if !status.is_success() {
    return Err(format!("the gateway answered {}: {}", status.as_u16(), body["error"]));
  }

  let text = body
    .pointer("/choices/0/message/content")
    .and_then(Value::as_str)
    .map(str::trim)
    .filter(|text| !text.is_empty())
    .map(str::to_owned)
    .ok_or_else(|| "the gateway answered no words".to_owned())?;

  Ok((text, spent_of(&body)))
}

/// One chat completion asked of the model gateway under `key`, as background work where `background` says:
/// its status and its body as they came.
pub(crate) async fn completion(
  ground: &Ground,
  key: &str,
  background: bool,
  request: &Value,
) -> Result<(reqwest::StatusCode, Value), String> {
  let marks = background.then_some((policy::gateway::BACKGROUND_HEADER, "1"));
  let answer = asking(ground, key, marks, request).await?;
  let status = answer.status();
  let body = answer.json().await.map_err(|why| format!("the gateway's answer: {why}"))?;

  Ok((status, body))
}

/// The same request carrying these headers, its answer's body still to be read.
pub(crate) async fn asking(
  ground: &Ground,
  key: &str,
  marks: impl IntoIterator<Item = (&'static str, &'static str)>,
  request: &Value,
) -> Result<reqwest::Response, String> {
  let machine = ground.machine();
  let url = harness_machine::gateway::url(machine.var("BMO_LLM_GATEWAY_URL"));
  let mut asked = crate::transport_road::client(&url)
    .post(format!("{url}/v1/chat/completions"))
    .bearer_auth(key.trim())
    .json(request);

  for (name, value) in marks {
    asked = asked.header(name, value);
  }

  asked.send().await.map_err(|why| format!("the gateway: {why}"))
}

/// What a gateway's answer counts of its request: the prompt's tokens and the answer's, none where it counts
/// neither.
pub fn spent_of(answer: &Value) -> Option<run_ledger::Spent> {
  let count = |name: &str| answer.pointer(&format!("/usage/{name}")).and_then(Value::as_i64);
  let (input, output) = (count("prompt_tokens"), count("completion_tokens"));

  // The gateway counts no cache, so those two kinds stay none.
  (input.is_some() || output.is_some()).then(|| run_ledger::Spent {
    input_tokens: input,
    output_tokens: output,
    ..run_ledger::Spent::default()
  })
}

/// The folder a run apart of this line works in.
pub(crate) fn apart_folder(trees: &Trees) -> PathBuf {
  trees.agents.join(AGENT)
}

// A file one run alone reads, removed once the run is over or let go.
struct OwnFile(std::path::PathBuf);

impl Drop for OwnFile {
  fn drop(&mut self) {
    let _ = std::fs::remove_file(&self.0);
  }
}

// A run apart's pane watched for nothing but its end.
struct Quiet;

impl Watch for Quiet {}

// One translation on one login, a run apart of its own.
struct OnLogin<'a> {
  ground: &'a Ground,
  trees: &'a Trees,
  work: Work,
  model: &'a str,
  effort: String,
  /// The model the program may consult, as the translator's road on Claude Code names it.
  advisor: Option<String>,
  system: std::path::PathBuf,
  input: &'a str,
  /// The folder of the pictures the question holds, which the run works in and may read, and nothing else.
  pictures: Option<&'a Path>,
}

impl Renewing for OnLogin<'_> {}

impl Attempt<String> for OnLogin<'_> {
  async fn attempt(&mut self, account: Option<Account>) -> Result<String, Failure> {
    let session = new_session();
    let args = apart_args(
      &ApartRun {
        line: LINE,
        model: self.model,
        effort: &self.effort,
        system_prompt: Some(&self.system),
        mcp_config: None,
        // Read reaches the working folder whatever rule allows it, so that folder holds the pictures alone.
        tools_shown: if self.pictures.is_some() { "Read" } else { "" },
        tools_allowed: if self.pictures.is_some() { "Read(./**)" } else { "" },
        tools_denied: "",
        host_commands: policy::run_lines::RUN_LINES.carries(LINE).slash_commands,
        advisor: self.advisor.as_deref(),
      },
      &session,
    )
    .map_err(|why| Failure::error(why.detail))?;
    let env = command_env(self.ground.env(), account.as_ref(), &Runs::here(self.ground), false, None)
      .map_err(|why| Failure::error(why.detail))?;
    let cwd = self.pictures.map_or_else(|| apart_folder(self.trees), Path::to_path_buf);

    std::fs::create_dir_all(&cwd).map_err(|why| Failure::error(why.to_string()))?;

    let command = Command {
      args,
      cwd: cwd.to_string_lossy().into_owned(),
      env,
    };
    let ending = apart::run(
      self.ground,
      Apart {
        agent: self.work.agent(),
        role: self.work.role(),
        line: LINE,
        provider: crate::lines::runner::PROVIDER,
        title: format!("{KEY} · {} · {}", self.work.word(), self.model),
        command,
        session,
        prompt: self.input.to_owned(),
        model: self.model.to_owned(),
        effort: self.effort.clone(),
        account: account.map(|account| account.id),
        parent: None,
        root: None,
        run: None,
        resume: None,
        resume_else: None,
        passed_over: None,
        fresh: false,
        asked: agent_session::Resume::Auto,
      },
      &mut Quiet,
    )
    .await
    .map_err(|why| Failure::Transport { message: why })?;
    // A question refused for itself is told apart here, where the program's word for the error still stands.
    let refused = match &ending {
      Ending::Errored { error, kind }
        if matches!(self.work, Work::Answer) && request_refused(error, kind.as_deref()) =>
      {
        Some(failure_text(error))
      }
      _ => None,
    };

    match (answered(ending, KEY), refused) {
      (Err(failed), Some(message)) if failed.account_failure().is_none() => {
        Err(Failure::Refused { message })
      }
      (ended, _) => Ok(ended?.text.trim().to_owned()),
    }
  }
}

// A run apart on Claude Code, on the accounts its road names, else those the key's walk offers its person, at the
// effort and with the advisor of the translator agent whose road it took. A translation holds no seat of its role
// (docs/role-agents.md, 「Which agent a run takes」): it goes out as the agent its road was taken from.
pub(crate) async fn apart_on_claude(
  ground: &Ground,
  trees: &Trees,
  work: Work,
  (model, entry): (&str, Option<&Entry>),
  (user, accounts): (Carrying, &[String]),
  (system, noted): (&str, bool),
  (input, pictures): (&str, Option<&Path>),
) -> Result<String, Failure> {
  let provider = crate::lines::runner::PROVIDER;
  let effort = effort_of(
    ground,
    &ground.machine(),
    provider,
    model,
    entry.and_then(|entry| entry.effort.as_deref()),
    None,
  )
  .await
  .map_err(|why| Failure::error(why.detail))?
  .unwrap_or_default();
  // A noted run reads a file of its own, since runs out at once carry different notes; the others share one
  // that stays, which a kept session's later ping reads again.
  let shared = format!("{LINE}-{}", work.word());
  let name = if noted { format!("{shared}-{}", new_session()) } else { shared };
  let system = system_prompt_file(trees, &name, system).map_err(|why| Failure::error(why.detail))?;
  let _own = noted.then(|| OwnFile(system.clone()));
  let mut attempt = OnLogin {
    ground,
    trees,
    work,
    model,
    effort,
    advisor: entry.and_then(Entry::advisor_taken),
    system,
    input,
    pictures,
  };
  let text = on_accounts(
    &Walking {
      ground,
      model,
      accounts,
    },
    KEY,
    user,
    &mut attempt,
  )
  .await?;

  Some(text)
    .filter(|text| !text.is_empty())
    .ok_or_else(|| Failure::error("the run answered no words".to_owned()))
}
