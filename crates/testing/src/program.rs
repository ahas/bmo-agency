//! A stand-in program a test writes and runs.

use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes `script` at `path` as a program a test runs at once, its folder made where missing.
///
/// A test binary runs its tests on many threads, and a process one of them starts holds a copy of every
/// descriptor open at that moment until it execs; the kernel refuses to run a file still open for writing
/// in any process ("Text file busy"). So the file is written by `tee`, a child of its own that starts
/// nothing, and is marked runnable only once that child has ended.
pub fn executable(path: &Path, script: &str) {
  if let Some(folder) = path.parent() {
    std::fs::create_dir_all(folder).unwrap();
  }

  let mut tee = Command::new("tee")
    .arg(path)
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .spawn()
    .expect("tee starts");

  tee.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
  assert!(tee.wait().unwrap().success(), "tee wrote {}", path.display());
  std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}
