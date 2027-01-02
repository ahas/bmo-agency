//! The fallback's view (docs/api.md, 「providers, models and model files」): the Claude accounts, the account in
//! use and the chosen one, and the provider the supervisor stands on now with what it has used, its windows read
//! off agency's own keeping. What a caller may know of a
//! credential is the path it is reached by, and of the OpenRouter key whether there is one. A gate's own
//! options are its consumer's, kept beside its own judgement.

use std::path::Path;

use axum::http::{Method, StatusCode};
use axum::response::Response;
use harness_providers::{Window, providers};
use policy::control_words::CONTROL_WORDS;
use policy::fill_marks;
use serde_json::{Value, json};
use usage_windows::{Keeping, KeptBalance, Slot};

use super::claude_account_changes::{
  self as changes, BasePromptGiven, CredentialGiven, Owning, SecretRefused,
};
use super::claude_accounts::{
  self, Account, CredentialKind, EndpointModels, Judging, SEED_ACCOUNT, accounts, walk_for_user,
};
use super::harness::{missing, named};
use super::{Call, Refused, Route, answer, bad};
use crate::access::Acting;
use crate::now_ms;

/// One slot's two headline windows, the session's and the week's, as the provider picks them out of every
/// window agency keeps under the slot; null where the slot holds no such window. A slot with no login is
/// read under the empty account. A login's slot answers only the windows its answering login was read
/// with: none seen at or before the account's unread mark, nor at or before the moment `login` was marked
/// as waiting for a person, neither of which hides anything of an account carrying on by its token
/// (docs/usage-windows.md, 「What reads the windows」). A keeping that cannot be read is a fault, answered
/// with its cause rather than read as a slot with no windows.
pub(super) async fn headline_windows(
  windows: &Keeping,
  name: &str,
  account: Option<&str>,
  login: Option<&Account>,
  data_root: &Path,
) -> Result<(Value, Value), Refused> {
  let provider = named(name)?;
  let reading = windows
    .read(Slot {
      mode: name,
      account: account.unwrap_or_default(),
    })
    .await
    .map_err(|fault| {
      eprintln!("{name} windows of {}: not read: {fault}", account.unwrap_or("no login"));
      Refused::from(fault)
    })?;
  let carried = login.is_some_and(|login| login.carrying_token(data_root, now_ms()).is_some());
  let after = login
    .filter(|_| !carried)
    .and_then(|login| login.needs_login_at)
    .max(account.filter(|_| !carried).and(reading.unread_at));
  let read: Vec<_> = reading
    .windows
    .into_iter()
    .filter(|kept| after.is_none_or(|after| kept.seen_at > after))
    .collect();
  let own: Vec<Value> = read
    .iter()
    .map(|kept| {
      let window = &kept.window;

      json!({
        "name": window.name,
        "account": account,
        "mode": name,
        "utilization": window.utilization,
        "resetsAt": window.resets_at,
        "seenAt": kept.seen_at,
        "durationMinutes": window.duration_minutes,
        "limitName": window.limit_name,
      })
    })
    .collect();
  let read: Vec<Window> = own
    .iter()
    .map(|window| Window {
      name: window["name"].as_str().unwrap_or_default(),
      duration_minutes: window["durationMinutes"].as_i64(),
    })
    .collect();
  let headline = provider.headline(&read);
  let at = |place: Option<usize>| place.map_or(Value::Null, |place| own[place].clone());

  Ok((at(headline.session), at(headline.week)))
}

/// An account's own two headline windows, the session's and the week's, as the Claude account reader and
/// its runs keep them under it; null for an endpoint account, which holds no windows, and where the account
/// holds no such window.
pub(super) async fn account_headlines(
  windows: &Keeping,
  account: &Account,
  data_root: &Path,
) -> Result<(Value, Value), Refused> {
  if !account.credential.has_windows() {
    return Ok((Value::Null, Value::Null));
  }

  let id = if account.id.is_empty() { SEED_ACCOUNT } else { account.id.as_str() };

  headline_windows(windows, usage_windows::claude::MODE, Some(id), Some(account), data_root).await
}

// A balance as the routes answer it: what is left, its currency, when it was seen and the request allowance
// read with it, or null.
fn balance_view(kept: Option<KeptBalance>) -> Value {
  kept.map_or(Value::Null, |kept| {
    json!({
      "amount": kept.balance.amount,
      "currency": kept.balance.currency,
      "seenAt": kept.seen_at,
      "requests": kept.balance.requests,
    })
  })
}

// A keeping that cannot be read is a fault, said with its cause.
fn unread(what: &str) -> impl FnOnce(store::Fault) -> Refused + '_ {
  move |fault| {
    eprintln!("the balance of {what}: not read: {fault}");
    Refused::from(fault)
  }
}

/// An endpoint account's balance as its provider's reader last kept it (docs/usage-windows.md,
/// 「Balances」); null for a directory or token account, which is paid by its subscription, and where none
/// was read.
pub(super) async fn account_balance(windows: &Keeping, account: &Account) -> Result<Value, Refused> {
  if account.credential.has_windows() {
    return Ok(Value::Null);
  }

  Ok(balance_view(
    windows.balance_of_account(&account.id).await.map_err(unread(&account.id))?,
  ))
}

/// The supervisor whose send went out last and what it has used: the provider its road answers on, the login
/// it walks to where the provider holds logins, that slot's two headline windows and its balance.
pub(super) async fn active_agent_usage(judging: Judging<'_>) -> Result<Value, Refused> {
  let db = judging.db;
  // The provider the latest send went out on, else the road of the first supervisor that names one.
  let latest = store::one(
    db,
    r#"SELECT COALESCE("last_mode", "provider") AS "provider", "owner_account" FROM "supervisors"
       WHERE COALESCE("last_mode", "provider") IS NOT NULL
       ORDER BY "last_run_at" DESC NULLS LAST, "name" LIMIT 1"#,
    vec![],
  )
  .await?;
  let owner = latest
    .as_ref()
    .and_then(|row| row.try_get::<Option<i64>>("", "owner_account").ok().flatten());
  let latest = latest.map(|row| row.try_get::<String>("", "provider")).transpose()?;
  let name = latest.unwrap_or_else(|| "claude-code".to_owned());
  let provider = named(&name)?;
  // The login the supervisor's next send walks to is its owner's.
  let account = if provider.holds_logins() {
    walk_for_user(judging, owner, None).await?.into_iter().next()
  } else {
    None
  };
  let id = account.as_ref().map(|one| one.id.clone());
  let (session, week) =
    headline_windows(judging.windows, &name, id.as_deref(), account.as_ref(), judging.data_root).await?;
  let balance = match &account {
    Some(account) => account_balance(judging.windows, account).await?,
    None => balance_view(
      judging
        .windows
        .balance(Slot {
          mode: &name,
          account: "",
        })
        .await
        .map_err(unread(&name))?,
    ),
  };
  let held = if provider.holds_logins() {
    accounts(db).await?.iter().filter(|one| one.enabled).count()
  } else {
    0
  };

  Ok(json!({
    "provider": name,
    "account": id,
    "accountName": account.map_or_else(|| provider.declared().label.clone(), |one| one.name),
    "accounts": held,
    "session": session,
    "week": week,
    "balance": balance,
  }))
}

/// Everything the fallback settings show.
pub struct FallbackView;

impl Route for FallbackView {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/fallback";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let db = call.store();
    let judging = Judging::of(call.ground());
    let machine = call.machine();
    let mut services = Vec::new();

    // Each provider whose models answer a request with no tools, and whether it can answer here.
    for provider in providers() {
      if provider.unregistered().is_some() {
        services.push(json!({
          "name": provider.name(),
          "code": provider.name(),
          "label": provider.declared().label,
          "shortLabel": provider.declared().label,
          "present": missing(db, machine, provider).await?.is_none(),
        }));
      }
    }

    // What the supervisors stand on now is the platform's, and names its account: a person reads it only where the
    // relations answer them `admin` on the platform, and never in a read of their own accounts alone.
    let owned = owned_asked(&call);
    let with_platform = !owned && acting.with_platform(call.ground()).await?;
    let active = match with_platform {
      true => active_agent_usage(judging).await?,
      false => Value::Null,
    };
    let accounts = match owned {
      true => owned_views(judging, acting).await?,
      false => account_views(judging, acting).await?,
    };
    let mut view = json!({
      "codexPresent": missing(db, machine, named("codex")?).await?.is_none(),
      "keyPresent": missing(db, machine, named("openrouter")?).await?.is_none(),
      "services": services,
      "active": active,
      "accounts": accounts,
    });

    if with_platform {
      view["personalSupply"] = json!(super::personal_supply::people(db).await?);
    }

    Ok(answer(StatusCode::OK, view))
  }
}

crate::moved!(FallbackView {
  id: "getFallback",
  summary: "The fallback roads, the Claude accounts and whether the fallback is answering.",
  params: [OWNED_IN_QUERY],
  answers: [200: Fallback],
});

// An account's secret not resolved: a name the caller fixes.
fn secret_refused(refused: SecretRefused) -> Refused {
  bad(refused.sentence())
}

/// The accounts a caller reads (docs/api.md, 「Who a caller acts for」): a person their own, and every one where the
/// relations answer them `admin` on the platform; the deployment's own hand every one.
pub(super) async fn account_views(judging: Judging<'_>, acting: Acting) -> Result<Vec<Value>, Refused> {
  let with_platform = acting.with_platform(judging.ground).await?;
  let person = acting.person();

  claude_accounts::views_of(judging, |one| person.is_none() || one.owner_account == person || with_platform)
    .await
}

/// Whether a read asks for the caller's own accounts alone, `owned=true` (docs/api.md, 「Who a caller acts for」).
pub(super) fn owned_asked(call: &Call) -> bool {
  call.query("owned").is_some_and(|owned| owned == "true")
}

/// The ids of the accounts the caller owns, as the account service's relations answer `owner` on each: a login
/// filed under the person, or under a unit the person belongs to. Being a platform administrator owns nothing, and
/// the deployment's own call, which names no person, owns no account.
pub(super) async fn owned_ids(
  ground: &crate::places::Ground,
  acting: Acting,
  held: &[Account],
) -> Result<std::collections::HashSet<String>, Refused> {
  let Some(person) = acting.person() else { return Ok(Default::default()) };
  let tuples: Vec<crate::relations::Tuple> = held
    .iter()
    .map(|one| {
      crate::relations::Tuple::new(
        crate::relations::Subject::User(person),
        crate::relations::Relation::Owner,
        claude_accounts::object(one),
      )
    })
    .collect();
  let owns = crate::relations::of(ground).checks(&tuples).await?;

  Ok(held.iter().zip(owns).filter(|(_, owns)| *owns).map(|(one, _)| one.id.clone()).collect())
}

/// The views of the accounts the caller owns, in the road's order.
async fn owned_views(judging: Judging<'_>, acting: Acting) -> Result<Vec<Value>, Refused> {
  let owned = owned_ids(judging.ground, acting, &accounts(judging.db).await?).await?;

  claude_accounts::views_of(judging, |one| owned.contains(&one.id)).await
}

pub(super) async fn accounts_answer(judging: Judging<'_>, acting: Acting) -> Result<Response, Refused> {
  Ok(answer(
    StatusCode::OK,
    json!({ "ok": true, "accounts": account_views(judging, acting).await? }),
  ))
}

/// The refusal of an account the caller does not hold, answered as if it stood nowhere.
pub(super) fn unknown_account(id: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, fill_marks(&CONTROL_WORDS.accounts.unknown, &[("id", id)]))
    .with_code("unknown-account")
}

/// The account a change names, where the caller may change it: any for the platform's caller; for a person, one
/// no unit owns that the relations let them edit, or a unit's too where they stand `admin` on the platform;
/// another's is answered as unknown.
async fn changed_account(judging: Judging<'_>, acting: Acting, id: &str) -> Result<(), Refused> {
  let Acting::Person(user) = acting else { return Ok(()) };
  let with_platform = acting.with_platform(judging.ground).await?;
  let held = accounts(judging.db)
    .await?
    .into_iter()
    .find(|one| one.id == id && (with_platform || one.owner_unit.is_none()));
  let Some(held) = held else { return Err(unknown_account(id)) };
  let object = claude_accounts::object(&held);

  if crate::relations::may_edit(judging.ground, user, &object).await? {
    Ok(())
  } else {
    Err(unknown_account(id))
  }
}

// The name and configuration home of an API key a person adds naming neither: the secret's name, from `-2` on
// where another account of theirs holds it, and a folder of its own under the data root.
async fn made_key_account(
  judging: Judging<'_>,
  person: i64,
  key_file: Option<&str>,
) -> Result<(String, String), Refused> {
  let secret = key_file
    .and_then(|file| Path::new(file).file_name())
    .ok_or_else(|| bad(CONTROL_WORDS.accounts.secret_needed.as_str()))?
    .to_string_lossy();
  let held = accounts(judging.db).await?;
  let names = changes::Names::Person(person).held(&held, None);
  let homes = judging.data_root.join("personal-homes");
  let (name, home) = (1..=held.len() * 2 + 1)
    .map(|turn| {
      let mark = if turn == 1 { String::new() } else { format!("-{turn}") };
      // A name is measured as the console counts it, in UTF-16 units.
      let room = changes::NAME_MAX - mark.len();
      let stem: String = secret
        .chars()
        .scan(0, |used, letter| {
          *used += letter.len_utf16();
          (*used <= room).then_some(letter)
        })
        .collect();
      let name = format!("{}{mark}", stem.trim_end());
      let home = homes.join(format!("u{person}-{name}"));

      (name, home)
    })
    .find(|(name, home)| {
      !names.contains(&name.as_str()) && !held.iter().any(|one| one.credential.path() == home.as_path())
    })
    .ok_or_else(|| Refused::failed(&CONTROL_WORDS.accounts.no_id))?;

  std::fs::create_dir_all(&home)
    .map_err(|why| Refused::failed(format!("the account's home was not made: {why}")))?;

  Ok((name, home.to_string_lossy().into_owned()))
}

/// What of an account's credential a change sends, whether the account is added or changed, or the
/// refusal: a kind is one the credential kinds name, and a path, an endpoint and a key file are text. The
/// model map is an object from a family word to the endpoint's model id, read as the row keeps it.
pub fn credential_given(body: &Value) -> Result<CredentialGiven, Refused> {
  let kind = match body.get("kind") {
    None => None,
    Some(kind) => Some(kind.as_str().and_then(CredentialKind::named).ok_or_else(|| {
      bad(fill_marks(
        &CONTROL_WORDS.accounts.credential_kind,
        &[("kinds", &CredentialKind::words())],
      ))
    })?),
  };
  let text = |field: &str, shape: &str| -> Result<Option<String>, Refused> {
    match body.get(field) {
      None | Some(Value::Null) => Ok(None),
      Some(Value::String(text)) => Ok(Some(text.clone())),
      Some(_) => Err(bad(shape)),
    }
  };
  let path = text("path", &CONTROL_WORDS.accounts.credential_path)?;
  let endpoint = text("endpoint", &CONTROL_WORDS.accounts.endpoint_url)?;
  let key_file = text("keyFile", &CONTROL_WORDS.accounts.key_file_needed)?;
  let models = match body.get("models") {
    None | Some(Value::Null) => None,
    Some(models) => Some(
      serde_json::from_value::<EndpointModels>(models.clone())
        .map_err(|_| bad(CONTROL_WORDS.accounts.models_shape.as_str()))?,
    ),
  };

  Ok(CredentialGiven {
    kind,
    path,
    endpoint,
    key_file,
    models,
  })
}

/// The base prompt a change sends, whether the account is added or changed: a prompt's name names it,
/// null or `none` lets the account's base go, and a body naming none keeps the base the account holds.
pub fn base_prompt_given(body: &Value) -> Result<BasePromptGiven, Refused> {
  match body.get("basePrompt") {
    None => Ok(BasePromptGiven::Keep),
    Some(Value::Null) => Ok(BasePromptGiven::None),
    Some(Value::String(name)) if name.trim() == "none" => Ok(BasePromptGiven::None),
    Some(Value::String(name)) => Ok(BasePromptGiven::Named(name.clone())),
    Some(_) => Err(bad(CONTROL_WORDS.accounts.base_prompt_shape.as_str())),
  }
}

/// A change of the Claude accounts answered, or nothing where the action is none of them. A person's call
/// changes the accounts the relations let them edit, their own and, standing `admin` on the platform, every one,
/// and pins what it adds to them; filing an account under a unit is a caller's with the platform, and no account is
/// lent (docs/api.md, 「Who a caller acts for」).
async fn own_change(
  ground: &crate::places::Ground,
  judging: Judging<'_>,
  acting: Acting,
  asker: &crate::platform_reads::Asker,
  action: &str,
  body: &Value,
) -> Result<Option<Response>, Refused> {
  let db = judging.db;
  let text = |field: &str| body.get(field).and_then(Value::as_str);
  let switch = body.get("enabled").and_then(Value::as_bool);

  match action {
    "set-account-enabled" => {
      let (Some(id), Some(enabled)) = (text("account"), switch) else {
        return Err(bad(CONTROL_WORDS.accounts.switch.as_str()));
      };

      changed_account(judging, acting, id).await?;

      changes::update(db, id, None, None, Some(enabled), BasePromptGiven::Keep).await?;

      return accounts_answer(judging, acting).await.map(Some);
    }
    "add-account" => {
      let mut given = credential_given(body)?
        .with_secret_under(
          None,
          judging.data_root,
          &crate::secret_spaces::of_owner(judging.ground, acting.person(), asker)
            .await
            .map_err(|why| Refused::kept(why).of_key())?,
        )
        .map_err(secret_refused)?;
      let name = match (acting.person(), given.kind, text("name"), &given.path) {
        (Some(person), Some(CredentialKind::ApiKey), None, None) => {
          let (name, home) = made_key_account(judging, person, given.key_file.as_deref()).await?;

          given.path = Some(home);
          name
        }
        (_, _, name, _) => name.ok_or_else(|| bad(CONTROL_WORDS.accounts.name_needed.as_str()))?.to_owned(),
      };

      if given.path.as_deref().is_none_or(|path| path.trim().is_empty()) {
        return Err(bad(CONTROL_WORDS.accounts.credential_path.as_str()));
      }

      // A person's account is their own; the deployment's own hand names the owner, a person or a unit.
      let owning = Owning {
        owner_account: acting.person().or_else(|| body.get("owner").and_then(Value::as_i64)),
        owner_unit: acting.person().is_none().then(|| body.get("unit").and_then(Value::as_i64)).flatten(),
        node: None,
      };

      let added = changes::add_owned(db, &name, &given, base_prompt_given(body)?, &owning).await?;

      if let Some(workspace) = body.get("workspace").and_then(Value::as_str) {
        changes::set_workspace(db, &added, Some(workspace)).await?;
      }

      return accounts_answer(judging, acting).await.map(Some);
    }
    "update-account" => {
      let id = text("account").ok_or_else(|| bad(CONTROL_WORDS.accounts.which_to_change.as_str()))?;

      changed_account(judging, acting, id).await?;

      let held = accounts(db).await?.into_iter().find(|one| one.id == id);
      let owner = held.as_ref().and_then(|one| one.owner_account);
      let given = credential_given(body)?
        .with_secret_under(
          held.map(|one| one.credential.kind()),
          judging.data_root,
          &crate::secret_spaces::of_owner(judging.ground, owner, asker)
            .await
            .map_err(|why| Refused::kept(why).of_key())?,
        )
        .map_err(secret_refused)?;
      // The workspace an api-key account's requests are spent in, set, or taken away with null.
      match body.get("workspace") {
        None => {}
        Some(Value::Null) => changes::set_workspace(db, id, None).await?,
        Some(Value::String(workspace)) => changes::set_workspace(db, id, Some(workspace)).await?,
        Some(_) => {
          return Err(bad("workspace: a workspace's id, or null for none.").with_field("workspace"));
        }
      }

      // The organisation an account of no person's belongs to, set or taken away by the owner alone
      // (docs/supply.md, 「Organisation supply」).
      match body.get("unitId") {
        None => {}
        Some(_) if !acting.with_platform(ground).await? => {
          return Err(
            Refused::new(axum::http::StatusCode::FORBIDDEN, CONTROL_WORDS.accounts.unit_owner.clone())
              .with_code("forbidden"),
          );
        }
        Some(Value::Null) => changes::set_unit(db, id, None).await?,
        Some(unit) => match unit.as_i64().filter(|unit| *unit > 0) {
          Some(unit) => changes::set_unit(db, id, Some(unit)).await?,
          None => return Err(bad(CONTROL_WORDS.accounts.unit_named.as_str()).with_field("unitId")),
        },
      }

      // A change naming part of a credential keeps the rest of the one the account already holds, and
      // one naming no base prompt keeps the base it holds.
      changes::update(db, id, text("name"), Some(&given), None, base_prompt_given(body)?).await?;

      return accounts_answer(judging, acting).await.map(Some);
    }
    "remove-account" => {
      let id = text("account").ok_or_else(|| bad(CONTROL_WORDS.accounts.which_to_remove.as_str()))?;

      changed_account(judging, acting, id).await?;
      changes::remove(db, id).await?;

      return accounts_answer(judging, acting).await.map(Some);
    }
    _ => Ok(None),
  }
}

// The per-provider model writes the tier settings took over, answered as gone.
const RETIRED: [&str; 6] = [
  "set-claude",
  "set-local-model",
  "set-codex",
  "reset-codex",
  "set-openrouter",
  "clear-openrouter",
];

/// A change the fallback screen makes, each action reading the fields it names.
pub struct FallbackChange;

impl Route for FallbackChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/fallback";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let asker = call.asker()?;
    let body = call.body().await?;
    let action = body.get("action").and_then(Value::as_str).unwrap_or_default();

    if let Some(answered) =
      own_change(call.ground(), Judging::of(call.ground()), acting, &asker, action, &body).await?
    {
      return Ok(answered);
    }

    if RETIRED.contains(&action) {
      return Err(Refused::new(StatusCode::GONE, CONTROL_WORDS.fallback.models_retired.as_str()));
    }

    Err(bad(CONTROL_WORDS.fallback.unknown_action.as_str()))
  }
}

crate::moved!(FallbackChange {
  id: "changeFallback",
  summary: "Change the fallback roads and the Claude accounts.",
  body: FallbackChange,
  answers: [200: Fallback],
  codes: ["forbidden", "unknown-account"],
});
