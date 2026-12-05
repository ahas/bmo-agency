//! A job tree's links to what its job holds (docs/worker-slots.md, 「A checkout lent to a job」): a consumer's tree
//! reaches a lent library's checkout where it reaches the library, the library's tree reaches the consumer's, and
//! both read their base checkouts again once nothing is held, the base checkouts themselves untouched.

use std::path::{Path, PathBuf};

use agency_server::places::job_trees::{Held, mirror, wire};

struct Layout {
  root: tempfile::TempDir,
  real: PathBuf,
  consumer: PathBuf,
  library: PathBuf,
}

impl Layout {
  // Base checkouts of a library and two consumers under `real/bmo`, and a support checkout of the consumer and of
  // the library each in a job tree of its own, the library's saying which it is in a file.
  fn new() -> Self {
    let root = tempfile::tempdir().unwrap();
    let real = root.path().join("real");

    for folder in ["bmo/base/chat", "bmo/base/sdk", "bmo/services/receiver", "bmo/services/telegram"] {
      std::fs::create_dir_all(real.join(folder)).unwrap();
    }

    std::fs::write(real.join("bmo/base/chat/who"), "base").unwrap();

    let consumer = root.path().join("receiver-w2/tree/bmo/services/receiver");
    let library = root.path().join("chat-w2/tree/bmo/base/chat");

    for (checkout, base) in [(&consumer, "bmo/services/receiver"), (&library, "bmo/base/chat")] {
      mirror(&shown(checkout), &shown(&real.join(base))).unwrap();
      std::fs::create_dir_all(checkout).unwrap();
    }

    std::fs::write(library.join("who"), "lent").unwrap();

    Self {
      root,
      real,
      consumer,
      library,
    }
  }

  fn base(&self, below: &str) -> String {
    shown(&self.real.join(below))
  }

  fn held_library(&self) -> Held {
    Held {
      base: self.base("bmo/base/chat"),
      cwd: shown(&self.library),
    }
  }

  fn held_consumer(&self) -> Held {
    Held {
      base: self.base("bmo/services/receiver"),
      cwd: shown(&self.consumer),
    }
  }
}

fn shown(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn linked(path: &Path) -> Option<PathBuf> {
  std::fs::read_link(path).ok()
}

#[test]
fn a_consumer_s_tree_reaches_the_lent_library_where_it_reaches_the_library() {
  let layout = Layout::new();
  let consumer = shown(&layout.consumer);

  wire(&consumer, &layout.base("bmo/services/receiver"), &[layout.held_library()]).unwrap();

  let base = layout.consumer.join("../../base");

  assert!(!base.symlink_metadata().unwrap().file_type().is_symlink());
  assert_eq!(linked(&base.join("chat")), Some(layout.library.clone()));
  assert_eq!(linked(&base.join("sdk")), Some(layout.real.join("bmo/base/sdk")));
  assert_eq!(std::fs::read_to_string(base.join("chat/who")).unwrap(), "lent");
  assert_eq!(std::fs::read_to_string(layout.real.join("bmo/base/chat/who")).unwrap(), "base");
  assert!(layout.real.join("bmo/base/chat").symlink_metadata().unwrap().is_dir());
}

#[test]
fn the_lent_library_s_tree_reaches_the_consumer_that_borrowed_it() {
  let layout = Layout::new();

  wire(&shown(&layout.library), &layout.base("bmo/base/chat"), &[layout.held_consumer()]).unwrap();

  let services = layout.library.join("../../services");

  assert_eq!(linked(&services.join("receiver")), Some(layout.consumer.clone()));
  assert_eq!(linked(&services.join("telegram")), Some(layout.real.join("bmo/services/telegram")));
}

#[test]
fn a_tree_whose_job_holds_nothing_beside_reads_its_base_checkouts_again() {
  let layout = Layout::new();
  let consumer = shown(&layout.consumer);
  let base = layout.base("bmo/services/receiver");

  wire(&consumer, &base, &[layout.held_library()]).unwrap();
  wire(&consumer, &base, &[]).unwrap();

  assert_eq!(linked(&layout.consumer.join("../../base")), Some(layout.real.join("bmo/base")));
  assert_eq!(std::fs::read_to_string(layout.consumer.join("../../base/chat/who")).unwrap(), "base");
}

#[test]
fn a_link_an_earlier_job_left_goes_for_what_is_held_now() {
  let layout = Layout::new();
  let consumer = shown(&layout.consumer);
  let base = layout.consumer.join("../../base");
  let elsewhere = layout.root.path().join("chat-w3/tree/bmo/base/chat");

  std::fs::create_dir_all(&elsewhere).unwrap();
  std::fs::remove_file(&base).unwrap();
  std::fs::create_dir(&base).unwrap();
  std::os::unix::fs::symlink(&elsewhere, base.join("chat")).unwrap();

  wire(&consumer, &layout.base("bmo/services/receiver"), &[layout.held_library()]).unwrap();

  assert_eq!(linked(&base.join("chat")), Some(layout.library.clone()));
  assert_eq!(linked(&base.join("sdk")), Some(layout.real.join("bmo/base/sdk")));
}

#[test]
fn a_checkout_standing_in_no_job_tree_is_left_as_it_stands() {
  let layout = Layout::new();
  let base = layout.base("bmo/services/receiver");

  wire(&base, &base, &[layout.held_library()]).unwrap();

  assert!(layout.real.join("bmo/base/chat").symlink_metadata().unwrap().is_dir());
  assert_eq!(std::fs::read_to_string(layout.real.join("bmo/base/chat/who")).unwrap(), "base");
}
