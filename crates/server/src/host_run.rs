//! One run left in its agent's host (docs/agent-control.md, 「The host」): its execution row begun, the
//! envelope written, the pointer put in the inbox of the data root's agent host (started where a copy of the
//! data root has none), the grant given and the start waited for. Nobody collects it: the run closes its own
//! row.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use agent_host::disk::{private_dir, publish, publish_bytes, read_json};
use agent_host::envelope::Outcome;
use agent_host::identity::ProcessIdentity;
use agent_host::layout::Layout;
use policy::deployment::DEPLOYMENT;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::door::execution::{Row, cancelled};
use crate::places::Ground;

// The waits before a launch whose host did not come up tries again; a test names a shorter one, which
// stands for each.
const PLACE_RETRIES: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(5)];

fn place_retries() -> [Duration; 2] {
  match std::env::var("BMO_PLACE_RETRY_MS").ok().and_then(|wait| wait.parse().ok()) {
    Some(wait) => [Duration::from_millis(wait); 2],
    None => PLACE_RETRIES,
  }
}

// How often a launch looks again for a host to stand.
const HOST_LOOK: Duration = Duration::from_millis(100);

/// The program a run starts: its words, the directory it works in, its environment and what it reads
/// on its standard input.
#[derive(Clone, Debug, serde::Deserialize, Serialize)]
pub struct Command {
  pub args: Vec<String>,
  pub cwd: String,
  pub env: BTreeMap<String, String>,
  pub stdin: Option<String>,
}

// The data root's agent host holding the claim now, where a live one does.
fn host_claim(data: &Path) -> Option<ProcessIdentity> {
  let held: ProcessIdentity = read_json(&Layout::new(data).claim())?;

  held.alive().then_some(held)
}

// The data root's agent host, waited for until it takes the claim: started first where a copy of the data
// root has none. The bot's own host is its unit's, which systemd stands up again however long that takes;
// a copy's is the transient unit started here, and its ending without a claim is what ends the wait. A
// launch whose run is cancelled meanwhile stops waiting.
async fn ensure_host(ground: &Ground, names: &[&str]) -> Result<ProcessIdentity, String> {
  let data = &ground.roots.data;

  if let Some(held) = host_claim(data) {
    return Ok(held);
  }

  let copy_unit = match ground.copy() {
    Some(_) => Some(start_copy_host(ground).await.map_err(|why| {
      format!("host-unavailable: agent-host for {} could not be started: {why}", data.display())
    })?),
    None => None,
  };

  loop {
    tokio::time::sleep(HOST_LOOK).await;

    if let Some(held) = host_claim(data) {
      return Ok(held);
    }

    if cancelled(&ground.db, names).await.unwrap_or(false) {
      return Err("cancelled: the run was cancelled while it waited for its host".to_owned());
    }

    if let Some(unit) = &copy_unit
      && !unit_standing(ground, unit).await
      && host_claim(data).is_none()
    {
      return Err(format!(
        "host-unavailable: the copy's agent-host unit {unit} ended without taking the claim at {}",
        Layout::new(data).claim().display()
      ));
    }
  }
}

// Whether a user unit is still standing: anything but systemd saying it is inactive or failed.
async fn unit_standing(ground: &Ground, unit: &str) -> bool {
  let Some(program) = ground.machine().program("systemctl") else { return true };
  let mut command = std::process::Command::new(program);

  command
    .args(["--user", "is-active", &format!("{unit}.service")])
    .stdin(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
  harness_machine::model_use::with_user_bus(&mut command);

  match tokio::process::Command::from(command).output().await {
    Ok(done) => !matches!(String::from_utf8_lossy(&done.stdout).trim(), "inactive" | "failed"),
    // A systemctl that cannot be asked has not said the unit is gone.
    Err(_) => true,
  }
}

// The pointer to the envelope put in the host's inbox, written beside its name and moved into place.
fn point(data: &Path, agent: &str, name: &str, directory: &Path) -> std::io::Result<()> {
  let inbox = Layout::new(data).inbox();
  let body = json!({ "agent": agent, "envelope": directory }).to_string();

  private_dir(&inbox)?;
  publish_bytes(&inbox.join(name), body.as_bytes())
}

// A copy's host, started as a transient user unit with the properties of the bot's own; answers the unit's
// name.
async fn start_copy_host(ground: &Ground) -> Result<String, String> {
  let root = ground.roots.data.to_string_lossy().into_owned();
  let unit = format!("bmo-agent-host-copy-{}", &format!("{:x}", Sha256::digest(root.as_bytes()))[..12]);
  let binary = [ground.roots.deploy.clone(), ground.code_root()]
    .into_iter()
    .map(|tree| tree.join("bin").join("agent-host"))
    .find(|binary| binary.exists())
    .unwrap_or_else(|| ground.roots.deploy.join("bin").join("agent-host"));
  let mut command = tokio::process::Command::new("systemd-run");

  command
    .args(["--user", "--quiet", "--collect", &format!("--unit={unit}"), "-p", "KillMode=process"])
    .args(["-p", "OOMPolicy=continue"])
    .arg(&binary)
    .args(["serve", "--data-root", &root, "--idle"])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null());

  if ground.vars().get("XDG_RUNTIME_DIR").is_none_or(String::is_empty) {
    // SAFETY: `getuid` reads the process's own user id and cannot fail.
    command.env("XDG_RUNTIME_DIR", format!("/run/user/{}", unsafe { libc::getuid() }));
  }

  if ground.vars().get("DBUS_SESSION_BUS_ADDRESS").map(String::as_str) == Some("disabled:") {
    command.env_remove("DBUS_SESSION_BUS_ADDRESS");
  }

  let done = command.output().await.map_err(|why| why.to_string())?;

  if done.status.success() {
    return Ok(unit);
  }

  let said = String::from_utf8_lossy(&done.stderr).trim().to_owned();

  Err(if said.is_empty() { format!("systemd-run exited {}", done.status) } else { said })
}

// The row a run left in a host begins with.
fn first_body(agent: &str, root: &str) -> serde_json::Map<String, Value> {
  let body = json!({
    "id": format!("bmo-execution-{}", uuid::Uuid::new_v4()),
    "agent": agent,
    "root": root,
    "parent": null,
    "role": null,
    "model": null,
    "effort": null,
    "sessionId": null,
    "provider": DEPLOYMENT.agent_key,
    "line": "coordinator",
    "paneId": null,
    "state": "launching",
    "startedAt": crate::now_ms(),
    "endedAt": null,
    "exitCode": null,
  });

  body.as_object().cloned().unwrap_or_default()
}

/// One run left in its agent's host, as its caller names it: whose host takes it, the agent it is carried
/// for where that is another, the name its row is rooted on and its unit goes by, what a person watching
/// herdr reads it as, and the program.
pub struct Left<'a> {
  pub agent: &'a str,
  /// The agent the run works for where the host is another's, such as a supervisor's person-book run in the
  /// writer's host, which its row names in the host's place.
  pub for_agent: Option<&'a str>,
  pub name: &'a str,
  pub title: &'a str,
  pub command: Command,
}

// The envelope of a run nobody collects: no owner and no policy, so the host neither answers to a collector
// for it nor reads a launch policy again at its start.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LeftEnvelope<'a> {
  command: &'a Command,
  title: &'a str,
}

/// One run started and left in its agent's host — a runner's coordinator — its
/// execution row rooted on the run's own name, which is what makes the name read as alive while it runs and
/// what a stop of that name reaches. The run closes its own row; what this answers is whether it started,
/// or the code of the reason it did not, with the row closed as a launch that never ran.
pub async fn leave(ground: &Ground, left: Left<'_>) -> Result<(), String> {
  let mut body = first_body(left.agent, left.name);

  if let Some(served) = left.for_agent {
    body.insert("agent".into(), json!(served));
  }

  let mut row = Row::open(&ground.db, body).await.map_err(|why| why.detail)?;
  let ended = match left_in_host(ground, &left, &row).await {
    Ok(()) => {
      row.set("paneId", Value::Null);
      row.set("state", json!("running"));
      Ok(())
    }
    Err(code) => {
      row.set("state", json!("launch-error"));
      row.set("endedAt", json!(crate::now_ms()));
      row.set("exitCode", json!(1));
      row.set("reconciliationEvidence", json!(code));
      Err(code)
    }
  };

  // A run that started closes its own row, and one with nothing to do may have closed it already: running
  // is written only over a row still open (docs/agent-control.md, 「Identity and launch handshake」).
  let saved = if ended.is_ok() {
    row.save_while_open(&ground.db).await.map(drop)
  } else {
    row.save(&ground.db).await
  };

  if let Err(why) = saved {
    eprintln!("{}: the row could not be saved: {}", row.id(), why.detail);
  }

  ended
}

// The run placed in its host and its start waited for, or the code of why it did not start.
async fn left_in_host(ground: &Ground, left: &Left<'_>, row: &Row) -> Result<(), String> {
  let data = &ground.roots.data;
  let directory = data.join("executions").join(row.id());

  private_dir(&data.join("executions")).map_err(|why| why.to_string())?;
  std::fs::create_dir(&directory).map_err(|why| why.to_string())?;

  let names = [row.id(), row.root()];
  let mut placed = Err(String::new());

  for wait in std::iter::once(None).chain(place_retries().into_iter().map(Some)) {
    if let Some(wait) = wait {
      eprintln!(
        "{}: {} could not be placed ({}); trying again in {}ms",
        left.agent,
        row.id(),
        placed.as_ref().err().map_or("", String::as_str),
        wait.as_millis()
      );
      tokio::time::sleep(wait).await;
    }

    // The envelope is whole and granted before the pointer is put down: the host may take the pointer the
    // moment it is written.
    let envelope = LeftEnvelope {
      command: &left.command,
      title: left.title,
    };

    publish(&directory.join("command.json"), &envelope).map_err(|why| why.to_string())?;
    publish(&directory.join("grant"), &json!({ "nonce": uuid::Uuid::new_v4().to_string() }))
      .map_err(|why| why.to_string())?;
    placed = match ensure_host(ground, &names).await {
      Ok(held) => point(data, left.agent, row.id(), &directory)
        .map(|()| held)
        .map_err(|why| format!("host-unavailable: {why}")),
      Err(why) => Err(why),
    };

    if placed.as_ref().is_ok() || placed.as_ref().is_err_and(|why| !why.starts_with("host-unavailable")) {
      break;
    }
  }

  let mut holder = match placed {
    Ok(holder) => holder,
    Err(why) => {
      let _ = std::fs::remove_dir_all(&directory);

      return Err(why.split(':').next().unwrap_or("launch-error").to_owned());
    }
  };
  // The host's start is waited for until it says the run started or how it ended; a host gone meanwhile
  // is waited for again, and only one that can no longer stand ends the wait.
  while !directory.join("started.json").exists() && !directory.join("outcome.json").exists() {
    let cancel = || publish_bytes(&directory.join("cancel"), b"");

    if !holder.alive() {
      holder = match ensure_host(ground, &names).await {
        Ok(held) => held,
        Err(why) => {
          let _ = cancel();
          return Err(why.split(':').next().unwrap_or("host-unavailable").to_owned());
        }
      };
    }

    tokio::time::sleep(Duration::from_millis(50)).await;
  }

  if !directory.join("started.json").exists() {
    let outcome: Option<Outcome> = read_json(&directory.join("outcome.json"));

    return Err(outcome.map_or("launch-error", |outcome| outcome.cause.as_str()).to_owned());
  }

  Ok(())
}
