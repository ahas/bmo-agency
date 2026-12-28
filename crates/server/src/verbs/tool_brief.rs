//! The tool brief (docs/agent-control.md, 「The tool brief」): a `PreToolUse` hook on every MCP tool that hands the
//! program, with a tool's first call in a session, the tool's manual as the toolbook describes it, its service's
//! skill with the first call of any of that service's tools, and the brain's lessons for it; it hands nothing on any
//! later call of it, nor where none of them can be read in time.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::process::Command;

use super::behind::{self, Read, session_of};
use super::handed;
use super::hook_text::HookText;

// How long either read may take before the call goes on without it.
pub(super) const READ_SECONDS: u64 = 5;

// How many lessons a brief carries, and the most of a manual it carries.
const LESSONS: u32 = 3;
const MANUAL_CHARS: usize = 24_000;

// The folders a server's skill is never looked for in: what a build or a package manager fills, and a repository's
// own tests, whose fixtures may hold skills of other services.
const PASSED_OVER: [&str; 6] = ["node_modules", "target", ".git", "tests", "fixtures", "examples"];

/// The tool a call names, by its full name: `<namespace>/<tool>`, a call through the toolbook taken as the tool it
/// names; none for a call of no MCP tool.
pub fn tool_named(payload: &Value) -> Option<String> {
  let called = payload.get("tool_name").and_then(Value::as_str)?;
  let rest = called.strip_prefix("mcp__")?;
  let (server, tool) = rest.split_once("__")?;

  if server == "toolbook" {
    return payload
      .pointer("/tool_input/name")
      .and_then(Value::as_str)
      .filter(|name| name.contains('/'))
      .map(str::to_owned);
  }

  Some(format!("{server}/{tool}"))
}

// A session's id as the file it keeps something in is named.
pub(super) fn session_name(session: &str) -> String {
  session.chars().filter(|one| one.is_ascii_alphanumeric() || *one == '-').collect()
}

// The file a session's briefed tools stand in, one name a line.
fn briefed_file(place: &Path, session: &str) -> PathBuf {
  place.join("tool-briefs").join(format!("{}.txt", session_name(session)))
}

fn briefed(place: &Path, session: &str) -> BTreeSet<String> {
  std::fs::read_to_string(briefed_file(place, session))
    .map(|text| text.lines().map(str::to_owned).collect())
    .unwrap_or_default()
}

fn mark_briefed(place: &Path, session: &str, tool: &str) {
  let file = briefed_file(place, session);
  let mut names = briefed(place, session);

  names.insert(tool.to_owned());

  if let Some(folder) = file.parent() {
    let _ = std::fs::create_dir_all(folder);
  }

  let _ = std::fs::write(&file, names.into_iter().collect::<Vec<_>>().join("\n") + "\n");
}

// A command's standard output, none where it fails or runs past the bound.
pub(super) async fn printed(command: &mut Command) -> Option<String> {
  let run = command.kill_on_drop(true).output();
  let output = tokio::time::timeout(Duration::from_secs(READ_SECONDS), run).await.ok()?.ok()?;

  output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

// One `bmo use` call's standard output.
pub(super) async fn used(args: &[&str]) -> Option<String> {
  printed(Command::new("bmo").arg("use").args(args)).await
}

/// The skill of a server, read from its service's deploy tree under `root` (the home's `.local/share`): of the
/// `SKILL.md` files standing in a `skills` folder of `bmo-<server>/deploy`, a few folders deep and never in its
/// tests, the one in the folder named for the service, `bmo-<server>`, else the tree's only one, its front matter
/// left out and cut to the bound; none where the tree holds no such file, or several and none named for it.
pub fn skill_of(root: &Path, server: &str) -> Option<String> {
  if server.is_empty() || !server.chars().all(|one| one.is_ascii_alphanumeric() || one == '-' || one == '_')
  {
    return None;
  }

  let found = service_skill(&skills_in(&root.join(format!("bmo-{server}")).join("deploy")), server)?;
  let text = std::fs::read_to_string(found).ok()?;
  let body = match text.strip_prefix("---") {
    Some(rest) => rest.split_once("\n---").map(|(_, body)| body.trim_start_matches('-')).unwrap_or(rest),
    None => text.as_str(),
  };
  let body = body.trim();

  (!body.is_empty()).then(|| body.chars().take(MANUAL_CHARS).collect())
}

// Of the skills a deploy tree holds, the one a service's tools are briefed with: the one in the folder named for the
// service, else the only one; a tree holding several skills, none named for it, holds other agents' skills
// (a research agent's own, a bench's), none of which says how the service's tools are used.
fn service_skill(found: &[PathBuf], server: &str) -> Option<PathBuf> {
  let named = format!("bmo-{server}");
  let own = found
    .iter()
    .find(|file| file.parent().and_then(Path::file_name).is_some_and(|folder| folder == named.as_str()));

  match (own, found) {
    (Some(own), _) => Some(own.clone()),
    (None, [only]) => Some(only.clone()),
    _ => None,
  }
}

// Every `SKILL.md` in a `skills` folder at or under `folder`, shallowest first and each depth in name order, five
// deep at most, past the folders `PASSED_OVER` names and every hidden one.
fn skills_in(folder: &Path) -> Vec<PathBuf> {
  let mut level = vec![folder.to_path_buf()];
  let mut found = Vec::new();

  for _ in 0..=5 {
    let mut next = Vec::new();

    for here in &level {
      let Ok(read) = std::fs::read_dir(here) else { continue };
      let mut entries: Vec<PathBuf> =
        read.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect();

      entries.sort();
      found.extend(
        entries
          .iter()
          .filter(|entry| {
            entry.file_name().is_some_and(|name| name == "SKILL.md")
              && entry
                .parent()
                .and_then(Path::parent)
                .and_then(Path::file_name)
                .is_some_and(|name| name == "skills")
          })
          .cloned(),
      );
      next.extend(entries.into_iter().filter(|entry| {
        let named = entry.file_name().and_then(|name| name.to_str()).unwrap_or_default();

        entry.is_dir() && !named.starts_with('.') && !PASSED_OVER.contains(&named)
      }));
    }

    level = next;
  }

  found
}

/// The service whose skill a tool is briefed with: the repository the tool host says it is registered for, its
/// `bmo-` left off, from the host's own description of it as `bmo use <tool> --describe --raw` prints it; the tool's
/// namespace where that names none, as for a plugin's own MCP server or a tool put by hand.
pub fn skill_server(tool: &str, raw: Option<&str>) -> String {
  let service = raw
    .and_then(|printed| serde_json::from_str::<Value>(printed).ok())
    .and_then(|shape| shape.get("service").and_then(Value::as_str).map(str::to_owned))
    .map(|service| service.strip_prefix("bmo-").map(str::to_owned).unwrap_or(service))
    .filter(|service| !service.is_empty());

  service.unwrap_or_else(|| tool.split('/').next().unwrap_or_default().to_owned())
}

// The tool's description and manual as the toolbook describes it, cut to the bound.
async fn manual_of(tool: &str) -> Option<String> {
  let text = described_text(&used(&[tool, "--describe"]).await?);

  (!text.trim().is_empty()).then(|| text.chars().take(MANUAL_CHARS).collect())
}

/// The words a describe printed: the text a JSON string holds, the texts of a tool answer's `content`, the
/// description and manual of an entry, or what was printed where it reads as none of them.
pub fn described_text(printed: &str) -> String {
  let Ok(value) = serde_json::from_str::<Value>(printed) else {
    return printed.trim().to_owned();
  };

  match &value {
    Value::String(text) => text.trim().to_owned(),
    Value::Object(fields) => {
      if let Some(content) = fields.get("content").and_then(Value::as_array) {
        return content
          .iter()
          .filter_map(|part| part.get("text").and_then(Value::as_str))
          .collect::<Vec<_>>()
          .join("\n")
          .trim()
          .to_owned();
      }

      ["description", "manual"]
        .iter()
        .filter_map(|field| fields.get(*field).and_then(Value::as_str))
        .filter(|text| !text.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
    }
    _ => printed.trim().to_owned(),
  }
}

/// The words a call's situation is read by: the tool's name and the names and short text values of its arguments.
pub fn situation_of(tool: &str, payload: &Value) -> String {
  let mut words = vec![tool.replace(['/', '_'], " ")];

  if let Some(input) = payload.get("tool_input").and_then(Value::as_object) {
    for (key, value) in input {
      words.push(key.clone());

      if let Some(text) = value.as_str().filter(|text| text.chars().count() <= 60) {
        words.push(text.to_owned());
      }
    }
  }

  words.join(" ")
}

// The brain's active tips and checks whose situation the call meets, one a line.
async fn lessons_of(situation: &str) -> Vec<String> {
  let asked = json!({ "situation": situation, "type": "tip,check", "status": "active", "limit": LESSONS })
    .to_string();

  used(&["bmo/brain_list", "--json", &asked])
    .await
    .map(|answer| lessons_in(&answer))
    .unwrap_or_default()
}

/// The lessons a `bmo/brain_list` answer holds, as `bmo use` prints it: the brain's own `memories` first, then the
/// platform's shared ones under its `base`, each a line and three in all; none where it reads as no such answer.
pub fn lessons_in(printed: &str) -> Vec<String> {
  let Ok(answer) = serde_json::from_str::<Value>(printed) else { return vec![] };

  ["memories", "base"]
    .iter()
    .filter_map(|group| answer.get(*group).and_then(Value::as_array))
    .flatten()
    .filter_map(|row| row.get("text").and_then(Value::as_str))
    .filter(|text| !text.trim().is_empty())
    .map(|text| format!("- {}", text.trim()))
    .take(LESSONS as usize)
    .collect()
}

// How long a brief being read is taken to be still under way.
const ASKING: Duration = Duration::from_secs(60);

// The file standing while a session's brief of a tool is being read.
fn asking_file(place: &Path, session: &str, tool: &str) -> PathBuf {
  place
    .join("tool-briefs")
    .join(format!("{}.{}.asking", session_name(session), session_name(tool)))
}

// Claims the reading of a tool's brief: false where another process has it under way.
fn claim(place: &Path, session: &str, tool: &str) -> bool {
  let file = asking_file(place, session, tool);
  let under_way = std::fs::metadata(&file)
    .and_then(|held| held.modified())
    .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < ASKING));

  if under_way {
    return false;
  }

  let _ = std::fs::remove_file(&file);

  file.parent().is_some_and(|folder| std::fs::create_dir_all(folder).is_ok())
    && std::fs::File::create_new(&file).is_ok()
}

/// The claim on a call's brief given up, once it was read or could not be.
pub fn release(place: &Path, payload: &Value) {
  if let Some(tool) = tool_named(payload) {
    let _ = std::fs::remove_file(asking_file(place, session_of(payload), &tool));
  }
}

fn answered(context: &str) -> String {
  json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "additionalContext": context } })
    .to_string()
}

/// The brief in a live talk's place, which no call waits for: the call is handed what fits of what the
/// session's reads left, and a tool not yet briefed is read behind it. A subagent's call waits as any other place's, since what is
/// left in the place is the session's own.
pub async fn brief_behind(
  place: &Path,
  payload: &Value,
  env: &BTreeMap<String, String>,
  binary: &Path,
) -> Option<String> {
  if payload.get("agent_id").is_some() {
    return brief(place, payload).await;
  }

  let mut context = HookText::default();

  handed::check(place, env, payload, false);
  behind::collect(place, payload, &mut context);

  if let Some(tool) = tool_named(payload) {
    let session = session_of(payload);

    if !briefed(place, session).contains(&tool) && claim(place, session, &tool) {
      behind::spawn(binary, place, env, session, Read::Brief(payload.clone()));
    }
  }

  let marks = context.marks().clone();

  context.text().map(|text| {
    handed::note(place, payload, "", &text, &marks);
    answered(&text)
  })
}

/// The brief a call is handed, as the hook's JSON answer: the tool's manual, its server's skill where the session
/// was handed none of that server's yet, and the lessons for the call; none where the call names no MCP tool, the
/// session has called that tool before, or nothing could be read of it.
pub async fn brief(place: &Path, payload: &Value) -> Option<String> {
  text(place, payload).await.map(|brief| answered(&brief))
}

/// The words of a call's brief, its tool marked as briefed.
pub async fn text(place: &Path, payload: &Value) -> Option<String> {
  let tool = tool_named(payload)?;
  let session = session_of(payload);

  if briefed(place, session).contains(&tool) {
    return None;
  }

  let situation = situation_of(&tool, payload);
  let raw_described = [tool.as_str(), "--describe", "--raw"];
  let (manual, lessons, raw) = tokio::join!(manual_of(&tool), lessons_of(&situation), used(&raw_described));
  let mut parts = Vec::new();
  let server = skill_server(&tool, raw.as_deref());
  let skill_mark = format!("skill:{server}");

  if let Some(manual) = manual {
    parts.push(format!("How {tool} is used:\n{manual}"));
  }

  // The service's skill, beside the tool's own manual or in place of it, once a session.
  if !briefed(place, session).contains(&skill_mark)
    && let Some(root) = std::env::home_dir().map(|home| home.join(".local/share"))
    && let Some(skill) = skill_of(&root, &server)
  {
    parts.push(format!("How the {server} tools are used:\n{skill}"));
    mark_briefed(place, session, &skill_mark);
  }

  if !lessons.is_empty() {
    parts.push(format!("Lessons kept for {tool}:\n{}", lessons.join("\n")));
  }

  // A tool nothing could be read of is briefed at its next call instead.
  if parts.is_empty() {
    return None;
  }

  mark_briefed(place, session, &tool);

  Some(parts.join("\n\n"))
}
