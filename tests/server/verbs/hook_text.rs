//! What one hook adds (docs/agent-control.md, 「A hook's added context is kept under the program's limit」).

use agency_server::verbs::hook_text::{HookText, limit, units};

#[test]
fn pieces_go_in_whole_up_to_the_limit_counted_in_utf_16_units() {
  let mut context = HookText::default();
  // Two units each, and the two of the separator before the next piece.
  let faces = "😀".repeat((limit() - 10) / 2);

  assert_eq!(units(&faces), limit() - 10);
  assert!(context.push(faces.clone()).is_ok());
  assert_eq!(context.push("x".repeat(9)), Err("x".repeat(9)));
  assert!(context.push("x".repeat(8)).is_ok());

  let text = context.text().unwrap();

  assert_eq!(units(&text), limit());
  assert_eq!(text, format!("{faces}\n\n{}", "x".repeat(8)));

  let mut beside = HookText::after(limit() - 10);

  assert!(beside.push("x".repeat(9)).is_err());
  assert!(beside.push("x".repeat(8)).is_ok());
}

#[test]
fn a_piece_longer_than_the_limit_goes_alone() {
  let long = "x".repeat(limit() + 1);
  let mut alone = HookText::default();

  assert!(alone.push(long.clone()).is_ok());
  assert!(alone.push("y".to_owned()).is_err());
  assert_eq!(alone.text(), Some(long.clone()));

  let mut after = HookText::default();

  assert!(after.push("y".to_owned()).is_ok());
  assert!(after.push(long.clone()).is_err());
  assert!(HookText::after(1).push(long).is_err());
}
