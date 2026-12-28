use policy::background_processors::BACKGROUND_PROCESSORS;

#[test]
fn the_part_reads_and_its_spared_names_are_patterns() {
  assert!(BACKGROUND_PROCESSORS.percent > 0);
  assert!(BACKGROUND_PROCESSORS.pass_seconds > 0);

  for pattern in &BACKGROUND_PROCESSORS.spared_units {
    assert!(glob::Pattern::new(pattern).is_ok(), "{pattern}");
  }
}
