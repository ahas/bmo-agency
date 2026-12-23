//! What the backend announces: a seated run, a changed session or system prompt, a road walked.

use super::*;

/// An open role session that stands on a seat of its role and holds no slot (docs/role-agents.md, 「When an agent
/// is busy」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatedRun {
  pub session: SessionId,
  pub role: String,
  pub seat: String,
  pub provider: String,
  pub model: String,
  pub line: Option<String>,
  pub path: String,
  /// The run going in it, none between runs.
  pub run: Option<String>,
}

/// A session changed: a send began, the run's wait began, changed or cleared, or the run ended
/// (docs/api.md, 「sessions」): the session, the run, when it happened, the wait where one stands, and the
/// end where the run ended.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionChanged {
  pub session: String,
  pub run: String,
  pub at: i64,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub waiting: Option<agent_session::Waiting>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub end: Option<SendEnd>,
}

impl Event for SessionChanged {
  const NAME: &'static str = "session.changed";
}

/// A session's system prompt changed, as the send that sent the changed prompt records it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemPromptChanged {
  pub session: String,
  pub run: String,
}

impl Event for SystemPromptChanged {
  const NAME: &'static str = "system-prompt-changed";
}

/// The road a conversational send walked (docs/run-records.md, 「The roads a send walked」): its stage, the
/// room and the run, the provider and model it went out on, how it ended, how long it held the run, its
/// tokens summed over the models that answered — none where it reported none — and how full the session's
/// window stood after it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoadWalked {
  pub stage: String,
  pub chat_id: i64,
  pub run: String,
  pub provider: String,
  pub model: String,
  pub outcome: &'static str,
  pub ms: i64,
  pub input_tokens: Option<i64>,
  pub output_tokens: Option<i64>,
  pub cache_read_tokens: Option<i64>,
  pub cache_write_tokens: Option<i64>,
  pub context_ratio: Option<f64>,
}

impl Event for RoadWalked {
  const NAME: &'static str = "road-walked";
}

impl RoadWalked {
  /// The road a send that came to no answer walked from `started`.
  pub fn unanswered(chat_id: i64, run: &str, provider: &str, model: &str, started: Instant) -> Self {
    Self::of(chat_id, run, provider, model, false, started, &[], None)
  }

  /// The road a send walked from `started`, its tokens added over what each model reported.
  #[allow(clippy::too_many_arguments)]
  pub fn of(
    chat_id: i64,
    run: &str,
    provider: &str,
    model: &str,
    answered: bool,
    started: Instant,
    spend: &[ModelSpend],
    context_ratio: Option<f64>,
  ) -> Self {
    let sum = |pick: fn(&ModelSpend) -> Option<i64>| spend.iter().map(pick).fold(None, run_ledger::added);

    Self {
      stage: "chat".to_owned(),
      chat_id,
      run: run.to_owned(),
      provider: provider.to_owned(),
      model: model.to_owned(),
      outcome: if answered { "answered" } else { "error" },
      ms: i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX),
      input_tokens: sum(|one| one.input_tokens),
      output_tokens: sum(|one| one.output_tokens),
      cache_read_tokens: sum(|one| one.cache_read_tokens),
      cache_write_tokens: sum(|one| one.cache_write_tokens),
      context_ratio,
    }
  }
}
