//! The bounds of the providers' peak hours and the windows a store is seeded with (docs/store.md, 「Its seeds」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeakHoursRules {
  /// The most windows the platform's list, or one account's, holds.
  pub most_per_list: usize,
  /// The windows a store is seeded with, each given once by its name.
  #[serde(default)]
  pub seed: Vec<PeakHoursSeed>,
}

/// One window a store is seeded with.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeakHoursSeed {
  /// Never changed: the store records it as given.
  pub name: String,
  /// The provider whose peak it is.
  pub provider: String,
  /// ISO weekdays it starts on, 1 Monday to 7 Sunday.
  pub days: Vec<u8>,
  /// `HH:MM` on the zone's clock.
  pub starts: String,
  /// `HH:MM`; earlier than the start it ends the next day, equal to it it lasts 24 hours.
  pub ends: String,
  /// An IANA time zone name.
  pub timezone: String,
}

crate::part!(pub PEAK_HOURS: PeakHoursRules = "peak-hours.toml");
