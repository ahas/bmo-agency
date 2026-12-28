use policy::background_memory::BACKGROUND_MEMORY;

#[test]
fn the_part_reads_with_its_thresholds_in_order_and_its_unswapped_names_patterns() {
  assert!(BACKGROUND_MEMORY.short_percent < BACKGROUND_MEMORY.enough_percent);

  for pattern in &BACKGROUND_MEMORY.unswapped_units {
    assert!(glob::Pattern::new(pattern).is_ok(), "{pattern}");
  }
}
