use crate::support::wording::assert_no_instruction;
use policy::resident_run::*;

#[test]
fn the_lead_names_the_paste_and_the_clocks_keep_their_order() {
  let leads = [
    &RESIDENT_RUN.pasted_lead,
    &RESIDENT_RUN.apart_lead,
    &RESIDENT_RUN.notice_lead,
    &RESIDENT_RUN.joined_lead,
  ];

  for (at, lead) in leads.iter().enumerate() {
    assert!(lead.starts_with("The text pasted after this line") && !lead.contains('\n'), "{lead:?}");
    assert_no_instruction(lead);

    for (other, longer) in leads.iter().enumerate() {
      assert!(at == other || !longer.starts_with(lead.as_str()), "{lead:?} heads {longer:?}");
    }
  }

  assert!(
    RESIDENT_RUN.round_lead.is_empty(),
    "a chat's lines are pasted with nothing typed before them"
  );
  assert!(RESIDENT_RUN.poll_ms < RESIDENT_RUN.redraw_ms);
  assert!(RESIDENT_RUN.gone_looks >= 1);
}
