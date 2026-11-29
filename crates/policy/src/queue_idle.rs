//! The queue's minute pass (docs/agent-control.md, 「An idle agent is told to the orderers of the items it could
//! take」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueIdle {
  /// How often the queue is looked at, in seconds.
  pub check_seconds: u64,
  /// How long an agent stays idle before the orderers of the items it could take are told, in seconds.
  pub launch_seconds: i64,
  /// What an orderer is told of an idle agent: `{agent}`, `{role}`, `{provider}`, `{model}` and `{items}`.
  pub agent_idle_order: String,
  /// One item an idle agent could take, as `{items}` lists it: `{item}` and `{title}`.
  pub agent_idle_item: String,
  /// The step the idle agent's notice recommends, the first item it could take launched on it: `{item}`, `{title}`
  /// and `{agent}`.
  pub agent_idle_recommended: String,
  /// How many of a draft's brief's first lines the supervisor is told.
  pub draft_brief_lines: usize,
  /// The most characters of those lines the supervisor is told.
  pub draft_brief_chars: usize,
  /// What the supervisor is told of a draft awaiting approval: `{item}`, `{title}`, `{raised_by}`,
  /// `{repository}` and `{brief}`.
  pub draft_order: String,
  /// How long a free agent that can be used stays with nothing to take before the owner is told, in seconds.
  pub unused_seconds: i64,
  /// What the owner is told of the agents with nothing to take: `{agents}`, each as `agents_unused_agent` gives it.
  pub agents_unused_order: String,
  /// One agent with nothing to take: `{agent}`, `{role}`, `{provider}`, `{model}` and `{minutes}`.
  pub agents_unused_agent: String,
  /// How long an open item with candidates stands under the same reason that none can take it now before its
  /// orderer is told, in seconds.
  pub room_wait_seconds: i64,
  /// What its orderer is told: `{item}`, `{title}`, `{minutes}` and `{why}`, the reason as the standing says it.
  pub room_order: String,
  /// How long after an idle agent's notice its recommendation's decision falls due, in seconds.
  pub decide_seconds: i64,
  /// The line under the recommended step saying when its decision falls due: `{at}`, the time of day.
  pub agent_idle_decide: String,
}

crate::part!(pub QUEUE_IDLE: QueueIdle = "queue-idle.toml");
