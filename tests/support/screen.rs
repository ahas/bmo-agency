//! A stand-in `bmo` for the screen news hooks: it keeps what it was called with, tells the news left in `news`
//! once, and answers the brain with the block in `memory`.

use std::collections::BTreeMap;
use std::path::Path;

use agency_server::lines::token::TOKEN_VARIABLE;
use serde_json::{Value, json};

use super::common::executable;

/// The hook environment whose `bmo` is the stand-in kept in `dir`.
pub fn env_in(dir: &Path) -> BTreeMap<String, String> {
  let script = r#"#!/bin/sh
cd "$(dirname "$0")"
echo "$*" >> calls
case "$2 $*" in
  "bmo/pc_news "*--async*) echo '{"id":"pc-1","state":"running"}' ;;
  "bmo/pc_news "*)
    if [ -e gone ]; then echo 'refused: ERROR: Tool bmo/pc_news not found' >&2; exit 1; fi
    if [ -e news ]; then cat news; rm news; else echo '{"watching":true,"text":null}'; fi ;;
  "--status "*) printf '{"id":"pc-1","state":"%s"}\n' "$(cat state 2>/dev/null || echo running)" ;;
  "bmo/brain_recall "*) printf '{"block":"%s"}\n' "$(cat memory 2>/dev/null)" ;;
  *) exit 1 ;;
esac
"#;

  executable(&dir.join("bmo"), script);

  BTreeMap::from([
    ("PATH".to_owned(), format!("{}:/usr/bin:/bin", dir.display())),
    (TOKEN_VARIABLE.to_owned(), "token".to_owned()),
    ("BMO_DATA_DIR".to_owned(), dir.display().to_string()),
  ])
}

/// News the stand-in tells the next time it is asked.
pub fn news(dir: &Path, watching: bool, text: &str) {
  let told = json!({ "watching": watching, "text": text });

  std::fs::write(dir.join("news"), told.to_string()).unwrap();
}

/// The calls of the news tool the stand-in was asked for, `--async` ones among them.
pub fn asked(dir: &Path) -> Vec<String> {
  std::fs::read_to_string(dir.join("calls"))
    .unwrap_or_default()
    .lines()
    .filter(|line| line.starts_with("use bmo/pc_news"))
    .map(str::to_owned)
    .collect()
}

/// The hook's payload after a call of `tool`.
pub fn called(session: &str, tool: &str) -> Value {
  json!({ "session_id": session, "hook_event_name": "PostToolUse", "tool_name": tool, "tool_input": {} })
}
