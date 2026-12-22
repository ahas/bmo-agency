use policy::queue_words::QUEUE_WORDS;

#[test]
fn the_queue_words_read_with_the_marks_they_are_filled_by() {
  let workers = &QUEUE_WORDS.workers;

  assert!(workers.name_taken.contains("{name}"));
  assert!(QUEUE_WORDS.pins.unknown.contains("{providers}"));
  assert!(QUEUE_WORDS.routes.model_wrong.contains("{selection}"));
  assert!(QUEUE_WORDS.stops.not_ended.contains("{units}"));
  assert!(!QUEUE_WORDS.pool.no_place.is_empty());
}
