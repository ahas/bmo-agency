use crate::support::wording::assert_no_instruction;
use policy::supervisor_runner::*;

#[test]
fn reads_and_marks_what_each_line_carries() {
  let runner = &*SUPERVISOR_RUNNER;

  assert!(runner.limits.calls > 0);
  assert!(runner.cut.notice.contains("{reason}"));
  assert!(runner.blocks.reference_opening.contains("{count}"));
  assert_eq!(runner.cut.instruction.len(), 4);

  // The facts carry no instruction; the last line is the next step the cut calls for, as every notice's is.
  let (next, facts) = runner.cut.instruction.split_last().unwrap();

  for line in facts {
    assert_no_instruction(line);
  }
  assert!(next.starts_with("Next: "), "{next}");
}
