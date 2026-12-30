//! The sessions' temporary folders (`session_temps`), each test on a temporary folder of its own.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use session_temps::{Held, Report, Rules, Running, Why, folder_name, sweep};

const ONE: &str = "3a0c0a45-fe35-4730-b465-cbc5ac28f322";
const TWO: &str = "0a3b8656-4126-47af-9b1c-af389eedb882";
const OTHER: &str = "0af8a90e-4d80-4091-a292-362d72f14352";

const HOUR: Duration = Duration::from_secs(3600);
const KEPT_HOURS: u32 = 72;

// Past the kept period for everything a test has just written.
fn later() -> SystemTime {
  SystemTime::now() + HOUR * (KEPT_HOURS + 1)
}

fn rules(keep: &[&str]) -> Rules {
  Rules {
    keep_secs: (HOUR * KEPT_HOURS).as_secs(),
    large_bytes: u64::MAX,
    keep: keep.iter().map(|session| (*session).to_owned()).collect(),
  }
}

fn running(sessions: &[&str]) -> Running {
  Running {
    sessions: sessions.iter().map(|session| (*session).to_owned()).collect(),
    ..Running::default()
  }
}

struct Temp {
  dir: tempfile::TempDir,
}

impl Temp {
  fn new() -> Temp {
    Temp {
      dir: tempfile::tempdir().unwrap(),
    }
  }

  fn base(&self) -> &Path {
    self.dir.path()
  }

  fn root(&self) -> PathBuf {
    let uid = fs::metadata(self.base()).unwrap().uid();

    self.base().join(format!("claude-{uid}"))
  }

  fn scratch(&self, session: &str) -> PathBuf {
    self.root().join("s").join(folder_name(session))
  }

  fn project(&self, session: &str) -> PathBuf {
    self.root().join("-home-project").join(session)
  }

  // Both folders of a session, each holding a file.
  fn session(&self, session: &str) -> [PathBuf; 2] {
    let both = [self.scratch(session), self.project(session)];

    for folder in &both {
      written(&folder.join("inner/file"));
    }

    both
  }

  fn sweep(&self, rules: &Rules, running: Running) -> Report {
    sweep(self.base(), rules, later(), || running)
  }
}

fn written(path: &Path) {
  fs::create_dir_all(path.parent().unwrap()).unwrap();
  fs::write(path, "kept or gone").unwrap();
}

fn mode(path: &Path, mode: u32) {
  fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_session_folder_is_named_as_the_program_names_it() {
  assert_eq!(folder_name(ONE), "637836490702");
}

#[test]
fn folders_past_the_period_go_and_no_other_name_is_touched() {
  let temp = Temp::new();
  let gone = temp.session(ONE);
  let others = [
    temp.root().join("s/not-a-session/file"),
    temp.root().join("-home-project/memory/file"),
    temp.root().join("bundled/file"),
    temp.base().join("claude-66d8-cwd/s/123456789012/file"),
  ];
  let outside = Temp::new();
  let linked = outside.session(TWO);

  others.iter().for_each(|file| written(file));
  symlink(outside.root(), temp.base().join("claude-7")).unwrap();

  let report = temp.sweep(&rules(&[OTHER]), Running::default());

  assert!(gone.iter().all(|folder| !folder.exists()), "{report:?}");
  assert!(others.iter().all(|file| file.exists()));
  assert!(linked.iter().all(|folder| folder.join("inner/file").exists()));
  assert_eq!((report.removed.folders, report.kept.folders), (2, 0));
  assert!(report.removed.bytes > 0);
  assert_eq!(report.failures, vec![]);
}

#[test]
fn a_new_file_in_one_folder_keeps_both_of_the_session() {
  let temp = Temp::new();
  let kept = temp.session(ONE);
  let file = File::options().write(true).open(kept[0].join("inner/file")).unwrap();

  file.set_modified(later() - HOUR).unwrap();

  let report = temp.sweep(&rules(&[OTHER]), Running::default());

  assert!(kept.iter().all(|folder| folder.exists()));
  assert_eq!((report.removed.folders, report.kept.folders), (0, 2));
}

#[test]
fn a_listed_a_running_and_a_mentioned_session_stay() {
  let temp = Temp::new();
  let (listed, run, mentioned) = (temp.session(ONE), temp.session(TWO), temp.session(OTHER));
  let look = Running {
    sessions: BTreeSet::from([TWO.to_owned()]),
    mentions: vec![format!("--output={}/inner/file", mentioned[1].display())],
    unread: None,
  };

  let report = temp.sweep(&rules(&[ONE]), look);

  assert!([listed, run, mentioned].iter().flatten().all(|folder| folder.exists()), "{report:?}");
  assert_eq!(report.removed.folders, 0);
}

#[test]
fn nothing_outside_a_folder_is_reached_through_a_link() {
  let temp = Temp::new();
  let outside = Temp::new();
  let file = outside.base().join("far/file");
  let [scratch, _] = temp.session(ONE);
  let swapped = temp.scratch(TWO);

  written(&file);
  written(&swapped.join("inner/file"));
  symlink(outside.base().join("far"), scratch.join("folder-link")).unwrap();
  symlink(&file, scratch.join("file-link")).unwrap();

  // Swapped for a link once it has been measured and judged.
  let report = sweep(temp.base(), &rules(&[OTHER]), later(), || {
    fs::rename(&swapped, temp.base().join("aside")).unwrap();
    symlink(outside.base().join("far"), &swapped).unwrap();
    Running::default()
  });

  assert!(!scratch.exists());
  assert!(file.exists() && temp.base().join("aside/inner/file").exists(), "{report:?}");
  assert_eq!(report.failures.len(), 1, "{report:?}");
}

#[test]
fn a_read_only_folder_inside_goes_and_an_unreadable_one_keeps_the_session() {
  let temp = Temp::new();
  let [gone, _] = temp.session(ONE);
  let unread = temp.session(TWO);

  mode(&gone.join("inner"), 0o500);
  mode(&unread[0].join("inner"), 0o000);

  let report = temp.sweep(&rules(&[OTHER]), Running::default());

  mode(&unread[0].join("inner"), 0o700);
  assert!(!gone.exists(), "{report:?}");
  assert!(unread.iter().all(|folder| folder.join("inner/file").exists()));
  assert_eq!(report.failures.len(), 1, "{report:?}");
}

#[test]
fn no_name_under_s_is_trusted_where_no_running_session_is_found_there() {
  let temp = Temp::new();
  let [scratch, project] = temp.session(ONE);

  let report = temp.sweep(&rules(&[OTHER]), running(&[TWO]));

  assert!(scratch.exists() && !project.exists());
  assert!(report.names_unconfirmed);
}

#[test]
fn a_look_not_read_whole_and_an_empty_keep_list_remove_nothing() {
  let temp = Temp::new();
  let kept = temp.session(ONE);
  let empty = temp.root().join("-home-empty");

  temp.session(TWO);
  fs::create_dir(&empty).unwrap();

  let partial = Running {
    unread: Some("no descriptor left".to_owned()),
    ..Running::default()
  };
  let held = [temp.sweep(&rules(&[OTHER]), partial), temp.sweep(&rules(&[]), running(&[TWO]))];

  assert!(kept.iter().all(|folder| folder.exists()) && empty.exists());
  assert_eq!(held.map(|report| report.held), [Some(Held::ProcessesUnread), Some(Held::KeepListEmpty)]);

  temp.sweep(&rules(&[OTHER]), Running::default());
  assert!(!empty.exists());
}

#[test]
fn a_large_folder_is_named_whether_it_goes_or_stays() {
  let temp = Temp::new();
  let [gone, kept] = [temp.scratch(ONE), temp.scratch(TWO)];

  for folder in [&gone, &kept] {
    written(&folder.join("file"));
    fs::write(folder.join("file"), vec![1u8; 1 << 20]).unwrap();
    fs::hard_link(folder.join("file"), folder.join("again")).unwrap();
  }

  let report = temp.sweep(
    &Rules {
      large_bytes: 1 << 19,
      ..rules(&[TWO])
    },
    Running::default(),
  );
  let mut said: Vec<(&str, Option<Why>)> =
    report.large.iter().map(|large| (large.path.as_str(), large.kept)).collect();

  said.sort_by_key(|(_, kept)| kept.is_some());
  assert_eq!(said, [(gone.to_str().unwrap(), None), (kept.to_str().unwrap(), Some(Why::Listed))]);
  // The file of two names counted once.
  assert!(report.large.iter().all(|large| large.bytes < 2 << 20), "{report:?}");
}

struct Waiting(Child);

impl Drop for Waiting {
  fn drop(&mut self) {
    let _ = self.0.kill();
    let _ = self.0.wait();
  }
}

#[test]
fn the_look_finds_a_session_by_environment_arguments_and_the_programs_record() {
  let temp = Temp::new();
  let [scratch, _] = temp.session(ONE);
  let home = temp.base().join("home");
  // It waits on its input, which stays open, and starts nothing.
  let child = Waiting(
    Command::new("sh")
      .args(["-c", "read line", "sh", "--resume", TWO, "-r", "pattern"])
      .env("CLAUDE_CODE_SESSION_ID", ONE)
      .env("HOME", &home)
      .env_remove("CLAUDE_CONFIG_DIR")
      .current_dir(&scratch)
      .stdin(Stdio::piped())
      .spawn()
      .unwrap(),
  );
  let record = home.join(format!(".claude/sessions/{}.json", child.0.id()));

  written(&record);
  fs::write(&record, format!(r#"{{"sessionId":"{OTHER}"}}"#)).unwrap();

  let look = Running::read();

  assert!(
    [ONE, TWO, OTHER].iter().all(|session| look.sessions.contains(*session)),
    "{:?}",
    look.sessions
  );
  assert!(!look.sessions.contains("pattern"));
  assert!(look.mentions.iter().any(|text| Path::new(text) == scratch.canonicalize().unwrap()));
}
