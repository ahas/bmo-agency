//! How long a job's shell call may wait (docs/live-claude-guard.md, 「The same hook refuses the shell habits that
//! stall a job」): a short wait stays possible and each limit fits inside the wider one.

use policy::shell_waits::SHELL_WAITS;

#[test]
fn each_limit_fits_inside_the_wider_one() {
  assert!(SHELL_WAITS.interval_seconds > 0 && SHELL_WAITS.interval_seconds <= SHELL_WAITS.watched_seconds);
  assert!(SHELL_WAITS.slept_seconds > 0 && SHELL_WAITS.slept_seconds <= SHELL_WAITS.watched_seconds);
  assert!(SHELL_WAITS.watched_seconds <= SHELL_WAITS.recent_total_seconds);
  assert!(SHELL_WAITS.recent_total_seconds < SHELL_WAITS.recent_window_seconds);
  assert!(SHELL_WAITS.unnamed_wait_seconds > SHELL_WAITS.watched_seconds);
}
