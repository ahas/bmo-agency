//! A long text of a tool brief cut into pieces a hook can hand one by one (docs/agent-control.md, 「The tool
//! brief」): by its sections, and a long section at a block's end, a line's end or a character.

use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, Parser, Tag};

use super::hook_text::units;

/// The most one piece takes, its head line among it.
pub const PIECE_UNITS: usize = 3_000;

/// One piece: the section it is of, whether that section stands ahead of the first level-2 heading, how often
/// the section names the tool asked for, and its words under their head line.
#[derive(Debug)]
pub struct Piece {
  pub section: usize,
  pub preamble: bool,
  pub named: usize,
  pub head: String,
  pub body: String,
}

impl Piece {
  pub fn text(&self) -> String {
    format!("{}{}", self.head, self.body)
  }
}

// Where the text's sections and top-level blocks begin.
#[derive(Default)]
struct Outline {
  sections: Vec<usize>,
  blocks: Vec<usize>,
  first_second_level: Option<usize>,
}

fn outline(text: &str) -> Outline {
  let mut outline = Outline::default();
  let mut depth = 0_usize;

  for (event, range) in Parser::new(text).into_offset_iter() {
    if depth == 0 && !matches!(event, Event::End(_)) {
      outline.blocks.push(range.start);

      if let Event::Start(Tag::Heading { level, .. }) = &event
        && matches!(level, HeadingLevel::H1 | HeadingLevel::H2)
      {
        outline.sections.push(range.start);

        if *level == HeadingLevel::H2 {
          outline.first_second_level.get_or_insert(range.start);
        }
      }
    }

    match event {
      Event::Start(_) => depth += 1,
      Event::End(_) => depth -= 1,
      _ => {}
    }
  }

  outline
}

/// How often `text` names `entry` as a word of its own.
pub fn named(text: &str, entry: &str) -> usize {
  let part_of_name = |one: char| one.is_ascii_alphanumeric() || one == '_';

  if entry.is_empty() {
    return 0;
  }

  text
    .match_indices(entry)
    .filter(|(at, _)| {
      !text[..*at].ends_with(part_of_name) && !text[at + entry.len()..].starts_with(part_of_name)
    })
    .count()
}

// The bytes of `text` from its start that take no more than `room` units.
fn fitting(text: &str, room: usize) -> usize {
  let mut used = 0;

  text
    .char_indices()
    .find(|(_, one)| {
      used += one.len_utf16();
      used > room
    })
    .map_or(text.len(), |(at, _)| at)
}

// A section's span cut into spans of at most `room` units.
fn cut(text: &str, section: Range<usize>, blocks: &[usize], room: usize) -> Vec<Range<usize>> {
  let mut spans = Vec::new();
  let mut from = section.start;

  while from < section.end {
    let rest = &text[from..section.end];
    let fits = fitting(rest, room);
    let length = if fits == rest.len() {
      fits
    } else {
      let block = blocks.iter().rev().find(|at| **at > from && **at <= from + fits).map(|at| at - from);

      block.or_else(|| rest[..fits].rfind('\n').map(|at| at + 1)).unwrap_or(fits)
    };

    spans.push(from..from + length);
    from += length;
  }

  spans
}

fn head(title: &str, part: usize, parts: usize) -> String {
  if parts == 1 {
    format!("{title}:\n")
  } else if part < parts {
    format!("{title} (part {part} of {parts}, more follows):\n")
  } else {
    format!("{title} (part {part} of {parts}):\n")
  }
}

/// The pieces of a text under `title`, their bodies joined the text itself; `entry` is the tool's name its
/// sections are counted for.
pub fn pieces(title: &str, text: &str, entry: &str) -> Vec<Piece> {
  let outline = outline(text);
  let longest_head = format!("{title} (part 9999 of 9999, more follows):\n");
  let room = PIECE_UNITS.saturating_sub(units(&longest_head)).max(2);
  let mut starts = vec![0];

  starts.extend(outline.sections.iter().copied().filter(|at| *at > 0));

  let ends = starts.iter().copied().skip(1).chain([text.len()]);
  let spans: Vec<(usize, Range<usize>, Range<usize>)> = starts
    .iter()
    .copied()
    .zip(ends)
    .enumerate()
    .flat_map(|(section, (start, end))| {
      cut(text, start..end, &outline.blocks, room)
        .into_iter()
        .map(move |span| (section, start..end, span))
    })
    .collect();
  let parts = spans.len();

  spans
    .into_iter()
    .enumerate()
    .map(|(at, (section, whole, span))| Piece {
      section,
      preamble: outline.first_second_level.is_none_or(|second| whole.start < second),
      named: named(&text[whole], entry),
      head: head(title, at + 1, parts),
      body: text[span].to_owned(),
    })
    .collect()
}
