//! Agency's own texts name only what agency has: a tool, a `bmo` command or a line's tag outside
//! `policy/app-guidance.toml` belongs to an app, which says it in a piece of its own (docs/prompt-layers.md,
//! 「What an app says」).

use std::path::{Path, PathBuf};

use pulldown_cmark::{Event, Parser};
use regex::Regex;
use serde::Deserialize;

#[derive(Deserialize)]
struct Ours {
  tools: Vec<String>,
  commands: Vec<String>,
  tags: Vec<String>,
  fields: Vec<String>,
  #[serde(default, rename = "exception")]
  exceptions: Vec<Exception>,
}

/// A name that is not agency's and still stands: in this file, inside these words, for this reason.
#[derive(Deserialize)]
struct Exception {
  file: String,
  text: String,
  why: String,
}

impl Exception {
  fn covers(&self, file: &str, line: &str, said: &Said) -> bool {
    let last = said.name.rsplit('/').next().unwrap_or_default();

    self.file == file && self.text.contains(last) && line.contains(&self.text)
  }
}

/// A name a text says, on the line that says it.
#[derive(Debug)]
struct Said {
  line: usize,
  kind: &'static str,
  name: String,
}

struct Names {
  called: Regex,
  tagged: Regex,
  word: Regex,
  served: Regex,
  bare: Regex,
}

impl Names {
  fn new() -> Self {
    let shape = |pattern: &str| Regex::new(pattern).unwrap();

    Self {
      called: shape(r"mcp__([a-z0-9-]+)__([a-z0-9_]+)"),
      tagged: shape(r"\[([a-z]+(?:-[a-z]+)*)(?::[^\]\n]*)?\](?:[^(]|$)"),
      // A whole word, paths and file names among them, so that no part of one reads as a tool's name.
      word: shape(r"[A-Za-z0-9_./-]+"),
      served: shape(r"^[a-z][a-z0-9-]*/[a-z0-9_]+$"),
      bare: shape(r"^[a-z]+(?:_[a-z0-9]+)+$"),
    }
  }

  fn of(&self, text: &str) -> Vec<Said> {
    let line_of = |at: usize| text[..at].matches('\n').count() + 1;
    let mut said = Vec::new();
    let mut add = |line, kind, name: String| said.push(Said { line, kind, name });

    for (at, line) in text.lines().enumerate() {
      for found in self.called.captures_iter(line) {
        add(at + 1, "tool", format!("{}/{}", &found[1], &found[2]));
      }

      for found in self.tagged.captures_iter(line) {
        add(at + 1, "tag", found[1].to_owned());
      }

      for found in self.word.find_iter(line) {
        let word = found.as_str().trim_end_matches(['.', '-']);

        if self.served.is_match(word) || self.bare.is_match(word) {
          add(at + 1, "tool", word.to_owned());
        }
      }
    }

    for (event, span) in Parser::new(text).into_offset_iter() {
      let Event::Code(code) = event else {
        continue;
      };
      let mut words = code.split_whitespace();

      if words.next() != Some("bmo") {
        continue;
      }

      let command = match words.next() {
        Some("job") => words.next().map(|verb| format!("bmo job {verb}")),
        Some(verb) if !verb.starts_with('-') => Some(format!("bmo {verb}")),
        _ => None,
      };

      if let Some(command) = command {
        add(line_of(span.start), "command", command);
      }
    }

    said
  }
}

impl Ours {
  fn has(&self, said: &Said) -> bool {
    match said.kind {
      // Agency's tools stand under its own server and under the tool host's.
      "tool" => {
        let name = said.name.strip_prefix("agency/").or_else(|| said.name.strip_prefix("bmo/"));
        let name = name.unwrap_or(&said.name).to_owned();

        self.tools.contains(&name) || self.fields.contains(&name)
      }
      "command" => self.commands.contains(&said.name),
      _ => self.tags.contains(&said.name),
    }
  }
}

fn root() -> &'static Path {
  Path::new(crate::ROOT)
}

fn markdown_under(folder: &str, found: &mut Vec<PathBuf>) {
  for entry in std::fs::read_dir(root().join(folder)).unwrap() {
    let path = entry.unwrap().path();
    let within = path.strip_prefix(root()).unwrap().to_str().unwrap().to_owned();

    // The plugin's skills are placed over at a deployment, from the repository that writes them.
    if path.is_dir() && !within.ends_with("/plugin") {
      markdown_under(&within, found);
    } else if path.extension().is_some_and(|kind| kind == "md") {
      found.push(path);
    }
  }
}

/// Every text of agency's that an agent is told, under the name it is reported by.
fn texts() -> Vec<(String, String)> {
  let mut files = Vec::new();

  markdown_under("prompts", &mut files);
  markdown_under("skills", &mut files);

  for tool in std::fs::read_dir(root().join("tools")).unwrap() {
    let manual = tool.unwrap().path().join("manual.md");

    if manual.is_file() {
      files.push(manual);
    }
  }

  let mut texts: Vec<(String, String)> = files
    .iter()
    .map(|path| {
      let name = path.strip_prefix(root()).unwrap().display().to_string();

      (name, std::fs::read_to_string(path).unwrap())
    })
    .collect();

  texts.push((
    "policy/chat-line.toml, [tools] paragraph".into(),
    policy::chat_line::CHAT_LINE.tools.paragraph.clone(),
  ));
  texts.sort();
  texts
}

fn ours() -> Ours {
  toml::from_str(&std::fs::read_to_string(root().join("policy/app-guidance.toml")).unwrap()).unwrap()
}

#[test]
fn agencys_texts_name_no_tool_command_or_tag_of_an_app() {
  let ours = ours();
  let names = Names::new();
  let mut unused: Vec<&Exception> = ours.exceptions.iter().collect();
  let mut foreign = Vec::new();

  for (file, text) in texts() {
    let lines: Vec<&str> = text.lines().collect();

    for said in names.of(&text).into_iter().filter(|said| !ours.has(said)) {
      let here = lines[said.line - 1];
      let covering = ours.exceptions.iter().find(|one| one.covers(&file, here, &said));

      if let Some(covering) = covering {
        unused.retain(|one| !std::ptr::eq(*one, covering));
      } else {
        foreign.push(format!("{file}:{}: {} `{}`", said.line, said.kind, said.name));
      }
    }
  }

  assert!(
    foreign.is_empty(),
    "a text of agency's names what is not agency's: move it to the app's own piece, or name it in \
     policy/app-guidance.toml with the reason (docs/prompt-layers.md)\n{}",
    foreign.join("\n")
  );

  let unused: Vec<String> = unused.iter().map(|one| format!("{}: {}", one.text, one.why)).collect();

  assert!(unused.is_empty(), "no line needs these exceptions:\n{}", unused.join("\n"));
}

#[test]
fn a_sentence_of_an_app_is_found_on_its_line() {
  let text = "# Page\n\nAsked to translate, use gate/translate unless told to do it yourself.\n\
              [deploy]: read brain_unconsolidated, then `bmo job done`.\n";
  let ours = ours();
  let found: Vec<(usize, String)> = Names::new()
    .of(text)
    .into_iter()
    .filter(|said| !ours.has(said))
    .map(|said| (said.line, said.name))
    .collect();

  for (line, name) in
    [(3, "gate/translate"), (4, "deploy"), (4, "brain_unconsolidated"), (4, "bmo job done")]
  {
    assert!(found.contains(&(line, name.to_owned())), "{line} {name}: {found:?}");
  }
}

#[test]
fn an_exception_covers_its_own_words_in_its_own_file_alone() {
  let ours = ours();
  let said = Said {
    line: 1,
    kind: "tool",
    name: "bmo/say".into(),
  };
  let exception = ours.exceptions.iter().find(|one| one.text.contains("bmo/say")).unwrap();
  let line = format!("- Where work overlaps, {} and go on.", exception.text);

  assert!(exception.covers(&exception.file, &line, &said), "{line}");
  assert!(!exception.covers("prompts/agents/chat/system.md", &line, &said));
  assert!(!exception.covers(&exception.file, "- Answer it with `bmo/say`.", &said));
}
