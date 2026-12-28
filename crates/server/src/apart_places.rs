//! The places a thrown-away session on a road whose program carries its own sends goes out in
//! (docs/api.md, 「sessions」): one place a session, named after it and marked as its own by a record in it,
//! so it stands under no agent's row and no sweep of leftovers takes it down while the session stands; ended
//! with the session, and every one the process before this one left ended as a server starts, since a
//! thrown-away session does not outlive the process that started it, except one carrying a send in flight
//! that the server picks up, a job's among them, which stands until that send's end is handed back and is
//! ended then (docs/sessions.md, 「A restart hands the session over」). A place on a node that was not reached as
//! it ended is kept, unmarked from the node, and ended again once the node is heard from (docs/work-nodes.md,
//! 「The workplace on a node」).

use std::path::Path;

use agent_session::SessionId;
use node_link::serve::APART_PLACE;
use policy::fill_marks;
use policy::place_words::PLACE_WORDS;
use serde_json::{Value, json};

use crate::Refusal;
use crate::lines::place::{Place, places_dir, token_of};
use crate::lines::token;
use crate::places::Ground;
use crate::places::locks::{agent_lock_path, hold};
use crate::watches::links;

/// The record a thrown-away session's place keeps while the session stands, naming the session.
pub const PLACE_RECORD: &str = "apart-place.json";

// The record's field naming the node an ended place is still to be ended on.
const ENDED_ON: &str = "endedOn";

/// The place a thrown-away session's sends go into, by the session's id: its agent and its number.
pub fn place_name(session: &SessionId) -> String {
  let named: String = session
    .0
    .chars()
    .map(|one| if one.is_ascii_alphanumeric() || one == '-' { one } else { '-' })
    .collect();

  format!("{APART_PLACE}{named}")
}

/// Whether a name is a thrown-away session's place, as its record says.
pub fn is_apart_place(data: &Path, name: &str) -> bool {
  agent_host::disk::read_json::<Value>(&Place::of(data, name).path.join(PLACE_RECORD))
    .is_some_and(|record| record["place"] == name)
}

/// The session a thrown-away session's place stands for, as its record names it; none for a name that is no
/// such place or whose record names no session.
pub fn session_of(data: &Path, name: &str) -> Option<String> {
  let record = agent_host::disk::read_json::<Value>(&Place::of(data, name).path.join(PLACE_RECORD))?;

  if record["place"] != name {
    return None;
  }

  record["session"].as_str().filter(|session| !session.is_empty()).map(str::to_owned)
}

/// The agent whose thrown-away session a place is, as its record names the session: the name before the
/// session's last `@`, where the run marker stands even for a node checkout's `base@node` agent; none for a
/// name that is no such place.
pub fn session_agent(data: &Path, name: &str) -> Option<String> {
  let session = session_of(data, name)?;
  let agent = session.rsplit_once('@').map_or(session.as_str(), |(agent, _)| agent);

  (!agent.is_empty()).then(|| agent.to_owned())
}

/// A job's run as the place it works in is shown to a person: the item it works where the job holds one, the
/// seat agent that does its work where the job has one yet, and the run's own name last, joined as the place's
/// words join them. A part that is missing is left out and the order of the rest stands: `Job#721 · coder-01 ·
/// job-814206`, `Job#721 · job-814206`, `coder-01 · job-814206`, `job-814206`. Reads look for the item first, which
/// is what a person hunts for, and the run's name is never the part a label opens with.
pub fn job_label(run: &str, item: Option<i64>, agent: Option<&str>) -> String {
  let words = &PLACE_WORDS.job_place;
  let mut parts = vec![];

  if let Some(item) = item {
    parts.push(fill_marks(&words.item, &[("item", &item.to_string())]));
  }

  if let Some(agent) = agent {
    parts.push(fill_marks(&words.agent, &[("agent", agent)]));
  }

  parts.push(run.to_owned());

  parts.join(&words.between)
}

/// What a thrown-away session's place is shown as by a person reading herdr: the job whose run works in it,
/// named by its item, the agent that does its work and its run; the place's own name for a place that stands
/// for no session, for a run that works for no job, and for a place whose job cannot be read. The name a
/// place is kept under — its folder, its record, its lock and the key the sweeps read it by — never moves
/// with this label.
pub async fn label(ground: &Ground, name: &str) -> String {
  let Some(session) = session_of(&ground.roots.data, name) else {
    return name.to_owned();
  };
  let job = match crate::job_facts::named_by_session(&ground.db, &session).await {
    Ok(Some(job)) => job,
    Ok(None) => return name.to_owned(),
    Err(why) => {
      eprintln!("{name}: its job was not read, so its place keeps its own name: {}", why.detail);

      return name.to_owned();
    }
  };

  job_label(
    &job.run,
    (job.item > 0).then_some(job.item),
    job.agent.as_deref().filter(|agent| !agent.is_empty()),
  )
}

/// Every thrown-away session's place standing now, by its name.
pub fn apart_places(data: &Path) -> Vec<String> {
  let Ok(entries) = std::fs::read_dir(places_dir(data)) else {
    return vec![];
  };

  entries
    .filter_map(|entry| entry.ok())
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .filter(|name| is_apart_place(data, name))
    .collect()
}

/// A session's place made ready for its sends: its folder and the record that names it, with the account its run
/// is of where it is one's, whose record of a node places it (docs/person-nodes.md, 「Which node is a person's」).
pub fn mark(ground: &Ground, name: &str, session: &SessionId, account: Option<&str>) -> Result<(), String> {
  let path = Place::of(&ground.roots.data, name).path;
  let record = json!({ "place": name, "session": session.0, "account": account });

  std::fs::create_dir_all(&path).map_err(|why| format!("{}: {why}", path.display()))?;
  std::fs::write(path.join(PLACE_RECORD), record.to_string())
    .map_err(|why| format!("{}: {why}", path.display()))
}

/// The account a thrown-away session's place runs for, as its record names it; none for a run of no account.
pub fn account_of(data: &Path, name: &str) -> Option<String> {
  let record = agent_host::disk::read_json::<Value>(&Place::of(data, name).path.join(PLACE_RECORD))?;

  record["account"].as_str().map(str::to_owned)
}

/// The node a thrown-away session's place stands on now: for a run of an account, the node the account's present
/// record names, the place marked again and that node's link spec written where it names another than the
/// place's mark; the mark as it stands otherwise (docs/person-nodes.md, 「Which node is a person's」).
pub async fn placed_now(ground: &Ground, name: &str) -> Result<Option<String>, Refusal> {
  let place = ground.roots.place(name);
  let marked = links::place_node(&place);
  let Some(account) = account_of(&ground.roots.data, name) else {
    return Ok(marked);
  };
  let now = crate::person_nodes::node_of(&ground.db, &account).await?;

  if now == marked {
    return Ok(marked);
  }

  let Some(cwd) = links::place_cwd(&place) else {
    return Err(Refusal::failed(format!("{name}: its mark names no folder, so it is not placed again")));
  };

  links::mark_place_on(&place, now.as_deref(), &cwd).map_err(Refusal::failed)?;

  if let Some(node) = &now
    && let Err(why) =
      links::write_node_spec(&ground.db, ground.peers.machines.as_ref(), &ground.roots, node).await
  {
    eprintln!("{name}: {node}'s link spec was not written again: {why}");
  }

  Ok(now)
}

// The node an ended place is still to be ended on, as its record names it.
fn ended_on(data: &Path, name: &str) -> Option<String> {
  let record = agent_host::disk::read_json::<Value>(&Place::of(data, name).path.join(PLACE_RECORD))?;

  record[ENDED_ON].as_str().map(str::to_owned)
}

/// A session's place ended: its program released, the session token it carried taken back, its workspace
/// closed in the herdr of the node it stands on, or of this machine, and its folder taken away, under its
/// lock, taken once a send still holding it ends however long that takes. The workspace lives as long as the
/// session: no send's end closes it. Where the workspace of a node's place could not be closed, the folder stays
/// for [`end_owed`].
pub async fn end(ground: &Ground, name: &str) {
  let _held = match hold(agent_lock_path(&ground.roots.data, name)).await {
    Ok(held) => held,
    Err(fault) => return eprintln!("thrown-away place {name}: its lock could not be taken ({fault})"),
  };

  end_held(ground, name).await;
}

/// Every place ended while its node was not reached, ended again where that node is heard from or keeps no
/// workplace any more.
pub async fn end_owed(ground: &Ground) {
  let data = &ground.roots.data;

  for name in apart_places(data) {
    let Some(node) = ended_on(data, &name) else { continue };

    if !ground.node_heard(Some(&node)) && has_workplace(ground, &node).await {
      continue;
    }

    let _held = match hold(agent_lock_path(data, &name)).await {
      Ok(held) => held,
      Err(fault) => {
        eprintln!("thrown-away place {name}: its lock could not be taken ({fault})");
        continue;
      }
    };

    // A send that readied the place while the lock was waited for wrote its record anew.
    if ended_on(data, &name).is_some() {
      end_held(ground, &name).await;
    }
  }
}

// Whether a node still keeps a workplace; one that cannot be read is taken to, so nothing owed there is dropped.
async fn has_workplace(ground: &Ground, node: &str) -> bool {
  let found = store::one(
    &ground.db,
    r#"SELECT 1 AS "one" FROM "node_workplaces" WHERE "node" = $1"#,
    vec![node.into()],
  )
  .await;

  !matches!(found, Ok(None))
}

// The place ended, its lock held by the caller.
async fn end_held(ground: &Ground, name: &str) {
  let data = &ground.roots.data;
  let place = Place::of(data, name);
  let node = links::place_node(&ground.roots.place(name)).or_else(|| ended_on(data, name));

  if let Some(token) = place.release().await.as_ref().and_then(token_of) {
    token::revoke(ground, token).await;
  }

  // Stood under the label the place shows, since a herdr that lost its tokens finds a home by that label.
  let closed = match ground.home_on(name, &label(ground, name).await, node.as_deref()).await {
    Ok(Some(home)) => home.close().await.map(drop).map_err(|why| why.message),
    Ok(None) => Ok(()),
    Err(why) => Err(why.detail),
  };

  if let Err(why) = closed {
    eprintln!("thrown-away place {name}: its workspace was not closed ({why})");

    if let Some(node) = node
      && has_workplace(ground, &node).await
    {
      return owe(&place.path, name, &node);
    }
  }

  let _ = std::fs::remove_dir_all(&place.path);
}

// A place kept to be ended on its node later: the node written in its record, then its mark taken off, so the
// node's link names it no more and the far end lets it go as soon as it is connected.
fn owe(path: &Path, name: &str, node: &str) {
  let record_path = path.join(PLACE_RECORD);
  let Some(mut record) = agent_host::disk::read_json::<Value>(&record_path) else {
    return eprintln!("thrown-away place {name}: its record was not read, so it keeps its mark");
  };

  record[ENDED_ON] = node.into();

  let owed = agent_host::disk::publish_bytes(&record_path, record.to_string().as_bytes())
    .map_err(|why| format!("{}: {why}", record_path.display()))
    .and_then(|()| links::mark_place_node(path, None));

  if let Err(why) = owed {
    eprintln!("thrown-away place {name}: it was not kept to be ended on {node}: {why}");
  }
}

/// The run a thrown-away place's hooks write for, as the place's run names it: a run in a pane of its own whose
/// line holds its stops (docs/agent-control.md, 「What a resident send reads」); none for a place naming none.
pub fn run_of(data: &Path, name: &str) -> Option<String> {
  crate::door::place_run::read_run(&Place::of(data, name).path).and_then(|run| run.name)
}

/// Every thrown-away place whose hooks write for the run named, but the one named `beside`, ended: the run's
/// send has ended, and its end has been handed back.
pub async fn end_run_places(ground: &Ground, run: &str, beside: &str) {
  for name in apart_places(&ground.roots.data) {
    if name != beside && run_of(&ground.roots.data, &name).as_deref() == Some(run) {
      end(ground, &name).await;
    }
  }
}

/// Every thrown-away session's place the process before this one left, ended as a server starts, after the
/// sends it left in flight are picked up: how many. A place carrying a send the pickup adopted stays, its
/// session ending with that send, and so does a place whose hooks write for such a send's run. What each place
/// ended held is written to the log first — the program its record names, whether that process runs, and what
/// its pane's head was last answered — since taking the place down takes that evidence with it.
pub async fn sweep(ground: &Ground) -> usize {
  let sends = crate::run_pickup::in_flight(&ground.db).await.unwrap_or_default();
  let carrying: Vec<String> = sends
    .iter()
    .map(|send| crate::run_pickup::place_name_of(&ground.roots.data, send))
    .collect();
  let mut ended = 0;

  for name in apart_places(&ground.roots.data) {
    let found = crate::door::liveness::place_found(&Place::of(&ground.roots.data, &name));
    let run = run_of(&ground.roots.data, &name);

    if carrying.contains(&name) || sends.iter().any(|send| run.as_deref() == Some(send.run.as_str())) {
      println!("agency: thrown-away place {name} carries a send picked up, kept until it ends: {found}");
      continue;
    }

    println!("agency: thrown-away place {name} as the last process left it: {found}");
    end(ground, &name).await;
    ended += 1;
  }

  ended
}
