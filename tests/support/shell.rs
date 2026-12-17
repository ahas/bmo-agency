//! A send's program of a test's own with one shell it left running in the background, as a job's program leaves
//! one: in a session of its own, writing into the task's output file. Both are taken down with it.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use agent_host::identity::ProcessIdentity;

pub struct Shelled {
  child: Child,
  pub program: ProcessIdentity,
  pub shell: ProcessIdentity,
  pub output: String,
}

impl Shelled {
  /// The program stood with `args` closing its command line, its shell writing task `task`'s output under `dir`.
  pub fn stand(dir: &Path, task: &str, args: &[&str]) -> Self {
    let tasks = dir.canonicalize().unwrap().join("tasks");
    let output = tasks.join(format!("{task}.output"));
    let said = tasks.join(format!("{task}.pid"));

    std::fs::create_dir_all(&tasks).unwrap();

    let script = "setsid sh -c 'echo building; echo $$ > \"$SAID\"; exec sleep 600' > \"$OUTPUT\" 2>&1 & \
      while :; do sleep 0.05; done";
    let child = Command::new("bash")
      .args(["-c", script])
      .args(args)
      .env("OUTPUT", &output)
      .env("SAID", &said)
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .spawn()
      .unwrap();
    let program = ProcessIdentity::of(child.id() as i32).unwrap();
    let by = Instant::now() + Duration::from_secs(10);
    let shell = loop {
      let written = std::fs::read_to_string(&said).unwrap_or_default();

      if let Some(pid) = written.strip_suffix('\n') {
        break ProcessIdentity::of(pid.parse().unwrap()).unwrap();
      }

      assert!(Instant::now() < by, "the background shell starts");
      std::thread::sleep(Duration::from_millis(10));
    };

    Self {
      child,
      program,
      shell,
      output: output.to_string_lossy().into_owned(),
    }
  }
}

impl Drop for Shelled {
  fn drop(&mut self) {
    if self.shell.alive() {
      // SAFETY: a signal sent to the shell this test's program started, still the process it was.
      unsafe {
        libc::kill(self.shell.pid, libc::SIGKILL);
      }
    }

    let _ = self.child.kill();
    let _ = self.child.wait();
  }
}
