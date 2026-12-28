//! The deploy step `deploy/processor-delegation`, run over stand-ins for `sudo` and `systemctl`
//! (docs/agent-control.md, 「The background work's processors」).

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::support::common::executable;

const BOUND: Duration = Duration::from_secs(10);

// `sudo` keeps what it is asked, and what is piped to it, and runs none of it.
const SUDO: &str = r#"#!/bin/sh
here=${0%/*}
echo "sudo $*" >> "$here/calls"
[ -e "$here/refused" ] && exit 1
[ "$2" != tee ] || cat >> "$here/calls"
"#;

const SYSTEMCTL: &str = r#"#!/bin/sh
echo "systemctl $*" >> "${0%/*}/calls"
"#;

// The script run where the user manager's control group holds `controllers`: its code, what it printed and
// what it asked of the stand-ins.
fn run(controllers: &str, refused: bool) -> (i32, String, String) {
  let root = tempfile::tempdir().unwrap();
  let bin = root.path().join("bin");
  let user = unsafe { libc::getuid() };
  let group = root.path().join(format!("user.slice/user-{user}.slice/user@{user}.service"));

  executable(&bin.join("sudo"), SUDO);
  executable(&bin.join("systemctl"), SYSTEMCTL);
  std::fs::create_dir_all(&group).unwrap();
  std::fs::write(group.join("cgroup.controllers"), controllers).unwrap();

  if refused {
    std::fs::write(bin.join("refused"), "").unwrap();
  }

  let (code, said) = script(root.path(), &bin);

  (code, said, std::fs::read_to_string(bin.join("calls")).unwrap_or_default())
}

fn script(root: &Path, bin: &Path) -> (i32, String) {
  let mut child = Command::new("sh")
    .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/deploy/processor-delegation"))
    .env_clear()
    .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default()))
    .env("BMO_CGROUP_ROOT", root)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .spawn()
    .unwrap();
  let deadline = Instant::now() + BOUND;

  while child.try_wait().unwrap().is_none() {
    if Instant::now() > deadline {
      child.kill().unwrap();
      child.wait().unwrap();
      panic!("the step did not end");
    }
    std::thread::sleep(Duration::from_millis(5));
  }

  let done = child.wait_with_output().unwrap();

  (done.status.code().unwrap_or(-1), String::from_utf8_lossy(&done.stdout).into_owned())
}

#[test]
fn delegation_is_turned_on_only_where_missing_and_a_refusal_stops_no_deployment() {
  assert_eq!(run("cpuset cpu memory pids\n", false), (0, String::new(), String::new()));

  let folder = "/etc/systemd/system/user@.service.d";
  let written = format!(
    "sudo -n mkdir -p {folder}\nsudo -n tee {folder}/30-bmo-cpuset.conf\n[Service]\n\
     Delegate=cpu cpuset memory pids\nsudo -n systemctl daemon-reload\nsystemctl --user daemon-reexec\n"
  );

  assert_eq!(run("cpu memory pids\n", false), (0, String::new(), written));

  let (code, said, asked) = run("cpu memory pids\n", true);

  assert_eq!((code, said.lines().count()), (0, 1), "{said}");
  assert_eq!(asked, format!("sudo -n mkdir -p {folder}\n"));
}
