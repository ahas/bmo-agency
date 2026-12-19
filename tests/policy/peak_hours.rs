//! The peak hours a store is seeded with (docs/store.md, "Its seeds"): each names a provider this build carries
//! and reads as a window, under a name of its own.

use std::collections::BTreeSet;

use agency_server::peak_hours::Window;
use harness_providers::ARCHIVE_PROVIDERS;
use policy::peak_hours::PEAK_HOURS;

#[test]
fn every_seeded_window_names_a_provider_of_the_build_and_reads() {
  let mut names = BTreeSet::new();

  for seed in &PEAK_HOURS.seed {
    assert!(names.insert(&seed.name), "{} is given twice", seed.name);
    assert!(
      ARCHIVE_PROVIDERS.contains(&seed.provider.as_str()),
      "{}: no provider {}",
      seed.name,
      seed.provider
    );
    assert!(
      Window::read(&seed.days, &seed.starts, &seed.ends, &seed.timezone).is_ok(),
      "{} does not read",
      seed.name
    );
  }
}
