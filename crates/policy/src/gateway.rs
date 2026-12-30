//! The model gateway's front (docs/own-llm.md, 「The gateway」, 「A streamed answer whose bytes stop is cut」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gateway {
  /// How long a streamed answer may send no byte, from its headers on, before the front cuts it, in seconds.
  pub stall_seconds: u64,
  /// How long a request that comes before the gateway serves any table waits for one, in seconds.
  pub table_wait_seconds: u64,
  /// How long a run whose card was granted waits for the gateway to serve the card's entry, in seconds.
  pub serve_seconds: u64,
  /// How long a request a registration's engine answered busy waits, where the engine names no time, before it
  /// stands in its line again, in seconds; a request in hand ending sends it sooner.
  pub busy_again_seconds: u64,
  /// The longest such a request waits whatever time the engine names, in seconds.
  pub busy_most_seconds: u64,
  /// How long the node lent to a registration's watch requests stays theirs after the last of them ends, in
  /// seconds.
  pub watch_keep_seconds: u64,
  /// How many times Claude Code tries a request on a registration again before it ends the send on the error.
  pub claude_retries: u64,
  /// How long a child asked to end is waited on before it is killed, in seconds.
  pub stop_seconds: u64,
  /// How long a stop lets the requests in hand go on before the rest are let go of, in seconds.
  pub drain_seconds: u64,
  /// How many upstream HTTP connections LiteLLM's child may hold open across all engines at once.
  pub upstream_connections: u64,
  /// How many upstream HTTP connections LiteLLM's child may hold open to any one engine.
  pub upstream_connections_per_host: u64,
  /// How long an idle upstream connection is kept before it closes, in seconds.
  pub upstream_keepalive_seconds: u64,
  /// The sentence a request naming a person's own member or registration is refused with when it carries a key that
  /// does not answer that account.
  pub own_key_only: String,
}

crate::part!(pub GATEWAY: Gateway = "gateway.toml");

/// The header a request names itself background work by, with the value `1`.
pub const BACKGROUND_HEADER: &str = "x-bmo-background";
/// The header a watch request names itself by, which is not handed on to an engine.
pub const WATCH_HEADER: &str = "x-bmo-watch";

/// The header a question for an agent asks by, with the value `1`, that no provider whose road leaves for a
/// hosted service answers it (docs/own-llm.md, 「An agent answers as a model」).
pub const OWN_ENGINE_HEADER: &str = "x-bmo-own-engine";

/// The headers an answer of a request that stood in a line carries: how long it waited there, in milliseconds,
/// and how many other requests its node had in hand as it was let in.
pub const WAITED_HEADER: &str = "x-bmo-waited-ms";
pub const BESIDE_HEADER: &str = "x-bmo-beside";
