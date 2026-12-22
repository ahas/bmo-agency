use policy::control_words::CONTROL_WORDS;

#[test]
fn the_control_words_read_with_the_marks_they_are_filled_by() {
  let words = &CONTROL_WORDS;

  assert!(words.fallback.order.contains("{providers}"));
  assert!(
    words.fallback.models_unread.contains("{provider}") && words.fallback.models_unread.contains("{why}")
  );
  assert!(words.accounts.unknown.contains("{id}") && words.accounts.name_long.contains("{most}"));
  assert!(words.workers.sampling.unknown.contains("{name}"));
  assert!(words.sessions.none_in_room.contains("{room}"));
  assert!(
    words.tiers.answer_tokens.contains("{providers}") && words.tiers.answer_tokens.contains("{choices}")
  );
  assert!(words.registry.in_use.contains("{what}") && words.registry.in_use.contains("{names}"));
  assert!(
    words.models.engine_switching.contains("{engine}") && words.models.engine_switching.contains("{entry}")
  );
  assert!(words.supervisor_reset.not_supervisor.contains("{agent}"));
}
