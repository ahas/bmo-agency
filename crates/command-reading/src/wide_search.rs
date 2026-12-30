//! A search over the whole machine, refused before it starts (docs/live-claude-guard.md, 「A search over the
//! whole machine is refused」): a program that walks folders, pointed at the home, a folder above it or a
//! `*` standing directly in one of those, with no depth that keeps it shallow.
//!
//! Each program's options are read by the few facts its own entry states: no library reads the command lines
//! of other programs.

use super::reading::{Run, expand_assigned, program_of, shortly};
use super::records::INNER_TEXT_DEPTH;
use super::shell;
use super::writes::{Standing, handed_text, resolved, within};

/// The deepest a limited search may go and still be let through.
const SHALLOW: u32 = 3;

struct Searcher {
  names: &'static [&'static str],
  /// Short options that take a value, attached or as the next word.
  valued_letters: &'static str,
  /// Long options that take a value, after `=` or as the next word.
  valued_words: &'static [&'static str],
  depth: &'static [&'static str],
  reach: fn(&Args) -> Reach,
}

/// What a command line asks its program to walk.
enum Reach {
  Nothing,
  /// The named paths, or the standing folder where there are none.
  Walks(Vec<String>),
}

const FIND: Searcher = Searcher {
  names: &["find"],
  valued_letters: "",
  valued_words: &[],
  depth: &["-maxdepth"],
  reach: |args| Reach::Walks(args.positional.clone()),
};

const FD: Searcher = Searcher {
  names: &["fd", "fdfind"],
  valued_letters: "deEtSocj",
  valued_words: &[
    "--max-depth",
    "--maxdepth",
    "--min-depth",
    "--exact-depth",
    "--extension",
    "--exclude",
    "--type",
    "--size",
    "--owner",
    "--color",
    "--threads",
    "--max-results",
    "--changed-within",
    "--changed-before",
    "--ignore-file",
    "--search-path",
    "--base-directory",
    "--format",
  ],
  depth: &["-d", "--max-depth", "--maxdepth", "--exact-depth"],
  reach: |args| {
    let mut paths = args.values(&["--search-path", "--base-directory"]);

    // The first word is the pattern.
    paths.extend(args.positional.iter().skip(1).cloned());
    Reach::Walks(paths)
  },
};

const RG: Searcher = Searcher {
  names: &["rg"],
  valued_letters: "efEmjgdtTABCMr",
  valued_words: &[
    "--regexp",
    "--file",
    "--pre",
    "--pre-glob",
    "--dfa-size-limit",
    "--encoding",
    "--engine",
    "--max-count",
    "--regex-size-limit",
    "--threads",
    "--glob",
    "--iglob",
    "--ignore-file",
    "--max-depth",
    "--maxdepth",
    "--max-filesize",
    "--type",
    "--type-not",
    "--type-add",
    "--type-clear",
    "--after-context",
    "--before-context",
    "--color",
    "--colors",
    "--context",
    "--context-separator",
    "--field-context-separator",
    "--field-match-separator",
    "--hostname-bin",
    "--hyperlink-format",
    "--max-columns",
    "--path-separator",
    "--replace",
    "--sort",
    "--sortr",
    "--generate",
  ],
  depth: &["-d", "--max-depth", "--maxdepth"],
  reach: |args| {
    if args.has(&["--type-list", "--generate"]) {
      return Reach::Nothing;
    }

    let patterned = args.has(&["-e", "-f", "--regexp", "--file", "--files"]);

    Reach::Walks(args.positional.iter().skip(usize::from(!patterned)).cloned().collect())
  },
};

const GREP: Searcher = Searcher {
  names: &["grep", "egrep", "fgrep", "rgrep"],
  valued_letters: "efmABCDd",
  valued_words: &[
    "--regexp",
    "--file",
    "--max-count",
    "--after-context",
    "--before-context",
    "--context",
    "--devices",
    "--directories",
    "--label",
    "--binary-files",
    "--exclude",
    "--exclude-dir",
    "--exclude-from",
    "--include",
    "--group-separator",
  ],
  depth: &[],
  reach: |args| {
    let recursive = args.program == "rgrep"
      || args.has(&["-r", "-R", "--recursive", "--dereference-recursive"])
      || args.values(&["-d", "--directories"]).iter().any(|value| value == "recurse");

    if !recursive {
      return Reach::Nothing;
    }

    let patterned = args.has(&["-e", "-f", "--regexp", "--file"]);

    Reach::Walks(args.positional.iter().skip(usize::from(!patterned)).cloned().collect())
  },
};

const DU: Searcher = Searcher {
  names: &["du"],
  valued_letters: "BdtX",
  valued_words: &["--block-size", "--max-depth", "--threshold", "--exclude", "--exclude-from"],
  // A depth only shortens what `du` prints: it walks everything all the same.
  depth: &[],
  reach: |args| match args.has(&["--files0-from"]) {
    true => Reach::Nothing,
    false => Reach::Walks(args.positional.clone()),
  },
};

const TREE: Searcher = Searcher {
  names: &["tree"],
  valued_letters: "LPIoHT",
  valued_words: &["--filelimit", "--timefmt", "--sort"],
  depth: &["-L"],
  reach: |args| Reach::Walks(args.positional.clone()),
};

const LS: Searcher = Searcher {
  names: &["ls"],
  valued_letters: "Iw",
  valued_words: &["--ignore", "--hide", "--block-size", "--width", "--tabsize"],
  depth: &[],
  // `ls` may be an alias of `eza`, whose tree view and recursion answer to these too.
  reach: |args| match args.has(&["-R", "-T", "--recursive", "--recurse", "--tree"]) {
    true => Reach::Walks(args.positional.clone()),
    false => Reach::Nothing,
  },
};

const EZA: Searcher = Searcher {
  names: &["eza", "exa"],
  valued_letters: "LIstw",
  valued_words: &["--level", "--ignore-glob", "--sort", "--time", "--time-style", "--width"],
  depth: &["-L", "--level"],
  reach: |args| match args.has(&["-R", "-T", "--recurse", "--tree"]) {
    true => Reach::Walks(args.positional.clone()),
    false => Reach::Nothing,
  },
};

const SEARCHERS: [&Searcher; 8] = [&FIND, &FD, &RG, &GREP, &DU, &TREE, &LS, &EZA];

/// A command line's words told apart: the options it gave, each with its value where it takes one, and the
/// words that are no option's.
struct Args {
  program: String,
  options: Vec<(String, Option<String>)>,
  positional: Vec<String>,
}

impl Args {
  fn read(searcher: &Searcher, program: &str, words: &[String]) -> Self {
    let mut read = Self {
      program: program.to_owned(),
      options: vec![],
      positional: vec![],
    };

    if program == "find" {
      read.expression(words);
    } else {
      read.options_and_words(searcher, words);
    }

    read
  }

  // `find` takes its starting points before its expression, and only a few options before them.
  fn expression(&mut self, words: &[String]) {
    let mut words = words.iter().peekable();

    while let Some(word) = words.peek() {
      match word.as_str() {
        "-H" | "-L" | "-P" => {}
        "-D" => {
          words.next();
        }
        level if level.starts_with("-O") => {}
        _ => break,
      }

      words.next();
    }

    while let Some(word) = words.next_if(|word| !word.starts_with(['-', '(', '!', ','])) {
      self.positional.push(word.clone());
    }

    while let Some(word) = words.next() {
      let value = (word == "-maxdepth").then(|| words.peek().map(|next| (*next).clone())).flatten();

      self.options.push((word.clone(), value));
    }
  }

  fn options_and_words(&mut self, searcher: &Searcher, words: &[String]) {
    let mut words = words.iter();

    while let Some(word) = words.next() {
      if word == "--" {
        self.positional.extend(words.cloned());
        break;
      }

      // What `fd` runs on its finds is no path of its own.
      if FD.names.contains(&self.program.as_str())
        && ["-x", "-X", "--exec", "--exec-batch"].contains(&word.as_str())
      {
        break;
      }

      if word.starts_with("--") {
        let (name, value) = match word.split_once('=') {
          Some((name, value)) => (name, Some(value.to_owned())),
          None if searcher.valued_words.contains(&word.as_str()) => (word.as_str(), words.next().cloned()),
          None => (word.as_str(), None),
        };

        self.options.push((name.to_owned(), value));
      } else if let Some(cluster) = word.strip_prefix('-').filter(|cluster| !cluster.is_empty()) {
        for (at, letter) in cluster.char_indices() {
          if !searcher.valued_letters.contains(letter) {
            self.options.push((format!("-{letter}"), None));
            continue;
          }

          let attached = &cluster[at + letter.len_utf8()..];
          let value = match attached.is_empty() {
            true => words.next().cloned(),
            false => Some(attached.to_owned()),
          };

          self.options.push((format!("-{letter}"), value));
          break;
        }
      } else {
        self.positional.push(word.clone());
      }
    }
  }

  fn has(&self, names: &[&str]) -> bool {
    self.options.iter().any(|(name, _)| names.contains(&name.as_str()))
  }

  fn values(&self, names: &[&str]) -> Vec<String> {
    self
      .options
      .iter()
      .filter(|(name, _)| names.contains(&name.as_str()))
      .filter_map(|(_, value)| value.clone())
      .collect()
  }
}

/// Why this command would walk the whole machine, or nothing. `home` is the home the command's paths are
/// spelled under, and `cwd` the directory the shell stands in, where the hook was handed one.
pub fn search_refusal(command: &str, home: &str, cwd: Option<&str>) -> Option<String> {
  if home.is_empty() {
    return None;
  }

  let standing = Standing {
    at: cwd.map(str::to_owned),
    home: home.to_owned(),
  };

  refusal_at(command, standing, 0)
}

fn refusal_at(original: &str, mut standing: Standing, depth: usize) -> Option<String> {
  let split = shell::split(&expand_assigned(original));
  let inner = |text: &str, standing: &Standing| {
    (depth < INNER_TEXT_DEPTH)
      .then(|| refusal_at(text, standing.clone(), depth + 1))
      .flatten()
  };

  for command in &split.commands {
    for word in &command.words {
      let process = ["<(", ">("]
        .iter()
        .find_map(|open| word.strip_prefix(open).and_then(|rest| rest.strip_suffix(')')));
      let substituted = shell::substitutions(word).into_iter().map(|found| found.text);

      for text in substituted.chain(process.map(str::to_owned)) {
        if let Some(refused) = inner(&text, &standing) {
          return Some(refused);
        }
      }
    }

    let words: Vec<String> = command.words.iter().map(|word| shell::value(word)).collect();
    let Some(run) = program_of(&words) else {
      continue;
    };

    if run.program == "cd" || run.program == "pushd" {
      let to: Vec<String> = run.args.iter().map(|word| from_home(word, &standing.home)).collect();

      standing.at = match to.iter().any(|word| word == "-") {
        true => None,
        false => standing.after_cd(&to),
      };
      continue;
    }

    if let Some(refused) = searched(&words, &run, command.stdin_given, &standing) {
      return Some(refused);
    }

    if let Some(text) = handed_text(&run)
      && let Some(refused) = inner(&text, &standing)
    {
      return Some(refused);
    }
  }

  None
}

// Why this program's own walk is too wide, or nothing.
fn searched(words: &[String], run: &Run, stdin_given: bool, standing: &Standing) -> Option<String> {
  let searcher = SEARCHERS.iter().find(|searcher| searcher.names.contains(&run.program.as_str()))?;
  // The runners standing before the program.
  let before = &words[..words.len() - run.args.len() - 1];

  // `command -v rg` asks where a program is and runs none.
  if before
    .windows(2)
    .any(|pair| pair[0] == "command" && (pair[1] == "-v" || pair[1] == "-V"))
  {
    return None;
  }

  let args = Args::read(searcher, &run.program, &run.args);
  let shallow = args
    .values(searcher.depth)
    .iter()
    .any(|value| value.parse::<u32>().is_ok_and(|depth| depth <= SHALLOW));

  if shallow || args.has(&["--help", "--version"]) {
    return None;
  }

  let Reach::Walks(mut paths) = (searcher.reach)(&args) else {
    return None;
  };

  if paths.is_empty() {
    // `xargs` hands its paths where the text does not show them, and a piped `rg` reads its input.
    if before.iter().any(|word| word == "xargs") || (run.program == "rg" && stdin_given) {
      return None;
    }

    paths.push(".".to_owned());
  }

  let wide = paths.iter().find(|path| is_wide(path, standing))?;

  Some(refusal(&run.program, wide))
}

// A word with a leading `~`, `$HOME` or `${HOME}` written out as the home.
fn from_home(word: &str, home: &str) -> String {
  ["~", "$HOME", "${HOME}"]
    .iter()
    .find_map(|spelling| {
      word
        .strip_prefix(spelling)
        .filter(|rest| rest.is_empty() || rest.starts_with('/'))
        .map(|rest| format!("{}{rest}", home.trim_end_matches('/')))
    })
    .unwrap_or_else(|| word.to_owned())
}

// Whether a path word names the home, a folder above it, or every entry of one. A word the text does not give
// the value of names nothing that can be judged.
fn is_wide(word: &str, standing: &Standing) -> bool {
  let word = from_home(word, &standing.home);

  if word.starts_with('~') || word.contains(['$', '`']) {
    return false;
  }

  let path = match (word.starts_with('/'), standing.at.as_deref()) {
    (true, _) => resolved("/", &word),
    (false, Some(at)) => resolved(at, &word),
    (false, None) => return false,
  };
  let folder = path.strip_suffix("/*").map_or(path.as_str(), |parent| match parent {
    "" => "/",
    parent => parent,
  });

  within(&standing.home, folder)
}

fn refusal(program: &str, path: &str) -> String {
  format!(
    "refused: {program} would walk {}, which takes in the whole home or more, and reading that much from the disk slows every session on this machine. Search the folder you mean instead: your own checkout or a folder you name, `rg --files <folder>` for its files; `command -v <name>` for a program; `systemctl --user cat <unit>` for a unit; and where you do not know the folder, `find <folder> -maxdepth {SHALLOW}` first (docs/live-claude-guard.md, 「A search over the whole machine is refused」).",
    shortly(path)
  )
}
