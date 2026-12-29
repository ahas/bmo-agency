use policy::tool_clock::*;

#[test]
fn a_call_is_watched_after_its_minimum_and_stopped_after_its_stall() {
  assert!(TOOL_CLOCK.call.stall_seconds > 0);
  assert!(TOOL_CLOCK.call.min_seconds > 0);
  assert!(TOOL_CLOCK.call.look_seconds > 0);
  assert!(TOOL_CLOCK.call.still_every_seconds >= TOOL_CLOCK.call.log_after_seconds / 2);
  assert!(TOOL_CLOCK.call.stop_bound_seconds >= TOOL_CLOCK.call.stop_stall_seconds);
  assert!(TOOL_CLOCK.send.bound_minutes >= 60);
  assert!(TOOL_CLOCK.send.cut.contains("{minutes}"));
}

#[test]
fn a_silent_call_is_asked_about_past_its_window_with_words_naming_it() {
  let silent = &TOOL_CLOCK.call.silent;

  assert!(silent.window_seconds >= TOOL_CLOCK.call.look_seconds);
  assert!((1..100).contains(&silent.idle_cpu_percent));
  assert!(silent.ask_chars >= 160);

  for mark in ["{item}", "{tool}", "{cpu}", "{minutes}"] {
    assert!(silent.what.contains(mark), "the ask names {mark}");
  }

  for mark in ["{tool}", "{seconds}", "{why}"] {
    assert!(silent.cut.contains(mark), "the cut words name {mark}");
  }
}

// The ask on a command a round rests on carries the log its output reaches; what to do with it is the page's.
#[test]
fn the_ask_on_a_resting_background_command_names_its_log() {
  let silent = &TOOL_CLOCK.call.silent;

  for sentence in [&silent.what_background, &silent.what_background_awaited] {
    assert!(sentence.contains("{log}") && !sentence.contains("{next}"), "{sentence}");
  }

  assert!(silent.what.contains("{cpu}") && !silent.what.contains("{log}"), "{}", silent.what);
  assert!(silent.what_awaited.contains("{awaited}"));

  assert!(silent.ask_log.contains("{log}") && silent.ask_log.contains("{counts}"));
  assert!(silent.ask_counts.contains("{passed}") && silent.ask_counts.contains("{failed}"));

  for mark in ["{command}", "{failed}", "{passed}", "{log}"] {
    assert!(TOOL_CLOCK.round.failing_words.contains(mark), "the failing words name {mark}");
  }
}
