use policy::place_words::PLACE_WORDS;

#[test]
fn the_place_words_read_with_the_marks_they_are_filled_by() {
  assert!(PLACE_WORDS.copy_label.contains("{label}") && PLACE_WORDS.copy_label.contains("{name}"));
  assert!(!PLACE_WORDS.dev_tab.is_empty());
}
