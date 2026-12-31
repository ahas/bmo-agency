//! An agent answering one question (docs/own-llm.md, 「An agent answers as a model」): an OpenAI chat completion
//! asked of the model `agent:<name>`, answered on the agent's own roads, the one in use first — the request
//! through the model gateway on a gateway road, a run apart on Claude Code. The agent lends its roads and its
//! owner's supply alone: no prompt, no tool of its own and no seat. A road that fails before the answer's first
//! piece leaves the question to the next.

use std::sync::Arc;

use axum::http::{HeaderValue, StatusCode};
use axum::response::sse::Event;
use futures_util::stream::BoxStream;
use futures_util::{Stream, StreamExt};
use harness_providers::registered::Registered;
use policy::gateway::{BACKGROUND_HEADER, BESIDE_HEADER, WAITED_HEADER, WATCH_HEADER};
use policy::roads::ROADS;
use policy::roles::{Function, ROLES};
use serde_json::{Value, json};
use sse_stream::{Sse, SseStream};
use tokio::sync::mpsc;

use crate::Refusal;
use crate::agent_functions::{self, Choice};
pub use crate::agent_passed::Passed;
use crate::agent_passed::{self, Failures};
pub use crate::agent_pictures::Picture;
use crate::agent_pictures::{Folder, picture};
use crate::job_run::claude::failure::{AccountFailure, Failure};
use crate::order::{Entry, Order};
use crate::places::Ground;
use crate::road::{self, Ask, BlockKind, Closed};
use crate::role_agents::RoleAgent;
use crate::role_roads;
use crate::run_ledger;
use crate::supply::{Chosen, Source};
use crate::translate::{self, LINE, Record, Work};

/// What a model name asking an agent opens with.
pub const PREFIX: &str = "agent:";

fn refusal(status: StatusCode, code: &str, why: impl Into<String>) -> Refusal {
  Refusal::new(status, code, why)
}

fn no_answer(why: impl Into<String>) -> Refusal {
  refusal(StatusCode::BAD_GATEWAY, "no-answer", why)
}

fn road_closed(why: impl Into<String>) -> Refusal {
  refusal(StatusCode::SERVICE_UNAVAILABLE, "road-closed", why)
}

/// What the caller's headers say of a question: that it is background work, that it is a watch of a screen, and
/// with `own_engine` that only the deployment's own engines may answer it, no hosted service.
#[derive(Clone, Copy, Debug, Default)]
pub struct Marks {
  pub background: bool,
  pub watch: bool,
  pub own_engine: bool,
}

impl Marks {
  // The marks the gateway is asked with.
  fn sent(self) -> impl Iterator<Item = (&'static str, &'static str)> {
    [(self.background, BACKGROUND_HEADER), (self.watch, WATCH_HEADER)]
      .into_iter()
      .filter_map(|(marked, header)| marked.then_some((header, "1")))
  }
}

/// An agent's answer: whole, or as it comes where the request asked for a stream, with the headers the gateway
/// said of its wait in line.
pub struct Answer {
  pub reply: Reply,
  pub line: Vec<(&'static str, HeaderValue)>,
}

pub enum Reply {
  Whole(Value),
  Streamed(BoxStream<'static, Result<Event, std::io::Error>>),
}

impl Reply {
  fn whole(value: Value) -> Answer {
    Answer {
      reply: Self::Whole(value),
      line: Vec::new(),
    }
  }
}

/// What one road made of a question it gave no answer to.
enum Failed {
  /// The question ends here.
  Ask(Refusal),
  /// The next road may answer it. `personal` says the refusal is this ask's alone and no other run's: it went
  /// out on the owner's supply, or its key does not reach the name.
  Road {
    why: String,
    barred: bool,
    personal: bool,
  },
}

impl Failed {
  // A road that failed to answer: nothing came of it, and nothing is said against it for other runs.
  fn silent(why: impl Into<String>) -> Self {
    Self::Road {
      why: why.into(),
      barred: false,
      personal: true,
    }
  }
}

// Why a feature rests, with where its agent is picked: a refusal of the question itself is left as it is.
fn resting(name: &str, mut refused: Refusal) -> Refusal {
  let rests = ["function-off", "unknown-agent", "agent-off", "no-road", "road-closed"];

  if ROLES.function(name).is_some() && rests.contains(&refused.code.as_str()) {
    refused.detail = format!("{}. {}", refused.detail, agent_functions::WHERE_PICKED);
  }

  refused
}

/// The chat completion the agent `request` names answers.
pub async fn answer(ground: &Arc<Ground>, request: &Value, marks: Marks) -> Result<Answer, Refusal> {
  let name = request["model"]
    .as_str()
    .and_then(|model| model.strip_prefix(PREFIX))
    .filter(|name| !name.is_empty())
    .ok_or_else(|| refusal(StatusCode::BAD_REQUEST, "bad-request", "the model names no agent"))?;

  asked(ground, name, request, marks).await.map_err(|refused| resting(name, refused))
}

// The question `request` asked of the agent `name` reads as, on its roads in turn.
async fn asked(ground: &Arc<Ground>, name: &str, request: &Value, marks: Marks) -> Result<Answer, Refusal> {
  let (agent, order) = roads_of(ground, name, marks).await?;
  let mut left = unreached(ground, &agent, &order).await?;
  let mut failures = Failures::of(ground, &agent.name).await;
  // Why the last road gave no answer, where that was no limit and no refused login.
  let mut silent: Option<String> = None;

  // Each road is left at most once, so the list is walked once.
  for _ in 0..order.entries.len() {
    // The role's kept road is not told of this walk: it is one agent's, and no run of the role.
    let resolution = resolved(ground, &agent, &order, &left).await?;
    let Some((taken, entry)) = resolution.going() else {
      return Err(silent.map_or_else(|| road_closed(resolution.sentence()), no_answer));
    };
    let answered = if taken.provider == crate::lines::runner::PROVIDER {
      on_claude(ground, &agent, (entry, &taken.model), &resolution.walked_accounts(), request).await
    } else if translate::on_the_gateway(&taken.provider) {
      on_gateway(ground, &agent, (entry, taken), request, marks).await
    } else {
      Err(Failed::Ask(no_answer(format!("{} carries no answer", taken.provider))))
    };
    let (why, barred, personal) = match answered {
      Ok(answer) => {
        failures.answered(ground, entry).await;

        return Ok(answer);
      }
      Err(Failed::Ask(refused)) => return Err(refused),
      Err(Failed::Road {
        why,
        barred,
        personal,
      }) => (why, barred, personal),
    };

    if barred && !personal {
      road::leave(ground, taken, &why).await;
    }

    failures.failed(ground, entry, barred, &why).await;
    silent = (!barred).then(|| why.clone());
    left.push(Closed {
      account: entry.account.clone(),
      model: Some(entry.model.clone()),
      ..Closed::plain(&entry.provider, why)
    });
  }

  Err(
    silent
      .map_or_else(|| road_closed(left.pop().map(|closed| closed.reason).unwrap_or_default()), no_answer),
  )
}

/// The provider and model the agent a name reads as would answer on now, or why none would.
pub async fn standing(ground: &Ground, name: &str, marks: Marks) -> Result<(String, String), Refusal> {
  let going = async {
    let (agent, order) = roads_of(ground, name, marks).await?;
    let left = unreached(ground, &agent, &order).await?;
    let resolution = resolved(ground, &agent, &order, &left).await?;

    resolution
      .going()
      .map(|(taken, _)| (taken.provider.clone(), taken.model.clone()))
      .ok_or_else(|| road_closed(resolution.sentence()))
  };

  going.await.map_err(|refused| resting(name, refused))
}

/// How a feature stands for a screen: the road that answers it or why it rests, and the roads passed over on
/// the way there.
pub struct Told {
  pub taken: Result<Option<(String, String)>, Refusal>,
  pub passed: Vec<Passed>,
}

impl Told {
  fn resting(function: &Function, refused: Refusal) -> Self {
    Self {
      taken: Err(resting(&function.name, refused)),
      passed: Vec::new(),
    }
  }
}

/// How the feature stands now. One asked as a model is told what its last question met: the gateway's rule of
/// owners and the roads that failed to answer are passed over. One a service runs itself asks its roads
/// outside agency, so neither applies.
pub async fn told(ground: &Ground, function: &Function) -> Told {
  let asked_here = function.told_with.is_none();
  let found = match &function.told_with {
    Some(told) => served(ground, function, told).await,
    None => roads_of(ground, &function.name, Marks::default()).await.map(Some),
  };
  let walked = async {
    let Some((agent, order)) = found? else {
      return Ok(None);
    };
    let (unreached, failures) = if asked_here {
      (unreached(ground, &agent, &order).await?, Failures::of(ground, &agent.name).await)
    } else {
      Default::default()
    };
    let left: Vec<Closed> = unreached.iter().cloned().chain(failures.closed(&order.entries)).collect();
    let resolution = resolved(ground, &agent, &order, &left).await?;
    let passed = agent_passed::passed(&resolution, &unreached, &failures);

    Ok(Some((resolution, passed)))
  };

  match walked.await {
    Ok(None) => Told {
      taken: Ok(None),
      passed: Vec::new(),
    },
    Ok(Some((resolution, passed))) => Told {
      taken: resolution
        .going()
        .map(|(taken, _)| Some((taken.provider.clone(), taken.model.clone())))
        .ok_or_else(|| resting(&function.name, road_closed(resolution.sentence()))),
      passed,
    },
    Err(refused) => Told::resting(function, refused),
  }
}

/// The roads of a feature a service runs itself, as a read of the role `told` tells them, or why it rests: the
/// picked agent's, else its own role's, and none where that role is the one read, whose agents the read already
/// holds. No road is tried.
pub async fn listed(ground: &Ground, function: &Function, told: &str) -> Result<Vec<Entry>, Refusal> {
  served(ground, function, told)
    .await
    .map(|found| found.map(|(_, order)| order.entries).unwrap_or_default())
    .map_err(|refused| resting(&function.name, refused))
}

async fn served(
  ground: &Ground,
  function: &Function,
  told: &str,
) -> Result<Option<(RoleAgent, Order)>, Refusal> {
  match agent_functions::chosen(&ground.db, function).await? {
    Choice::Default if function.role == told => Ok(None),
    // With no road of its role's either, the service goes on with the agent it already runs.
    Choice::Default => match of_role(ground, &function.role).await {
      Ok(agent) => {
        let entries = agent.walk();

        Ok((!entries.is_empty()).then(|| {
          let order = Order {
            entries,
            forced: None,
          };

          (agent, order)
        }))
      }
      Err(refused) if refused.code == "unknown-agent" => Ok(None),
      Err(refused) => Err(refused),
    },
    _ => roads_of(ground, &function.name, Marks::default()).await.map(Some),
  }
}

/// Whether the model gateway keeps a model from the questions of an agent of `owner`: a registration answers its
/// owner's agents alone, one no one owns the agents of no account; an agent of no account reaches no member
/// somebody owns, and an owned one goes out on its own key's member in place of another's.
pub(crate) async fn withheld(
  ground: &Ground,
  owner: Option<i64>,
  provider: &str,
  model: &str,
) -> Result<bool, Refusal> {
  if !translate::on_the_gateway(provider) {
    return Ok(false);
  }

  let registered = provider == crate::control::registry::PROVIDER;

  if !registered && owner.is_some() {
    return Ok(false);
  }

  // A unit's model is judged by the gateway for an owned agent, whose account may hold a share of it.
  if crate::supply::model_unit(ground, provider, model).await?.is_some() {
    return Ok(owner.is_none());
  }

  Ok(crate::supply::owner_of(ground, provider, model).await? != owner)
}

// The roads of an order the gateway would refuse the agent, closed before any question goes out on them.
async fn unreached(ground: &Ground, agent: &RoleAgent, order: &Order) -> Result<Vec<Closed>, Refusal> {
  let mut closed = Vec::new();

  for entry in &order.entries {
    if withheld(ground, agent.owner_account, &entry.provider, &entry.model).await? {
      closed.push(agent_passed::closing(entry, &ROADS.reasons.not_owner));
    }
  }

  Ok(closed)
}

// The agent a name reads as and the roads of it this question may go out on.
async fn roads_of(ground: &Ground, name: &str, marks: Marks) -> Result<(RoleAgent, Order), Refusal> {
  let agent = agent_named(ground, name).await?;
  let mut entries = agent.walk();

  if marks.own_engine {
    entries.retain(|entry| {
      harness_providers::provider(&entry.provider).is_some_and(|found| !found.declared().hosted)
    });
  }

  if entries.is_empty() {
    let which = if marks.own_engine { " that keeps what is asked off a hosted service" } else { "" };

    return Err(refusal(
      StatusCode::CONFLICT,
      "no-road",
      format!("the agent {name} holds no road of its own{which}"),
    ));
  }

  Ok((
    agent,
    Order {
      entries,
      forced: None,
    },
  ))
}

async fn resolved(
  ground: &Ground,
  agent: &RoleAgent,
  order: &Order,
  left: &[Closed],
) -> Result<road::Resolution, Refusal> {
  road::resolve(
    ground,
    &Ask {
      left,
      ..Ask::of(road::Row::Role(&agent.role), LINE, order).carrying(agent.carrying())
    },
  )
  .await
  .map_err(road_closed)
}

// The agent a name reads as: for a feature, the agent picked for it, else the agent its role's name reads as;
// else the role agent of that name, else the first switched-on seat of the platform's — no one's or an
// administrator's — that the role of that name opens to a run naming none. A declaration takes no run.
async fn agent_named(ground: &Ground, name: &str) -> Result<RoleAgent, Refusal> {
  let Some(function) = ROLES.function(name) else {
    return match held(ground, name).await? {
      Some(agent) => Ok(agent),
      None => of_role(ground, name).await,
    };
  };

  match agent_functions::chosen(&ground.db, function).await? {
    Choice::Default => of_role(ground, &function.role).await,
    Choice::Off => Err(off_function(function)),
    // Another agent never stands in for the one picked.
    Choice::Agent(picked) => held(ground, &picked).await?.ok_or_else(|| unknown(&picked)),
  }
}

fn off_function(function: &Function) -> Refusal {
  refusal(
    StatusCode::CONFLICT,
    "function-off",
    format!("the feature {} is switched off", function.name),
  )
}

fn unknown(name: &str) -> Refusal {
  refusal(StatusCode::NOT_FOUND, "unknown-agent", format!("no agent is named {name}"))
}

fn off(name: &str) -> Refusal {
  refusal(StatusCode::CONFLICT, "agent-off", format!("the agent {name} is switched off"))
}

// The role agent of the name, none where no agent holds it.
async fn held(ground: &Ground, name: &str) -> Result<Option<RoleAgent>, Refusal> {
  let failed = |why: store::Fault| no_answer(why.detail);

  match crate::role_agents::named(&ground.db, name).await.map_err(failed)? {
    Some(agent) if agent.declared => Err(unknown(name)),
    Some(agent) if !agent.enabled => Err(off(name)),
    found => Ok(found),
  }
}

// The seat of the role of a name that takes a question naming the role.
async fn of_role(ground: &Ground, name: &str) -> Result<RoleAgent, Refusal> {
  let failed = |why: store::Fault| no_answer(why.detail);
  let role = crate::agent_roles::named(&ground.db, name)
    .await
    .map_err(failed)?
    .ok_or_else(|| unknown(name))?;
  let given = role_roads::given(&ground.db, name).await?;
  let own: Vec<RoleAgent> = role
    .agents
    .into_iter()
    .filter(|agent| !agent.declared && agent.owner_unit.is_none())
    .filter(|agent| agent.owner_account.is_none() || given.as_deref() == Some(agent.name.as_str()))
    .collect();

  if own.is_empty() {
    return Err(unknown(name));
  }

  own
    .into_iter()
    .find(|agent| agent.enabled && agent.open_to_unnamed(crate::queue::GLOBAL_PLACE))
    .ok_or_else(|| off(name))
}

// The name and the key a gateway request of the agent goes out under, as its owner's runs do (docs/own-llm.md,
// 「The keys」 and 「Personal members」): an agent of no account goes out under the gateway's own key; an owned one
// under its owner's call key, and on their own key's member where the model is a member that is not theirs
// already. Answers the name, the key and whether it is the owner's.
pub(crate) async fn sent_under(
  ground: &Ground,
  agent: &RoleAgent,
  entry: &Entry,
  taken: &road::Road,
) -> Result<(String, String, bool), String> {
  let machine = ground.machine();
  let (name, at) = match agent.owner_account {
    None => (taken.model.clone(), Registered::key_file(&machine)),
    Some(account) => {
      let owned = crate::supply::owner_of(ground, &taken.provider, &taken.model)
        .await
        .map_err(|why| why.detail)?
        == Some(account);
      let member = (!owned && taken.provider != crate::control::registry::PROVIDER)
        .then(|| Chosen {
          account: Some(account),
          source: Source::Personal,
          key: entry.account.as_deref().and_then(crate::credentials::key_id),
          ..Chosen::deployment(String::new(), &taken.provider, &taken.model)
        })
        .and_then(|chosen| crate::supply::personal_member(Some(&chosen), &machine, &taken.model));
      let at = crate::call_keys::ensure(&ground.db, &ground.roots.data, account)
        .await
        .map_err(|why| why.detail)?;

      (member.unwrap_or_else(|| taken.model.clone()), at)
    }
  };
  let key = std::fs::read_to_string(&at).map_err(|why| format!("{}: {why}", at.display()))?;

  Ok((name, key, agent.owner_account.is_some()))
}

// The caller's request as it stands but for the model's name and, where the road sets it, thinking.
fn gateway_body(request: &Value, model: &str, thinking: Option<&str>) -> Value {
  let mut body = request.clone();

  body["model"] = model.into();

  if let Some(thinking) = thinking {
    body["chat_template_kwargs"]["enable_thinking"] = (thinking == "on").into();
  }

  body
}

async fn on_gateway(
  ground: &Arc<Ground>,
  agent: &RoleAgent,
  (entry, taken): (&Entry, &road::Road),
  request: &Value,
  marks: Marks,
) -> Result<Answer, Failed> {
  let (name, key, personal) = sent_under(ground, agent, entry, taken)
    .await
    .map_err(|why| Failed::Ask(no_answer(why)))?;
  let body = gateway_body(request, &name, entry.thinking.as_deref());
  let kept = Kept {
    record: Record::open(ground, Work::Answer.role(), taken).await,
    provider: taken.provider.clone(),
    agent: agent.name.clone(),
    asked: request["messages"].to_string().chars().count(),
  };
  let answered = match translate::asking(ground, &key, marks.sent(), &body).await {
    Ok(answered) => answered,
    Err(why) => return Err(kept.failed(ground, Failed::silent(why)).await),
  };
  let status = answered.status();
  let line = [WAITED_HEADER, BESIDE_HEADER]
    .into_iter()
    .filter_map(|name| Some((name, answered.headers().get(name)?.clone())))
    .collect();

  if !status.is_success() {
    let said: Value = answered.json().await.unwrap_or_default();
    let error = &said["error"];
    // Written as the one failure reading takes a status (`BlockKind::of_words`).
    let why = format!("API Error: {} {error}", status.as_u16());
    // Whether the gateway refused the key for the name, which says nothing of the road.
    let unreached = matches!(error["code"].as_str(), Some("not-your-member" | "no-supply"));
    let failed = refused_as(why, status.is_server_error(), personal || unreached);

    return Err(kept.failed(ground, failed).await);
  }

  let streams = answered
    .headers()
    .get(reqwest::header::CONTENT_TYPE)
    .and_then(|kind| kind.to_str().ok())
    .is_some_and(|kind| kind.starts_with("text/event-stream"));

  if streams {
    return streamed(ground, kept, answered, personal).await.map(|reply| Answer { reply, line });
  }

  match answered.json::<Value>().await {
    Ok(answer) if says_something(&answer, "message") => {
      let back = answer["choices"].to_string().chars().count();

      kept.close(ground, back, Ok(translate::spent_of(&answer))).await;

      Ok(Answer {
        reply: Reply::Whole(answer),
        line,
      })
    }
    Ok(_) => Err(kept.failed(ground, Failed::silent("the gateway answered nothing")).await),
    Err(why) => Err(kept.failed(ground, Failed::silent(format!("the gateway's answer: {why}"))).await),
  }
}

// What a road's refusal in these words means for the question: a limit or a refused login and a server's
// failure leave it to the next road, anything else ends it.
fn refused_as(why: String, server_failed: bool, personal: bool) -> Failed {
  if BlockKind::of_words(&why).is_some_and(BlockKind::is_credential) {
    Failed::Road {
      why,
      barred: true,
      personal,
    }
  } else if server_failed {
    Failed::silent(why)
  } else {
    Failed::Ask(no_answer(why))
  }
}

// Whether a completion holds anything a caller reads: `part` is where a choice keeps it, `message` whole and
// `delta` in a stream.
fn says_something(answer: &Value, part: &str) -> bool {
  answer["choices"].as_array().is_some_and(|choices| {
    choices.iter().any(|choice| {
      ["content", "reasoning_content", "reasoning", "refusal", "tool_calls", "function_call"]
        .iter()
        .any(|field| match &choice[part][field] {
          Value::Null => false,
          Value::String(words) => !words.is_empty(),
          Value::Array(items) => !items.is_empty(),
          _ => true,
        })
    })
  })
}

// The record of one road's request, open until its answer ends.
struct Kept {
  record: Record,
  provider: String,
  agent: String,
  asked: usize,
}

impl Kept {
  async fn close(self, ground: &Ground, back: usize, outcome: Result<Option<run_ledger::Spent>, &str>) {
    let note =
      format!("{} · {} · {} characters in, {back} back", Work::Answer.word(), self.agent, self.asked);

    self.record.close(ground, &self.provider, note, outcome).await;
  }

  // The record closed on the failure the road ends in.
  async fn failed(self, ground: &Ground, failed: Failed) -> Failed {
    let why = match &failed {
      Failed::Ask(refused) => refused.detail.clone(),
      Failed::Road { why, .. } => why.clone(),
    };

    self.close(ground, 0, Err(&why)).await;

    failed
  }
}

type Events = BoxStream<'static, Result<Sse, sse_stream::Error>>;

// The gateway's stream held until its first piece of an answer, then carried on as it comes. One that fails or
// ends before that piece leaves the question to the next road; after it no other road is asked.
async fn streamed(
  ground: &Arc<Ground>,
  kept: Kept,
  answered: reqwest::Response,
  personal: bool,
) -> Result<Reply, Failed> {
  let mut events: Events = SseStream::from_bytes_stream(answered.bytes_stream()).boxed();
  let mut held = Vec::new();

  loop {
    let data = match events.next().await {
      Some(Ok(event)) => event.data,
      Some(Err(why)) => {
        let failed = Failed::silent(format!("the gateway's stream: {why}"));

        return Err(kept.failed(ground, failed).await);
      }
      None => None,
    };
    let Some(data) = data.filter(|data| data != "[DONE]") else {
      let failed = Failed::silent("the gateway's stream ended with no answer");

      return Err(kept.failed(ground, failed).await);
    };
    let piece: Value = serde_json::from_str(&data).unwrap_or_default();

    if piece["error"].is_object() {
      let why = format!("API Error: {}", piece["error"]);
      let failed = match refused_as(why, true, personal) {
        Failed::Ask(refused) => Failed::silent(refused.detail),
        failed => failed,
      };

      return Err(kept.failed(ground, failed).await);
    }

    held.push(data);

    if says_something(&piece, "delta") {
      break;
    }
  }

  let (told, pieces) = mpsc::channel::<Result<Event, std::io::Error>>(16);

  tokio::spawn(relay(ground.clone(), kept, held, events, told));

  Ok(Reply::Streamed(received(pieces).boxed()))
}

fn received<T: Send + 'static>(pieces: mpsc::Receiver<T>) -> impl Stream<Item = T> + Send {
  futures_util::stream::unfold(pieces, |mut pieces| async { pieces.recv().await.map(|one| (one, pieces)) })
}

// The stream's pieces carried to the caller, and its record closed as it ends, fails or is let go by the caller.
async fn relay(
  ground: Arc<Ground>,
  kept: Kept,
  held: Vec<String>,
  mut events: Events,
  told: mpsc::Sender<Result<Event, std::io::Error>>,
) {
  let mut back = 0;
  let mut spent = None;
  let mut held = held.into_iter();
  let outcome = loop {
    let data = match held.next() {
      Some(data) => data,
      None => {
        let next = tokio::select! {
          () = told.closed() => break Err("the caller left before the answer ended".to_owned()),
          next = events.next() => next,
        };

        match next {
          Some(Ok(event)) => match event.data {
            Some(data) => data,
            None => continue,
          },
          Some(Err(why)) => {
            let why = format!("the gateway's stream: {why}");
            let _ = told.send(Err(std::io::Error::other(why.clone()))).await;

            break Err(why);
          }
          None => break Ok(()),
        }
      }
    };
    let piece: Value = serde_json::from_str(&data).unwrap_or_default();

    back += piece["choices"][0]["delta"]["content"]
      .as_str()
      .map_or(0, |words| words.chars().count());
    spent = translate::spent_of(&piece).or(spent);

    if told.send(Ok(Event::default().data(&data))).await.is_err() {
      break Err("the caller left before the answer ended".to_owned());
    }
    if piece["error"].is_object() {
      break Err(piece["error"].to_string());
    }
    if data == "[DONE]" {
      break Ok(());
    }
  };

  kept
    .close(&ground, back, outcome.as_ref().map(|()| spent).map_err(String::as_str))
    .await;
}

/// A question as a run apart is asked it: the system prompt, the input, the pictures the input names by their
/// files, and whether the answer is owed as JSON.
#[derive(Debug, PartialEq, Eq)]
pub struct Said {
  pub system: String,
  pub input: String,
  pub pictures: Vec<Picture>,
  pub json: bool,
}

/// The question of a chat completion a run apart may be asked, or none where a message holds anything but words
/// and pictures carried in the request itself. A schema the request asks for is said at the end of the system
/// prompt.
pub fn said(request: &Value) -> Option<Said> {
  let mut system = Vec::new();
  let mut input = Vec::new();
  let mut pictures: Vec<Picture> = Vec::new();

  for message in request["messages"].as_array()? {
    let words = match &message["content"] {
      Value::String(words) => words.clone(),
      Value::Array(parts) => {
        let mut words = Vec::new();

        for part in parts {
          match part["type"].as_str() {
            Some("text") => words.push(part["text"].as_str()?.to_owned()),
            Some("image_url") => {
              let taken = picture(part["image_url"]["url"].as_str()?, pictures.len() + 1)?;

              words.push(format!("[{}]", taken.name));
              pictures.push(taken);
            }
            _ => return None,
          }
        }

        words.join("\n")
      }
      _ => return None,
    };

    match message["role"].as_str() {
      Some("system" | "developer") => system.push(words),
      _ => input.push(words),
    }
  }

  let format = &request["response_format"];
  let owed = match format["type"].as_str() {
    Some("json_schema") => Some(format!(
      "Answer with this JSON alone, matching the schema:\n{}",
      format["json_schema"]["schema"]
    )),
    Some("json_object") => Some("Answer with one JSON object alone.".to_owned()),
    _ => None,
  };
  let json = owed.is_some();

  system.extend(owed);

  Some(Said {
    system: system.join("\n\n"),
    input: input.join("\n\n"),
    pictures,
    json,
  })
}

// The words without the code fence a model may set its JSON in.
pub(crate) fn unfenced(words: &str) -> &str {
  words
    .strip_prefix("```")
    .and_then(|rest| rest.strip_suffix("```"))
    .map_or(words, |inner| inner.strip_prefix("json").unwrap_or(inner).trim())
}

async fn on_claude(
  ground: &Ground,
  agent: &RoleAgent,
  (entry, model): (&Entry, &str),
  accounts: &[String],
  request: &Value,
) -> Result<Answer, Failed> {
  let said = said(request).ok_or_else(|| {
    Failed::Ask(refusal(
      StatusCode::BAD_REQUEST,
      "text-only",
      format!("the agent {} answers words and pictures sent as data alone on Claude Code", agent.name),
    ))
  })?;
  let trees = crate::lines::Trees::of(ground);
  let folder = (!said.pictures.is_empty())
    .then(|| Folder::lay(&translate::apart_folder(&trees), &said.pictures))
    .transpose()
    .map_err(|why| Failed::Ask(no_answer(format!("the pictures could not be laid down: {why}"))))?;
  let input = match &folder {
    Some(folder) => {
      let files: Vec<String> = said
        .pictures
        .iter()
        .map(|picture| folder.path().join(&picture.name).display().to_string())
        .collect();

      format!(
        "{}\n\nRead each of these pictures with the Read tool before you answer, in this order:\n{}",
        said.input,
        files.join("\n")
      )
    }
    None => said.input.clone(),
  };
  let words = translate::apart_on_claude(
    ground,
    &trees,
    Work::Answer,
    (model, Some(entry)),
    (agent.carrying(), accounts),
    // Every question has a system prompt of its own, so none shares another's file.
    (&said.system, true),
    (&input, folder.as_ref().map(Folder::path)),
  )
  .await
  .map_err(|failure| match failure {
    Failure::Refused { message } => Failed::Ask(no_answer(message)),
    failure => Failed::Road {
      barred: matches!(failure.account_failure(), Some(AccountFailure::Limit | AccountFailure::Login)),
      why: failure.message(),
      personal: true,
    },
  })?;
  let content = if said.json {
    let inner = unfenced(&words);

    serde_json::from_str::<Value>(inner)
      .map_err(|why| Failed::Ask(no_answer(format!("the answer is no JSON: {why}"))))?;
    inner
  } else {
    &words
  };

  let created = crate::now_ms() / 1000;

  if request["stream"] == true {
    // A run apart answers once it is done, so its answer goes as one piece.
    let piece = json!({
      "object": "chat.completion.chunk",
      "created": created,
      "model": model,
      "choices": [{
        "index": 0,
        "delta": { "role": "assistant", "content": content },
        "finish_reason": "stop",
      }],
    });
    let events = [piece.to_string(), "[DONE]".to_owned()].map(|data| Ok(Event::default().data(data)));

    return Ok(Answer {
      reply: Reply::Streamed(futures_util::stream::iter(events).boxed()),
      line: Vec::new(),
    });
  }

  Ok(Reply::whole(json!({
    "object": "chat.completion",
    "created": created,
    "model": model,
    "choices": [{
      "index": 0,
      "message": { "role": "assistant", "content": content },
      "finish_reason": "stop",
    }],
  })))
}
