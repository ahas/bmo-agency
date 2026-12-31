//! The account service's delegation chain as agency asks it (the web's `docs/accounts.md`, 「The delegation
//! chain」): every setting agency declares, declared as the server stands and again where a resolution finds one
//! undeclared; a kind resolved for a person or a unit; and a link's entry read or a value written in the name of
//! the person a console call is made for, so the chain itself judges who may write it. No answer is kept: every
//! consumer asks afresh as it acts. The chain itself, and the client under it, is built once for an account service
//! and kept: building a client reads the system's root certificates, which every caller check would otherwise
//! repeat, and the kept client's pool carries the checks over connections it reuses.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

pub use bmo_chain::{Answered, Subject, flag, path_of, units_of};
use bmo_chain::{Chain, Resolution};
use policy::organisation::ORGANISATION;
use policy::prompt_layers::{Kind, PROMPT_LAYERS};
use serde_json::{Value, json};
use tool_call::account_service::{AccountService, Mode};

use crate::catalogue_registry::Registry;

// The tool host's name as the declarer of the kinds it judges by.
const POCKET: &str = "pocket";

/// The chain as agency asks it: the account service's address and token, agency's key beside the token where it
/// holds one, agency named as the unit declaring its kinds (bmo-chat's `docs/chain.md`).
pub fn of(service: &AccountService) -> Chain {
  // One chain for each account service named: its address, token and key. A deployment names one.
  type Named = (String, String, Option<String>);
  static KEPT: LazyLock<Mutex<HashMap<Named, Chain>>> = LazyLock::new(Mutex::default);

  let named = (service.address.clone(), service.token.clone(), service.key.clone());
  let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

  kept
    .entry(named)
    .or_insert_with(|| {
      Chain::new(
        &service.address,
        &service.token,
        &PROMPT_LAYERS.declared_by,
        Duration::from_secs(PROMPT_LAYERS.ask_seconds),
      )
      .with_road(bmo_app_transport::apply)
      .keyed(service.key.clone())
    })
    .clone()
}

/// Every kind agency declares: the prompt layers' and the organisation's.
pub fn kinds() -> Vec<Kind> {
  let organisation = &ORGANISATION;

  let mut kinds = vec![
    own(&PROMPT_LAYERS.organisation.kind),
    own(&PROMPT_LAYERS.persona.kind),
    own(&PROMPT_LAYERS.personal.allowed),
    own(&PROMPT_LAYERS.personal.text),
    own(&PROMPT_LAYERS.maintainer),
    own(&organisation.repositories),
    own(&organisation.personal_apps.make),
    own(&organisation.personal_apps.network),
    own(&organisation.personal_apps.secrets),
    own(&organisation.personal_local_ai),
    own(&organisation.own_agents.add),
    own(&organisation.own_agents.road),
    own(&organisation.own_agents.extensions),
    own(&organisation.own_roles.change),
    own(&organisation.resources),
    own(&organisation.settings.research_supervisor),
    own(&organisation.settings.deploy_flush_minutes),
    own(&organisation.settings.deepseek_card_secret),
    own(&organisation.settings.deepseek_login_secret),
  ];

  // One kind per provider this build carries, saying whether its sources may be gone out on under a link
  // (docs/supply.md, 「The sources a run walks」): a link turns a provider off below it, none turns it back on.
  kinds.extend(harness_providers::ARCHIVE_PROVIDERS.map(|code| Kind {
    key: format!("provider.{code}.offered"),
    description: format!(
      "Whether {code} may be gone out on under this link: a link turns the provider's sources, the platform's \
       and its units' and its people's, off for everyone below it; none turns it back on."
    ),
    shape: "flag".to_owned(),
    choices: Vec::new(),
    mode: "narrowing".to_owned(),
    rules: true,
    levels: vec!["platform".to_owned(), "unit".to_owned()],
    unit_permission: "manage".to_owned(),
    person_writer: "heads".to_owned(),
    default: Some(toml::Value::Boolean(true)),
  }));

  // One list per provider of the models withheld under a link (docs/supply.md, 「The sources a run walks」): a
  // value agency judges, every link's list read together, so a link withholds below it what it names and none
  // takes it back. A model no link names stands open.
  kinds.extend(harness_providers::ARCHIVE_PROVIDERS.map(|code| Kind {
    key: crate::supply::withheld::key(code),
    description: format!(
      "The models of {code} withheld under this link: no run of anyone below it goes out on a model named here, \
       on any source. The lists of every link add up; none takes back a model a link above named."
    ),
    shape: "json".to_owned(),
    choices: Vec::new(),
    mode: "layered".to_owned(),
    rules: false,
    levels: vec!["platform".to_owned(), "unit".to_owned(), "person".to_owned()],
    unit_permission: "manage".to_owned(),
    person_writer: "heads".to_owned(),
    default: None,
  }));

  kinds
}

/// The kinds the tool host judges by and declares as its own: the personal apps' and one switch per outside skill
/// registry this build carries an adapter for, its default the adapter's own.
pub fn pocket_kinds() -> Vec<Kind> {
  let apps = &ORGANISATION.personal_apps;
  let registries = Registry::ALL.map(|registry| Kind {
    key: registry.attached_key(),
    description: format!(
      "Whether the store searches and installs from {} under this link: a link turns the registry off for \
       everyone below it; none turns it back on.",
      registry.title()
    ),
    shape: "flag".to_owned(),
    choices: Vec::new(),
    mode: "narrowing".to_owned(),
    rules: true,
    levels: vec!["platform".to_owned(), "unit".to_owned()],
    unit_permission: "manage".to_owned(),
    person_writer: "heads".to_owned(),
    default: Some(toml::Value::Boolean(registry.attached_by_default())),
  });

  [&apps.share_scope, &apps.share_review, &apps.install]
    .into_iter()
    .map(own)
    .chain(registries)
    .collect()
}

fn own(kind: &Kind) -> Kind {
  Kind {
    key: kind.key.clone(),
    description: kind.description.clone(),
    shape: kind.shape.clone(),
    choices: kind.choices.clone(),
    mode: kind.mode.clone(),
    rules: kind.rules,
    levels: kind.levels.clone(),
    unit_permission: kind.unit_permission.clone(),
    person_writer: kind.person_writer.clone(),
    default: kind.default.clone(),
  }
}

/// The body the account service takes a kind's declaration in.
pub fn declaration(kind: &Kind) -> Value {
  let mut body = json!({
    "key": kind.key,
    "description": kind.description,
    "shape": kind.shape,
    "choices": kind.choices,
    "mode": kind.mode,
    "rules": kind.rules,
    "levels": kind.levels,
    "unitPermission": kind.unit_permission,
    "personWriter": kind.person_writer,
  });

  if let Some(default) = &kind.default {
    body["default"] = serde_json::to_value(default).unwrap_or(Value::Null);
  }

  body
}

/// Every kind agency declares, declared on the account service, `PUT /chain/kinds/{key}`; the first refusal or
/// failure is the error. Nothing is asked where no account service is named.
pub async fn declare(service: &AccountService) -> Result<(), String> {
  let chain = of(service);

  if !chain.named() {
    return Ok(());
  }

  let declared = chain.declare(&kinds().iter().map(declaration).collect::<Vec<_>>()).await;

  if let Err(why) = declare_pocket(service).await {
    eprintln!("agency: {why}");
  }

  declared
}

/// Each of `pocket_kinds` declared as the tool host's, agency named as the declarer asking, so a kind agency
/// declared before changes hands where the account service takes that. One refusal stops none of the others.
pub async fn declare_pocket(service: &AccountService) -> Result<(), String> {
  if !of(service).named() {
    return Ok(());
  }

  let wait = Duration::from_secs(PROMPT_LAYERS.ask_seconds);
  let client = bmo_app_transport::apply(reqwest::Client::builder().timeout(wait), &service.address)
    .build()
    .map_err(|why| format!("no client for the account service: {why}"))?;
  let mut refused = Vec::new();

  for kind in pocket_kinds() {
    let mut body = declaration(&kind);
    body["declaredBy"] = json!(POCKET);

    let mut request = client
      .put(format!("{}/chain/kinds/{}", service.address, kind.key))
      .bearer_auth(&service.token)
      .header("Declared-By", &PROMPT_LAYERS.declared_by)
      .json(&body);

    if let Some(key) = &service.key {
      request = request.header(bmo_chain::CALLER_KEY, key);
    }

    match request.send().await {
      Ok(answer) if answer.status().is_success() => {}
      Ok(answer) => refused.push(format!("{} with {}", kind.key, answer.status().as_u16())),
      Err(why) => refused.push(format!("{}: {why}", kind.key)),
    }
  }

  if refused.is_empty() {
    Ok(())
  } else {
    Err(format!("the tool host's setting kinds were not declared: {}", refused.join(", ")))
  }
}

/// One kind resolved for a subject, every kind declared again and the kind asked once more where it stood
/// undeclared; a kind that stays undeclared, or a subject the service does not hold, says nothing, and a declaration
/// the service does not take answers nothing. Where no
/// account service is named, nothing is said in standalone mode, and in console mode nothing is answered at all, so
/// no setting's default stands in for a judgement that could not be made (docs/account-isolation.md, 「The
/// platform mode」).
pub async fn resolve(
  service: &AccountService,
  key: &str,
  subject: Subject,
) -> Result<Option<Value>, String> {
  let chain = of(service);

  if !chain.named() {
    return match service.mode {
      Mode::Standalone => Ok(None),
      Mode::Console => Err("no account service is named (WEB_ADDRESS, WEB_TOKEN)".to_owned()),
    };
  }

  match chain.resolve(key, subject).await? {
    Resolution::Resolved(answer) => Ok(Some(answer)),
    Resolution::Nothing => Ok(None),
    Resolution::Undeclared => {
      declare(service)
        .await
        .map_err(|why| format!("its delegation chain kinds were not declared: {why}"))?;

      match chain.resolve(key, subject).await? {
        Resolution::Resolved(answer) => Ok(Some(answer)),
        Resolution::Nothing | Resolution::Undeclared => Ok(None),
      }
    }
  }
}

/// A link's entry of a kind, read in the caller's name: the chain answers it to whoever writes the link and to a
/// person at their own, and refuses anyone else 403.
pub async fn entry(
  service: &AccountService,
  key: &str,
  link: &str,
  caller: i64,
) -> Result<Answered, String> {
  of(service).entry(key, link, caller).await
}

/// A link's value written in the caller's name, null to follow the link above; the chain judges whether the caller
/// writes it, and whether a lock above withholds it. The call names agency as the unit that declared the kind, so
/// the chain takes a `json` value agency judged on its own route.
pub async fn write_value(
  service: &AccountService,
  key: &str,
  link: &str,
  caller: i64,
  value: Value,
) -> Result<Answered, String> {
  of(service).write_value(key, link, caller, value).await
}

/// A link's delegation written in the caller's name, `allow`, `lock` or `inherit`; the chain judges whether the caller
/// writes it.
pub async fn write_delegation(
  service: &AccountService,
  key: &str,
  link: &str,
  caller: i64,
  delegation: &str,
) -> Result<Answered, String> {
  of(service).write_delegation(key, link, caller, delegation).await
}

/// A read of the account service at `path`, in the caller's name where one is named: a unit, its subtree or a group
/// of the chain.
pub async fn read(service: &AccountService, path: &str, caller: Option<i64>) -> Result<Answered, String> {
  of(service).read(path, caller).await
}

/// A link's rules written whole in the caller's name, each `who` and `value`.
pub async fn write_rules(
  service: &AccountService,
  key: &str,
  link: &str,
  caller: i64,
  rules: Value,
) -> Result<Answered, String> {
  of(service).write_rules(key, link, caller, rules).await
}
