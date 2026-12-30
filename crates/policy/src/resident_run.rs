//! One send put into an agent's standing program (docs/agent-control.md, 「The order for putting in one
//! send and waiting for it to end」): the lead its words go in behind, and the paces it keeps. None of them
//! ends a send or a wait in it but the bounds a program is held to before it takes its send.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResidentRun {
  /// What the typed lead says about the words pasted after it.
  pub pasted_lead: String,
  /// What it says about a room's round pasted after it: nothing, since a round carries no typed lead.
  pub round_lead: String,
  /// What it says about a run apart's task pasted after it.
  pub apart_lead: String,
  /// What it says about a notice of agency's own put into a working send.
  pub notice_lead: String,
  /// What it says about words added to a working send.
  pub joined_lead: String,
  pub poll_ms: u64,
  /// How often the record is looked at for a word asked to be read at once.
  pub word_look_ms: u64,
  pub talk_paste_chars: usize,
  pub talk_enter_ms: u64,
  pub redraw_ms: u64,
  pub screen_answers: u32,
  pub submit_ms: u64,
  /// How often the record of the pane program that carries its own send is looked at.
  pub inbox_poll_ms: u64,
  /// The most lines of a pane program's error stream one send's run log takes.
  pub stderr_lines: usize,
  pub gone_looks: u32,
  pub gone_gap_ms: u64,
  /// How long a run whose pane went away before its program stood ready waits before it is put in again, one
  /// wait a try.
  pub unready_again_ms: Vec<u64>,
  pub end_poll_ms: u64,
  /// How long a send its record closed waits for the reading of its price after its end, before it ends with
  /// none.
  pub status_after_ms: u64,
  /// How long an answered send in a pane of its own on a token holds its answer for the reading of its
  /// account's windows.
  pub apart_reading_ms: u64,
  pub token_reading_ms: u64,
  /// How long a send read off its place's hooks, whose run they closed, waits for its transcript to end on the
  /// send's end before it is read as the transcript stands.
  pub hooks_end_wait_ms: u64,
  /// How full a session's context may be before it is folded once its send is over, where neither the
  /// fold-ratio table nor the session's provider names a share.
  pub fold_ratio: f64,
  /// The tokens a send's first request may write to a session's cache again before the write is told.
  pub cache_rewrite_tokens: i64,
  /// The tokens a session grew by past which a cold one is cheaper opened anew than resumed.
  pub reopen_tokens: i64,
  /// How long a send picked up across agency's restart that no job holds may go from its start before it is
  /// cut.
  pub adopted_bound_minutes: u64,
  /// Why such a send was cut; `{minutes}` is the bound in minutes.
  pub adopted_cut: String,
  /// What a job's send whose program did not outlive agency's restart goes out again with, ahead of the
  /// send's own words, on the session the program was working in.
  pub resumed_words: String,
  /// How long a program on a node may go without taking its send, its node's link heard, before the send's
  /// waiting names it, and before the send ends on it.
  pub node_take_notice_ms: u64,
  pub node_take_bound_ms: u64,
  /// What the waiting says, and why the send ends; `{node}` and `{seconds}` are filled in.
  pub node_take_waiting: String,
  pub node_take_cut: String,
  /// How long a program on this machine may go without taking its send, its record gaining no line, before the
  /// send ends on it; `{seconds}` is filled in the words it ends with.
  pub local_take_bound_ms: u64,
  pub local_take_cut: String,
  /// How long a live talk's send waits, for its node's link and then for its program to take it.
  pub live_take_bound_ms: u64,
  /// How long after a live talk's session is put to rest its program and screen are taken down.
  pub live_rest_after_ms: u64,
  /// How long a program on a person's PC is waited on while the far end there could not listen on a port the
  /// program reaches home through, before the send ends on it.
  pub node_listen_bound_ms: u64,
  /// What the waiting says, and why the send ends; `{node}`, `{port}` and `{why}` are filled in.
  pub node_listen_waiting: String,
  pub node_listen_cut: String,
  /// How long a call to a node's herdr is waited on before it is answered as herdr silent.
  pub node_herdr_ceiling_ms: u64,
}

crate::part!(pub RESIDENT_RUN: ResidentRun = "resident-run.toml");
