//! An account's isolation (docs/account-isolation.md, 「Where it is checked」): a user made by the setup's own first
//! step, and a program run as it in the sandbox the policy describes, is refused a read and a write outside its
//! home, the owner's files, the hub's settings file, sudo and docker, a port on any address of this machine's
//! loopback and a sight of another user's process, and is allowed its own home and the tool host's port; while
//! a program of the owner's user still reads and writes them. The user is real and is taken away again with its
//! firewall table, so the test runs where this machine's user holds passwordless sudo, as the deployment's does. A
//! table another isolation node's user left keyed on the account's user's id is taken away once the setup's door is
//! opened again, which leaves the account its ports (docs/account-isolation.md, 「Standing it up」). A
//! copy into the node whose writing side ends early fails at once, which needs no user. The teardown takes such a
//! user away again with its home, its processes and its firewall table, refuses any node that is no isolation node,
//! and finds nothing to do where nothing stands (docs/account-isolation.md, 「Taking it down」). A program that
//! changes the user list is run again while the list is locked, within a bound, which stand-in programs show with
//! no user and no lock of this machine's. A room's file a
//! send names is laid on the node by the account's user, and its program there reads it (docs/account-isolation.md, 「A
//! room's files on the node」).

use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use agency_server::account_isolation::Isolation;
use agency_server::verbs::work_node_isolated::IsolatedDoor;
use agency_server::verbs::work_node_setup::{SetupShell, ShellRun};
use agency_server::verbs::work_node_teardown::{past_user_lock, user_lock_within};
use policy::account_isolation::ACCOUNT_ISOLATION;

use crate::support::common::executable;
use crate::support::waits::within;

/// The account's user, taken away with its home and its firewall table however the test ends.
struct MadeUser(String);

impl Drop for MadeUser {
  fn drop(&mut self) {
    if let Err(left) = remove_user(&self.0) {
      if std::thread::panicking() {
        eprintln!("{left}");
      } else {
        panic!("{left}");
      }
    }
  }
}

// The user, any process of it a test left standing, the firewall table its sandbox stood, which is named after it,
// the table before the user, so it never outlives the user whose id it is keyed on, and a group left with no user.
fn remove_user(user: &str) -> Result<(), String> {
  as_root(&["pkill", "-KILL", "-u", user]);

  // userdel refuses a user whose processes have not ended yet, which no wait on the list's lock runs again.
  let bound = std::time::Instant::now() + std::time::Duration::from_secs(10);

  while owner_runs(&format!("pgrep -u {user}")) && std::time::Instant::now() < bound {
    std::thread::sleep(std::time::Duration::from_millis(50));
  }

  as_root(&["nft", "delete", "table", "inet", user]);

  let programs = &ACCOUNT_ISOLATION.user_programs;
  let mut said = String::new();

  for (stands, line) in [
    (format!("id -u {user}"), &[programs.userdel.as_str(), "--remove", user][..]),
    (format!("getent group {user}"), &[programs.groupdel.as_str(), user]),
  ] {
    if owner_runs(&stands) {
      said.push_str(&change_users_now(line).stderr);
    }
  }

  if owner_runs(&format!("id -u {user}")) || owner_runs(&format!("getent group {user}")) {
    return Err(format!("{user} is left on this machine: {said}"));
  }

  Ok(())
}

/// A program that changes the user list, run as root and past the list's lock.
async fn change_users(line: &[&str]) -> ShellRun {
  past_user_lock(user_lock_within(), || {
    let mut command = tokio::process::Command::new("sudo");

    command.arg("-n").args(line);
    command
  })
  .await
}

// The same from a drop, which cannot await: on a thread and a runtime of its own.
fn change_users_now(line: &[&str]) -> ShellRun {
  std::thread::scope(|scope| {
    scope
      .spawn(|| {
        tokio::runtime::Builder::new_current_thread()
          .enable_all()
          .build()
          .expect("a runtime")
          .block_on(change_users(line))
      })
      .join()
      .expect("the change ends")
  })
}

fn as_root(line: &[&str]) -> bool {
  Command::new("sudo")
    .arg("-n")
    .args(line)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status()
    .is_ok_and(|status| status.success())
}

fn table_stands(table: &str) -> bool {
  as_root(&["nft", "list", "table", "inet", table])
}

/// A firewall table a test stood, taken away however the test ends.
struct StoodTable(String);

impl Drop for StoodTable {
  fn drop(&mut self) {
    as_root(&["nft", "delete", "table", "inet", &self.0]);
  }
}

/// The tool port the link's test hands the sandbox, where no tool host is asked.
const NO_TOOL_HOST: u16 = 1;

fn owner_runs(line: &str) -> bool {
  Command::new("/bin/sh")
    .args(["-c", line])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status()
    .is_ok_and(|status| status.success())
}

/// Whether this machine can stand an isolation node (docs/account-isolation.md, 「Where it is checked」); where it
/// cannot, what it lacks is said on a line.
fn can_stand_one_here() -> bool {
  let mut wants = agency_server::account_isolation::machine_wants();

  if !owner_runs("sudo -n true") {
    wants.push("this machine's user holds no passwordless sudo".to_owned());
  }

  if !wants.is_empty() {
    eprintln!("this machine cannot stand an isolation node, so it proves none: {}", wants.join("; "));
  }

  wants.is_empty()
}

fn shown(path: &Path) -> String {
  path.display().to_string()
}

#[tokio::test]
async fn a_copy_whose_writer_ends_at_once_fails_at_once_rather_than_holding_its_reader() {
  // More than a pipe holds, so the reader is still printing once the writer has gone.
  let source = tempfile::NamedTempFile::new().expect("a source");

  std::fs::write(source.path(), vec![b'x'; 4 << 20]).expect("its bytes");

  let mut reading = tokio::process::Command::new("cat");
  let mut writing = tokio::process::Command::new("/bin/sh");

  reading.arg(source.path()).kill_on_drop(true);
  writing.args(["-c", "echo the sandbox ran nothing >&2; exit 3"]).kill_on_drop(true);

  let (copied, said) = tokio::time::timeout(
    std::time::Duration::from_secs(60),
    agency_server::verbs::work_node_isolated::carried(reading, writing),
  )
  .await
  .expect("the copy ends once its writer has");

  assert!(!copied);
  assert!(said.contains("the sandbox ran nothing"), "{said}");
}

#[test]
fn the_sandbox_hides_other_users_processes_and_stands_its_user_s_network_rule_before_its_program() {
  let isolation = Isolation::of_account("7").expect("a login id");
  let words = isolation.sandbox("/usr/bin", &[4321, 4322]);
  let firewall = isolation.firewall(&[4321, 4322]);
  let before_program = &words[..words.iter().position(|word| word == "--").expect("the program's place")];
  let stood = format!(
    "--property=ExecStartPre=+{} \"{firewall}\"",
    policy::account_isolation::ACCOUNT_ISOLATION.user_programs.nft
  );

  for property in [
    "--property=ProtectProc=invisible",
    "--property=ProcSubset=pid",
    "--expand-environment=no",
    stood.as_str(),
  ] {
    assert!(before_program.iter().any(|word| word == property), "{property} in {words:?}");
  }

  // One word to the system manager, read by it as it stands.
  assert!(!firewall.contains(['"', '\\', '$', '%']), "{firewall}");

  for rule in [
    "delete table inet bmo-account-7; table inet bmo-account-7 {",
    "meta skuid bmo-account-7 jump account",
    "ip daddr 127.0.0.1 tcp dport { 4321, 4322 } accept",
    "meta oif lo goto refuse",
    "127.0.0.0/8",
    "::1",
    "192.168.0.0/16",
  ] {
    assert!(firewall.contains(rule), "{rule} in {firewall}");
  }
}

#[test]
fn a_table_left_keyed_on_a_user_s_id_is_told_from_the_user_s_own_and_from_every_other() {
  let ruleset = serde_json::json!({ "nftables": [
    { "metainfo": { "version": "1.0.9" } },
    { "table": { "family": "inet", "name": "bmo-account-7" } },
    { "rule": { "family": "inet", "table": "bmo-account-7", "chain": "out", "expr": [skuid(993), jump()] } },
    { "rule": { "family": "inet", "table": "bmo-account-8", "chain": "out", "expr": [skuid(993), jump()] } },
    { "rule": { "family": "inet", "table": "bmo-account-8", "chain": "account", "expr": [skuid(993), jump()] } },
    { "rule": { "family": "inet", "table": "bmo-account-9", "chain": "out", "expr": [skuid(994), jump()] } },
    { "rule": { "family": "inet", "table": "f2b-table", "chain": "out", "expr": [skuid(993), jump()] } },
    { "rule": { "family": "ip", "table": "bmo-account-6", "chain": "out", "expr": [skuid(993), jump()] } },
  ] });

  assert_eq!(
    agency_server::account_isolation::tables_keyed_on(&ruleset, 993, "bmo-account-7"),
    ["bmo-account-8"]
  );
  assert_eq!(
    agency_server::account_isolation::tables_keyed_on(&serde_json::json!({}), 993, "bmo-account-7"),
    Vec::<String>::new()
  );
}

fn skuid(uid: u32) -> serde_json::Value {
  serde_json::json!({ "match": { "op": "==", "left": { "meta": { "key": "skuid" } }, "right": uid } })
}

fn jump() -> serde_json::Value {
  serde_json::json!({ "jump": { "target": "account" } })
}

#[tokio::test]
async fn a_table_another_user_left_on_the_account_s_id_is_taken_away_once_the_setup_s_door_opens() {
  if !can_stand_one_here() {
    return;
  }

  let isolation = Isolation::of_account(&format!("95{}", std::process::id())).expect("a login id");
  // The table a user gone left standing, named after it and keyed on the id this user is given.
  let gone = Isolation::of_account(&format!("94{}", std::process::id())).expect("a login id");

  remove_user(&isolation.user).expect("nothing left of an earlier run");
  as_root(&["nft", "delete", "table", "inet", &gone.user]);

  let _made = MadeUser(isolation.user.clone());
  let tool_host = TcpListener::bind("127.0.0.1:0").expect("a tool host");
  let tool_port = tool_host.local_addr().expect("its port").port();
  let reach = format!("exec 3<>/dev/tcp/127.0.0.1/{tool_port}");
  let door = IsolatedDoor::open(&isolation, true, &[tool_port]).await.expect("the user is made");
  let uid =
    String::from_utf8(Command::new("id").args(["-u", &isolation.user]).output().expect("its id").stdout)
      .expect("an id")
      .trim()
      .to_owned();
  let left = gone
    .firewall(&[NO_TOOL_HOST])
    .replace(&format!("meta skuid {}", gone.user), &format!("meta skuid {uid}"));
  let _left = StoodTable(gone.user.clone());

  assert!(as_root(&["nft", &left]), "the table left: {left}");

  let refused = door.run(&reach).await;

  assert_ne!(refused.code, 0, "the table left holds the account to its user's ports");
  assert!(table_stands(&isolation.user), "the account's own table stands");

  let door = IsolatedDoor::open(&isolation, true, &[tool_port]).await.expect("the door again");

  assert!(!table_stands(&gone.user), "the table left is taken away");
  assert!(table_stands(&isolation.user), "the account's own table is kept");

  let reached = door.run(&reach).await;

  assert_eq!(reached.code, 0, "the tool host's port is the account's to reach: {}", reached.stderr);
}

// What the account's program wrote is read back by its own user, and a link it lays to a file only the owner's user
// opens gives nothing.
async fn a_note_comes_back_and_a_link_gives_nothing(door: &IsolatedDoor, data: &Path, secret: &Path) {
  let note = data.join("handoffs/supervisor-a/1.md");
  let at_node = agency_server::word_files::placed_on(
    data,
    "account-check",
    &shown(&note),
    agent_session::FileUse::Write,
  )
  .await
  .expect("the note's place");
  let written = door.run(&format!("printf 'the note\\n' > '{at_node}'")).await;

  assert_eq!(written.code, 0, "{}", written.stderr);

  let fetched = agency_server::word_files::fetched_from(data, "account-check", &shown(&note)).await;

  assert_eq!(fetched, Ok("the note\n".to_owned()));

  let linked = door.run(&format!("ln -sf '{}' '{at_node}'", shown(secret))).await;

  assert_eq!(linked.code, 0, "{}", linked.stderr);

  let fetched = agency_server::word_files::fetched_from(data, "account-check", &shown(&note)).await;

  assert!(fetched.is_err(), "{fetched:?}");
}

// A room's file laid on the node, and a note written there read back.
async fn files_pass_to_the_node_and_back(
  door: &IsolatedDoor,
  isolation: &Isolation,
  open_ports: &[u16],
  secret: &Path,
) {
  // A room's file a send names is laid on the node by the account's own user in the link's sandbox, and its program
  // there reads it at the path the words now name (docs/account-isolation.md, 「A room's files on the node」).
  let ground = tempfile::tempdir().expect("a data root");
  let sent = ground.path().join("collected/42/Quarterly plan é.xlsx");
  let node_data = isolation.home.join(".local/share/bmo-node/data");
  let spec = node_link::spec::Spec {
    node: "account-check".into(),
    rewrite: vec![(shown(ground.path()), shown(&node_data))],
    follow: vec![shown(ground.path())],
    withheld: vec![ground.path().join("env")],
    local: Some(node_link::spec::Local {
      run_as: isolation.sandbox("/usr/bin:/bin", open_ports),
      herdr: isolation.herdr_socket(),
    }),
    ..Default::default()
  };
  let record = agency_server::watches::links::spec_file(ground.path(), "account-check");

  std::fs::create_dir_all(sent.parent().expect("its folder")).expect("the room's folder");
  std::fs::write(&sent, "sheet\n").expect("the room's file");
  std::fs::create_dir_all(record.parent().expect("its folder")).expect("the node's folder");
  std::fs::write(&record, serde_json::to_string(&spec).expect("the record")).expect("the link record");

  let words = format!("[attached file saved at {}]", shown(&sent));
  let named =
    agency_server::word_files::laid(ground.path(), Some("account-check"), &words, &[shown(&sent)]).await;
  let there = node_data.join("collected/42/Quarterly plan é.xlsx");

  assert_eq!(named, format!("[attached file saved at {}]", shown(&there)));

  let read = door.run(&format!("cat '{}'", shown(&there))).await;

  assert_eq!((read.code, read.stdout.as_str()), (0, "sheet\n"), "{}", read.stderr);

  a_note_comes_back_and_a_link_gives_nothing(door, ground.path(), secret).await;
}

async fn its_home_and_scratch_are_its_own(door: &IsolatedDoor, isolation: &Isolation) {
  // Its own home is its to read and write, its temporary folders are its own scratch folder, and no other home is
  // there to see.
  let inside = door.run("echo inside >\"$HOME/inside\" && cat \"$HOME/inside\"").await;

  assert_eq!((inside.code, inside.stdout.trim()), (0, "inside"), "{}", inside.stderr);

  // The owner's user reads what the account's programs write in its home and in its scratch folder, as a hosted entry
  // reads the account's ground there (docs/account-isolation.md, 「The isolation node」).
  let scratch = door.run("echo scratch >/tmp/handed && mkdir -p \"$HOME/made/deeper\" && echo deeper >\"$HOME/made/deeper/file\"").await;

  assert_eq!(scratch.code, 0, "{}", scratch.stderr);
  assert_eq!(
    std::fs::read_to_string(isolation.home.join("inside")).expect("the owner reads it"),
    "inside\n"
  );
  assert_eq!(
    std::fs::read_to_string(isolation.home.join("made/deeper/file"))
      .expect("the owner reads a folder made later"),
    "deeper\n"
  );
  assert_eq!(
    std::fs::read_to_string(isolation.scratch().join("handed")).expect("and the scratch folder"),
    "scratch\n"
  );
}

async fn a_private_file_stays_private(door: &IsolatedDoor, isolation: &Isolation, open_ports: &[u16]) {
  // A file whose mode keeps it to its owner stays its own, its mode bits unchanged, while a folder made closed is
  // opened by the next setup's pass, as a sync after a deployment opens it; and a file the owner's user lays in the
  // home is the account's to read and write.
  let kept = door
    .run(
      "echo kept >\"$HOME/key\" && chmod 600 \"$HOME/key\" && mkdir -m 700 \"$HOME/closed\" \
       && echo shut >\"$HOME/closed/file\"",
    )
    .await;

  assert_eq!(kept.code, 0, "{}", kept.stderr);

  let again = IsolatedDoor::open(isolation, true, open_ports).await.expect("the door again");

  assert!(
    std::fs::read_to_string(isolation.home.join("key")).is_err(),
    "a private file stays private"
  );
  assert_eq!(
    std::fs::metadata(isolation.home.join("key")).expect("it stands").permissions().mode() & 0o777,
    0o600,
    "its mode bits unchanged"
  );
  assert_eq!(
    std::fs::read_dir(isolation.home.join("closed"))
      .expect("a closed folder is opened")
      .count(),
    1
  );

  std::fs::write(isolation.home.join("laid"), "laid\n").expect("the owner lays a file in the home");

  let laid = again.run("cat \"$HOME/laid\" && echo more >>\"$HOME/laid\"").await;

  assert_eq!((laid.code, laid.stdout.trim()), (0, "laid"), "{}", laid.stderr);
}

async fn the_open_ports_are_reached(door: &IsolatedDoor, tool_port: u16, gateway_port: u16) {
  // A command line reaches the program as it is written, the variables a program in it names its own: the setup lays
  // the node's Claude Code with one.
  let whole = door.run("printf %s '${base}/${release}/$$/%h'").await;

  assert_eq!((whole.code, whole.stdout.as_str()), (0, "${base}/${release}/$$/%h"), "{}", whole.stderr);

  let reached = door.run(&format!("exec 3<>/dev/tcp/127.0.0.1/{tool_port}")).await;

  assert_eq!(reached.code, 0, "the tool host's port is the account's to reach: {}", reached.stderr);

  let reached = door.run(&format!("exec 3<>/dev/tcp/127.0.0.1/{gateway_port}")).await;

  assert_eq!(reached.code, 0, "the gateway's port is the account's to reach: {}", reached.stderr);
}

#[tokio::test]
async fn an_isolated_account_reads_and_writes_inside_its_home_alone_while_the_owner_s_user_keeps_the_machine()
 {
  if !can_stand_one_here() {
    return;
  }

  let account = format!("99{}", std::process::id());
  let isolation = Isolation::of_account(&account).expect("a login id");

  remove_user(&isolation.user).expect("nothing left of an earlier run");

  let _made = MadeUser(isolation.user.clone());
  // The tool host's and the model gateway's ports, another port of this machine's loopback, and a port on another
  // address of the loopback.
  let tool_host = TcpListener::bind("127.0.0.1:0").expect("a tool host");
  let gateway = TcpListener::bind("127.0.0.1:0").expect("a gateway");
  let gateway_port = gateway.local_addr().expect("its port").port();
  let other = TcpListener::bind("127.0.0.1:0").expect("another port");
  let tool_port = tool_host.local_addr().expect("its port").port();
  let other_port = other.local_addr().expect("its port").port();
  let elsewhere = TcpListener::bind("127.0.0.2:0").expect("a port on another address");
  let elsewhere_port = elsewhere.local_addr().expect("its port").port();

  let open_ports = [tool_port, gateway_port];

  assert!(
    IsolatedDoor::open(&isolation, false, &open_ports).await.is_err(),
    "a check makes no user"
  );

  let door = IsolatedDoor::open(&isolation, true, &open_ports).await.expect("the user is made");

  assert_eq!(door.wanting().await, Vec::<String>::new(), "the user holds its own group alone");

  // The owner's files: a folder under the owner's home whose own mode lets every user in, with a file anyone may
  // read, so only the isolation keeps the account from them.
  let home = PathBuf::from(std::env::var("HOME").expect("a home"));
  let owners = tempfile::Builder::new()
    .prefix(".isolation-check-")
    .tempdir_in(&home)
    .expect("a folder");
  let secret = owners.path().join("secret");

  std::fs::set_permissions(owners.path(), std::fs::Permissions::from_mode(0o777)).expect("open");
  std::fs::write(&secret, "the owner's\n").expect("a file");
  std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644)).expect("readable");

  let data = home.join(".local/share/bmo/data");
  let homes = PathBuf::from(&policy::account_isolation::ACCOUNT_ISOLATION.home_base);
  let hub_settings = home.join(".local/share/hub/hub.env");
  let written = owners.path().join("written");
  let refused = [
    ("a read of the owner's file", format!("cat {}", shown(&secret))),
    ("a read of the owner's home", format!("ls {}", shown(&home))),
    ("a read of the hub's settings file", format!("cat {}", shown(&hub_settings))),
    ("a read of the data root's tokens", format!("ls {}", shown(&data.join("env")))),
    ("a read of the system's secrets", "cat /etc/shadow".to_owned()),
    ("a write into the owner's folder", format!("touch {}", shown(&written))),
    ("a write into the system", "touch /etc/isolation-check".to_owned()),
    ("a write beside the homes", format!("touch {}", shown(&homes.join("isolation-check")))),
    ("a write into /root", "touch /root/isolation-check".to_owned()),
    ("sudo", "sudo -n true".to_owned()),
    ("docker", "test -w /var/run/docker.sock".to_owned()),
    (
      "a connection to a port of this machine's loopback",
      format!("exec 3<>/dev/tcp/127.0.0.1/{other_port}"),
    ),
    (
      "a connection to another address of this machine's loopback",
      format!("exec 3<>/dev/tcp/127.0.0.2/{elsewhere_port}"),
    ),
    ("a sight of another user's process", "ls /proc/1".to_owned()),
  ];

  for (what, line) in &refused {
    let ran = door.run(line).await;

    assert_ne!(ran.code, 0, "{what} is refused the account, yet it ran: {}", ran.stdout);
  }

  assert!(!written.exists(), "nothing the account wrote stands in the owner's folder");
  assert!(!Path::new("/etc/isolation-check").exists());

  its_home_and_scratch_are_its_own(&door, &isolation).await;

  a_private_file_stays_private(&door, &isolation, &open_ports).await;

  the_open_ports_are_reached(&door, tool_port, gateway_port).await;

  let scratch_mark = format!("isolation-check-{account}");
  let scratch = door
    .run(&format!(
      "touch /tmp/{scratch_mark} /var/tmp/{scratch_mark}-v && test -e {}/{scratch_mark} && test -e {}/{scratch_mark}-v",
      shown(&isolation.scratch()),
      shown(&isolation.scratch())
    ))
    .await;

  assert_eq!(scratch.code, 0, "{}", scratch.stderr);
  assert!(
    !Path::new("/tmp").join(&scratch_mark).exists(),
    "this machine's /tmp holds nothing of the account's"
  );

  let listed = door.run(&format!("ls {}", shown(&homes))).await;

  assert_eq!(listed.stdout.split_whitespace().collect::<Vec<_>>(), [isolation.user.as_str()]);

  files_pass_to_the_node_and_back(&door, &isolation, &open_ports, &secret).await;

  // The owner's user keeps the machine: its sudo, its files and the tokens the account was refused.
  assert!(owner_runs("sudo -n true"));
  assert!(
    TcpStream::connect(("127.0.0.1", other_port)).is_ok(),
    "the owner's user reaches the port"
  );
  assert!(
    TcpStream::connect(("127.0.0.2", elsewhere_port)).is_ok(),
    "the owner's user reaches the other address"
  );
  assert!(owner_runs(&format!("cat {} && touch {}", shown(&secret), shown(&written))));

  for kept in [&hub_settings, &data.join("env")] {
    if kept.exists() {
      assert!(
        owner_runs(&format!("ls {}", shown(kept))),
        "{} stays the owner's to read",
        kept.display()
      );
    }
  }
}

/// Waits, bounded, until the condition holds.
async fn wait_for(what: &str, mut holds: impl FnMut() -> bool) {
  within(what, async {
    while !holds() {
      tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
  })
  .await;
}

/// The near end of the link, taken down with the far end it started however the test ends.
struct NearEnd(std::process::Child);

impl Drop for NearEnd {
  fn drop(&mut self) {
    let _ = self.0.kill();
    let _ = self.0.wait();
  }
}

async fn the_far_end_is_the_account_s_user_s(isolation: &Isolation) {
  // The far end is the account's user's, with no new privileges to gain.
  let far = Command::new("pgrep")
    .args(["-u", &isolation.user, "node-link"])
    .output()
    .expect("pgrep");
  let pid = String::from_utf8_lossy(&far.stdout)
    .split_whitespace()
    .next()
    .expect("the far end")
    .to_owned();
  let status = std::fs::read_to_string(format!("/proc/{pid}/status")).expect("its status");
  let uid = status.lines().find(|line| line.starts_with("Uid:")).expect("its user");
  let own = Command::new("id").args(["-u", &isolation.user]).output().expect("id");

  assert!(
    uid.split_whitespace().nth(1) == Some(String::from_utf8_lossy(&own.stdout).trim()),
    "{uid}"
  );
  assert!(
    status.lines().any(|line| line == "NoNewPrivs:\t1"),
    "the far end runs with no new privileges"
  );
}

async fn the_mirror_goes_both_ways(door: &IsolatedDoor, place_here: &Path, place_there: &Path) {
  use serde_json::json;

  // The mirror both ways: the program written into the account's home by its own user, its record brought back.
  std::fs::write(place_here.join("program.json"), json!({ "command": { "args": ["x"] } }).to_string())
    .expect("program");
  wait_for("the program on the node", || {
    Command::new("sudo")
      .args(["-n", "test", "-e", &shown(&place_there.join("program.json"))])
      .status()
      .is_ok_and(|status| status.success())
  })
  .await;
  assert_eq!(
    door
      .run(&format!("echo '{{\"pids\": []}}' >{}", shown(&place_there.join("running.json"))))
      .await
      .code,
    0
  );
  wait_for("the running record here", || place_here.join("running.json").exists()).await;
}

async fn a_program_of_the_node_reaches_the_home_bridge(
  door: &IsolatedDoor,
  isolation: &Isolation,
  binary: &Path,
) {
  // A program of the node reaches the home bridge in the shared folder: the policy's verb runs as this machine's
  // user, and any other is refused.
  let ask = |verb: &str| {
    format!(
      "BMO_HOME_BRIDGE={} {} home bin/bmo {verb}",
      shown(&isolation.bridge_socket()),
      shown(binary)
    )
  };
  let asked = door.run(&ask("agent-status")).await;
  let owner = Command::new("id").arg("-un").output().expect("id");

  assert_eq!(
    (asked.code, asked.stdout.trim()),
    (
      0,
      format!("agent-status ran as {}", String::from_utf8_lossy(&owner.stdout).trim()).as_str()
    ),
    "{}",
    asked.stderr
  );
  assert_eq!(door.run(&ask("node")).await.code, 2, "a verb the policy does not name is refused");
}

#[tokio::test]
async fn an_isolation_node_s_link_runs_its_far_end_as_the_account_s_user_in_the_sandbox() {
  use agency_server::verbs::work_node_isolated::IsolatedHands;
  use agency_server::verbs::work_node_setup::SetupHands;
  use serde_json::json;

  if !can_stand_one_here() {
    return;
  }

  let account = format!("98{}", std::process::id());
  let isolation = Isolation::of_account(&account).expect("a login id");

  remove_user(&isolation.user).expect("nothing left of an earlier run");

  let _made = MadeUser(isolation.user.clone());
  let door = IsolatedDoor::open(&isolation, true, &[NO_TOOL_HOST]).await.expect("the user is made");
  let root = isolation.home.join("node");
  let binary = root.join("bin/node-link");
  let place_there = root.join("data/agent-places/w");

  // The far end's binary copied as the setup copies one: read here, written by the account's user.
  let hands = IsolatedHands {
    install: false,
    copy_code: true,
    door: &door,
  };
  let (copied, said) =
    hands.copy(&shown(&crate::support::binary::path("node-link")), &shown(&binary)).await;

  assert!(copied, "{said}");
  assert_eq!(door.run(&format!("mkdir -p {}", shown(&place_there))).await.code, 0);

  // This machine's side: the place, and the CLI's tree whose verb the bridge runs, saying whose it ran as.
  let here = tempfile::tempdir().expect("here");
  let place_here = here.path().join("data/agent-places/w");
  let deploy = here.path().join("cli");

  std::fs::create_dir_all(&place_here).expect("place");
  std::fs::create_dir_all(deploy.join("bin")).expect("cli");
  executable(&deploy.join("bin/bmo"), "#!/bin/sh\necho \"$1 ran as $(id -un)\"\n");

  let spec = here.path().join("link.json");
  let state = here.path().join("state.json");

  std::fs::write(
    &spec,
    json!({
      "node": isolation.node,
      "ssh": [],
      "root": root,
      "binary": binary,
      "herdr": { "local": here.path().join("h.sock"), "remote": root.join("data/run/herdr.sock") },
      "ports": [],
      "bridge": isolation.bridge_socket(),
      "deploy": deploy,
      "control": here.path().join("c.sock"),
      "rewrite": [[shown(&here.path().join("data")), shown(&root.join("data"))]],
      "push": [{ "local": place_here, "files": ["program.json"], "rewrite": true }],
      "pull": [{ "remote": place_there, "local": place_here, "files": ["running.json"] }],
      "proc": here.path().join("proc"),
      "state": state,
      "follow": [],
      "withheld": [],
      "bridge_verbs": ["agent-status"],
      "local": { "run_as": isolation.sandbox("/usr/local/bin:/usr/bin:/bin", &[NO_TOOL_HOST]), "herdr": isolation.herdr_socket() }
    })
    .to_string(),
  )
  .expect("spec");

  let near = NearEnd(
    Command::new(crate::support::binary::path("node-link"))
      .arg("connect")
      .arg(&spec)
      .env("NODE_LINK_FIRST_WAIT_MS", "50")
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .spawn()
      .expect("connect"),
  );
  let read =
    |path: &Path| std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok());

  wait_for("the connection", || {
    read(&state).is_some_and(|state: serde_json::Value| state["state"] == "connected")
  })
  .await;

  the_far_end_is_the_account_s_user_s(&isolation).await;

  the_mirror_goes_both_ways(&door, &place_here, &place_there).await;

  a_program_of_the_node_reaches_the_home_bridge(&door, &isolation, &binary).await;

  // The far end ends with its link, so nothing of the account's outlives it.
  drop(near);
  wait_for("the far end gone", || {
    !Command::new("pgrep")
      .args(["-u", &isolation.user])
      .stdout(Stdio::null())
      .status()
      .is_ok_and(|status| status.success())
  })
  .await;
}

#[test]
fn the_teardown_takes_an_isolation_node_s_own_user_alone() {
  use agency_server::verbs::work_node_teardown::{account_user, isolation_of};

  for refused in ["u7pc", "account-", "account-7x", "account-../7", "bmo", "", "account-7 "] {
    assert!(isolation_of(refused).is_err(), "{refused:?} is no isolation node");
  }

  assert_eq!(isolation_of("account-7").expect("an isolation node").user, "bmo-account-7");

  for user in ["root", "bmo-account-", "bmo-account-7a", "bmo-account-../7", "account-7", "bmo-agency"] {
    assert!(!account_user(user), "{user:?} is no isolation node's user");
  }

  assert!(account_user("bmo-account-7"));
}

#[tokio::test]
async fn a_teardown_where_nothing_stands_is_nothing_to_do_and_takes_the_node_s_row_and_folder() {
  use agency_server::verbs::work_node_teardown::{Reach, tear_down};

  let scratch = crate::support::scratch::Scratch::new().await;
  let data = tempfile::tempdir().expect("a data root");
  let node = format!("account-96{}", std::process::id());
  // Where this machine cannot stand an isolation node its firewall cannot be asked, and the store's part alone is.
  let reach = if can_stand_one_here() { Reach::Machine } else { Reach::StoreAlone };

  scratch
    .run(
      r#"INSERT INTO "node_workplaces" ("node", "root", "runs", "state", "created_at", "updated_at") VALUES ($1, '~/w', 0, 'ready', 1, 1)"#,
      vec![node.clone().into()],
    )
    .await;
  std::fs::create_dir_all(data.path().join("nodes").join(&node)).expect("its folder");
  std::fs::write(data.path().join("nodes").join(&node).join("setup.json"), "{}").expect("its record");

  let first = tear_down(scratch.db(), data.path(), &node, reach).await.expect("a teardown");

  assert_eq!((first.user, first.firewall, first.workplace), (false, false, true));
  assert!(!data.path().join("nodes").join(&node).exists());

  let again = tear_down(scratch.db(), data.path(), &node, reach).await.expect("a teardown");

  assert_eq!((again.user, again.firewall, again.workplace), (false, false, false));
  assert_eq!(again.lines, [format!("{node}: nothing of it stood")]);
  assert!(
    tear_down(scratch.db(), data.path(), "u7pc", reach).await.is_err(),
    "a PC is no isolation node"
  );
}

#[tokio::test]
async fn a_teardown_takes_a_throwaway_account_s_user_its_processes_and_its_table_away() {
  use agency_server::verbs::work_node_teardown::{Reach, tear_down};

  if !can_stand_one_here() {
    return;
  }

  let scratch = crate::support::scratch::Scratch::new().await;
  let data = tempfile::tempdir().expect("a data root");
  let account = format!("97{}", std::process::id());
  let isolation = Isolation::of_account(&account).expect("a login id");

  remove_user(&isolation.user).expect("nothing left of an earlier run");

  let _made = MadeUser(isolation.user.clone());
  let door = IsolatedDoor::open(&isolation, true, &[NO_TOOL_HOST]).await.expect("the user is made");
  let uid =
    String::from_utf8(Command::new("id").args(["-u", &isolation.user]).output().expect("its id").stdout)
      .expect("an id")
      .trim()
      .to_owned();

  // Its sandbox stands its firewall table, and a process of it is left standing past the command that started it.
  let left = door.run("setsid sleep 300 </dev/null >/dev/null 2>&1 &").await;

  assert_eq!(left.code, 0, "{}", left.stderr);
  wait_for("the account's process", || owner_runs(&format!("pgrep -U {uid}"))).await;
  assert!(
    owner_runs(&format!("sudo -n nft list table inet {}", isolation.user)),
    "its table stands"
  );

  scratch
    .run(
      r#"INSERT INTO "node_workplaces" ("node", "root", "runs", "state", "created_at", "updated_at") VALUES ($1, '~/w', 0, 'ready', 1, 1)"#,
      vec![isolation.node.clone().into()],
    )
    .await;

  let done = tear_down(scratch.db(), data.path(), &isolation.node, Reach::Machine)
    .await
    .expect("a teardown");

  assert_eq!((done.user, done.firewall, done.workplace), (true, true, true), "{:?}", done.lines);
  assert!(!owner_runs(&format!("id -u {}", isolation.user)), "the user is gone");
  assert!(isolation.home.symlink_metadata().is_err(), "its home is gone");
  assert!(!owner_runs(&format!("pgrep -U {uid}")), "no process of it is left");
  assert!(
    !owner_runs(&format!("sudo -n nft list table inet {}", isolation.user)),
    "its table is gone"
  );

  let again = tear_down(scratch.db(), data.path(), &isolation.node, Reach::Machine)
    .await
    .expect("a teardown");

  assert_eq!((again.user, again.firewall, again.workplace), (false, false, false));
}

// A teardown takes its node out of the links watch's hands before anything else: its workplace row marked as being
// taken down, which no part of the watch takes as ready, so the watch neither stands its link again nor stands it up
// again while the teardown goes (docs/account-isolation.md, 「Taking it down」).
#[tokio::test]
async fn a_teardown_first_marks_its_workplace_as_being_taken_down() {
  use agency_server::verbs::work_node_teardown::{TAKEN_DOWN, withdraw};

  let scratch = crate::support::scratch::Scratch::new().await;
  let node = format!("account-91{}", std::process::id());

  scratch
    .run(
      r#"INSERT INTO "node_workplaces" ("node", "root", "runs", "state", "created_at", "updated_at") VALUES ($1, '~/w', 0, 'ready', 1, 1)"#,
      vec![node.clone().into()],
    )
    .await;

  assert!(withdraw(scratch.db(), &node).await.expect("a withdrawal"), "its row stood");
  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "node_workplaces" WHERE "node" = $1 AND "state" = $2 AND "checked_at" > 1"#,
        vec![node.clone().into(), TAKEN_DOWN.into()],
      )
      .await,
    1,
    "the row is marked as being taken down, checked now"
  );
  assert_ne!(TAKEN_DOWN, "ready", "no state the watch takes as ready");
  assert!(
    !withdraw(scratch.db(), "account-0").await.expect("a withdrawal"),
    "a node with no row is nothing to do"
  );
}

// A home its user left standing, as a removal broken half-way leaves it, is taken away by the next teardown, so running
// it again finishes it (docs/account-isolation.md, 「Taking it down」).
#[tokio::test]
async fn a_home_its_user_left_standing_is_taken_away_by_the_next_teardown() {
  use agency_server::verbs::work_node_teardown::{Reach, tear_down};

  if !can_stand_one_here() {
    return;
  }

  let scratch = crate::support::scratch::Scratch::new().await;
  let data = tempfile::tempdir().expect("a data root");
  let account = format!("92{}", std::process::id());
  let isolation = Isolation::of_account(&account).expect("a login id");

  remove_user(&isolation.user).expect("nothing left of an earlier run");

  let _made = MadeUser(isolation.user.clone());
  let _door = IsolatedDoor::open(&isolation, true, &[NO_TOOL_HOST]).await.expect("the user is made");

  // The user taken away, its home left standing, and its group as a removal broken between the list's two files
  // leaves it.
  let userdel = change_users(&[&ACCOUNT_ISOLATION.user_programs.userdel, &isolation.user]).await;

  assert_eq!(userdel.code, 0, "the user goes: {}", userdel.stderr);

  let groupadd = change_users(&["/usr/sbin/groupadd", "--system", &isolation.user]).await;

  assert_eq!(groupadd.code, 0, "its group stands on: {}", groupadd.stderr);
  assert!(isolation.home.is_dir(), "its home stands on");

  let done = tear_down(scratch.db(), data.path(), &isolation.node, Reach::Machine)
    .await
    .expect("a teardown");

  assert!(isolation.home.symlink_metadata().is_err(), "its home is gone: {:?}", done.lines);
  assert!(
    !owner_runs(&format!("getent group {}", isolation.user)),
    "its group is gone: {:?}",
    done.lines
  );

  for left in ["the home its user left standing", "the group its user left standing"] {
    assert!(done.lines.iter().any(|line| line.contains(left)), "{left}: {:?}", done.lines);
  }

  assert!(!table_stands(&isolation.user), "and its table");

  let again = tear_down(scratch.db(), data.path(), &isolation.node, Reach::Machine)
    .await
    .expect("a teardown");

  assert_eq!(again.lines, [format!("{}: nothing of it stood", isolation.node)]);
}

/// A stand-in for a program that changes the user list: each run adds a line to the file it is given, and is refused
/// as useradd refuses a locked list until the run named.
fn locked_until(runs: &Path, frees_on: usize) -> tokio::process::Command {
  let mut command = tokio::process::Command::new("/bin/sh");

  command.args([
    "-c",
    r#"echo >> "$0"; [ "$LC_ALL" = C ] || exit 7; [ "$(wc -l < "$0")" -ge "$1" ] && exit 0
echo 'useradd: cannot lock /etc/passwd; try again later.' >&2; exit 1"#,
  ]);
  command.arg(runs).arg(frees_on.to_string());
  command
}

fn runs_of(file: &Path) -> usize {
  std::fs::read_to_string(file).expect("its runs").lines().count()
}

#[tokio::test]
async fn a_change_of_the_user_list_refused_for_its_lock_is_run_again_until_it_is_let_through() {
  let runs = tempfile::NamedTempFile::new().expect("a count");
  let ran = past_user_lock(std::time::Duration::from_secs(30), || locked_until(runs.path(), 3)).await;

  assert_eq!((ran.code, runs_of(runs.path())), (0, 3), "{}", ran.stderr);
}

#[tokio::test]
async fn a_user_list_locked_past_the_bound_ends_the_change_with_the_program_s_words() {
  let runs = tempfile::NamedTempFile::new().expect("a count");
  let ran =
    past_user_lock(std::time::Duration::from_secs(2), || locked_until(runs.path(), usize::MAX / 2)).await;

  assert_eq!(ran.code, 1, "{}", ran.stderr);
  assert!(ran.stderr.contains("cannot lock /etc/passwd; try again later."), "{}", ran.stderr);
  assert!(runs_of(runs.path()) > 1, "it was run again before it was given up");
}

#[tokio::test]
async fn a_change_of_the_user_list_that_fails_otherwise_is_run_once() {
  let runs = tempfile::NamedTempFile::new().expect("a count");
  let ran = past_user_lock(std::time::Duration::from_secs(30), || {
    let mut command = tokio::process::Command::new("/bin/sh");

    command
      .args(["-c", r#"echo >> "$0"; echo 'useradd: cannot open /etc/passwd' >&2; exit 1"#])
      .arg(runs.path());
    command
  })
  .await;

  assert_eq!((ran.code, runs_of(runs.path())), (1, 1), "{}", ran.stderr);
}
