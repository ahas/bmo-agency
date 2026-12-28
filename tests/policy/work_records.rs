//! The part saying which calls move work and which record it reads, and names no call on both sides.

use policy::work_records::WORK_RECORDS;

#[test]
fn no_call_both_moves_work_and_records_it() {
  let moving = WORK_RECORDS.moves.iter().chain(WORK_RECORDS.moves_when.iter().map(|when| &when.tool));

  for tool in moving {
    assert!(!WORK_RECORDS.records.contains(tool), "{tool}");
  }

  for marker in &WORK_RECORDS.markers {
    assert!(WORK_RECORDS.held.contains(marker.as_str()), "a hold names {marker}");
  }
}
