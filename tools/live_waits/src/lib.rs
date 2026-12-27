//! `live_waits`: a supervisor changes the two waits of its own live talk (docs/tools.md, 「The live talk
//! waits」). The supervisor is the agent the calling send belongs to, so a call reaches no other's settings.

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tool_call::{Agency, Answer, Control, Handed, Refusal, Run, Session};

/// The tool's namespace and entry.
pub const NAMESPACE: &str = "bmo";
pub const NAME: &str = "live_waits";
pub const TITLE: &str = "Change your live talk's waits";
pub const DESCRIPTION: &str = "Change how long your own live talk waits in silence before it takes a finished or an unfinished line as said.";
pub const CAPABILITIES: &[&str] = &["room.tools"];

pub fn entry() -> String {
  format!("{NAMESPACE}/{NAME}")
}

// A wait left out is not sent: a null would set it back to its default.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LiveWaitsInput {
  #[serde(default, rename(serialize = "liveSilenceMs"), skip_serializing_if = "Option::is_none")]
  pub silence_ms: Option<i64>,
  #[serde(default, rename(serialize = "livePatienceMs"), skip_serializing_if = "Option::is_none")]
  pub patience_ms: Option<i64>,
}

// One wait as the settings read answers it: the stored one, else the default.
fn standing(view: &Value, field: &str) -> Value {
  match &view["settings"][field] {
    Value::Null => view["liveWaits"][field]["default"].clone(),
    stored => stored.clone(),
  }
}

/// One call against the server `control` names.
pub async fn change_with(control: &Control, session: &Session, input: LiveWaitsInput) -> Answer {
  let Some(agent) = Run::of(session).agent else {
    return Answer::failure("these are a supervisor's own waits, and this call stands in no agent's send");
  };

  if input.silence_ms.is_none() && input.patience_ms.is_none() {
    return Answer::failure("name silenceMs, patienceMs or both");
  }

  let agency = match Agency::new(control) {
    Ok(agency) => agency,
    Err(why) => return Answer::failure(format!("agency's server cannot be named: {why}")),
  };
  let request = agency.request(Method::PATCH, &["supervisors", &agent, "settings"]).json(&input);

  match agency.answered(request).await {
    Ok(view) => Answer::text(
      json!({
        "silenceMs": standing(&view, "liveSilenceMs"),
        "patienceMs": standing(&view, "livePatienceMs"),
      })
      .to_string(),
    ),
    Err(Refusal::Answered { error, .. }) => Answer::failure(error),
    Err(Refusal::Unreachable(why)) => Answer::failure(format!("agency could not be asked: {why}")),
  }
}

async fn change(session: &Session, arguments: Value) -> Result<Answer, String> {
  let input = serde_json::from_value(arguments).map_err(|why| format!("the call does not read: {why}"))?;

  Ok(change_with(&Control::of(session)?, session, input).await)
}

/// The tool's entry point: one call, answered.
pub async fn answer(handed: Handed) -> Result<Value, String> {
  tool_call::answer_entry(handed, &entry(), change).await
}
