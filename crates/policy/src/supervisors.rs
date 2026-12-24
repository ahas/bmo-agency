//! The pieces role and the supervisors' limits (docs/supervisors.md, 「What a send is given」, 「Its
//! settings」), and the generation settings their sends are asked with (「Its generation settings」).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model_catalogue::NumberBounds;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupervisorRules {
  /// The role every send of the pieces shape is given, in its fixed order.
  pub pieces_role: Vec<String>,
  /// The platform's rulebooks a supervisor of no account, or one serving the platform, reads on a send of the
  /// pieces shape.
  pub pieces_platform: Vec<String>,
  /// The rulebooks under prompts/rules/ any other supervisor of an account reads on a send of the pieces shape in
  /// the platform's rulebooks' place: where its work stands.
  pub pieces_account: Vec<String>,
  /// The longest a persona the settings hold may be, in characters.
  pub persona_most: usize,
  /// The pattern a supervisor is registered by.
  pub name_pattern: String,
  /// The most call names a supervisor's row may hold.
  pub call_names_most: usize,
  /// The longest a call name may be, in characters once trimmed.
  pub call_name_longest: usize,
  /// The mark a screen puts beside a supervisor added on the console.
  pub added_icon: String,
  /// Whether a supervisor's sends are given their reference where its settings never held the switch.
  pub reference_on: bool,
  /// The wait after a line judged finished.
  pub live_silence_ms: LiveWait,
  /// The wait after a line judged unfinished.
  pub live_patience_ms: LiveWait,
  /// The thinking level a live talk's answering program goes out with.
  pub live_effort: String,
  /// Whether that program thinks before it answers.
  pub live_thinking: bool,
  /// By output language setting, the languages it may be set to.
  pub output_languages: BTreeMap<String, Vec<String>>,
  /// What a supervisor of one room never holds.
  pub bound: BoundRules,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundRules {
  pub withheld_capabilities: Vec<String>,
  /// Full entry names, one ending in `*` naming every entry that begins with what stands before it.
  pub withheld_entries: Vec<String>,
}

impl BoundRules {
  pub fn withholds(&self, entry: &str) -> bool {
    self.withheld_entries.iter().any(|named| match named.strip_suffix('*') {
      Some(start) => entry.starts_with(start),
      None => entry == named,
    })
  }
}

/// The bounds of one of a live talk's waits and what it is where the settings hold none, in milliseconds.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LiveWait {
  pub min: i64,
  pub max: i64,
  pub default: i64,
}

crate::part!(pub SUPERVISORS: SupervisorRules = "supervisors.toml");

/// One generation setting, by the name the engine reads it under. Its bounds are read flattened, which
/// serde reads only without refusing unknown fields.
#[derive(Debug, Deserialize)]
pub struct GenerationSetting {
  pub name: String,
  /// Whether it takes on or off rather than a number.
  #[serde(default)]
  pub switch: bool,
  /// Whether the chat template reads it, so a request carries it under `chat_template_kwargs`.
  #[serde(default)]
  pub template: bool,
  /// Its bounds where it takes a number; a switch has none.
  #[serde(flatten)]
  pub bounds: Option<NumberBounds>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenerationSettings {
  pub settings: Vec<GenerationSetting>,
}

impl GenerationSettings {
  pub fn setting(&self, name: &str) -> Option<&GenerationSetting> {
    self.settings.iter().find(|setting| setting.name == name)
  }
}

crate::part!(pub GENERATION: GenerationSettings = "generation.toml");
