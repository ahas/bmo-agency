//! `worker_ask`: a supervisor hands a small coding task to a run of the worker role, with no queue item: a
//! slot of the role asked and waited for however long the line takes, one run of the role at the task's
//! folder on the road the slot carries, and the words it wrote and the files it changed read back
//! (docs/tools.md, 「The worker ask」).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use credential::Credential;
use serde::Deserialize;
use serde_json::{Value, json};
use tool_call::account_service::identity_key;
use tool_call::{Answer, Control, Handed, Run, Session};

pub mod ground;

use ground::{Environment, Reach, made_plainly, process_environment};

/// The entry the manifest declares.
pub const NAMESPACE: &str = "bmo";
pub const NAME: &str = "worker_ask";
pub const TITLE: &str = "Ask a worker run";
pub const DESCRIPTION: &str = "Give a run of the worker role a small coding task with no queue item, and answer with its words and the files it changed.";
pub const CAPABILITIES: &[&str] = &["room.tools"];

/// The role a worker ask runs as, and the source its slot is asked under (docs/role-slots.md, 「Who takes a
/// slot」).
pub const ROLE: &str = "worker";
pub const SOURCE: &str = "ask";

/// How often a waiting slot asks again for its admission: a pace, never a bound on how long the ask waits.
pub const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// How many admissions a waiting ask asks between two looks for the slots dead asks left.
pub const LOOKS_PER_SWEEP: u32 = 30;

pub fn entry() -> String {
  format!("{NAMESPACE}/{NAME}")
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskInput {
  pub words: String,
  #[serde(default)]
  pub folder: Option<String>,
  /// A personal app of the person the session acts for, whose folder of 'my apps' the run works in.
  #[serde(default)]
  pub app: Option<String>,
}

/// The folder under the data root the apps' sources stand in, one folder an app, which a person's PC reads as its
/// own (docs/person-nodes.md, 「Personal apps」).
pub const MY_APPS: &str = "my-apps";

/// The guide an app's run is led by, under the tree the tool reads `prompts/` from.
pub const GUIDE: &str = "prompts/agents/worker/app-guide.md";

/// An app's name: a lower-case letter, then lower-case letters, digits and `_`.
pub fn app_name(name: &str) -> bool {
  name.chars().next().is_some_and(|first| first.is_ascii_lowercase())
    && name.chars().all(|one| one.is_ascii_lowercase() || one.is_ascii_digit() || one == '_')
}

// The app's folder and the guide its run is led by, or why it cannot be asked: an app and a folder together, an app
// under a record naming no account, a name outside an app's alphabet, or a guide that cannot be read.
fn app_of(session: &Session, input: &AskInput) -> Result<Option<(String, String)>, String> {
  let Some(app) = input.app.as_deref().map(str::trim).filter(|app| !app.is_empty()) else {
    return Ok(None);
  };

  if input.folder.as_deref().is_some_and(|folder| !folder.trim().is_empty()) {
    return Err("name an app or a folder, not both".to_owned());
  }

  if session.owner_account.as_deref().is_none_or(|account| account.trim().is_empty()) {
    return Err("this session acts for no person, and makes no personal app".to_owned());
  }

  if !app_name(app) {
    return Err(format!(
      "{app:?} is no app's name: a lower-case letter, then lower-case letters, digits and `_`"
    ));
  }

  let here =
    std::env::current_dir().map_err(|why| format!("the tool's working folder cannot be read: {why}"))?;
  let tree = tool_call::prompts_tree(&here)?;
  let guide = std::fs::read_to_string(tree.join(GUIDE))
    .map_err(|why| format!("the guide {GUIDE} could not be read: {why}"))?;
  let folder = session.data_root()?.join(MY_APPS).join(app);

  Ok(Some((folder.to_string_lossy().into_owned(), guide)))
}

/// Agency's server as the tool reaches it (docs/tools.md, 「The worker ask」), and the pace a waiting slot asks
/// again at.
pub struct Api {
  pub control: Control,
  /// The pace a waiting slot asks again at for its admission: never a bound on how long it waits.
  pub pace: std::time::Duration,
}

impl Api {
  /// The server the call's data root describes, each variable this process holds standing first.
  pub fn from_record(session: &Session) -> Result<Self, String> {
    Self::read(&session.data_root()?, |name| std::env::var(name).ok())
  }

  /// The server the data root's `env/agency.env` describes, each variable `variable` answers standing first.
  pub fn read(data_root: &Path, variable: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
    Ok(Self {
      control: Control::read(data_root, variable)?,
      pace: LOOK_EVERY,
    })
  }

  // A read answered whenever agency answers: no timeout cuts the wait.
  async fn get(&self, path: &str) -> Result<(reqwest::StatusCode, Value), String> {
    let request = reqwest::Client::new().get(format!("{}{path}", self.control.base()));
    let answered = self
      .control
      .send(request)
      .await
      .map_err(|why| format!("agency could not be asked {path}: {why}"))?;
    let status = answered.status();

    Ok((status, answered.json().await.unwrap_or(Value::Null)))
  }

  // A request answered once agency answers, a send's once it has ended, however long that takes.
  async fn post(&self, path: &str, body: Value) -> Result<(reqwest::StatusCode, Value), String> {
    self.send(reqwest::Method::POST, path, body).await
  }

  async fn patch(&self, path: &str, body: Value) -> Result<(reqwest::StatusCode, Value), String> {
    self.send(reqwest::Method::PATCH, path, body).await
  }

  // Everything an owner holds given back.
  async fn release(&self, owner: &str) -> Result<(reqwest::StatusCode, Value), String> {
    let request = reqwest::Client::new()
      .delete(format!("{}/slot-requests", self.control.base()))
      .query(&[("owner", owner)]);
    let answered = self
      .control
      .send(request)
      .await
      .map_err(|why| format!("agency could not be asked to release {owner}: {why}"))?;
    let status = answered.status();

    Ok((status, answered.json().await.unwrap_or(Value::Null)))
  }

  async fn send(
    &self,
    method: reqwest::Method,
    path: &str,
    body: Value,
  ) -> Result<(reqwest::StatusCode, Value), String> {
    let request = reqwest::Client::new()
      .request(method, format!("{}{path}", self.control.base()))
      .json(&body);
    let answered = self
      .control
      .send(request)
      .await
      .map_err(|why| format!("agency could not be asked {path}: {why}"))?;
    let status = answered.status();

    Ok((status, answered.json().await.unwrap_or(Value::Null)))
  }
}

/// The folder a run works in: a folder the caller named, made where its own ground reaches; the folder this
/// entry derived for an app, made where it always stood; or, where the call named neither, the asking
/// supervisor's own scratch workspace under the data root. Nothing is named to the caller: a folder that stands
/// is answered as the place it stands at, which is the road the slot carries to the run.
fn workspace(session: &Session, folder: Option<&str>, reach: Option<&Reach>) -> Result<PathBuf, String> {
  if let Some(folder) = folder {
    return match reach {
      Some(reach) => reach.work_folder(folder),
      None => made_plainly(folder),
    };
  }

  let path = tool_call::agent_workspace(&session.data_root()?, &asker(session));

  made_plainly(&path.to_string_lossy())
}

/// Every file path a run's log lines name as changed, under the folder the run worked in.
fn changed(lines: &[Value], folder: &Path) -> Vec<String> {
  let mut found = BTreeSet::new();
  let prefix = folder.to_string_lossy().into_owned();

  fn walk(value: &Value, prefix: &str, found: &mut BTreeSet<String>) {
    match value {
      Value::Object(map) => {
        for (key, value) in map {
          if matches!(key.as_str(), "path" | "file" | "filePath" | "file_path")
            && let Some(path) = value.as_str()
            && path.starts_with(prefix)
          {
            found.insert(path.to_owned());
          }

          walk(value, prefix, found);
        }
      }
      Value::Array(items) => items.iter().for_each(|item| walk(item, prefix, found)),
      _ => {}
    }
  }

  for line in lines {
    walk(line, &prefix, &mut found);
  }

  found.into_iter().collect()
}

/// One worker ask, answered with the run's words and the files it changed.
pub async fn ask(session: &Session, input: AskInput) -> Answer {
  let api = match Api::from_record(session) {
    Ok(api) => api,
    Err(why) => return Answer::failure(why),
  };

  ask_with(&api, &process_environment, session, input).await
}

/// The same ask against the server the caller names, reading what the record does not name from `environment`
/// rather than this process's own, for a test of the refusals and the round trip.
pub async fn ask_with(api: &Api, environment: &Environment, session: &Session, input: AskInput) -> Answer {
  match asked(api, environment, session, input).await {
    Ok(answer) | Err(answer) => answer,
  }
}

async fn asked(
  api: &Api,
  environment: &Environment,
  session: &Session,
  input: AskInput,
) -> Result<Answer, Answer> {
  if input.words.trim().is_empty() {
    return Err(Answer::failure("words must not be empty"));
  }

  let (input, guide, named) = for_app(session, input)?;
  let folder = folder_of(api, environment, session, &input, named).await?;

  // Read before a slot is asked, so no slot stands held while the gate's translator works.
  let words = english(session, input.words.trim()).await;

  give_back_dead(api).await;

  let asker = asker(session);
  let slot = asked_slot(api, &asker, &input.words, &folder).await?;
  let Some(token) = text(&slot, "token").map(str::to_owned) else {
    return Err(Answer::failure("agency answered the slot with no token"));
  };
  let (run_session, run) = bound_run(api, &token, slot, &folder, &asker).await?;
  let since = now_ms();
  let prompt = prompt_of(&folder, &input, guide, &words);
  let turned = ok(
    api
      .post(
        &format!("/sessions/{run_session}/messages"),
        json!({
          "prompt": prompt,
          "resume": { "kind": "auto" },
          "name": run,
          "title": format!("asked by {asker}"),
          "chat": Run::of(session).chat.unwrap_or_default(),
          "hearsWords": true,
          "variables": {},
          "endsSession": true,
        }),
      )
      .await,
    "the run did not come back",
  );
  // A send that came back ended its session, and the slot with it.
  let turned = match turned {
    Ok(turned) => turned,
    Err(why) => {
      finish(api, &token, &format!("failed: {why}"), false).await;

      return Err(Answer::failure(why));
    }
  };

  Ok(answered(api, &turned, since, &folder).await)
}

// The input with the folder of the app it names, and that app's guide, beside the folder the caller named.
fn for_app(
  session: &Session,
  input: AskInput,
) -> Result<(AskInput, Option<String>, Option<String>), Answer> {
  // The folder as the caller named it, kept across an app's name replacing it: only what a caller named is
  // judged against its own ground, since an app's folder is derived by this entry (docs/tools.md).
  let named = input
    .folder
    .as_deref()
    .map(str::trim)
    .filter(|folder| !folder.is_empty())
    .map(str::to_owned);
  let (input, guide) = match app_of(session, &input) {
    Ok(Some((folder, guide))) => (
      AskInput {
        folder: Some(folder),
        ..input
      },
      Some(guide),
    ),
    Ok(None) => (input, None),
    Err(why) => return Err(Answer::failure(why)),
  };

  Ok((input, guide, named))
}

// The folder the run works in, judged against the caller's ground before anything is made.
async fn folder_of(
  api: &Api,
  environment: &Environment,
  session: &Session,
  input: &AskInput,
  named: Option<String>,
) -> Result<PathBuf, Answer> {
  // The folder the caller named is judged against its own ground before its name is carried to any unit:
  // beyond that ground it is refused in the one sentence, and a ground no unit can answer closes the ask rather
  // than letting the run work anywhere (docs/account-isolation.md, 「A hosted entry's path」).
  let reach = match named.as_deref() {
    Some(folder) => match Reach::judge(session, environment, folder).await {
      Ok(reach) => Some(reach),
      Err(why) => return Err(Answer::failure(why)),
    },
    None => None,
  };
  let worked = input.folder.as_deref().map(str::trim).filter(|folder| !folder.is_empty());
  // A checkout is judged before anything is made: one on a node is no folder here.
  let checkout = match worked {
    Some(folder) => checkout_of(api, Path::new(folder)).await,
    None => Ok(None),
  };

  match checkout {
    Ok(Some(checkout)) if checkout.node.is_some() => {
      return Err(Answer::failure(format!(
        "{} is {}'s checkout on {}, and this tool names no folder on that node",
        worked.unwrap_or_default(),
        checkout.repository,
        checkout.node.unwrap_or_default()
      )));
    }
    Ok(_) => {}
    Err(why) => return Err(Answer::failure(why)),
  }

  workspace(session, worked.or(named.as_deref()), reach.as_ref()).map_err(Answer::failure)
}

async fn asked_slot(api: &Api, asker: &str, words: &str, folder: &Path) -> Result<Value, Answer> {
  let key = format!("{SOURCE}:{asker}:{}:{}", now_ms(), std::process::id());
  let asked = json!({
    "requestKey": key,
    "owner": key,
    "role": ROLE,
    "source": SOURCE,
    "title": first_line(words),
    "askedBy": asker,
    "path": folder.display().to_string(),
  });
  ok(api.post("/slot-requests", asked).await, "no slot was asked").map_err(Answer::failure)
}

// The run started on the slot once it is let in and bound to it, its session and its name; the slot is given
// back where any of that fails.
async fn bound_run(
  api: &Api,
  token: &str,
  slot: Value,
  folder: &Path,
  asker: &str,
) -> Result<(String, String), Answer> {
  // The run starts on the slot once it is let in; the slot's road is agency's to read (docs/api.md, 「sessions」).
  if let Err(why) = admitted(api, token, slot).await {
    finish(api, token, "cancelled: never let in", true).await;

    return Err(Answer::failure(why));
  }

  let start = json!({
    "scope": "role",
    "agentName": ROLE,
    "slot": token,
    "cwd": folder.display().to_string(),
  });
  let run_session = match ok(api.post("/sessions", start).await, "the worker run was not started") {
    Ok(started) => match text(&started, "id") {
      Some(id) => id.to_owned(),
      None => {
        finish(api, token, "cancelled: its run was not started", true).await;

        return Err(Answer::failure("agency answered the worker run with no session"));
      }
    },
    Err(why) => {
      finish(api, token, "cancelled: its run was not started", true).await;

      return Err(Answer::failure(why));
    }
  };
  let run = format!("{SOURCE}-{asker}-{}", now_ms());

  if let Err(why) = ok(
    api
      .patch(&format!("/slot-requests/{token}"), json!({ "state": "bound", "childId": run }))
      .await,
    "the slot was not bound",
  ) {
    finish(api, token, "cancelled: not bound", true).await;

    return Err(Answer::failure(why));
  }

  Ok((run_session, run))
}

fn prompt_of(folder: &Path, input: &AskInput, guide: Option<String>, words: &str) -> String {
  match (&guide, &input.app) {
    (Some(guide), Some(app)) => format!(
      "Work in {}, the folder of the personal app {}, and follow the guide below.\n\n{}\n\n{guide}",
      folder.display(),
      app.trim(),
      words
    ),
    _ => format!("Work in {}.\n\n{words}", folder.display()),
  }
}

// What the run said, with the files it changed; a failure saying why where the run did not answer, or answered
// with neither words nor a changed file.
async fn answered(api: &Api, turned: &Value, since: i64, folder: &Path) -> Answer {
  let lines: Vec<Value> = api
    .get(&format!("/log/agents/{ROLE}/lines?since={since}"))
    .await
    .ok()
    .and_then(|(_, body)| body.get("lines").and_then(Value::as_array).cloned())
    .unwrap_or_default();
  let files = changed(&lines, folder);
  let mut said = text(turned, "answer").unwrap_or_default().trim_end().to_owned();
  let outcome = text(turned, "outcome").unwrap_or("unknown");
  let failed = if outcome != "answered" {
    Some(format!("the worker run did not answer: {outcome}: {}", why_of(turned)))
  } else if said.is_empty() && files.is_empty() {
    Some("the worker run answered with no words and changed no file".to_owned())
  } else {
    None
  };

  if !files.is_empty() {
    said.push_str("\n\nFiles changed:\n");

    for file in files {
      said.push_str(&format!("- {file}\n"));
    }
  }

  match failed {
    Some(why) => Answer::failure(format!("{why}\n\n{said}").trim_end().to_owned()),
    None => Answer::text(said),
  }
}

// Why a run ended as it did, as its send's end names it.
fn why_of(turned: &Value) -> &str {
  text(turned, "reason")
    .filter(|why| !why.trim().is_empty())
    .or_else(|| turned.pointer("/engineError/kind").and_then(Value::as_str))
    .unwrap_or("no reason was given")
}

/// A repository checkout a folder is: the repository's name and the node it stands on, where it is not this
/// machine.
struct Checkout {
  repository: String,
  node: Option<String>,
}

// The repository checkout the folder is, read from agency's repositories, or none.
async fn checkout_of(api: &Api, folder: &Path) -> Result<Option<Checkout>, String> {
  let said = ok(api.get("/repositories").await, "the repositories could not be read")?;

  for repository in said.get("items").and_then(Value::as_array).into_iter().flatten() {
    let name = text(repository, "name").unwrap_or_default();
    let checkouts = repository.get("checkouts").and_then(Value::as_array).cloned().unwrap_or_default();

    for place in std::iter::once(repository).chain(checkouts.iter()) {
      if text(place, "path").is_some_and(|path| Path::new(path) == folder) {
        return Ok(Some(Checkout {
          repository: name.to_owned(),
          node: text(place, "nodeName").map(str::to_owned),
        }));
      }
    }
  }

  Ok(None)
}

/// The slot let in, asked for its admission at the pace however long the line takes; or why it never will
/// be: it was given back before it was let in, or agency could not be asked.
async fn admitted(api: &Api, token: &str, mut slot: Value) -> Result<Value, String> {
  let path = format!("/slot-requests/{token}");
  let mut looks = 0;

  loop {
    match text(&slot, "state") {
      Some("active") => return Ok(slot),
      Some(state @ ("released" | "cancelled" | "finished")) => {
        return Err(format!("the slot was given back ({state}) before it was let in"));
      }
      _ => {}
    }

    tokio::time::sleep(api.pace).await;
    looks += 1;

    if looks % LOOKS_PER_SWEEP == 0 {
      give_back_dead(api).await;
    }

    let said = ok(api.patch(&path, json!({})).await, "the slot could not be let in")?;

    slot = match said.get("request").filter(|request| !request.is_null()) {
      Some(now) => now.clone(),
      None => ok(api.get(&path).await, "the slot could not be read")?,
    };

    if text(&slot, "state") == Some("active") && said.get("request").is_none_or(Value::is_null) {
      slot["state"] = json!("waiting");
    }
  }
}

// The slots asks whose process is gone still hold, given back. A request bound to a session is left: its send
// may still be working, and ends the session itself.
async fn give_back_dead(api: &Api) {
  let path = format!("/slot-requests?role={ROLE}");
  let open = match ok(api.get(&path).await, "the slots dead asks left could not be read") {
    Ok(open) => open,
    Err(why) => return eprintln!("{why}"),
  };

  for request in open.get("items").and_then(Value::as_array).into_iter().flatten() {
    if text(request, "source") != Some(SOURCE) || text(request, "session").is_some() {
      continue;
    }

    let Some(owner) = text(request, "owner").filter(|owner| asked_by_a_gone_process(owner)) else {
      continue;
    };

    if let Err(why) = ok(api.release(owner).await, "a dead ask's slot was not given back") {
      eprintln!("{why}");
    }
  }
}

// Whether the owner is an ask's, `ask:<name>:<moment>:<pid>`, whose process no longer stands on this machine.
fn asked_by_a_gone_process(owner: &str) -> bool {
  owner
    .strip_prefix(SOURCE)
    .and_then(|rest| rest.strip_prefix(':'))
    .and_then(|rest| rest.rsplit_once(':'))
    .and_then(|(_, pid)| pid.parse::<u32>().ok())
    .is_some_and(|pid| !Path::new("/proc").join(pid.to_string()).exists())
}

// The slot given back with what its run came to, cancelled where it never ran.
async fn finish(api: &Api, token: &str, outcome: &str, cancel: bool) {
  let body = json!({ "state": "finished", "outcome": outcome, "cancel": cancel });

  if let Err(why) =
    ok(api.patch(&format!("/slot-requests/{token}"), body).await, "the slot was not given back")
  {
    eprintln!("{why}");
  }
}

// A call whose answer must be a success: its body, or the error agency gave.
fn ok(answered: Result<(reqwest::StatusCode, Value), String>, what: &str) -> Result<Value, String> {
  let (status, said) = answered?;

  if status.is_success() {
    return Ok(said);
  }

  let why = said.get("error").and_then(Value::as_str).unwrap_or("no reason given");

  Err(format!("{what}: agency answered {status}: {why}"))
}

fn text<'a>(value: &'a Value, field: &str) -> Option<&'a str> {
  value.get(field).and_then(Value::as_str).filter(|text| !text.is_empty())
}

// The ask's first line, which its slot is listed by.
fn first_line(words: &str) -> String {
  words.trim().lines().next().unwrap_or_default().chars().take(120).collect()
}

// The supervisor the asking send is, else the record's own, else the chat supervisor.
fn asker(session: &Session) -> String {
  Run::of(session)
    .agent
    .or_else(|| session.variables.get(tool_call::AGENT_VARIABLE).cloned())
    .map(|agent| agent.trim().to_owned())
    .filter(|agent| !agent.is_empty())
    .unwrap_or_else(|| "chat".to_owned())
}

pub async fn call(session: &Session, arguments: Value) -> Result<Answer, String> {
  let input: AskInput =
    serde_json::from_value(arguments).map_err(|why| format!("invalid arguments: {NAME}: {why}"))?;

  Ok(ask(session, input).await)
}

pub async fn answer(handed: Handed) -> Result<Value, String> {
  tool_call::answer_entry(handed, &entry(), call).await
}

fn now_ms() -> i64 {
  std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map_or(0, |since| since.as_millis() as i64)
}

/// The longest the gate is waited on for the English of an ask's words; its translator works through a queue.
pub const GATE_CEILING: std::time::Duration = std::time::Duration::from_secs(120);

/// The words a run is handed, in English (docs/tools.md, 「The worker ask」): words in the Latin script as written,
/// and any other as the gate the record names reads them into English, else as written, each outcome told once on
/// the error stream. Never refused for its language.
pub async fn english(session: &Session, words: &str) -> String {
  let latin = words.chars().filter(|letter| letter.is_alphabetic()).all(
    |letter| matches!(letter, 'a'..='z' | 'A'..='Z' | '\u{00c0}'..='\u{024f}' | '\u{1e00}'..='\u{1eff}'),
  );

  if latin {
    return words.to_owned();
  }

  match gate_reading(session, words).await {
    Ok((text, true)) => {
      eprintln!("worker_ask: the words were put into English by the gate");
      text
    }
    Ok((text, false)) => {
      eprintln!("worker_ask: the words were put into English only in part by the gate");
      text
    }
    Err(why) => {
      eprintln!("worker_ask: the words go as written: {why}");
      words.to_owned()
    }
  }
}

// What a unit is called with: agency's key first with the unit's own token behind it, else that token alone.
pub(crate) fn unit_credential(
  session: &Session,
  callee: &'static str,
  token: Option<String>,
) -> Option<Credential> {
  match session.data_root().ok().and_then(|root| identity_key(&root)) {
    Some(key) => Some(Credential::new(callee, key).or_old(token)),
    None => token.map(|token| Credential::new(callee, token)),
  }
}

// The gate's reading of `words` into English and whether it is whole, at the address and with the token file the
// record names, else this process's environment, asked under agency's key first.
async fn gate_reading(session: &Session, words: &str) -> Result<(String, bool), String> {
  let named = |name: &str| {
    session
      .variables
      .get(name)
      .cloned()
      .or_else(|| std::env::var(name).ok())
      .map(|value| value.trim().to_owned())
      .filter(|value| !value.is_empty())
  };
  let address = named("BMO_GATE_URL").ok_or("the record names no gate in BMO_GATE_URL")?;
  let token = named("BMO_GATE_TOKEN_FILE")
    .ok_or_else(|| "the record names no gate token in BMO_GATE_TOKEN_FILE".to_owned())
    .and_then(|file| {
      std::fs::read_to_string(&file)
        .map(|token| token.trim().to_owned())
        .map_err(|why| format!("the gate's token file could not be read: {why}"))
    });
  let credential = unit_credential(session, "gate", token.as_ref().ok().cloned())
    .ok_or_else(|| token.err().unwrap_or_default())?;
  let mut request = reqwest::Client::new()
    .post(format!("{}/translations", address.trim_end_matches('/')))
    .json(&json!({ "language": "en", "originals": [words] }))
    .timeout(GATE_CEILING);

  if let Some(account) = session.owner_account.as_deref().map(str::trim).filter(|named| !named.is_empty()) {
    request = request.header("Acting-Account", account);
  }

  let answer = credential
    .send(request)
    .await
    .map_err(|why| format!("the gate did not answer: {why}"))?;

  if !answer.status().is_success() {
    return Err(format!("the gate answered {}", answer.status()));
  }

  let body: Value = answer.json().await.map_err(|why| format!("the gate's answer is no reading: {why}"))?;
  let reading = &body["readings"][0];

  match (reading["text"].as_str(), reading["whole"].as_bool()) {
    (Some(text), Some(whole)) => Ok((text.to_owned(), whole)),
    _ => Err("the gate's answer is no reading".to_owned()),
  }
}
