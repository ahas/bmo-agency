//! The Claude logins' watch on the keepalive pass (docs/cache-fallback.md, 「A login that is about to
//! end」): a login that has ended marked so every walk passes it over, a login signed in again losing
//! that mark, and a login near its end, or past it, published once for that ending as
//! `account-login-notice`, which the consumer owning the owner's chat says there; beside each, the
//! account's token for the work nodes (docs/work-nodes.md, 「The logins on a node」), marked apart from its
//! login here. Nothing here launches anything, and nothing here keeps a credential.

use std::collections::BTreeMap;
use std::path::Path;

use policy::providers::claude_code::CLAUDE_CODE;
use serde::Serialize;
use store::run;

use crate::Refusal;
use crate::control::claude_accounts::{
  Account, Judging, NODE_TOKEN_GONE_KEY, account_open, accounts, login_end, login_standing,
};
use crate::door::place_run::read_run;
use crate::door::turn::{account_of_login, program_login};
use crate::events::{Bus, Event};
use crate::lines::fault;
use crate::lines::place::{Place, places_dir};
use crate::now_ms;
use crate::queue::settings;
use crate::watches::links::Roots;

/// Which login of an account a notice is about: the one on this machine, or its token for the work nodes.
const LOGIN_HERE: &str = "here";
const NODE_TOKEN: &str = "node-token";

/// A login's end found by the watch, published once for that ending (docs/api.md, 「Events」): the account,
/// by id and name, which login it is, how it stands, how long is left where that is read, and the words the
/// policy composes of it with the one command the owner runs. Saying it to the owner is the consumer's.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountLoginNotice {
  pub account: String,
  pub name: String,
  /// `here` or `node-token`.
  pub login: &'static str,
  /// `gone`, `ending` or `missing`.
  pub stands: &'static str,
  pub left_ms: Option<f64>,
  pub notice: String,
}

impl Event for AccountLoginNotice {
  const NAME: &'static str = "account.changed";
}

// The variables a program is handed its login by.
const LOGIN_VARIABLES: [&str; 2] = ["CLAUDE_CONFIG_DIR", "CLAUDE_CODE_OAUTH_TOKEN"];

// What a warning about one ending is recorded under, so the same ending is said once.
fn notice_key(account: &str) -> String {
  format!("claude_login_notice:{account}")
}

async fn every(db: &sea_orm::DatabaseConnection) -> Result<Vec<Account>, Refusal> {
  accounts(db).await.map_err(|refused| fault(refused.error))
}

async fn named(db: &sea_orm::DatabaseConnection, id: &str) -> Result<Option<Account>, Refusal> {
  Ok(every(db).await?.into_iter().find(|account| account.id == id))
}

/// Every login read once on the pass, as it stands at `now` in milliseconds, each account's token for the
/// work nodes with it.
pub async fn watch(judging: Judging<'_>, events: &Bus, roots: &Roots, now: i64) -> Result<(), Refusal> {
  let db = judging.db;

  // An endpoint account holds no login for the watch to read: the judgement lifts its mark off its key.
  for account in every(db).await?.into_iter().filter(|account| account.credential_file().is_some()) {
    clear_if_back(db, &account.id, &roots.data, now).await?;

    let held = named(db, &account.id).await?.unwrap_or(account);

    if login_end(&held).is_some_and(|end| end <= now as f64) {
      mark_gone(db, &held.id, now).await?;
    }

    let held = named(db, &held.id).await?.unwrap_or(held);

    tell(db, events, &held, &roots.data, now).await?;

    // A token account's own file is its login here too, whose year the watch above already reads.
    if held.credential.node_token_apart()
      && held.node_token_end(&roots.data).is_some_and(|end| end <= now as f64)
    {
      mark_node_token_gone(db, &held, &roots.data).await?;
    }

    tell_node_token(db, events, &held, roots, now).await?;
  }

  retire_closed(judging, &roots.data, now).await
}

/// Every standing program whose login cannot answer now — off, its window full, waiting for a person —
/// taken down where no turn is in it, so the loop in its pane does not start it again on that login and
/// resume its session there: the place is handed back to the host, and the next turn of that agent stands
/// its program again on the login the walk offers then, a fresh session where the login moved. A program
/// that names no login of its own is the machine's and is left alone.
pub async fn retire_closed(judging: Judging<'_>, data_root: &Path, now: i64) -> Result<(), Refusal> {
  let accounts = every(judging.db).await?;
  let Ok(places) = std::fs::read_dir(places_dir(data_root)) else { return Ok(()) };

  for entry in places.flatten() {
    let Some(agent) = entry.file_name().to_str().map(str::to_owned) else { continue };
    let place = Place::of(data_root, &agent);
    let Some(program) = place.program() else { continue };
    let env = &program.command.env;

    if !LOGIN_VARIABLES
      .iter()
      .any(|variable| env.get(*variable).is_some_and(|value| !value.is_empty()))
    {
      continue;
    }

    if read_run(&place.path).is_some_and(|run| run.ended_at.is_none()) {
      continue;
    }

    let Some(account) = account_of_login(&accounts, &program_login(Path::new(""), env), data_root) else {
      continue;
    };

    if account_open(judging, &account, now).await.map_err(|refused| fault(refused.error))? {
      continue;
    }

    if place.release().await.is_some() {
      println!("{agent}: its program stood on {account}, which does not answer now, and was taken down");
    }
  }

  Ok(())
}

// A login standing again, read off the credential rather than anybody's word: a moment in the future is
// a login somebody has signed in to since, as a key written after the mark is an endpoint account's, and
// the mark goes.
async fn clear_if_back(
  db: &sea_orm::DatabaseConnection,
  id: &str,
  data_root: &Path,
  now: i64,
) -> Result<(), Refusal> {
  let Some(held) = named(db, id).await? else { return Ok(()) };

  if held.needs_login_at.is_none() || !held.login_back_here(data_root, now) {
    return Ok(());
  }

  run(
    db,
    r#"UPDATE "claude_accounts" SET "needs_login_at" = NULL WHERE "id" = $1"#,
    vec![id.into()],
  )
  .await?;
  println!("claude account {id}: its login is standing again");

  Ok(())
}

/// A login found gone, which the walk passes over until a person signs in again.
pub async fn mark_gone(db: &sea_orm::DatabaseConnection, id: &str, now: i64) -> Result<(), Refusal> {
  let Some(held) = named(db, id).await? else { return Ok(()) };

  if held.needs_login_at.is_some() {
    return Ok(());
  }

  run(
    db,
    r#"UPDATE "claude_accounts" SET "needs_login_at" = $1 WHERE "id" = $2"#,
    vec![(now / 1000).into(), id.into()],
  )
  .await?;
  println!("claude account {id}: its login is gone and waits for a person");

  Ok(())
}

/// A moment as JavaScript writes a number into text, so a warning recorded here or by the TypeScript side
/// (`packages/agent/claude-login.ts`) is read as the same ending by the other.
pub fn moment_text(moment: f64) -> String {
  if moment.fract() == 0.0 && moment.abs() < 1e15 {
    format!("{}", moment as i64)
  } else {
    format!("{moment}")
  }
}

// How long is left, as the login's message says it.
fn span(left: f64) -> String {
  let wording = &CLAUDE_CODE.login;

  if left < 60.0 * 60_000.0 {
    wording.minutes.replace("{n}", &((left / 60_000.0).round().max(1.0) as i64).to_string())
  } else {
    wording.hours.replace("{n}", &((left / (60.0 * 60_000.0)).round() as i64).to_string())
  }
}

// A moment as the day it falls on, which is how a token's end is said.
fn day_text(moment: f64) -> String {
  chrono::DateTime::from_timestamp_millis(moment as i64)
    .map_or_else(|| moment_text(moment), |at| at.format("%Y-%m-%d").to_string())
}

/// The one command that signs this account in again on this machine.
pub fn login_command(account: &Account) -> String {
  let wording = &CLAUDE_CODE.login;
  let command = if account.credential.token_file().is_some() {
    &wording.token_command
  } else {
    &wording.directory_command
  };

  command.replace("{path}", &account.credential.path().to_string_lossy())
}

/// The warning about one login's ending, as the owner reads it: the account, when it ends, the one command
/// the owner runs, and, where the account carries on by its token for the work nodes once its login ends,
/// that it does and the moment that token ends; never anything out of its credential.
pub fn notice(account: &Account, gone: bool, left_ms: Option<f64>, carried_until: Option<f64>) -> String {
  let wording = &CLAUDE_CODE.login;
  let span = left_ms.map(span);
  let when = match (gone, span) {
    (true, _) => wording.gone.clone(),
    (false, None) => wording.ending.clone(),
    (false, Some(span)) => wording.ending_in.replace("{left}", &span),
  };
  let token = account.credential.token_file().is_some();
  let after = match (carried_until, gone) {
    (Some(end), true) => wording.carried_on.replace("{end}", &day_text(end)),
    (Some(end), false) => wording.carries_on.replace("{end}", &day_text(end)),
    (None, true) => wording.gone_after.clone(),
    (None, false) => wording.ending_after.clone(),
  };

  [
    wording.head.replace("{name}", &account.name).replace("{when}", &when),
    wording.run.clone(),
    login_command(account),
    if token { wording.token_after.clone() } else { wording.directory_after.clone() },
    after,
  ]
  .join("\n")
}

/// The ending published once: recorded under the moment it is about as it is published, so a later pass
/// over the same ending publishes nothing. Delivering it is the consumer's. An endpoint account has no
/// login to end and is never told about.
pub async fn tell(
  db: &sea_orm::DatabaseConnection,
  events: &Bus,
  account: &Account,
  data_root: &Path,
  now: i64,
) -> Result<(), Refusal> {
  let standing = login_standing(account, now);

  // A login never held here has no end to tell of; the account list and the road's sentence say it.
  if matches!(standing, "standing" | "none") || account.credential_file().is_none() {
    return Ok(());
  }

  let end = login_end(account);
  let about = end.map_or_else(|| account.needs_login_at.unwrap_or(0).to_string(), moment_text);
  let key = notice_key(&account.id);

  if settings::get(db, &key).await?.as_deref() == Some(about.as_str()) {
    return Ok(());
  }

  let left = end.map(|end| (end - now as f64).max(0.0));
  let gone = standing == "gone";
  // A directory account carries on by its token for the work nodes once its login here ends, where that
  // token answers (docs/cache-fallback.md, 「A directory account carries on by its token」).
  let carried_until = account
    .credential
    .node_token_apart()
    .then(|| account.answering_node_token(data_root))
    .flatten()
    .and_then(|_| account.node_token_end(data_root));

  events.publish(AccountLoginNotice {
    account: account.id.clone(),
    name: account.name.clone(),
    login: LOGIN_HERE,
    stands: if gone { "gone" } else { "ending" },
    left_ms: left,
    notice: notice(account, gone, left, carried_until),
  });

  settings::set(db, &key, &about).await
}

// The settings an account's token for the work nodes is kept apart under (docs/work-nodes.md, 「The
// logins on a node」): the mark of one found gone, and the notice said about it.
fn node_gone_key(account: &str) -> String {
  format!("{NODE_TOKEN_GONE_KEY}{account}")
}

fn node_notice_key(account: &str) -> String {
  format!("claude_node_token_notice:{account}")
}

// Which token for the nodes this machine holds now: the moment its file was written, or none held.
fn node_stamp(account: &Account, data_root: &Path) -> String {
  account.node_token_stamp(data_root)
}

/// Whether the account's token for the work nodes is marked gone. The mark names the token held when it
/// was made, so a token made since stands clear of it with nobody's word.
pub async fn node_token_gone(
  db: &sea_orm::DatabaseConnection,
  account: &Account,
  data_root: &Path,
) -> Result<bool, Refusal> {
  Ok(
    settings::get(db, &node_gone_key(&account.id)).await?.as_deref()
      == Some(node_stamp(account, data_root).as_str()),
  )
}

/// The account's token for the work nodes found gone, as it is held now, which a run on a node passes
/// over until a person makes another; nothing for an endpoint account, which has none.
pub async fn mark_node_token_gone(
  db: &sea_orm::DatabaseConnection,
  account: &Account,
  data_root: &Path,
) -> Result<(), Refusal> {
  if account.node_token_file(data_root).is_none() || node_token_gone(db, account, data_root).await? {
    return Ok(());
  }

  settings::set(db, &node_gone_key(&account.id), &node_stamp(account, data_root)).await?;
  println!(
    "claude account {}: its token for the work nodes is gone and waits for a person",
    account.id
  );

  Ok(())
}

/// A program's turn that failed on its login where the program was handed a directory account's token for
/// the work nodes, on this machine or on a node: that token is found gone, marked and told once, as a job's
/// run finds it (docs/cache-fallback.md, 「A directory account carries on by its token」). Anything else the
/// turn failed on, and a program on any other login, leaves every mark as it stands. A mark that cannot be
/// written is said, never the turn's own failure.
pub async fn node_token_refused(
  ground: &crate::places::Ground,
  env: &BTreeMap<String, String>,
  said: &str,
) {
  use crate::job_run::claude::failure::{AccountFailure, of_unanswered};

  if of_unanswered(said, "").account_failure() != Some(AccountFailure::Login) {
    return;
  }

  let login = program_login(Path::new(""), env);

  if login.token.is_none() {
    return;
  }

  let marked = async {
    let held = every(&ground.db).await?;
    let Some(id) = account_of_login(&held, &login, &ground.roots.data) else {
      return Ok(());
    };
    let Some(account) = held.iter().find(|one| one.id == id && one.credential.node_token_apart()) else {
      return Ok(());
    };

    mark_node_token_gone(&ground.db, account, &ground.roots.data).await?;
    tell_node_token(&ground.db, &ground.events, account, &ground.roots, now_ms()).await
  };

  if let Err(why) = marked.await {
    eprintln!("a turn refused on a token for the work nodes: its mark was not written: {}", why.detail);
  }
}

/// Whether a program's screen stands for want of a login, by the words the provider's policy names.
pub fn asks_for_login(screen: &str) -> bool {
  let shown = screen.to_lowercase();

  CLAUDE_CODE
    .login
    .signed_out_screens
    .iter()
    .any(|words| shown.contains(&words.to_lowercase()))
}

/// A program ended for standing on a node past its bound without taking its turn: where it stood on a person's
/// own login signed in on their node, which agency reads no login of, that login is marked waiting for its
/// person (docs/supply.md, 「Signing a person's login in」).
pub async fn node_program_stood(ground: &crate::places::Ground, env: &BTreeMap<String, String>) {
  let login = program_login(Path::new(""), env);
  let marked = async {
    let held = every(&ground.db).await?;
    let Some(id) = account_of_login(&held, &login, &ground.roots.data) else {
      return Ok(());
    };

    if !held.iter().any(|one| one.id == id && one.on_own_node()) {
      return Ok(());
    }

    mark_gone(&ground.db, &id, now_ms()).await
  };

  if let Err(why) = marked.await {
    eprintln!(
      "a program that stood on a node past its bound: its login's mark was not written: {}",
      why.detail
    );
  }
}

/// How an account's token for the work nodes stands where it is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeToken {
  Gone,
  Missing,
  Ending,
}

impl NodeToken {
  /// The word the event and the account's view say it in.
  pub fn word(self) -> &'static str {
    match self {
      Self::Gone => "gone",
      Self::Missing => "missing",
      Self::Ending => "ending",
    }
  }
}

/// An account's token for the work nodes where there is something to tell of it.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeTokenStanding {
  pub stands: NodeToken,
  /// The end of the token's year in milliseconds, where that is read.
  pub end: Option<f64>,
  /// What a telling of it is recorded under, so the same one is told once.
  pub about: String,
}

/// How an account's token for the work nodes stands at `now`: gone or never made where it is marked so, and
/// otherwise ending once one of the policy's leads before its year's end is crossed. None where neither
/// holds, and for an account that has no such token. A token account's own file is its login here too, so
/// its ending is the login's.
pub async fn node_token_standing(
  db: &sea_orm::DatabaseConnection,
  account: &Account,
  data_root: &Path,
  now: i64,
) -> Result<Option<NodeTokenStanding>, Refusal> {
  if account.node_token_file(data_root).is_none() {
    return Ok(None);
  }

  let end = account.node_token_end(data_root).filter(|_| account.credential.node_token_apart());

  if node_token_gone(db, account, data_root).await? {
    let stamp = node_stamp(account, data_root);
    let stands = if stamp == "none" { NodeToken::Missing } else { NodeToken::Gone };

    return Ok(Some(NodeTokenStanding {
      stands,
      end,
      about: format!("gone:{stamp}"),
    }));
  }

  Ok(end.and_then(|end| {
    node_token_lead(end - now as f64).map(|lead| NodeTokenStanding {
      stands: NodeToken::Ending,
      end: Some(end),
      about: format!("{}:{lead}", moment_text(end)),
    })
  }))
}

/// The one command that makes this account's token for the work nodes on this machine.
pub fn node_token_command(account: &Account, deploy: &Path) -> String {
  let name = account.name.replace('\'', r"'\''");

  CLAUDE_CODE
    .node_login
    .command
    .replace("{deploy}", &deploy.to_string_lossy())
    .replace("{name}", &name)
}

/// The warning about an account's token for the work nodes, as the owner reads it: the account, how its
/// token stands, and the one command the owner runs on this machine, never anything out of the token.
pub fn node_notice(account: &Account, deploy: &Path, standing: NodeToken, left_ms: Option<f64>) -> String {
  let wording = &CLAUDE_CODE.node_login;
  let when = match standing {
    NodeToken::Gone => wording.gone.clone(),
    NodeToken::Missing => wording.missing.clone(),
    NodeToken::Ending => wording.ending_in.replace("{left}", &span(left_ms.unwrap_or(0.0))),
  };

  [
    wording.head.replace("{name}", &account.name).replace("{when}", &when),
    CLAUDE_CODE.login.run.clone(),
    node_token_command(account, deploy),
    wording.after.clone(),
    if standing == NodeToken::Ending {
      CLAUDE_CODE.login.ending_after.clone()
    } else {
      wording.gone_after.clone()
    },
  ]
  .join("\n")
}

/// An account's token for the work nodes published once: gone or never made where it is marked so, and
/// otherwise ending, once as each of the policy's leads before its year's end is crossed, the nearest lead
/// crossed standing for those it passed at once.
pub async fn tell_node_token(
  db: &sea_orm::DatabaseConnection,
  events: &Bus,
  account: &Account,
  roots: &Roots,
  now: i64,
) -> Result<(), Refusal> {
  let Some(held) = node_token_standing(db, account, &roots.data, now).await? else {
    return Ok(());
  };
  let key = node_notice_key(&account.id);

  if settings::get(db, &key).await?.as_deref() == Some(held.about.as_str()) {
    return Ok(());
  }

  let left = held.end.map(|end| (end - now as f64).max(0.0));

  events.publish(AccountLoginNotice {
    account: account.id.clone(),
    name: account.name.clone(),
    login: NODE_TOKEN,
    stands: held.stands.word(),
    left_ms: left,
    notice: node_notice(account, &roots.deploy, held.stands, left),
  });

  settings::set(db, &key, &held.about).await
}

/// The nearest of the policy's leads, in days, that a token `left_ms` before its end has crossed; none where
/// it is still further away than every lead.
pub fn node_token_lead(left_ms: f64) -> Option<i64> {
  CLAUDE_CODE
    .node_login
    .notice_ahead_days
    .iter()
    .copied()
    .filter(|days| left_ms <= *days as f64 * 24.0 * 60.0 * 60_000.0)
    .min()
}
