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

/// A line that names what is not agency's and still stands, by words of that line, with the reason.
#[derive(Deserialize)]
struct Exception {
  text: String,
  why: String,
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
  served: Regex,
  bare: Regex,
}

impl Names {
  fn new() -> Self {
    let shape = |pattern: &str| Regex::new(pattern).unwrap();

    Self {
      called: shape(r"mcp__([a-z0-9-]+)__([a-z0-9_]+)"),
      tagged: shape(r"\[([a-z]+(?:-[a-z]+)*)(?::[^\]\n]*)?\](?:[^(]|$)"),
      served: shape(r"^([a-z][a-z0-9-]*/[a-z0-9_]+)$"),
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
    }

    for (event, span) in Parser::new(text).into_offset_iter() {
      let Event::Code(code) = event else {
        continue;
      };
      let line = line_of(span.start);
      let mut words = code.split_whitespace();
      let Some(first) = words.next() else {
        continue;
      };

      if first == "bmo" {
        match words.next() {
          Some("use") => {
            if let Some(tool) = words.find(|word| self.served.is_match(word)) {
              add(line, "tool", tool.to_owned());
            }
          }
          Some("job") => {
            if let Some(verb) = words.next() {
              add(line, "command", format!("bmo job {verb}"));
            }
          }
          Some(verb) if !verb.starts_with('-') => add(line, "command", format!("bmo {verb}")),
          _ => {}
        }
      } else if self.served.is_match(first) {
        add(line, "tool", first.to_owned());
      } else if self.bare.is_match(first) {
        add(line, "tool", first.to_owned());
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

      if ours.exceptions.iter().any(|one| here.contains(&one.text)) {
        unused.retain(|one| !here.contains(&one.text));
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
  let text = "# Page\n\nAsked to translate, use `gate/translate`.\n[deploy]: tell, then `bmo job ask`.\n";
  let found: Vec<(usize, String)> = Names::new()
    .of(text)
    .into_iter()
    .filter(|said| !ours().has(said))
    .map(|said| (said.line, said.name))
    .collect();

  for said in [(3, "gate/translate"), (4, "deploy"), (4, "bmo job ask")] {
    assert!(found.contains(&(said.0, said.1.to_owned())), "{said:?}: {found:?}");
  }
}
