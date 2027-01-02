//! What the resident door writes as a send goes (docs/agent-control.md, 「The order for putting in one
//! send and waiting for it to end」): a send's notes, the headings its kept screens are filed under, what
//! is written of a confirmation's answer, the status line at the foot of a resident program's screen, and
//! why a send on a provider switched off is refused.

use serde::Deserialize;

/// What a send writes into its run's log as it goes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notes {
  pub title: String,
  pub trust_written: String,
  pub trust_unwritten: String,
  pub key_written: String,
  pub key_unwritten: String,
  pub trusted_folder: String,
  pub approved_key: String,
  pub passed_over: String,
  pub record_missing: String,
  pub cache_expired: String,
  pub tools_moved: String,
  pub cache_rewrite: String,
  pub rewrite_tools: String,
  pub rewrite_prompt: String,
  pub rewrite_definitions: String,
  pub rewrite_unknown: String,
  pub declined_offer: String,
  pub resumed_whole: String,
  pub person_send: String,
  pub unready_again: String,
  pub stand_again: String,
  pub untrusted: String,
  pub not_ready: String,
  pub not_taken: String,
  pub enter_pressed: String,
  pub overrun_unasked: String,
  /// The words a program is handed when it compacted its session mid-send.
  pub compacted: String,
  pub herdr_silent: String,
  pub herdr_back: String,
  pub quiet: String,
  pub error_menu: String,
}

/// The heading a kept screen is filed under as a send ends without its answer.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screens {
  pub vanished: String,
  pub vanished_missing: String,
  pub not_ready: String,
  pub not_taken: String,
  pub stopped: String,
  pub overran: String,
  pub silent: String,
  pub unknown_window: String,
}

/// What is written of a confirmation put up in the middle of a send and how it was answered.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confirm {
  pub mark: String,
  pub left_to_person: String,
  pub no_allow: String,
  pub allowed: String,
  pub refused_with_reason: String,
  pub refused: String,
  pub closed: String,
  pub tries: String,
  pub again: String,
  pub answered: String,
  pub changed: String,
  pub repeated: String,
  pub closed_early: String,
  pub stopped_at: String,
  pub unasked: String,
}

/// The one line at the foot of a resident program's screen.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusLine {
  pub resting: String,
  pub person: String,
  pub running: String,
  pub rested_after_person: String,
  pub rested_after_run: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputBoxWords {
  /// The mark the input box's first row opens on.
  pub cursor: String,
  /// What the program's own hint in an empty box opens on; it closes on a quote.
  pub hint: String,
  /// The words under a dialog's own rows, in lower case.
  pub dialog: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentView {
  /// The words the input box opens on while it addresses a background agent.
  pub addressed: String,
  /// The mark of the list's chosen row.
  pub cursor: String,
  /// The list's row of the main conversation.
  pub main_row: String,
  /// The words the screen's foot shows while the list is focused.
  pub list_focused: String,
  /// The key that focuses the list, the one that moves up it and the one that takes a row.
  pub open_list: String,
  pub up: String,
  pub take: String,
  /// How many keys the door gives itself before it ends the send blocked.
  pub steps: usize,
  /// The note once the input was taken back to the main conversation.
  pub returned: String,
  /// Why nothing was typed where the input still addressed an agent.
  pub stuck: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackgroundStop {
  /// The program was ended with its background work; `{tasks}` is filled.
  pub ended_program: String,
  /// The background shells were ended; `{tasks}` is filled.
  pub ended_shells: String,
  /// Processes still standing past the bound; `{pids}` is filled.
  pub left: String,
}

/// What the door puts into a chat's working send, each as one line of the chat page's grammar.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatWords {
  /// The line every such word stands in; `{time}` and `{words}` are filled.
  pub line: String,
  /// The same for a chat's send.
  pub compacted: String,
  /// Put in where a send is stopped from outside.
  pub stop: String,
  /// A command that stopped on a confirmation and was refused; `{what}` is filled.
  pub refused: String,
  /// The line a person's typed line stands in where it could not be composed; `{time}` and `{words}` are filled.
  pub typed: String,
  /// The line another person's BMO's words stand in; `{from}`, `{time}` and `{words}` are filled.
  pub relay: String,
}

/// How a live talk's hooks tell words that ask for an answer, the tools that answer them, and the refusal of
/// another tool called first.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TalkGuard {
  /// The mark in a line's head of a part said in the talk, and of one whose speaker had not finished.
  pub part: String,
  pub unfinished: String,
  /// The openings of the talk's instructions that ask for an answer.
  pub asks: Vec<String>,
  /// The opening of the talk's line saying first words were said aloud, which settles what is owed.
  pub said: String,
  pub speaks: Vec<String>,
  /// The tool that decides on lines held unsounded, and its word that lets them sound.
  pub holds: String,
  pub keeps: String,
  pub refused: String,
  /// How the instruction that opens a talk begins.
  pub opening: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoorWords {
  pub provider_off: String,
  pub fold_title: String,
  /// The title of the pane a kept session's warm ping runs in.
  pub keepalive_title: String,
  pub notes: Notes,
  pub screens: Screens,
  pub confirm: Confirm,
  pub input_box: InputBoxWords,
  pub agent_view: AgentView,
  pub background_stop: BackgroundStop,
  pub status_line: StatusLine,
  pub chat: ChatWords,
  pub talk_guard: TalkGuard,
}

crate::part!(pub DOOR_WORDS: DoorWords = "door-words.toml");
