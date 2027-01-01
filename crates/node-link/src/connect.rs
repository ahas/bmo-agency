//! The near end of a node's link (docs/work-nodes.md, 「The link」), the standing process of its unit:
//! it holds one SSH connection to the node carrying the herdr socket, the tool host's port and the home
//! bridge, keeps the mirror both ways over the session's standing input and output, answers the bot on
//! its control socket, and makes the connection again whenever it drops.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::process::{ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc;

use crate::bridge;
use crate::frame::{Frame, Held, Home, Pull, Refused, decode, encode};
use crate::home::{DIAL_WAIT, Stream};
use crate::rewrite::{NodeEnv, rewrite_json};
use crate::serve::{files_of, shell_quoted, write_whole};
use crate::spec::{Landing, Local, Spec};

/// How often the pushed files are looked at, how often the spec is, and the bounds of the wait before
/// the connection is made again.
const PUSH_EVERY: Duration = Duration::from_millis(300);
const SPEC_EVERY: Duration = Duration::from_secs(2);
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// How often the state file is written while frames keep arriving.
const HEARD_EVERY: Duration = Duration::from_secs(2);
/// How long a connection may go without a word from the node before it is dropped and made again: the far end
/// speaks every few seconds while it stands, so a connection silent this long is a dead one.
const UNHEARD_BOUND: Duration = Duration::from_secs(120);
/// How often the near end of an SSH connection says it is there.
const BEAT_EVERY: Duration = Duration::from_secs(10);

/// A bound the environment names in milliseconds under `name`, which a test sets short, else the one given.
pub(crate) fn bound_named(name: &str, given: Duration) -> Duration {
  std::env::var(name)
    .ok()
    .and_then(|ms| ms.parse().ok())
    .map_or(given, Duration::from_millis)
}

fn now_ms() -> u128 {
  SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis())
}

/// What the bot reads of the link: whether it is up, since when, when it last heard the node, the
/// node's home, why it last dropped, and on a person's PC each port its far end could not listen on.
#[derive(Default)]
pub struct State {
  connected_since: Option<u128>,
  heard: Option<u128>,
  home: Option<String>,
  dropped: Option<String>,
  refused: Vec<Refused>,
  written: Option<u128>,
  lists: Lists,
}

/// How many of the watch lists asked last are kept, so a frame read under one of them still lands where it put it.
const LISTS_KEPT: usize = 64;

/// The watch lists asked of the far end, by the number each was given, the latest of them kept.
#[derive(Default)]
struct Lists {
  last: u64,
  asked: VecDeque<(u64, Vec<Landing>)>,
}

impl Lists {
  fn ask(&mut self, spec: &Spec) -> u64 {
    self.last += 1;
    self.asked.push_back((self.last, spec.pull.clone()));

    while self.asked.len() > LISTS_KEPT {
      self.asked.pop_front();
    }

    self.last
  }

  /// Where a frame of what is watched lands: by the list it names, or by the spec's own where it names none, as a
  /// far end that numbers no list sends; nowhere where its list is no longer kept.
  fn landing<'a>(&'a self, spec: &'a Spec, list: Option<u64>, index: usize) -> Option<&'a Landing> {
    match list {
      None => spec.pull.get(index),
      Some(list) => self
        .asked
        .iter()
        .rev()
        .find(|(number, _)| *number == list)
        .and_then(|(_, landings)| landings.get(index)),
    }
  }
}

impl State {
  fn write(&mut self, spec: &Spec) {
    let body = json!({
      "node": spec.node,
      "state": if self.connected_since.is_some() { "connected" } else { "down" },
      "since": self.connected_since,
      "heard": self.heard,
      "home": self.home,
      "dropped": self.dropped,
      "refused": self.refused,
      "pid": std::process::id(),
    });

    let _ = write_whole(&spec.state, format!("{body}\n").as_bytes(), 0o600);
    self.written = Some(now_ms());
  }
}

/// The file in a link's folder holding what the node's last pass over its temporary folders came to.
pub const SWEPT_TEMPS_FILE: &str = "session-temps.json";

/// The sender of the connection standing now, which the control socket hands a frame to.
type Current = Arc<Mutex<Option<mpsc::UnboundedSender<Frame>>>>;

/// A path under a pull's landing, refused where it would step out of it.
pub fn landed(root: &Path, relative: &str) -> Option<PathBuf> {
  let path = Path::new(relative);

  path
    .components()
    .all(|part| matches!(part, Component::Normal(_)))
    .then(|| root.join(path))
}

/// The SSH command for one connection: the policy's login with the forwards and the far end's command.
fn ssh_command(spec: &Spec, remote_bridge: &str) -> Command {
  let (destination, options) = spec
    .ssh
    .split_last()
    .map_or((String::new(), &[][..]), |(last, rest)| (last.clone(), rest));
  // A test names a stand-in for OpenSSH that runs the far end here.
  let mut command = Command::new(std::env::var("NODE_LINK_SSH").unwrap_or_else(|_| "ssh".to_owned()));

  command.args(options).args([
    "-o",
    "ExitOnForwardFailure=yes",
    "-o",
    "ServerAliveInterval=10",
    "-o",
    "ServerAliveCountMax=3",
    "-o",
    "StreamLocalBindUnlink=yes",
  ]);
  command.arg("-L").arg(format!("{}:{}", spec.herdr.local.display(), spec.herdr.remote));
  command.arg("-R").arg(format!("{remote_bridge}:{}", spec.bridge.display()));

  for port in &spec.ports {
    command.arg("-R").arg(format!("127.0.0.1:{port}:127.0.0.1:{port}"));
  }

  let mut far = vec![
    spec.binary.as_str(),
    "serve",
    "--root",
    spec.root.as_str(),
    "--bridge",
    remote_bridge,
    "--herdr-socket",
    spec.herdr.remote.as_str(),
  ];

  if let Some(session) = &spec.herdr.session {
    far.extend(["--herdr-session", session.as_str()]);
  }

  // OpenSSH joins these words into one line the node's shell reads, so each is quoted.
  command.arg(destination).args(far.into_iter().map(shell_quoted));
  command
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);

  command
}

// The far end of a node on this machine, started under the words that run it as the node's own user: the bridge
// socket the near end holds as its bridge, and the socket it joins to its herdr session. Its end is the end of its
// standard input, so no signal need reach it across the user it runs as.
fn local_command(spec: &Spec, local: &Local) -> Command {
  let mut line: Vec<String> = local.run_as.clone();

  line.extend([
    spec.binary.clone(),
    "serve".into(),
    "--root".into(),
    spec.root.clone(),
    "--bridge".into(),
    spec.bridge.display().to_string(),
    "--herdr-socket".into(),
    spec.herdr.remote.clone(),
    "--herdr-unix".into(),
    local.herdr.display().to_string(),
  ]);

  if let Some(session) = &spec.herdr.session {
    line.extend(["--herdr-session".into(), session.clone()]);
  }

  let mut command = Command::new(&line[0]);

  command
    .args(&line[1..])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);

  command
}

// What a link to a node on this machine holds beside its mirror: the herdr socket here joined to the socket the far
// end joins to the node's herdr session.
fn local_sides(spec: &Spec, local: &Local) -> Vec<tokio::task::JoinHandle<()>> {
  let _ = std::fs::remove_file(&spec.herdr.local);

  match UnixListener::bind(&spec.herdr.local) {
    Ok(listener) => {
      let far = local.herdr.clone();

      vec![tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
          let far = far.clone();

          tokio::spawn(async move {
            if let Ok(mut far) = tokio::net::UnixStream::connect(&far).await {
              let _ = tokio::io::copy_bidirectional(&mut client, &mut far).await;
            }
          });
        }
      })]
    }
    Err(error) => {
      eprintln!("{}: {}: {error}", spec.node, spec.herdr.local.display());
      Vec::new()
    }
  }
}

// A connection to a port on a person's PC: the hub's connect program, its words ahead of the agent and the port,
// presenting a credential that reaches that agent alone.
fn hub_command(hub: &crate::spec::Hub, port: u16) -> Result<Command, String> {
  let credential = crate::hub::agent_credential(&hub.hub_env, &hub.variables.key, &hub.agent)?;
  let (program, words) =
    hub.connect.split_first().map_or(("", &[][..]), |(one, rest)| (one.as_str(), rest));
  let mut command = Command::new(program);

  command
    .args(words)
    .args([hub.agent.as_str(), &port.to_string()])
    .env(&hub.variables.credential, credential)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
  Ok(command)
}

// What a link to a person's PC holds beside its mirror, for as long as the connection stands: the herdr socket
// here joined to the far end's herdr port, and the hub let go of every listen it keeps for the agent
// (docs/person-nodes.md, 「The link over the hub」).
fn hub_sides(spec: &Spec, hub: &crate::spec::Hub) -> Vec<tokio::task::JoinHandle<()>> {
  let mut sides = Vec::new();
  let (agent, hub_env, node) = (hub.agent.clone(), hub.hub_env.clone(), spec.node.clone());
  let variables = hub.variables.clone();

  sides.push(tokio::spawn(async move {
    match crate::hub::drop_listens(&hub_env, &variables, &agent).await {
      Ok(dropped) => {
        for port in dropped {
          eprintln!("{node}: the hub let go of its listen on port {port}");
        }
      }
      Err(why) => eprintln!("{node}: the hub was not asked to let go of its listens: {why}"),
    }
  }));
  let _ = std::fs::remove_file(&spec.herdr.local);

  match UnixListener::bind(&spec.herdr.local) {
    Ok(listener) => {
      let hub = hub.clone();
      sides.push(tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
          let hub = hub.clone();
          tokio::spawn(async move { carry_over_hub(client, &hub, hub.herdr_port).await });
        }
      }));
    }
    Err(error) => eprintln!("{}: {}: {error}", spec.node, spec.herdr.local.display()),
  }

  sides
}

/// A connection the far end on a person's PC holds dialed home (docs/person-nodes.md, 「The link over the hub」): what
/// it reaches here joined first, a port the link carries or the bridge's socket and nothing else, then a new stream
/// opened to the far end's mirror port, its greeting read, the connection named on it, and the two joined.
pub async fn dial_home(
  hub: &crate::spec::Hub,
  id: u64,
  to: Home,
  ports: &[u16],
  bridge: &Path,
) -> Result<(), String> {
  let mut here: Box<dyn Stream> = match to {
    Home::Port(port) if ports.contains(&port) => Box::new(
      tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .map_err(|why| format!("port {port} here: {why}"))?,
    ),
    Home::Port(port) => return Err(format!("port {port} is not one the link carries")),
    Home::Bridge => Box::new(
      tokio::net::UnixStream::connect(bridge)
        .await
        .map_err(|why| format!("{}: {why}", bridge.display()))?,
    ),
  };
  let mut command = hub_command(hub, hub.mirror_port)?;
  let mut child = command.stderr(Stdio::null()).spawn().map_err(|why| {
    let program = command.as_std().get_program().to_string_lossy().into_owned();

    format!("{program}: {why}")
  })?;
  let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
    return Err("the hub's connect program gave no input or output".into());
  };
  let mut output = BufReader::new(output);
  let mut greeting = String::new();

  match tokio::time::timeout(DIAL_WAIT, output.read_line(&mut greeting)).await {
    Ok(Ok(read)) if read > 0 && matches!(Frame::read(&greeting), Some(Frame::Hello { .. })) => {}
    _ => return Err("the far end did not greet the stream".into()),
  }

  input
    .write_all(Frame::Back { id }.line().as_bytes())
    .await
    .map_err(|why| format!("the stream: {why}"))?;

  let mut stream = tokio::io::join(output, input);
  let _ = tokio::io::copy_bidirectional(&mut stream, &mut here).await;
  let _ = child.start_kill();

  Ok(())
}

/// One call of a personal tool asked on the runner's socket here (docs/person-nodes.md, 「Personal tools on a PC」):
/// its first line read, and refused where it is for an account other than the one the spec says the PC runs
/// personal tools for, or where it names none; otherwise a new stream opened to the far end's mirror port, its
/// greeting read, the passage named for that owner on it, the call's line sent and the two joined. The caller's
/// connection ending first ends the stream, which ends the run on the PC; the stream ending first ends the
/// connection.
pub async fn carry_run(spec_path: &Path, client: tokio::net::UnixStream) {
  let (reading, mut writing) = client.into_split();
  let mut reading = BufReader::new(reading);
  let mut first = String::new();

  if !matches!(reading.read_line(&mut first).await, Ok(read) if read > 0) {
    return;
  }

  let refuse = |why: String| crate::runner::Answered::Refused { why }.line();
  let asked_for = serde_json::from_str::<Value>(&first)
    .ok()
    .and_then(|asked| asked.get("owner").and_then(Value::as_str).map(str::to_owned));
  let spec = Spec::read(spec_path);
  let carried = match (&spec, &asked_for) {
    (Err(why), _) => Err(why.clone()),
    (_, None) => Err("the call names no owner".to_owned()),
    (Ok(spec), Some(owner)) => match (&spec.hub, &spec.runner_owner) {
      (Some(hub), Some(runs_for)) if runs_for == owner => Ok((hub.clone(), owner.clone())),
      (Some(_), Some(_)) => Err(format!("{} runs no personal tool of the account {owner}", spec.node)),
      (Some(_), None) => Err(format!(
        "{} runs no personal tools: it is shared by several accounts, or owned by none",
        spec.node
      )),
      (None, _) => Err(format!("{} is no person's PC, and runs no personal tools", spec.node)),
    },
  };
  let (hub, owner) = match carried {
    Ok(carried) => carried,
    Err(why) => {
      let _ = writing.write_all(refuse(why).as_bytes()).await;
      return;
    }
  };
  let reach_to = serde_json::from_str::<Value>(&first)
    .ok()
    .and_then(|asked| asked.get("reach").and_then(Value::as_str).map(str::to_owned));

  // A test of the account's local AI: the PC asked to reach the address, the caller told whether it did, and the
  // two joined (docs/person-nodes.md, 「A local AI on a PC」).
  if let Some(to) = reach_to {
    let (mut child, mut input, mut output) = match open_reach(&hub, &to).await {
      Ok(opened) => opened,
      Err(why) => {
        let _ = writing.write_all(refuse(why).as_bytes()).await;
        return;
      }
    };

    if writing.write_all(Frame::Reached { why: None }.line().as_bytes()).await.is_err() {
      let _ = child.start_kill();
      return;
    }

    tokio::select! {
      _ = tokio::io::copy(&mut reading, &mut input) => {}
      _ = tokio::io::copy(&mut output, &mut writing) => {
        let _ = writing.flush().await;
      }
    }

    let _ = child.start_kill();
    let _ = child.wait().await;
    return;
  }

  let mut command = match hub_command(&hub, hub.mirror_port) {
    Ok(command) => command,
    Err(why) => {
      let _ = writing
        .write_all(refuse(format!("the PC could not be reached: {why}")).as_bytes())
        .await;
      return;
    }
  };
  let mut child = match command.stderr(Stdio::null()).spawn() {
    Ok(child) => child,
    Err(why) => {
      let program = command.as_std().get_program().to_string_lossy().into_owned();
      let _ = writing.write_all(refuse(format!("{program}: {why}")).as_bytes()).await;
      return;
    }
  };
  let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
    return;
  };
  let mut output = BufReader::new(output);
  let mut greeting = String::new();

  match tokio::time::timeout(DIAL_WAIT, output.read_line(&mut greeting)).await {
    Ok(Ok(read)) if read > 0 && matches!(Frame::read(&greeting), Some(Frame::Hello { .. })) => {}
    _ => {
      let _ = writing
        .write_all(refuse("the PC's far end did not greet the stream".to_owned()).as_bytes())
        .await;
      let _ = child.start_kill();
      return;
    }
  }

  let named = format!("{}{first}", Frame::Run { owner }.line());

  if input.write_all(named.as_bytes()).await.is_err() {
    let _ = writing.write_all(refuse("the stream to the PC closed".to_owned()).as_bytes()).await;
    let _ = child.start_kill();
    return;
  }

  tokio::select! {
    _ = tokio::io::copy(&mut reading, &mut input) => {}
    _ = tokio::io::copy(&mut output, &mut writing) => {
      let _ = writing.flush().await;
    }
  }

  let _ = child.start_kill();
  let _ = child.wait().await;
}

/// How long the far end is waited on to say whether it reached a local AI's address: its own try's bound and the
/// greeting's.
const REACHED_WAIT: Duration = Duration::from_secs(20);

/// A new stream to the far end's mirror port through the hub, greeted and named for a local AI's address `to`
/// (docs/person-nodes.md, 「A local AI on a PC」), once the far end said it reached it: the hub's connect program
/// standing for the stream, what goes to the address and what comes back from it. Where it is not reached, why.
async fn open_reach(
  hub: &crate::spec::Hub,
  to: &str,
) -> Result<
  (
    tokio::process::Child,
    tokio::process::ChildStdin,
    BufReader<tokio::process::ChildStdout>,
  ),
  String,
> {
  let mut command =
    hub_command(hub, hub.mirror_port).map_err(|why| format!("the PC could not be reached: {why}"))?;
  let mut child = command.stderr(Stdio::null()).spawn().map_err(|why| {
    let program = command.as_std().get_program().to_string_lossy().into_owned();

    format!("{program}: {why}")
  })?;
  let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
    return Err("the stream to the PC has no ends".to_owned());
  };
  let mut output = BufReader::new(output);
  let mut line = String::new();
  let greeted = matches!(
    tokio::time::timeout(DIAL_WAIT, output.read_line(&mut line)).await,
    Ok(Ok(read)) if read > 0 && matches!(Frame::read(&line), Some(Frame::Hello { .. }))
  );

  if !greeted {
    let _ = child.start_kill();
    return Err("the PC's far end did not greet the stream".to_owned());
  }

  if input.write_all(Frame::Reach { to: to.to_owned() }.line().as_bytes()).await.is_err() {
    let _ = child.start_kill();
    return Err("the stream to the PC closed".to_owned());
  }

  line.clear();

  match tokio::time::timeout(REACHED_WAIT, output.read_line(&mut line)).await {
    Ok(Ok(read)) if read > 0 => match Frame::read(&line) {
      Some(Frame::Reached { why: None }) => Ok((child, input, output)),
      Some(Frame::Reached { why: Some(why) }) => {
        let _ = child.start_kill();
        Err(why)
      }
      _ => {
        let _ = child.start_kill();
        Err("the PC's far end does not carry a local AI yet".to_owned())
      }
    },
    _ => {
      let _ = child.start_kill();
      Err("the PC's far end did not say whether it reached the address".to_owned())
    }
  }
}

/// How often the near end reads its spec for the local AIs it listens for.
const REACH_EVERY: Duration = Duration::from_secs(3);

/// The ports of this machine's loopback the near end listens on for a person's local AIs (docs/person-nodes.md, 「A
/// local AI on a PC」), kept to what the spec names as it is read again: a port it names newly is listened on, one
/// it no longer names let go. Each connection taken is carried to the address the spec names for its port as it is
/// taken, and closed where the PC does not reach it.
async fn reaches(spec_path: PathBuf) {
  let mut listening: HashMap<u16, tokio::task::JoinHandle<()>> = HashMap::new();

  loop {
    let wanted: BTreeSet<u16> = match Spec::read(&spec_path) {
      Ok(spec) if spec.hub.is_some() => spec.reach.iter().map(|one| one.port).collect(),
      _ => BTreeSet::new(),
    };

    listening.retain(|port, accepting| {
      let kept = wanted.contains(port) && !accepting.is_finished();

      if !kept {
        accepting.abort();
      }

      kept
    });

    for port in wanted {
      if listening.contains_key(&port) {
        continue;
      }

      match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(listener) => {
          let spec_path = spec_path.clone();

          listening.insert(port, tokio::spawn(accept_reach(listener, port, spec_path)));
        }
        Err(why) => eprintln!("a local AI's port {port} could not be listened on: {why}"),
      }
    }

    tokio::time::sleep(REACH_EVERY).await;
  }
}

// Each connection on a local AI's port carried to the PC as the spec names the port's address now.
async fn accept_reach(listener: tokio::net::TcpListener, port: u16, spec_path: PathBuf) {
  loop {
    let Ok((client, _)) = listener.accept().await else { continue };
    let spec_path = spec_path.clone();

    tokio::spawn(async move {
      let Ok(spec) = Spec::read(&spec_path) else { return };
      let (Some(hub), Some(to)) = (
        spec.hub.as_ref(),
        spec.reach.iter().find(|one| one.port == port).map(|one| one.to.clone()),
      ) else {
        return;
      };
      let (mut child, mut input, mut output) = match open_reach(hub, &to).await {
        Ok(opened) => opened,
        Err(why) => return eprintln!("{}: a local AI at {to} was not reached: {why}", spec.node),
      };
      let (mut reading, mut writing) = client.into_split();

      tokio::select! {
        _ = tokio::io::copy(&mut reading, &mut input) => {}
        _ = tokio::io::copy(&mut output, &mut writing) => {
          let _ = writing.flush().await;
        }
      }

      let _ = child.start_kill();
      let _ = child.wait().await;
    });
  }
}

// One connection here carried to a port on the PC through the hub's connect program.
async fn carry_over_hub(client: tokio::net::UnixStream, hub: &crate::spec::Hub, port: u16) {
  let mut command = match hub_command(hub, port) {
    Ok(command) => command,
    Err(why) => return eprintln!("{}: port {port} could not be reached: {why}", hub.agent),
  };
  let mut child = match command.stderr(Stdio::null()).spawn() {
    Ok(child) => child,
    Err(error) => {
      let program = command.as_std().get_program().to_string_lossy().into_owned();

      return eprintln!("{}: port {port} could not be reached: {program}: {error}", hub.agent);
    }
  };
  let (Some(mut input), Some(mut output)) = (child.stdin.take(), child.stdout.take()) else {
    return;
  };
  let (mut reader, mut writer) = client.into_split();

  tokio::select! {
    _ = tokio::io::copy(&mut reader, &mut input) => {}
    _ = tokio::io::copy(&mut output, &mut writer) => {}
  }
  let _ = child.start_kill();
}

/// Whether two specs make the same connection, so a change between them needs no new one.
fn same_transport(one: &Spec, other: &Spec) -> bool {
  one.ssh == other.ssh
    && one.hub == other.hub
    && one.local == other.local
    && one.herdr.local == other.herdr.local
    && one.herdr.remote == other.herdr.remote
    && one.herdr.session == other.herdr.session
    && one.ports == other.ports
    && one.root == other.root
    && one.binary == other.binary
}

fn spec_stamp(path: &Path) -> Option<(i64, i64, u64)> {
  fs::metadata(path).ok().map(|meta| (meta.mtime(), meta.mtime_nsec(), meta.len()))
}

fn file_stamp(path: &Path) -> Option<(i64, i64, u64, u64)> {
  fs::metadata(path)
    .ok()
    .filter(fs::Metadata::is_file)
    .map(|meta| (meta.mtime(), meta.mtime_nsec(), meta.len(), meta.ino()))
}

/// The pushed files of a spec and what was last sent of each, kept for one connection.
struct Pushing {
  sent: HashMap<PathBuf, (i64, i64, u64, u64)>,
  // Files a pushed program named under the data root, which go to the node beside it.
  followers: BTreeSet<PathBuf>,
}

impl Pushing {
  fn new() -> Self {
    Self {
      sent: HashMap::new(),
      followers: BTreeSet::new(),
    }
  }

  /// Whether a file named by a pushed one may go along: under a root that follows, under none that is
  /// withheld unless it is one the spec hands all the same, and not one the node itself sends back.
  fn may_follow(spec: &Spec, path: &Path) -> bool {
    spec.follow.iter().any(|root| path.starts_with(root))
      && (spec.handed.iter().any(|handed| path == handed)
        || !spec.withheld.iter().any(|root| path.starts_with(root)))
      && !spec.pull.iter().any(|landing| path.starts_with(&landing.local))
  }

  fn body(
    spec: &Spec,
    node_path: Option<&str>,
    path: &Path,
    rewrite: bool,
    followers: &mut BTreeSet<PathBuf>,
  ) -> Option<Vec<u8>> {
    let bytes = fs::read(path).ok()?;

    if !rewrite || path.extension().is_none_or(|extension| extension != "json") {
      return Some(bytes);
    }

    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else { return Some(bytes) };
    let mut named = Vec::new();

    let env = NodeEnv {
      keep: &spec.env_keep,
      path: node_path,
      add: &spec.env_add,
      programs: &spec.programs,
    };

    rewrite_json(&mut value, &spec.rewrite, &env, &spec.follow, &mut named);

    for one in named {
      let path = PathBuf::from(one);

      if Self::may_follow(spec, &path) && path.is_file() {
        followers.insert(path);
      }
    }

    Some(format!("{value}\n").into_bytes())
  }

  /// Every pushed file that changed since it was last sent, sent; every one gone, said gone.
  fn push(&mut self, spec: &Spec, node_path: Option<&str>, send: &mpsc::UnboundedSender<Frame>) {
    let mut wanted: Vec<(PathBuf, bool)> = spec
      .push
      .iter()
      .flat_map(|push| push.files.iter().map(move |name| (push.local.join(name), push.rewrite)))
      .collect();

    wanted.extend(self.followers.iter().map(|path| (path.clone(), true)));

    // A file no longer pushed is forgotten as sent: the far end lets go of a place its watch list no longer names,
    // so a place named again is sent whole again.
    self.sent.retain(|path, _| wanted.iter().any(|(one, _)| one == path));

    for (path, rewrite) in wanted {
      let remote = spec.to_node(&path.to_string_lossy());

      match file_stamp(&path) {
        None => {
          if self.sent.remove(&path).is_some() {
            let _ = send.send(Frame::Gone {
              pull: None,
              path: remote,
              list: None,
            });
          }
        }
        Some(stamp) if self.sent.get(&path) == Some(&stamp) => {}
        Some(stamp) => {
          let Some(bytes) = Self::body(spec, node_path, &path, rewrite, &mut self.followers) else {
            continue;
          };

          let _ = send.send(Frame::Put {
            pull: None,
            path: remote,
            data: encode(&bytes),
            mode: Some(0o600),
            list: None,
          });
          self.sent.insert(path, stamp);
        }
      }
    }
  }
}

/// A frame the node sent, put where it lands here.
pub fn apply(spec: &Spec, frame: Frame, state: &mut State) {
  match frame {
    Frame::Hello { home, .. } => {
      state.home = Some(home);
    }
    Frame::Put {
      pull: Some(index),
      path,
      data,
      mode,
      list,
    } => {
      let (Some(landing), Some(bytes)) = (state.lists.landing(spec, list, index), decode(&data)) else {
        return;
      };
      let Some(local) = landed(&landing.local, &path) else { return };

      let _ = write_whole(&local, &bytes, mode.unwrap_or(0o600) | 0o600);
    }
    Frame::Append {
      pull,
      path,
      offset,
      data,
      list,
    } => {
      let (Some(landing), Some(bytes)) = (state.lists.landing(spec, list, pull), decode(&data)) else {
        return;
      };
      let Some(local) = landed(&landing.local, &path) else { return };

      if let Some(dir) = local.parent() {
        let _ = fs::create_dir_all(dir);
      }

      let Ok(mut file) = fs::OpenOptions::new().create(true).truncate(false).write(true).open(&local)
      else {
        return;
      };

      // What the node holds from this offset on is what this file holds from it: anything after it
      // here was written by an earlier run of the same file that the node has since replaced.
      if file.set_len(offset).is_ok() && file.seek(SeekFrom::Start(offset)).is_ok() {
        let _ = file.write_all(&bytes);
      }
    }
    Frame::Gone {
      pull: Some(index),
      path,
      list,
    } => {
      if let Some(local) =
        state.lists.landing(spec, list, index).and_then(|landing| landed(&landing.local, &path))
      {
        let _ = fs::remove_file(local);
      }
    }
    Frame::Alive { pull, alive, list } => {
      if let Some(landing) = state.lists.landing(spec, list, pull) {
        let body = json!({ "at": now_ms(), "alive": alive });

        let _ = write_whole(&landing.local.join("node-alive.json"), format!("{body}\n").as_bytes(), 0o600);
      }
    }
    Frame::Proc { files } => {
      for (name, text) in files {
        if let Some(local) = landed(&spec.proc, &name) {
          let _ = write_whole(&local, text.as_bytes(), 0o644);
        }
      }
    }
    Frame::SweptTemps { asked, report } => {
      let body = json!({ "at": asked, "report": report });
      let path = spec.state.with_file_name(SWEPT_TEMPS_FILE);

      let _ = write_whole(&path, format!("{body}\n").as_bytes(), 0o600);
    }
    Frame::Trouble { said } => eprintln!("{}: the node said: {said}", spec.node),
    Frame::Carried { refused } => {
      if refused != state.refused {
        for one in &refused {
          eprintln!("{}: the far end could not listen on port {}: {}", spec.node, one.port, one.why);
        }

        if refused.is_empty() {
          eprintln!("{}: the far end listens on every port it carries", spec.node);
        }
      }

      state.refused = refused;
      state.written = None;
    }
    _ => {}
  }
}

/// What the far end is to watch, under a number of its own, with how much of each growing file this machine already
/// holds of it, so a new connection goes on from there rather than sending every transcript again from nothing.
pub fn watch(spec: &Spec, state: &mut State) -> Frame {
  let mut held = Vec::new();

  for (index, landing) in spec.pull.iter().enumerate().filter(|(_, landing)| landing.pull.append) {
    let here = Pull {
      remote: landing.local.to_string_lossy().into_owned(),
      ..landing.pull.clone()
    };

    for path in files_of(&here) {
      if let Ok(meta) = fs::metadata(landing.local.join(&path)) {
        held.push(Held {
          pull: index,
          path,
          len: meta.len(),
        });
      }
    }
  }

  Frame::Watch {
    pulls: spec.pulls(),
    held,
    list: Some(state.lists.ask(spec)),
  }
}

// The ports here a program on a person's PC reaches, named to its far end to carry home; nothing for a node
// reached otherwise, whose connection forwards them itself.
fn carry(spec: &Spec, send: &mpsc::UnboundedSender<Frame>) {
  if spec.hub.is_some() {
    let _ = send.send(Frame::Carry {
      ports: spec.ports.clone(),
    });
  }
}

/// One connection, from its start to its end: since when it stood, where it did, and why it ended. The state is
/// written down as it ends, before what the connection started is waited for.
async fn run_once(
  spec_path: &Path,
  spec: &mut Spec,
  current: &Current,
  state: &mut State,
) -> (Option<u128>, String) {
  // The sides stand as long as this connection does.
  let (mut child, _sides) = match started(spec) {
    Ok(started) => started,
    Err(why) => return (None, why),
  };
  let (send, sending) = mpsc::unbounded_channel::<Frame>();
  let Some(input) = child.stdin.take() else { return (None, "ssh gave no input".into()) };
  let Some(mut output) = child.stdout.take() else {
    return (None, "ssh gave no output".into());
  };
  let writer = write_frames(input, sending);
  // OpenSSH's own last words, which say why a connection ended where the node said nothing.
  let last_said = Arc::new(Mutex::new(String::new()));
  let errors = keep_last_line(child.stderr.take(), last_said.clone());

  if let Ok(mut held) = current.lock() {
    *held = Some(send.clone());
  }

  let mut link = Link {
    spec_path,
    spec,
    state,
    send,
    pushing: Pushing::new(),
    node_path: None,
    stamp: spec_stamp(spec_path),
  };
  let reason = link.follow(&mut output).await;

  if let Ok(mut held) = current.lock() {
    *held = None;
  }

  drop(link);

  let since = state.connected_since.take();

  state.dropped = Some(reason.clone());
  state.write(spec);

  let _ = child.start_kill();
  let _ = child.wait().await;
  writer.abort();
  let _ = errors.await;

  let said = last_said.lock().map(|held| held.clone()).unwrap_or_default();

  (since, if said.is_empty() { reason } else { format!("{reason}: {said}") })
}

// The connection's program started, with what stands beside it.
fn started(spec: &Spec) -> Result<(tokio::process::Child, Sides), String> {
  let remote_bridge = format!("{}/data/run/bridge-{}-{}.sock", spec.root, std::process::id(), now_ms());
  let (mut command, sides) = match (&spec.hub, &spec.local) {
    (Some(hub), _) => match hub_command(hub, hub.mirror_port) {
      Ok(command) => (command, hub_sides(spec, hub)),
      Err(why) => return Err(format!("the connection could not start: {why}")),
    },
    (None, Some(local)) => (local_command(spec, local), local_sides(spec, local)),
    (None, None) => (ssh_command(spec, &remote_bridge), Vec::new()),
  };
  let sides = Sides(sides);
  let child = match command.spawn() {
    Ok(child) => child,
    Err(error) => {
      let program = command.as_std().get_program().to_string_lossy().into_owned();

      return Err(format!("the connection could not start: {program}: {error}"));
    }
  };

  Ok((child, sides))
}

fn write_frames(
  mut input: ChildStdin,
  mut sending: mpsc::UnboundedReceiver<Frame>,
) -> tokio::task::JoinHandle<()> {
  tokio::spawn(async move {
    while let Some(frame) = sending.recv().await {
      if input.write_all(frame.line().as_bytes()).await.is_err() || input.flush().await.is_err() {
        break;
      }
    }
  })
}

fn keep_last_line(errors: Option<ChildStderr>, said: Arc<Mutex<String>>) -> tokio::task::JoinHandle<()> {
  tokio::spawn(async move {
    let Some(errors) = errors else { return };
    let mut lines = BufReader::new(errors).lines();

    while let Ok(Some(line)) = lines.next_line().await {
      if !line.trim().is_empty()
        && let Ok(mut held) = said.lock()
      {
        *held = line;
      }
    }
  })
}

// One connection as it is followed.
struct Link<'a> {
  spec_path: &'a Path,
  spec: &'a mut Spec,
  state: &'a mut State,
  send: mpsc::UnboundedSender<Frame>,
  pushing: Pushing,
  // The path the node's programs are found on, once the far end has greeted.
  node_path: Option<String>,
  stamp: Option<(i64, i64, u64)>,
}

impl Link<'_> {
  // The node's frames applied and what it is sent kept up, until the connection ends; why it did.
  async fn follow(&mut self, output: &mut ChildStdout) -> String {
    let mut lines = BufReader::new(output).lines();
    let mut push_tick = tokio::time::interval(PUSH_EVERY);
    let mut spec_tick = tokio::time::interval(SPEC_EVERY);
    let unheard = bound_named("NODE_LINK_UNHEARD_MS", UNHEARD_BOUND);
    let mut heard_at = tokio::time::Instant::now();
    let beats = self.spec.hub.is_none() && self.spec.local.is_none();
    let mut beat_tick = tokio::time::interval(BEAT_EVERY);

    loop {
      tokio::select! {
        () = tokio::time::sleep_until(heard_at + unheard) => {
          break format!("nothing was heard from the node in {} seconds", unheard.as_secs_f64());
        }
        line = lines.next_line() => {
          let Ok(Some(line)) = line else { break "the session ended".to_owned() };
          heard_at = tokio::time::Instant::now();
          let Some(frame) = Frame::read(&line) else { continue };

          self.heard(frame);
        }
        // The first tick is due at once, so the first beat follows the far end's greeting.
        _ = beat_tick.tick(), if beats && self.node_path.is_some() => {
          let _ = self.send.send(Frame::Beat);
        }
        _ = push_tick.tick() => {
          if self.node_path.is_some() {
            self.pushing.push(self.spec, self.node_path.as_deref(), &self.send);
          }
        }
        _ = spec_tick.tick() => {
          if let Some(changed) = self.reread() {
            break changed;
          }
        }
      }
    }
  }

  fn heard(&mut self, frame: Frame) {
    let now = now_ms();

    // A connection made is said at once; while it stands, the state is written every few
    // seconds of frames.
    let hello = matches!(frame, Frame::Hello { .. });

    if let Frame::Hello { path, .. } = &frame {
      self.greeted(path, now);
    }

    if let (Frame::Dial { id, to }, Some(hub)) = (&frame, &self.spec.hub) {
      let (id, to, hub, ports, bridge) =
        (*id, *to, hub.clone(), self.spec.ports.clone(), self.spec.bridge.clone());
      let node = self.spec.node.clone();

      tokio::spawn(async move {
        if let Err(why) = dial_home(&hub, id, to, &ports, &bridge).await {
          eprintln!("{node}: a connection on the node was not dialed home: {why}");
        }
      });
    }

    apply(self.spec, frame, self.state);
    self.state.heard = Some(now);

    if hello || self.state.written.is_none_or(|at| now.saturating_sub(at) >= HEARD_EVERY.as_millis()) {
      self.state.write(self.spec);
    }
  }

  fn greeted(&mut self, path: &str, now: u128) {
    let head = self.spec.path_head.join(":");

    self.node_path = Some(if head.is_empty() { path.to_owned() } else { format!("{head}:{path}") });

    if self.state.connected_since.is_none() {
      eprintln!("{}: link up", self.spec.node);
    }

    self.state.connected_since = Some(now);
    self.state.dropped = None;
    let _ = self.send.send(Frame::Near {
      node: self.spec.node.clone(),
    });
    self.ask_watched();
    self.pushing = Pushing::new();
  }

  // What the far end is asked to watch, make and carry.
  fn ask_watched(&mut self) {
    let _ = self.send.send(watch(self.spec, self.state));
    let _ = self.send.send(Frame::Folders {
      paths: self.spec.folders.clone(),
      shared_with: self.spec.folders_shared_with,
    });
    carry(self.spec, &self.send);
  }

  // The spec read again where its file moved; why the connection ends where it names another transport.
  fn reread(&mut self) -> Option<String> {
    let now = spec_stamp(self.spec_path);

    if now == self.stamp {
      return None;
    }

    self.stamp = now;

    match Spec::read(self.spec_path) {
      Ok(read) if same_transport(self.spec, &read) => {
        *self.spec = read;

        // Before the far end greets, what it is asked waits for the greeting, which asks it whole and after
        // the node's name.
        if self.node_path.is_some() {
          self.ask_watched();
        }
      }
      Ok(read) => {
        *self.spec = read;
        return Some("the node's connection was changed".to_owned());
      }
      Err(error) => eprintln!("{error}"),
    }

    None
  }
}

// What a connection holds beside its mirror, ended with it.
struct Sides(Vec<tokio::task::JoinHandle<()>>);

impl Drop for Sides {
  fn drop(&mut self) {
    for side in &self.0 {
      side.abort();
    }
  }
}

/// The bot's questions on the control socket: a signal for a process on the node, the pass over its
/// temporary folders, and the link's own state. One JSON line in, one out.
async fn control(listener: UnixListener, current: Current, state_path: PathBuf) {
  loop {
    let Ok((stream, _)) = listener.accept().await else { continue };
    let current = current.clone();
    let state_path = state_path.clone();

    tokio::spawn(async move {
      let (reading, mut writing) = stream.into_split();
      let mut line = String::new();

      if BufReader::new(reading).read_line(&mut line).await.is_err() {
        return;
      }

      let asked: Value = serde_json::from_str(line.trim_end()).unwrap_or(Value::Null);
      let frame = match asked.get("signal") {
        Some(signal) => Some(Frame::Signal {
          pid: signal.get("pid").and_then(Value::as_i64).unwrap_or(0) as i32,
          birth: signal.get("birth").and_then(Value::as_str).map(str::to_owned),
          signal: signal.get("signal").and_then(Value::as_i64).unwrap_or(i64::from(libc::SIGTERM)) as i32,
        }),
        None => Frame::read(&line).filter(|frame| matches!(frame, Frame::SweepTemps { .. })),
      };
      let answer = match frame {
        Some(frame) => {
          let sender = current.lock().ok().and_then(|held| held.clone());

          match sender {
            Some(sender) if sender.send(frame).is_ok() => json!({ "ok": true }),
            _ => json!({ "ok": false, "error": "the link to the node is down" }),
          }
        }
        None => fs::read_to_string(&state_path)
          .ok()
          .and_then(|text| serde_json::from_str(&text).ok())
          .unwrap_or(json!({ "state": "unknown" })),
      };

      let _ = writing.write_all(format!("{answer}\n").as_bytes()).await;
    });
  }
}

pub fn bind(path: &Path) -> std::io::Result<UnixListener> {
  bind_mode(path, 0o600)
}

/// A socket bound at `path` with the mode given, its folder made where it is not.
pub fn bind_mode(path: &Path, mode: u32) -> std::io::Result<UnixListener> {
  if let Some(dir) = path.parent() {
    fs::create_dir_all(dir)?;
  }

  let _ = fs::remove_file(path);
  let listener = UnixListener::bind(path)?;

  fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(mode))?;

  Ok(listener)
}

/// The mode of the bridge socket a node on this machine reaches as its own user: open to every user that reaches
/// its folder, which the folder's own mode leaves to the owner's user and the node's.
const SHARED_SOCKET_MODE: u32 = 0o666;

pub async fn connect(spec_path: PathBuf) -> Result<(), String> {
  let mut spec = Spec::read(&spec_path)?;
  let current: Current = Arc::new(Mutex::new(None));
  let control_listener =
    bind(&spec.control).map_err(|error| format!("{}: {error}", spec.control.display()))?;
  let bridge_mode = if spec.local.is_some() { SHARED_SOCKET_MODE } else { 0o600 };
  let bridge_listener =
    bind_mode(&spec.bridge, bridge_mode).map_err(|error| format!("{}: {error}", spec.bridge.display()))?;

  tokio::spawn(control(control_listener, current.clone(), spec.state.clone()));

  // On a person's PC, each local AI of its account's listened for here and carried to the PC.
  if spec.hub.is_some() {
    tokio::spawn(reaches(spec_path.clone()));
  }

  // On a person's PC, each call of a personal tool asked here carried to the PC's runner over a stream of its own.
  if let (Some(_), Some(socket)) = (&spec.hub, &spec.runner) {
    let listener = bind(socket).map_err(|error| format!("{}: {error}", socket.display()))?;
    let spec_path = spec_path.clone();

    tokio::spawn(async move {
      loop {
        let Ok((stream, _)) = listener.accept().await else { continue };
        let spec_path = spec_path.clone();

        tokio::spawn(async move { carry_run(&spec_path, stream).await });
      }
    });
  }

  {
    let spec_path = spec_path.clone();

    tokio::spawn(async move {
      loop {
        let Ok((stream, _)) = bridge_listener.accept().await else { continue };
        let Ok(spec) = Spec::read(&spec_path) else { continue };

        tokio::spawn(async move {
          let deploy = spec.deploy.clone();
          let node = spec.node.clone();
          let verbs = spec.bridge_verbs.clone();

          let _ = bridge::answer(stream, deploy, node, verbs, move |path| spec.here(path)).await;
        });
      }
    });
  }

  let mut state = State::default();
  // A test names a shorter first wait.
  let first_wait = bound_named("NODE_LINK_FIRST_WAIT_MS", FIRST_WAIT);
  let mut wait = first_wait;

  loop {
    state.connected_since = None;
    state.write(&spec);

    let began = std::time::Instant::now();
    let (since, reason) = run_once(&spec_path, &mut spec, &current, &mut state).await;

    match since {
      Some(since) => eprintln!(
        "{}: link down after {} seconds: {reason}",
        spec.node,
        now_ms().saturating_sub(since) / 1000
      ),
      None => eprintln!("{}: link not made: {reason}", spec.node),
    }
    state.dropped = Some(reason);
    state.write(&spec);

    // A connection that stood a while was a good one, and the next try starts from the shortest wait.
    wait = if began.elapsed() > LONGEST_WAIT { first_wait } else { (wait * 2).min(LONGEST_WAIT) };
    tokio::time::sleep(wait).await;

    if let Ok(read) = Spec::read(&spec_path) {
      spec = read;
    }
  }
}
