//! The people of a live talk (docs/agent-control.md, 「The step recall」): who the brain says may be called what in
//! the talk's room, kept in the place as the last ask answered it, and what of it a session is still to be
//! handed: at the opening the lines of those who have one, later the ones that changed and those of a name said.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use agent_host::disk::publish_bytes;
use bmo_brain_client::{AddressLine, AddressedPerson, naming};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::step_recall::Subject;
use super::tool_brief::session_name;

/// The line what is handed about people stands under.
pub const HEAD: &str = "How to address people here. Use these forms of address and manners of speaking from your \
                        very first word, and never say these notes in the room.";

/// The most characters the people handed at the opening run to.
pub const OPENING_CHARS: usize = 4_000;

/// The rooms a list was read for: its one room, or several, which the brain reads as no room.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Heard {
  Room(String),
  Several,
}

impl Heard {
  /// What the brain's tool reads the people by among these subjects; none where they name no room.
  pub fn of(subjects: &[Subject]) -> Option<Self> {
    let mut rooms = subjects.iter().filter(|subject| subject.kind == "room");
    let first = rooms.next()?;

    Some(match rooms.next() {
      Some(_) => Self::Several,
      None => Self::Room(first.key.clone()),
    })
  }
}

/// The people as an ask answered them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Listed {
  pub heard: Heard,
  pub people: Vec<AddressedPerson>,
}

/// What a session was told of the people under the key it holds them by.
#[derive(Debug, Default, Deserialize, Serialize)]
pub struct Told {
  key: String,
  opened: Vec<Heard>,
  // The rows handed of each person, by the person's key; an edited row comes under a new id.
  rows: BTreeMap<String, BTreeSet<i64>>,
  // The names it was told to ask about.
  asked: BTreeSet<String>,
}

fn file(place: &Path, session: &str) -> PathBuf {
  place.join("step-recall").join(format!("{}.people.json", session_name(session)))
}

impl Listed {
  /// The people of a `bmo/brain_recall` answer to `ask`; none where the answer holds no readable list.
  pub fn of(ask: &Value, answer: &Value) -> Option<Self> {
    let subjects = Vec::<Subject>::deserialize(&ask["subjects"]).ok()?;

    Some(Self {
      heard: Heard::of(&subjects)?,
      people: Vec::<AddressedPerson>::deserialize(answer.get("people")?).ok()?,
    })
  }

  /// Puts the list in the place for the session, in place of the one before.
  pub fn keep(&self, place: &Path, session: &str) {
    let file = file(place, session);
    let written = file
      .parent()
      .map_or(Ok(()), std::fs::create_dir_all)
      .and_then(|()| serde_json::to_vec(self).map_err(std::io::Error::other))
      .and_then(|bytes| publish_bytes(&file, &bytes));

    if let Err(why) = written {
      eprintln!("agent-status: {}: {why}", file.display());
    }
  }

  pub fn read(place: &Path, session: &str) -> Option<Self> {
    serde_json::from_slice(&std::fs::read(file(place, session)).ok()?).ok()
  }

  /// What the session is still to be told, marked as told: the opening's people or the rows changed since, then
  /// what the names in `said` call for. None where nothing is due.
  pub fn hand(&self, told: &mut Told, said: Option<&str>) -> Option<String> {
    let holders = self.holders();
    let mut entries = Vec::new();

    if told.opened.contains(&self.heard) {
      for person in &self.people {
        if told.rows.contains_key(&person.key) {
          entries.extend(told.take(person, &holders));
        }
      }
    } else {
      told.opened.push(self.heard.clone());

      let mut room = OPENING_CHARS;

      for person in self.people.iter().filter(|person| !person.lines.is_empty()) {
        let Some(left) = room.checked_sub(entry(person, &person.lines, &holders).chars().count()) else {
          break;
        };

        room = left;
        entries.extend(told.take(person, &holders));
      }
    }

    if let Some(said) = said {
      entries.extend(told.named(said, &holders));
    }

    (!entries.is_empty()).then(|| format!("{HEAD}\n{}", entries.join("\n")))
  }

  // Who goes by each name, case aside.
  fn holders(&self) -> Holders<'_> {
    let mut holders = Holders::new();

    for person in &self.people {
      for name in &person.names {
        let held = holders.entry(name.to_lowercase()).or_insert_with(|| (name, Vec::new()));

        if !held.1.iter().any(|known| known.key == person.key) {
          held.1.push(person);
        }
      }
    }

    holders
  }
}

// Each name folded, with the name as written and the people who go by it.
type Holders<'a> = BTreeMap<String, (&'a str, Vec<&'a AddressedPerson>)>;

fn entry(person: &AddressedPerson, lines: &[AddressLine], holders: &Holders<'_>) -> String {
  let names: Vec<String> = person
    .names
    .iter()
    .map(|name| match holders.get(&name.to_lowercase()) {
      Some((_, people)) if people.len() > 1 => format!("{name} (another person goes by it too)"),
      _ => name.clone(),
    })
    .collect();
  let said = if lines.is_empty() {
    "no form of address is set".to_owned()
  } else {
    lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join(" / ")
  };

  format!("- {}: {said}", names.join(", "))
}

impl Told {
  /// Forgets what was told where the session holds it by another key now, a compaction having taken it.
  pub fn under(&mut self, key: String) {
    if self.key != key {
      *self = Self {
        key,
        ..Self::default()
      };
    }
  }

  // The entry of the person's rows not handed yet.
  fn take(&mut self, person: &AddressedPerson, holders: &Holders<'_>) -> Option<String> {
    let handed = self.rows.get(&person.key);
    let new: Vec<AddressLine> = person
      .lines
      .iter()
      .filter(|line| handed.is_none_or(|ids| !ids.contains(&line.id)))
      .cloned()
      .collect();

    if new.is_empty() {
      return None;
    }

    self.rows.entry(person.key.clone()).or_default().extend(new.iter().map(|line| line.id));

    Some(entry(person, &new, holders))
  }

  // What the names said call for: a person's rows, or for a name several go by, once, all of them to ask
  // between.
  fn named(&mut self, said: &str, holders: &Holders<'_>) -> Vec<String> {
    let found: Vec<_> = holders.iter().filter(|(_, (name, _))| naming::says(said, name)).collect();
    let mut entries = Vec::new();

    for (folded, (name, people)) in &found {
      // A name said as part of a longer one said is that longer one's.
      if found.iter().any(|(other, _)| other != folded && other.contains(folded.as_str())) {
        continue;
      }

      if let [person] = people.as_slice() {
        entries.extend(self.take(person, holders));
      } else if people.iter().any(|person| !person.lines.is_empty()) && self.asked.insert((*folded).clone())
      {
        entries.push(format!(
          "More than one person goes by {name}. Do not choose between them: ask briefly who is meant."
        ));

        for person in people {
          self
            .rows
            .entry(person.key.clone())
            .or_default()
            .extend(person.lines.iter().map(|line| line.id));
          entries.push(entry(person, &person.lines, holders));
        }
      }
    }

    entries
  }
}
