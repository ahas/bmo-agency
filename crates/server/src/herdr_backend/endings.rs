//! How a send ended: what it spent, why it failed and what a carried run closes.

use super::*;

// What a send on a session came to, before it is published: a failure carries why, and the engine's error
// where its engine ended the send with one.
pub(super) enum Came {
  /// The answer, with what the send spent where its road reported it, the context it left where it read,
  /// each send's answer it was built from where its road read them, and whether the program compacted the
  /// session while it went.
  Answered(String, Option<run_ledger::Spent>, Option<Context>, Vec<SpannedAnswer>, bool),
  Stopped,
  Failed(String, Option<EngineError>),
  /// Nothing answers on the send's road now; `sent` where its words went out first.
  Closed {
    closing: crate::road::Closing,
    sent: bool,
    reason: String,
  },
  /// A job's send, whose end is read whole where it is carried.
  Ended(Box<SendEnd>),
  /// A send put back to its caller before anything went in: the session it names was opened under another
  /// command than the send's.
  Back,
}

impl Came {
  // A run's answer as a send on a session came to it.
  pub(super) fn answered(reply: &Reply) -> Self {
    Self::Answered(
      reply.text.clone(),
      spent_of(&reply.spend),
      left(reply),
      reply.answers.clone(),
      reply.compacted,
    )
  }

  // A send whose run found no supply source left.
  pub(super) fn supply_closed(closed: &crate::supply::Closed, sent: bool) -> Self {
    Self::Closed {
      closing: crate::road::Closing::of_supply(closed),
      sent,
      reason: closed.sentence.clone(),
    }
  }

  // Why a send that came to no answer says it did not.
  pub(super) fn words(self) -> String {
    match self {
      Self::Failed(why, _) | Self::Closed { reason: why, .. } => why,
      _ => String::new(),
    }
  }

  // The send's end under the run it went out as. A send whose program compacted its session says so, so its
  // caller lets go of what it recorded the session as holding (docs/sessions.md, 「Session compaction」).
  pub(super) fn end(self, run: &str) -> SendEnd {
    match self {
      Self::Answered(text, _, _, answers, compacted) => SendEnd {
        compacted,
        ..SendEnd::answered_of(run, text, answers)
      },
      Self::Stopped => SendEnd::of(run, Outcome::Stopped),
      Self::Failed(why, engine) => SendEnd::failed(run, why, engine),
      Self::Closed {
        closing,
        sent,
        reason,
      } => SendEnd {
        failure: Some(agent_session::Failure::Closed {
          why: closing.why.to_owned(),
          until: closing.until,
          sent,
          reason: reason.clone(),
        }),
        ..SendEnd::failed(run, reason, None)
      },
      Self::Ended(end) => *end,
      Self::Back => SendEnd::of(run, Outcome::Reprepared),
    }
  }

  // What the send spent, read off the answer where it carried it and off a job's end where that did.
  pub(super) fn spent(&self) -> Option<run_ledger::Spent> {
    match self {
      Self::Answered(_, spent, _, _, _) => *spent,
      Self::Ended(end) => send_spent(end),
      _ => None,
    }
  }

  // The context the send left, where its answer read it.
  pub(super) fn context(&self) -> Option<Context> {
    match self {
      Self::Answered(_, _, context, _, _) => *context,
      Self::Ended(end) => end
        .reply
        .as_ref()
        .and_then(|reply| carried_of(reply.context_tokens, reply.context_ratio)),
      _ => None,
    }
  }
}

// The context a supervisor run's answer left.
fn left(reply: &Reply) -> Option<Context> {
  carried_of(reply.context_tokens, reply.context_ratio)
}

/// What a send's models spent, each figure summed over them and none where none of them reported that kind;
/// none at all where they reported nothing.
pub fn spent_of(spend: &[ModelSpend]) -> Option<run_ledger::Spent> {
  (!spend.is_empty()).then(|| {
    spend.iter().fold(run_ledger::Spent::default(), |sum, one| run_ledger::Spent {
      input_tokens: run_ledger::added(sum.input_tokens, one.input_tokens),
      output_tokens: run_ledger::added(sum.output_tokens, one.output_tokens),
      cache_read_tokens: run_ledger::added(sum.cache_read_tokens, one.cache_read_tokens),
      cache_write_tokens: run_ledger::added(sum.cache_write_tokens, one.cache_write_tokens),
      cost_micros: sum.cost_micros + crate::supply::reservations::micros(one.cost),
    })
  })
}

/// The word a send's end goes by: an answer and a send put back go by their outcome; any other by the
/// ending the door's last send under its send came to, where one went through it and did not answer, else
/// by its outcome.
pub fn ending_of(end: &SendEnd) -> &'static str {
  let outcome = match end.outcome {
    Outcome::Answered => "answered",
    Outcome::Blocked => "blocked",
    Outcome::Stopped => "stopped",
    Outcome::Failed => "failed",
    Outcome::Reprepared => "reprepared",
  };

  match end.outcome {
    Outcome::Answered | Outcome::Reprepared => outcome,
    _ => match crate::door::liveness::door_ending() {
      Some("answered") | None => outcome,
      Some(word) => word,
    },
  }
}

/// Why a run came to no answer, and the engine's error where its engine ended it with one.
pub fn failure_of(no: NoAnswer) -> (String, Option<EngineError>) {
  match no {
    NoAnswer::Errored { error, kind } => (error, Some(EngineError { kind })),
    NoAnswer::Cut(why)
    | NoAnswer::Stopped(why)
    | NoAnswer::Failed(why)
    | NoAnswer::Unsubmitted(why)
    | NoAnswer::Stalled(why) => (why, None),
    NoAnswer::Overtaken => ("the supervisor's reset overtook the send".to_owned(), None),
  }
}

// Whether an agent's name is a gate work key: a gate's conversation carries the caller's whole system prompt.
pub(super) fn gate_work_key(agent: &str) -> bool {
  policy::work_keys::WORK_KEYS
    .profile(agent)
    .is_some_and(|profile| profile.kind == "gate")
}

// The run of a send agency carries, as the ledger opens it: the name its log lines are written under, and the
// room it runs for and its title, each where the send names one.
pub(super) struct CarriedRun {
  pub(super) kind: AgentKind,
  pub(super) unit: String,
  pub(super) room: Option<i64>,
  pub(super) title: Option<String>,
}

impl CarriedRun {
  // Opened in the ledger (docs/run-records.md, 「The run ledger」) with the round its context names and the
  // latest message it answers. A run the ledger would not take is said and never fails the send.
  pub(super) async fn open(
    self,
    ground: &Ground,
    agent: &str,
    context: &SendContext,
    at: i64,
  ) -> Option<i64> {
    let opening = run_ledger::Opening {
      agent: agent.to_owned(),
      kind: self.kind,
      chat_id: self.room,
      work_unit: self.unit.clone(),
      depth: 0,
      cap_ms: None,
      started_at: at,
      started_by: None,
      search_id: None,
      round: context.round.clone(),
      message_id: context.answers.iter().max().copied(),
      title: self.title,
      stage: None,
      carried: true,
    };

    match run_ledger::start(ground, &opening).await {
      Ok(id) => Some(id),
      Err(why) => {
        eprintln!("{}: the send's run could not be written to the ledger: {}", self.unit, why.detail);
        None
      }
    }
  }
}

/// The end of a role session's send that answered in a place of its own: its answer whole, the record its
/// road read with it — the harness session it answered on beside its text — and the road and the effort its
/// command was composed at, so the caller that keeps a session of its own can name that session on its next
/// send and judge it moved by the same words it asks it at (docs/sessions.md, 「A role's session」). The key
/// of the command it went out under stands on the end as it is published.
pub fn apart_ended(
  run: &str,
  taken: &crate::road::Road,
  apart: &agent_session::Apart,
  reply: &Reply,
) -> SendEnd {
  SendEnd {
    reply: Some(Box::new(crate::supervisor_run::run::contract_of(reply))),
    went_out: Some(WentOut {
      provider: taken.provider.clone(),
      model: taken.model.clone(),
      effort: apart.effort.clone().filter(|effort| !effort.is_empty()),
      tier: None,
    }),
    ..SendEnd::answered_of(run, reply.text.clone(), reply.answers.clone())
  }
}

// What a job's send spent, each figure summed over the models that answered it and none where none of them
// reported that kind; none at all where it reported none.
pub fn send_spent(end: &SendEnd) -> Option<run_ledger::Spent> {
  let spend = &end.reply.as_ref()?.spend;

  (!spend.is_empty()).then(|| {
    spend.iter().fold(run_ledger::Spent::default(), |sum, one| run_ledger::Spent {
      input_tokens: run_ledger::added(sum.input_tokens, one.input_tokens),
      output_tokens: run_ledger::added(sum.output_tokens, one.output_tokens),
      cache_read_tokens: run_ledger::added(sum.cache_read_tokens, one.cache_read_tokens),
      cache_write_tokens: run_ledger::added(sum.cache_write_tokens, one.cache_write_tokens),
      cost_micros: sum.cost_micros + crate::supply::reservations::micros(one.cost.unwrap_or_default()),
    })
  })
}

/// The run of a send agency carries closed as its send ended: how it ended, the tokens its context carried —
/// its answer's, else the context the send left — and what it spent.
pub async fn close_session_run(
  ground: &Ground,
  ledger: Option<i64>,
  end: &SendEnd,
  spent: Option<run_ledger::Spent>,
  left: Option<Context>,
) {
  let Some(id) = ledger else {
    return;
  };
  let closing = run_ledger::Closing {
    finished_at: now_ms(),
    outcome: serde_json::to_value(end.outcome)
      .ok()
      .and_then(|outcome| outcome.as_str().map(str::to_owned))
      .unwrap_or_else(|| "failed".to_owned()),
    context_tokens: end
      .reply
      .as_ref()
      .and_then(|reply| reply.context_tokens)
      .or_else(|| left.and_then(|left| i64::try_from(left.carried).ok())),
    spent,
  };

  if let Err(run_ledger::NotClosed::Store(why)) = run_ledger::end(ground, id, &closing).await {
    eprintln!("{}: the send's run could not be closed in the ledger: {}", end.run, why.detail);
  }
}

// The cause the receiver's room line names for an owed replacement of the one session across rooms, by the reason
// it was owed for (docs/sessions.md, 「A restart hands the session over」, what the ask carries).
pub(super) fn cause_of(why: &str) -> Cause {
  if why == HANDOFF.reasons.moved {
    Cause::Documents
  } else if why == HANDOFF.reasons.road {
    Cause::Road
  } else if why == HANDOFF.reasons.reset {
    Cause::Reset
  } else if why == HANDOFF.reasons.lost {
    Cause::Other
  } else if why == HANDOFF.reasons.cold {
    Cause::Cold
  } else {
    Cause::Road
  }
}

// Why a room's session hands over for the reset waiting for it: clean where the reset asks it so
// (docs/session-resets.md, 「What a reset is」).
pub(super) async fn reset_why(db: &sea_orm::DatabaseConnection, agent: &str, chat_id: i64) -> Why {
  match sessions::waiting_reset(db, agent, Some(chat_id)).await {
    Ok(Some(reset)) if reset.clean => Why::CleanReset,
    _ => Why::Reset,
  }
}
