use policy::door_words::DOOR_WORDS;
use policy::fill_marks;

#[test]
fn reads_its_lines_and_each_names_the_marks_it_is_filled_by() {
  assert!(!DOOR_WORDS.provider_off.is_empty());
  assert!(!DOOR_WORDS.fold_title.is_empty());
  assert!(DOOR_WORDS.notes.title.contains("{attempt}"));
  assert!(DOOR_WORDS.notes.herdr_back.contains("{state}"));
  assert!(DOOR_WORDS.screens.not_taken.contains("{message}"));
  assert!(DOOR_WORDS.screens.unknown_window.contains("{screen}"));
  assert!(DOOR_WORDS.confirm.tries.contains("{tries}"));
  assert!(DOOR_WORDS.status_line.running.contains("{title}"));
}

#[test]
fn a_status_line_fills_into_one_line() {
  let line = fill_marks(&DOOR_WORDS.status_line.rested_after_run, &[("at", "09:30"), ("name", "run-1")]);

  assert_eq!(line, "resting · since 09:30 · last run run-1");
}

#[test]
fn the_words_a_chat_is_told_are_one_tagged_line_each() {
  let chat = &DOOR_WORDS.chat;
  let line = fill_marks(&chat.line, &[("time", "12-11 16:09"), ("words", &chat.compacted)]);

  assert_eq!(line, "[session][whisper][time:12-11 16:09]: compacted");
  assert_eq!(fill_marks(&chat.refused, &[("what", "not run")]), "refused: not run");
  assert_eq!(
    fill_marks(&chat.typed, &[("time", "12-11 16:09"), ("words", "plan")]),
    "[typed][time:12-11 16:09]: plan"
  );
  assert_eq!(
    fill_marks(&chat.relay, &[("from", "alpha"), ("time", "12-11 16:09"), ("words", "hi")]),
    "[bmo:alpha][time:12-11 16:09]: hi"
  );

  for words in [&chat.line, &chat.compacted, &chat.stop, &chat.refused, &chat.typed, &chat.relay] {
    assert!(!words.contains('\n') && !words.contains("<<"), "{words}");
  }
}
