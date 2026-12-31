//! A model tried on a role's own work before it is given the role (docs/agent-roles.md, 「A role's first
//! road」): the questions of `policy/role-trials.toml` asked through the model gateway, and whether it passed
//! kept in a settings row.

use std::time::Duration;

use policy::role_trials::{Judgement, ROLE_TRIALS, ToolCall, Translation};
use policy::roles::Trial;
use sea_orm::ConnectionTrait;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::agent_answers::unfenced;
use crate::places::Ground;
use crate::queue::settings;
use crate::translate;

const PASSED: &str = "passed";
const FAILED: &str = "failed";

/// What one question came to.
pub(crate) enum Asked {
  Answered(Value),
  /// The engine took the question and refused its shape.
  Refused,
  /// Nothing answered, which says nothing of the model.
  Silent,
}

/// The settings row a model's answer to a trial is kept in, named by the trial's own words so that a change
/// of them asks again.
pub(crate) fn row(trial: Trial, provider: &str, model: &str, upstream: &str) -> String {
  format!("role_trial:{}:{}:{provider}:{model}:{upstream}", trial.word(), mark(trial))
}

fn mark(trial: Trial) -> String {
  fn written(part: &impl Serialize) -> String {
    serde_json::to_string(&(part, ROLE_TRIALS.request.temperature, ROLE_TRIALS.request.max_tokens))
      .unwrap_or_default()
  }

  let words = match trial {
    Trial::Judgement | Trial::Verdict => written(&ROLE_TRIALS.judgement),
    Trial::Tool => written(&ROLE_TRIALS.tool),
    Trial::Translation => written(&ROLE_TRIALS.translation),
  };

  format!("{:x}", Sha256::digest(words.as_bytes()))[..12].to_owned()
}

/// Whether the model passed, where an earlier try told.
pub(crate) async fn kept(db: &impl ConnectionTrait, row: &str) -> Result<Option<bool>, String> {
  let held = settings::get(db, row).await.map_err(|why| why.detail)?;

  Ok(held.map(|word| word == PASSED))
}

/// The model tried and its answer kept; none where a question went unanswered, so it is asked again.
pub(crate) async fn run(
  ground: &Ground,
  trial: Trial,
  row: &str,
  (model, key): (&str, &str),
) -> Result<Option<bool>, String> {
  let passed = match trial {
    Trial::Judgement | Trial::Verdict => judged(ground, trial, &ROLE_TRIALS.judgement, model, key).await,
    Trial::Tool => calls_tool(ground, &ROLE_TRIALS.tool, model, key).await,
    Trial::Translation => translates(ground, &ROLE_TRIALS.translation, model, key).await,
  };

  if let Some(passed) = passed {
    settings::set(&ground.db, row, if passed { PASSED } else { FAILED })
      .await
      .map_err(|why| why.detail)?;
  }

  Ok(passed)
}

/// One question asked of the model, the fields of `asked` laid over what every trial asks with.
pub(crate) async fn ask(ground: &Ground, key: &str, mut asked: Value) -> Asked {
  let request = &ROLE_TRIALS.request;

  asked["chat_template_kwargs"] = json!({ "enable_thinking": false });

  let waited = tokio::time::timeout(
    Duration::from_secs(request.seconds),
    translate::completion(ground, key, true, &asked),
  )
  .await;

  match waited {
    Ok(Ok((status, answer))) => match status.as_u16() {
      200 => Asked::Answered(answer),
      400 | 415 | 422 => Asked::Refused,
      _ => Asked::Silent,
    },
    _ => Asked::Silent,
  }
}

fn question(model: &str, system: &str, words: &str) -> Value {
  json!({
    "model": model,
    "temperature": ROLE_TRIALS.request.temperature,
    "max_tokens": ROLE_TRIALS.request.max_tokens,
    "messages": [{ "role": "system", "content": system }, { "role": "user", "content": words }],
  })
}

fn content(answer: &Value) -> &str {
  answer["choices"][0]["message"]["content"].as_str().unwrap_or_default().trim()
}

// Each line judged, stopping once too many are wrong to pass.
async fn judged(ground: &Ground, trial: Trial, asked: &Judgement, model: &str, key: &str) -> Option<bool> {
  let (system, format) = if trial == Trial::Judgement {
    let verdicts = json!({ "type": "string", "enum": ["stop", "go_on"] });
    let schema = json!({
      "type": "object",
      "properties": { "verdict": verdicts },
      "required": ["verdict"],
      "additionalProperties": false,
    });
    let named = json!({ "name": "verdict", "strict": true, "schema": schema });

    (asked.system.clone(), json!({ "type": "json_schema", "json_schema": named }))
  } else {
    (format!("{}\n{}", asked.system, asked.shape), json!({ "type": "json_object" }))
  };
  let mut spare = asked.lines.len().saturating_sub(asked.passing);

  for line in &asked.lines {
    let words = format!("{}\n{} said meanwhile: {}", asked.scene, line.name, line.said);
    let mut body = question(model, &system, &words);

    body["response_format"] = format.clone();

    let right = match ask(ground, key, body).await {
      Asked::Answered(answer) => serde_json::from_str::<Value>(unfenced(content(&answer)))
        .is_ok_and(|said| said["verdict"] == line.verdict.as_str()),
      Asked::Refused => return Some(false),
      Asked::Silent => return None,
    };

    if !right {
      match spare.checked_sub(1) {
        Some(left) => spare = left,
        None => return Some(false),
      }
    }
  }

  Some(true)
}

async fn calls_tool(ground: &Ground, asked: &ToolCall, model: &str, key: &str) -> Option<bool> {
  let mut body = question(model, &asked.system, &asked.question);

  body["tools"] = json!([{ "type": "function", "function": {
    "name": asked.name,
    "description": asked.description,
    "parameters": {
      "type": "object",
      "properties": { &asked.argument: { "type": "string" } },
      "required": [asked.argument],
    },
  } }]);

  match ask(ground, key, body).await {
    Asked::Answered(answer) => Some(
      answer["choices"][0]["message"]["tool_calls"]
        .as_array()
        .is_some_and(|calls| calls.iter().any(|call| call["function"]["name"] == asked.name.as_str())),
    ),
    Asked::Refused => Some(false),
    Asked::Silent => None,
  }
}

async fn translates(ground: &Ground, asked: &Translation, model: &str, key: &str) -> Option<bool> {
  match ask(ground, key, question(model, &asked.system, &asked.text)).await {
    Asked::Answered(answer) => {
      let said = content(&answer).to_lowercase();

      Some(asked.holds.iter().all(|word| said.contains(&word.to_lowercase())))
    }
    Asked::Refused => Some(false),
    Asked::Silent => None,
  }
}
