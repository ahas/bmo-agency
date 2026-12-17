use crate::support::wording::assert_no_instruction;
use policy::resident_run::*;

#[test]
fn the_lead_names_the_paste_and_the_clocks_keep_their_order() {
  assert!(RESIDENT_RUN.pasted_lead.starts_with("The text pasted after this line"));
  assert!(RESIDENT_RUN.apart_lead.starts_with("The text pasted after this line"));
  assert_no_instruction(&RESIDENT_RUN.pasted_lead);
  assert_no_instruction(&RESIDENT_RUN.apart_lead);
  assert!(
    RESIDENT_RUN.round_lead.is_empty(),
    "a chat's lines are pasted with nothing typed before them"
  );
  assert!(RESIDENT_RUN.poll_ms < RESIDENT_RUN.redraw_ms);
  assert!(RESIDENT_RUN.gone_looks >= 1);
}
