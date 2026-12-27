//! The chat line (docs/launch-lines.md): what its system prompt is made of, the tools it holds, and what
//! the owner is told of a room's answer.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct System {
  pub page: String,
  pub absolute_rules: String,
  /// The paragraph the owner's user numbers are told in, after the page; `{owner}` is filled.
  pub owner: String,
  /// The live talk's rule files for each part a session takes in a talk.
  pub live_talk: LiveTalk,
  pub rulebooks: Vec<String>,
  /// The platform's rulebooks a supervisor of no account, or one serving the platform, reads on this line.
  pub platform: Vec<String>,
  /// The rulebooks under prompts/rules/ any other supervisor of an account reads on this line in the platform's
  /// rulebooks' place: where its work stands.
  pub account: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiveTalk {
  pub apart: Vec<String>,
  pub working: Vec<String>,
  pub beside: Vec<String>,
}

/// The part a session takes in its supervisor's live talk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TalkDuty {
  /// The talk's own session, apart from the one that works.
  Apart,
  /// The working session, which answers the talk itself.
  Working,
  /// A working session while another session answers the talk.
  #[default]
  Beside,
}

impl System {
  /// The files under the chat's prompt folder that hold the live talk's rules for a session of this duty.
  pub fn talk_files(&self, duty: TalkDuty) -> &[String] {
    match duty {
      TalkDuty::Apart => &self.live_talk.apart,
      TalkDuty::Working => &self.live_talk.working,
      TalkDuty::Beside => &self.live_talk.beside,
    }
  }

  /// The owner paragraph for every user number the owner writes as.
  pub fn owner_paragraph(&self, owner: &[i64]) -> String {
    let numbers = owner.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");

    crate::fill_marks(&self.owner, &[("owner", &numbers)])
  }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tools {
  pub shown: String,
  pub listed: String,
  pub paragraph: String,
  pub absent: String,
  pub absent_summary: String,
  pub unreached: String,
  pub apps_changed: String,
  pub apps_changed_summary: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Persona {
  pub base_layer: String,
  pub header: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Downgrade {
  pub fact: String,
  pub intent: String,
  pub room: String,
  pub ttl_minutes: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fallback {
  pub taken: String,
  pub moved: String,
  pub intent: String,
  pub ttl_minutes: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatLine {
  pub system: System,
  pub tools: Tools,
  pub persona: Persona,
  pub downgrade: Downgrade,
  pub fallback: Fallback,
}

crate::part!(pub CHAT_LINE: ChatLine = "chat-line.toml");
