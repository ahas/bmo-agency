//! An agent answering one question (docs/own-llm.md, 「An agent answers as a model」): an OpenAI chat completion
//! asked of the model `agent:<name>`, answered on the agent's own roads, the one in use first — the request
//! through the model gateway on a gateway road, a run apart with no tool on Claude Code. The agent lends its
//! roads and its owner's supply alone: no prompt, no tool and no seat.

use axum::http::StatusCode;
use harness_providers::registered::Registered;
use serde_json::{Value, json};

use crate::Refusal;
use crate::job_run::claude::failure::AccountFailure;
use crate::order::{Entry, Order};
use crate::places::Ground;
use crate::queue::settings;
use crate::reviewer_seat;
use crate::road::{self, Ask, BlockKind, Closed};
use crate::role_agents::RoleAgent;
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

/// Why one road gave no answer: a refusal that ends the ask, or the road's own failure in its words, `personal`
/// where its limit or access is this ask's alone and no other run's: it went out on the owner's supply, or its
/// key does not reach the name. `barred` says it was a limit or access refused, which the next road may pass.
enum Failed {
  Ask(Refusal),
  Road {
    why: String,
    barred: bool,
    personal: bool,
  },
}

/// The chat completion the agent `request` names answers, asked as background work where `background` says.
pub async fn answer(ground: &Ground, request: &Value, background: bool) -> Result<Value, Refusal> {
  let name = request["model"]
    .as_str()
    .and_then(|model| model.strip_prefix(PREFIX))
    .filter(|name| !name.is_empty())
    .ok_or_else(|| refusal(StatusCode::BAD_REQUEST, "bad-request", "the model names no agent"))?;
  let agent = agent_named(ground, name).await?;
  let order = Order {
    entries: agent.walk(),
    forced: None,
  };

  if order.entries.is_empty() {
    return Err(refusal(
      StatusCode::CONFLICT,
      "no-road",
      format!("the agent {name} holds no road of its own"),
    ));
  }

  let mut left: Vec<Closed> = Vec::new();

  // Each road is left at most once, so the list is walked once.
  for _ in 0..order.entries.len() {
    // The role's kept road is not told of this walk: it is one agent's, and no run of the role.
    let resolution = road::resolve(
      ground,
      &Ask {
        left: &left,
        ..Ask::of(road::Row::Role(&agent.role), LINE, &order).carrying(agent.carrying())
      },
    )
    .await
    .map_err(road_closed)?;
    let Some((taken, entry)) = resolution.going() else {
      return Err(road_closed(resolution.sentence()));
    };
    let answered = if taken.provider == crate::lines::runner::PROVIDER {
      on_claude(ground, &agent, (entry, &taken.model), &resolution.walked_accounts(), request).await
    } else if translate::on_the_gateway(&taken.provider) {
      on_gateway(ground, &agent, (entry, taken), request, background).await
    } else {
      Err(Failed::Ask(no_answer(format!("{} carries no answer", taken.provider))))
    };
    let (why, barred, personal) = match answered {
      Ok(answer) => return Ok(answer),
      Err(Failed::Ask(refused)) => return Err(refused),
      Err(Failed::Road {
        why,
        barred,
        personal,
      }) => (why, barred, personal),
    };

    if !barred {
      return Err(no_answer(why));
    }

    if !personal {
      road::leave(ground, taken, &why).await;
    }

    left.push(Closed {
      account: entry.account.clone(),
      model: Some(entry.model.clone()),
      ..Closed::plain(&entry.provider, why)
    });
  }

  let why = left.pop().map(|closed| closed.reason).unwrap_or_default();

  Err(road_closed(why))
}

// The agent a name reads as: the role agent of that name, else the first switched-on seat of the platform's — no
// one's or an administrator's — that the role of that name opens to a run naming none. A declaration takes no run.
async fn agent_named(ground: &Ground, name: &str) -> Result<RoleAgent, Refusal> {
  let failed = |why: store::Fault| no_answer(why.detail);
  let unknown = || refusal(StatusCode::NOT_FOUND, "unknown-agent", format!("no agent is named {name}"));
  let off = || refusal(StatusCode::CONFLICT, "agent-off", format!("the agent {name} is switched off"));

  if let Some(agent) = crate::role_agents::named(&ground.db, name).await.map_err(failed)? {
    return match (agent.declared, agent.enabled) {
      (true, _) => Err(unknown()),
      (false, false) => Err(off()),
      (false, true) => Ok(agent),
    };
  }

  let role = crate::agent_roles::named(&ground.db, name).await.map_err(failed)?.ok_or_else(unknown)?;
  let given = settings::get(&ground.db, reviewer_seat::GIVEN)
    .await
    .map_err(|why| no_answer(why.detail))?;
  let own: Vec<RoleAgent> = role
    .agents
    .into_iter()
    .filter(|agent| !agent.declared && agent.owner_unit.is_none())
    .filter(|agent| agent.owner_account.is_none() || given.as_deref() == Some(agent.name.as_str()))
    .collect();

  if own.is_empty() {
    return Err(unknown());
  }

  own
    .into_iter()
    .find(|agent| agent.enabled && agent.open_to_unnamed(crate::queue::GLOBAL_PLACE))
    .ok_or_else(off)
}

// The name and the key a gateway request of the agent goes out under, as its owner's runs do (docs/own-llm.md,
// 「The keys」 and 「Personal members」): an agent of no account goes out under the gateway's own key; an owned one
// under its owner's call key, and on their own key's member where the model is a member that is not theirs
// already. Answers the name, the key and whether it is the owner's.
async fn sent_under(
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
  ground: &Ground,
  agent: &RoleAgent,
  (entry, taken): (&Entry, &road::Road),
  request: &Value,
  background: bool,
) -> Result<Value, Failed> {
  let (name, key, personal) = sent_under(ground, agent, entry, taken)
    .await
    .map_err(|why| Failed::Ask(no_answer(why)))?;
  let body = gateway_body(request, &name, entry.thinking.as_deref());
  let record = Record::open(ground, Work::Answer.role(), taken).await;
  // Whether the gateway refused the key for the name, which says nothing of the road.
  let mut unreached = false;
  let answered = match translate::completion(ground, &key, background, &body).await {
    Ok((status, answer)) if status.is_success() => Ok(answer),
    // Written as the one failure reading takes a status (`BlockKind::of_words`).
    Ok((status, answer)) => {
      unreached = matches!(answer["error"]["code"].as_str(), Some("not-your-member" | "no-supply"));
      Err(format!("API Error: {} {}", status.as_u16(), answer["error"]))
    }
    Err(why) => Err(why),
  };
  let note = note(
    agent,
    request["messages"].to_string().chars().count(),
    answered.as_ref().map_or(0, |answer| answer["choices"].to_string().chars().count()),
  );
  let outcome = answered.as_ref().map(translate::spent_of).map_err(String::as_str);

  record.close(ground, &taken.provider, note, outcome).await;

  answered.map_err(|why| Failed::Road {
    barred: BlockKind::of_words(&why).is_some_and(BlockKind::is_credential),
    why,
    personal: personal || unreached,
  })
}

fn note(agent: &RoleAgent, asked: usize, back: usize) -> String {
  format!("{} · {} · {asked} characters in, {back} back", Work::Answer.word(), agent.name)
}

/// A question as a run apart is asked it: the system prompt and the input, and whether the answer is owed as
/// JSON.
#[derive(Debug, PartialEq, Eq)]
pub struct Said {
  pub system: String,
  pub input: String,
  pub json: bool,
}

/// The question of a chat completion in words alone, or none where a message holds anything else: a run apart
/// reads no picture. A schema the request asks for is said at the end of the system prompt.
pub fn said(request: &Value) -> Option<Said> {
  let mut system = Vec::new();
  let mut input = Vec::new();

  for message in request["messages"].as_array()? {
    let words = match &message["content"] {
      Value::String(words) => words.clone(),
      Value::Array(parts) => parts
        .iter()
        .map(|part| part["text"].as_str().filter(|_| part["type"] == "text"))
        .collect::<Option<Vec<_>>>()?
        .join("\n"),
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
    json,
  })
}

// The words without the code fence a model may set its JSON in.
fn unfenced(words: &str) -> &str {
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
) -> Result<Value, Failed> {
  let said = said(request).ok_or_else(|| {
    Failed::Ask(refusal(
      StatusCode::BAD_REQUEST,
      "text-only",
      format!("the agent {} answers words alone on Claude Code", agent.name),
    ))
  })?;
  let trees = crate::lines::Trees::of(ground);
  let words = translate::apart_on_claude(
    ground,
    &trees,
    Work::Answer,
    (model, Some(entry)),
    (agent.carrying(), accounts),
    // Every question has a system prompt of its own, so none shares another's file.
    (&said.system, true),
    &said.input,
  )
  .await
  .map_err(|failure| Failed::Road {
    barred: matches!(failure.account_failure(), Some(AccountFailure::Limit | AccountFailure::Login)),
    why: failure.message(),
    personal: true,
  })?;
  let content = if said.json {
    let inner = unfenced(&words);

    serde_json::from_str::<Value>(inner)
      .map_err(|why| Failed::Ask(no_answer(format!("the answer is no JSON: {why}"))))?;
    inner
  } else {
    &words
  };

  Ok(json!({
    "object": "chat.completion",
    "created": crate::now_ms() / 1000,
    "model": model,
    "choices": [{
      "index": 0,
      "message": { "role": "assistant", "content": content },
      "finish_reason": "stop",
    }],
  }))
}
