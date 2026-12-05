//! `bmo-agency repair-record-digests`: the digests an earlier pass of agency's took out of the sessions' own
//! records under every login home of the machine, counted, and set back where `--write` is asked
//! (docs/agent-control.md, 「A session record's digests are mended」). It says how many it found and mended, by
//! field, and nothing of what a record holds.

use std::time::SystemTime;

use harness_providers::Machine;

use super::{Answer, VerbError};
use crate::door::session_digests::{mend_digests, quiet_before};

/// Every quiet session record of the machine's login homes read for digests to mend, each rewritten with them
/// set back where `write` is asked.
pub fn repair_record_digests(machine: &Machine, write: bool) -> Result<Answer, VerbError> {
  let mended = mend_digests(machine, quiet_before(SystemTime::now()), write);
  let lines = mended.lines(write);

  if mended.faults.is_empty() {
    Ok(Answer::from(lines))
  } else {
    Err(VerbError::Partly {
      lines,
      refusal: mended.faults.join("\n"),
    })
  }
}
