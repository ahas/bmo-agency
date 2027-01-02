use policy::first_words::FIRST_WORDS;

#[test]
fn the_first_words_program_is_bounded_in_its_session_and_its_send() {
  assert!(FIRST_WORDS.session_tokens > 0);
  assert!(FIRST_WORDS.send_bound_seconds > 0);
  assert!(FIRST_WORDS.look_ms > 0);
}
