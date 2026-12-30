//! The tool brief (docs/agent-control.md, 「The tool brief」): a `PreToolUse` hook on every MCP tool that hands the
//! program, with a tool's first call, the brain's lessons for it, the tool's own words, and its manual and its
//! service's skill, each once however many tools share it, in pieces (`brief_pieces`) of which what the call
//! needs goes first; a part that could not be read is read again at a later call.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_host::supervise::OWN_PROGRAM;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::process::Command;

use super::behind::{self, Left, Read, Waiting};
use super::brief_pieces;
use super::handed;
use super::hook_text::{self, Brief, HookText, Rank, units};
use super::step_recall::{append_line, nothing_to_ask};
use crate::places::locks::hold_waiting;

// How long either read may take before the call goes on without it.
pub(super) const READ_SECONDS: u64 = 5;

/// The file under the data root a line is added to for each lesson read that failed.
pub const CUT_FILE: &str = "agency/brief-cuts";

// How many lessons a brief carries.
const LESSONS: u32 = 3;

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
    // `describe` names a tool too, and calls none.
    return payload
      .pointer("/tool_input/tool")
      .filter(|_| tool == "call" || tool == "act")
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

// The file the parts a recipient was briefed with stand in, one a line: `tool:<name>`, `lessons:<name>` or a
// book's name. A line of no such kind marks nothing.
fn briefed_file(place: &Path, recipient: &str) -> PathBuf {
  place.join("tool-briefs").join(format!("{}.txt", session_name(recipient)))
}

fn briefed(place: &Path, recipient: &str) -> BTreeSet<String> {
  std::fs::read_to_string(briefed_file(place, recipient))
    .map(|text| text.lines().map(str::to_owned).collect())
    .unwrap_or_default()
}

fn mark_briefed(place: &Path, recipient: &str, parts: &[String]) {
  if parts.is_empty() {
    return;
  }

  let file = briefed_file(place, recipient);
  let mut marks = briefed(place, recipient);

  marks.extend(parts.iter().cloned());

  let written = file
    .parent()
    .map_or(Ok(()), std::fs::create_dir_all)
    .and_then(|()| std::fs::write(&file, marks.into_iter().collect::<Vec<_>>().join("\n") + "\n"));

  if let Err(why) = written {
    eprintln!("agent-status: {}: {why}", file.display());
  }
}

fn tool_mark(tool: &str) -> String {
  format!("tool:{tool}")
}

fn lessons_mark(tool: &str) -> String {
  format!("lessons:{tool}")
}

fn briefed_whole(marks: &BTreeSet<String>, tool: &str) -> bool {
  marks.contains(&tool_mark(tool)) && marks.contains(&lessons_mark(tool))
}

/// What a read gave: what was asked, nothing there is to give, or no answer, which a later read may get.
#[derive(Debug, PartialEq, Eq)]
pub enum Reading<T> {
  Got(T),
  Nothing,
  Unread,
}

// A command's standard output, none where it fails or runs past the bound.
pub(super) async fn printed(command: &mut Command) -> Option<String> {
  let run = command.kill_on_drop(true).output();
  let output = tokio::time::timeout(Duration::from_secs(READ_SECONDS), run).await.ok()?.ok()?;

  output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// What a call of `tool` run as `command` gave: a refusal that says there is nothing to read is told apart from
/// a call that was not answered.
pub async fn reading(command: &mut Command, tool: &str) -> Reading<String> {
  answer_of(command, tool).await.unwrap_or(Reading::Unread)
}

// What a call gave, else why it was not answered: `timeout`, `unrun` or the exit status.
async fn answer_of(command: &mut Command, tool: &str) -> Result<Reading<String>, String> {
  let run = command.kill_on_drop(true).output();

  match tokio::time::timeout(Duration::from_secs(READ_SECONDS), run).await {
    Err(_) => Err("timeout".to_owned()),
    Ok(Err(_)) => Err("unrun".to_owned()),
    Ok(Ok(output)) if output.status.success() => {
      Ok(Reading::Got(String::from_utf8_lossy(&output.stdout).into_owned()))
    }
    Ok(Ok(output)) if nothing_to_ask(&String::from_utf8_lossy(&output.stderr), tool) => {
      Ok(Reading::Nothing)
    }
    Ok(Ok(output)) => Err(output.status.to_string()),
  }
}

/// The skill of a server, read from its service's deploy tree under `root` (the home's `.local/share`): of the
/// `SKILL.md` files standing in a `skills` folder of `bmo-<server>/deploy`, a few folders deep and never in its
/// tests, the one in the folder named for the service, `bmo-<server>`, else the tree's only one, its front matter
/// left out; none where the tree holds no such file, or several and none named for it.
pub fn skill_of(root: &Path, server: &str) -> Option<String> {
  if server.is_empty() || !server.chars().all(|one| one.is_ascii_alphanumeric() || one == '-' || one == '_')
  {
    return None;
  }

  let found = service_skill(&skills_in(&root.join(format!("bmo-{server}")).join("deploy")), server)?;
  skill_body(&found)
}

// The folder name a tool's own skill stands under, ahead of the tool's name.
const TOOL_SKILL: &str = "bmo-tools-";

/// The skill a tool carries of its own, `bmo-tools-<name>` among the skills of the deploy tree of the service that
/// registers it, under `root` (the home's `.local/share`), its front matter left out.
pub fn tool_skill_of(root: &Path, server: &str, tool: &str) -> Option<String> {
  let entry = tool.rsplit('/').next()?;

  if entry.is_empty() || !entry.chars().all(|one| one.is_ascii_alphanumeric() || one == '-' || one == '_') {
    return None;
  }

  let named = format!("{TOOL_SKILL}{entry}");
  let found = skills_in(&root.join(format!("bmo-{server}")).join("deploy"))
    .into_iter()
    .find(|file| folder_of(file) == Some(named.as_str()))?;

  skill_body(&found)
}

fn folder_of(skill: &Path) -> Option<&str> {
  skill.parent().and_then(Path::file_name).and_then(|folder| folder.to_str())
}

fn skill_body(found: &Path) -> Option<String> {
  let text = std::fs::read_to_string(found).ok()?;
  let body = match text.strip_prefix("---") {
    Some(rest) => rest.split_once("\n---").map(|(_, body)| body.trim_start_matches('-')).unwrap_or(rest),
    None => text.as_str(),
  };
  let body = body.trim();

  (!body.is_empty()).then(|| body.to_owned())
}

// Of the skills a deploy tree holds, the one a service's tools are briefed with: the one in the folder named for the
// service, else the only one; a tree holding several skills, none named for it, holds other agents' skills
// (a research agent's own, a bench's), none of which says how the service's tools are used.
fn service_skill(found: &[PathBuf], server: &str) -> Option<PathBuf> {
  let named = format!("bmo-{server}");
  // A tool's own skill says nothing of the service's other tools.
  let shared: Vec<&PathBuf> = found
    .iter()
    .filter(|file| !folder_of(file).is_some_and(|folder| folder.starts_with(TOOL_SKILL)))
    .collect();
  let own = shared.iter().find(|file| folder_of(file) == Some(named.as_str()));

  match (own, shared.as_slice()) {
    (Some(own), _) => Some((*own).clone()),
    (None, [only]) => Some((*only).clone()),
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

/// What a tool's brief is made of beside its lessons: the tool's own description and arguments, its own skill,
/// its manual, and its server's skill.
#[derive(Debug, Default)]
pub struct ToolText {
  pub own: Option<String>,
  pub tool_skill: Option<String>,
  pub manual: Option<String>,
  pub server: String,
  pub skill: Option<String>,
}

// The tool's own words in what a describe printed, its manual taken out with the label it stood under.
fn own_words(described: &str, manual: Option<&str>) -> Option<String> {
  let parts = match manual.and_then(|manual| described.split_once(manual)) {
    Some((before, after)) => {
      let before = before.trim_end();

      vec![before.strip_suffix("Manual:").unwrap_or(before), after]
    }
    None => vec![described],
  };
  let words: Vec<&str> = parts.into_iter().map(str::trim).filter(|part| !part.is_empty()).collect();

  (!words.is_empty()).then(|| words.join("\n\n"))
}

async fn tool_text(tool: &str) -> Reading<ToolText> {
  let mut describing = Command::new("bmo");
  let mut shaping = Command::new("bmo");

  describing.args(["use", tool, "--describe"]);
  shaping.args(["use", tool, "--describe", "--raw"]);

  let (described, raw) = tokio::join!(reading(&mut describing, tool), reading(&mut shaping, tool));
  let raw = match raw {
    Reading::Got(raw) => Some(raw),
    Reading::Nothing => None,
    Reading::Unread => return Reading::Unread,
  };
  let manual = raw
    .as_deref()
    .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
    .and_then(|shape| shape.get("manual").and_then(Value::as_str).map(|manual| manual.trim().to_owned()))
    .filter(|manual| !manual.is_empty());
  let own = match described {
    Reading::Got(printed) => own_words(&described_text(&printed), manual.as_deref()),
    Reading::Nothing => None,
    Reading::Unread => return Reading::Unread,
  };
  let server = skill_server(tool, raw.as_deref());
  let shared = std::env::home_dir().map(|home| home.join(".local/share"));
  let skill = shared.as_deref().and_then(|root| skill_of(root, &server));
  let tool_skill = shared.as_deref().and_then(|root| tool_skill_of(root, &server, tool));

  Reading::Got(ToolText {
    own,
    tool_skill,
    manual,
    server,
    skill,
  })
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
async fn lessons_of(situation: &str, env: &BTreeMap<String, String>) -> Reading<Vec<String>> {
  let asked = json!({ "situation": situation, "type": "tip,check", "status": "active", "limit": LESSONS })
    .to_string();
  let mut listing = Command::new("bmo");

  listing.args(["use", "bmo/brain_list", "--json", &asked]);
  lessons_read(&mut listing, env).await
}

/// The lessons `command`, a `bmo/brain_list` call, gives. A read that failed or printed no listing is left as a
/// line naming its cause in `CUT_FILE`, never what was printed or asked.
pub async fn lessons_read(command: &mut Command, env: &BTreeMap<String, String>) -> Reading<Vec<String>> {
  let cause = match answer_of(command, "bmo/brain_list").await {
    Ok(Reading::Got(answer)) => match lessons_in(&answer) {
      Some(lessons) => return Reading::Got(lessons),
      None => "unreadable".to_owned(),
    },
    Ok(_) => return Reading::Nothing,
    Err(cause) => cause,
  };

  append_line(env, CUT_FILE, &format!("{} bmo/brain_list {cause}\n", crate::now_ms()));

  Reading::Unread
}

/// The lessons a `bmo/brain_list` answer holds, as `bmo use` prints it: the brain's own `memories` first, then the
/// platform's shared ones under its `base`, each a line and three in all; none where it reads as no such answer.
pub fn lessons_in(printed: &str) -> Option<Vec<String>> {
  let answer = serde_json::from_str::<Value>(printed).ok()?;
  let own = answer.get("memories")?.as_array()?;
  let base = answer.get("base").and_then(Value::as_array);

  Some(
    own
      .iter()
      .chain(base.into_iter().flatten())
      .filter_map(|row| row.get("text").and_then(Value::as_str))
      .filter(|text| !text.trim().is_empty())
      .map(|text| format!("- {}", text.trim()))
      .take(LESSONS as usize)
      .collect(),
  )
}

// How long after a reading began it is taken to be under way, and one that fell short is not made again.
const ASKING: Duration = Duration::from_secs(60);

// The file standing from when a recipient's brief of a tool is read until all of it was.
fn asking_file(place: &Path, recipient: &str, tool: &str) -> PathBuf {
  place
    .join("tool-briefs")
    .join(format!("{}.{}.asking", session_name(recipient), session_name(tool)))
}

// How the claim on the reading of a tool's brief stands for a call.
enum Claim {
  // Nobody read it yet.
  First,
  UnderWay,
  // An earlier reading did not get all of it.
  Again,
}

fn claim(place: &Path, recipient: &str, tool: &str) -> Claim {
  let file = asking_file(place, recipient, tool);
  let age = std::fs::metadata(&file)
    .and_then(|held| held.modified())
    .map(|at| at.elapsed().unwrap_or_default());

  if age.as_ref().is_ok_and(|age| *age < ASKING) {
    return Claim::UnderWay;
  }

  let _ = std::fs::remove_file(&file);
  let claimed = file.parent().is_some_and(|folder| std::fs::create_dir_all(folder).is_ok())
    && std::fs::File::create_new(&file).is_ok();

  match (claimed, age) {
    (false, _) => Claim::UnderWay,
    (true, Err(_)) => Claim::First,
    (true, Ok(_)) => Claim::Again,
  }
}

/// The claim on a call's brief given up, once all of it was read.
pub(super) fn release(place: &Path, payload: &Value) {
  if let Some(tool) = tool_named(payload) {
    let _ = std::fs::remove_file(asking_file(place, &behind::recipient(payload), &tool));
  }
}

/// What was read for a call's brief; a part not asked for stands as unread.
#[derive(Debug)]
pub struct Parts {
  pub tool: Reading<ToolText>,
  pub lessons: Reading<Vec<String>>,
}

// A piece on its way to the pile, or one already waiting there that this call asks for.
enum Ordered {
  New {
    text: String,
    book: String,
    section: usize,
  },
  Waiting(Waiting),
}

impl Ordered {
  fn text(&self) -> &str {
    match self {
      Self::New { text, .. } => text,
      Self::Waiting(waiting) => &waiting.text,
    }
  }
}

fn new_pieces(title: &str, text: &str, book: &str, entry: &str) -> Vec<Ordered> {
  brief_pieces::pieces(title, text, entry)
    .into_iter()
    .map(|piece| Ordered::New {
      text: piece.text(),
      book: book.to_owned(),
      section: piece.section,
    })
    .collect()
}

// A shared text's pieces, what a call of `entry` needs first and the rest: its preamble and the sections that
// name the tool, those naming it most first; the whole in its own order where none names it.
fn book_pieces(title: &str, text: &str, book: &str, entry: &str) -> (Vec<Ordered>, Vec<Ordered>) {
  let mut pieces = brief_pieces::pieces(title, text, entry);
  let any_named = pieces.iter().any(|piece| piece.named > 0);
  let rest = if any_named {
    let (mut first, rest): (Vec<_>, Vec<_>) =
      pieces.into_iter().partition(|piece| piece.preamble || piece.named > 0);

    first.sort_by_key(|piece| (!piece.preamble, Reverse(piece.named)));
    pieces = first;
    rest
  } else {
    Vec::new()
  };
  let ordered = |pieces: Vec<brief_pieces::Piece>| {
    pieces
      .into_iter()
      .map(|piece| Ordered::New {
        text: piece.text(),
        book: book.to_owned(),
        section: piece.section,
      })
      .collect()
  };

  (ordered(pieces), ordered(rest))
}

// Of a book's waiting pieces, those of the sections that name the tool, those naming it most first.
fn waiting_named(waiting: &mut Vec<Waiting>, book: &str, entry: &str) -> Vec<Ordered> {
  let mut named: BTreeMap<usize, usize> = BTreeMap::new();

  for piece in waiting.iter().filter(|piece| piece.brief.book == book) {
    // The head line names the server, which may be the tool's name too.
    let body = piece.text.split_once('\n').map_or("", |(_, body)| body);

    *named.entry(piece.brief.section).or_default() += brief_pieces::named(body, entry);
  }

  let count = |piece: &Waiting| named.get(&piece.brief.section).copied().unwrap_or_default();
  let (mut due, others): (Vec<_>, Vec<_>) = std::mem::take(waiting)
    .into_iter()
    .partition(|piece| piece.brief.book == book && count(piece) > 0);

  *waiting = others;
  due.sort_by_key(|piece| (Reverse(count(piece)), piece.brief.section));
  due.into_iter().map(Ordered::Waiting).collect()
}

fn hash_book(text: &str) -> String {
  format!("book:{:x}", Sha256::digest(text.as_bytes()))
}

// Leaves or ranks the pieces in order: the first ones one hook holds go with it, `early` of them ahead of the
// rest of its manuals, and what follows waits behind everything else. Answers the books that were not stored.
fn store(place: &Path, recipient: &str, ordered: Vec<Ordered>, early: usize) -> BTreeSet<String> {
  let mut unstored = BTreeSet::new();
  let mut used = 0;
  let mut full = false;

  for (at, piece) in ordered.into_iter().enumerate() {
    let cost = units(piece.text()) + if used == 0 { 0 } else { 2 };

    full = full || used + cost > hook_text::limit();

    let rank = match (full, at < early) {
      (true, _) => Rank::Later,
      (false, true) => Rank::Head,
      (false, false) => Rank::Needed,
    };

    if !full {
      used += cost;
    }

    match piece {
      Ordered::New {
        text,
        book,
        section,
      } => {
        let left = Left {
          key: None,
          hand_key: None,
          text,
          brief: Some(Brief {
            book: book.clone(),
            section,
            rank,
          }),
          news: false,
        };

        if let Err(why) = behind::leave(place, recipient, &left) {
          eprintln!("agent-status: {why}");
          unstored.insert(book);
        }
      }
      Ordered::Waiting(waiting) => behind::say_unleft(behind::rank(&waiting, rank)),
    }
  }

  unstored
}

/// Leaves in the recipient's pile what of a call's brief it was not handed yet, in the order a call needs it:
/// the lessons, the tool's own words, what of its manual and its server's skill the tool needs, then the rest.
/// A part is marked once its pieces are stored, and one that was not read is left unmarked.
pub fn leave_parts(place: &Path, payload: &Value, parts: Parts) {
  let Some(tool) = tool_named(payload) else { return };
  let recipient = behind::recipient(payload);
  let entry = tool.rsplit('/').next().unwrap_or(&tool);
  let lock = place.join("tool-briefs").join(format!("{}.lock", session_name(&recipient)));
  let _held = match hold_waiting(&lock) {
    Ok(held) => held,
    Err(why) => {
      eprintln!("agent-status: {}: {why}", lock.display());
      return;
    }
  };
  let marks = briefed(place, &recipient);
  let (mut ordered, mut after, mut owed) = (Vec::new(), Vec::new(), Vec::new());

  if !marks.contains(&lessons_mark(&tool)) && parts.lessons != Reading::Unread {
    let book = lessons_mark(&tool);

    if let Reading::Got(lessons) = &parts.lessons {
      for lesson in lessons {
        ordered.extend(new_pieces(&format!("Lesson kept for {tool}"), lesson, &book, entry));
      }
    }

    owed.push((book.clone(), vec![book]));
  }

  let mut early = ordered.len();

  if !marks.contains(&tool_mark(&tool)) && !matches!(parts.tool, Reading::Unread) {
    let mut books = vec![tool_mark(&tool)];

    if let Reading::Got(text) = parts.tool {
      let mut waiting = behind::waiting_briefs(place, &recipient);

      // What this call needs goes ahead of what an earlier one still waits for.
      for piece in waiting.iter().filter(|piece| piece.brief.rank == Rank::Needed) {
        behind::say_unleft(behind::rank(piece, Rank::Later));
      }

      if let Some(own) = &text.own {
        ordered.extend(new_pieces(&format!("How {tool} is used"), own, &tool_mark(&tool), entry));
        early = ordered.len();
      }

      // In its own order, ahead of the manual: it is about this tool throughout.
      if let Some(skill) = &text.tool_skill {
        let book = format!("book:tool-skill:{entry}");

        if !marks.contains(&book) {
          ordered.extend(new_pieces(&format!("The skill of {tool}"), skill, &book, entry));
          early = ordered.len();
          books.push(book);
        }
      }

      let shared = [
        text
          .manual
          .map(|manual| (hash_book(&manual), format!("Manual of the {} tools", text.server), manual)),
        text.skill.map(|skill| {
          let server = &text.server;

          (format!("book:skill:{server}"), format!("How the {server} tools are used"), skill)
        }),
      ];

      for (book, title, words) in shared.into_iter().flatten() {
        if marks.contains(&book) {
          ordered.extend(waiting_named(&mut waiting, &book, entry));
        } else {
          let (first, rest) = book_pieces(&title, &words, &book, entry);

          ordered.extend(first);
          after.extend(rest);
          books.push(book);
        }
      }
    }

    owed.push((tool_mark(&tool), books));
  }

  ordered.append(&mut after);

  let unstored = &store(place, &recipient, ordered, early);
  let stored: Vec<String> = owed
    .into_iter()
    .flat_map(|(part, books)| {
      let whole = books.iter().all(|book| !unstored.contains(book));

      books
        .into_iter()
        .filter(move |book| !unstored.contains(book) && (whole || *book != part))
    })
    .collect();

  mark_briefed(place, &recipient, &stored);
}

/// Reads what of a call's brief its recipient was not handed yet and leaves it in the pile; whether it now has
/// all of it.
pub(super) async fn read_and_leave(place: &Path, payload: &Value, env: &BTreeMap<String, String>) -> bool {
  let Some(tool) = tool_named(payload) else { return true };
  let recipient = behind::recipient(payload);
  let marks = briefed(place, &recipient);

  if briefed_whole(&marks, &tool) {
    return true;
  }

  let situation = situation_of(&tool, payload);
  let (text, lessons) = tokio::join!(
    async { if marks.contains(&tool_mark(&tool)) { Reading::Unread } else { tool_text(&tool).await } },
    async {
      if marks.contains(&lessons_mark(&tool)) {
        Reading::Unread
      } else {
        lessons_of(&situation, env).await
      }
    }
  );

  leave_parts(
    place,
    payload,
    Parts {
      tool: text,
      lessons,
    },
  );

  briefed_whole(&briefed(place, &recipient), &tool)
}

fn answered(context: &str) -> String {
  json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "additionalContext": context } })
    .to_string()
}

/// The brief a call is handed, as the hook's JSON answer: what of the tool's lessons, manual and server's skill
/// its caller was not handed yet, as far as one hook holds it, and none where nothing waits for it. The first
/// reading is waited for, except in a live talk's place, `behind` naming the binary its reads go on in; a
/// subagent's call waits there too. What a reading did not get is read again behind, in any place.
pub async fn brief(
  place: &Path,
  payload: &Value,
  env: &BTreeMap<String, String>,
  behind: Option<&Path>,
) -> Option<String> {
  let waits = behind.is_none() || payload.get("agent_id").is_some();

  handed::check(place, env, payload, false);

  if let Some(tool) = tool_named(payload) {
    let recipient = behind::recipient(payload);

    if !briefed_whole(&briefed(place, &recipient), &tool) {
      match claim(place, &recipient, &tool) {
        Claim::UnderWay => {}
        Claim::First if waits => {
          if read_and_leave(place, payload, env).await {
            release(place, payload);
          }
        }
        Claim::First | Claim::Again => {
          let binary = behind.unwrap_or(Path::new(OWN_PROGRAM));

          behind::spawn(binary, place, env, &recipient, Read::Brief(payload.clone()));
        }
      }
    }
  }

  let mut context = HookText::default();

  behind::collect(place, payload, &mut context);
  behind::collect_later(place, payload, &mut context);

  let marks = context.marks().clone();
  let text = context.text()?;

  handed::note(place, payload, "", &text, &marks);

  Some(answered(&text))
}
