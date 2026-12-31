//! The layers of a supervisor's system prompt that stand between its harness and its role, and the persona's
//! choice (docs/prompt-layers.md): the platform's rules, attached to the supervisors serving the platform and to
//! the runs of no account; the organisation's instructions, the persona's choice and the person's own instructions, read off the
//! account service's delegation chain for the person a supervisor serves, and the instruction pieces installed
//! items left with them, which stand after the person's own while their copies stand. Agency declares its settings
//! on the chain as its server stands, and again where a resolution finds one undeclared (`crate::chain`).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use harness_machine::supervisor_prompt::{Layers, Personal, organisation};
use policy::prompt_layers::{Kind, PROMPT_LAYERS};
use sea_orm::ConnectionTrait;
use serde_json::Value;
use tool_call::account_service::AccountService;

/// The body the account service takes a kind's declaration in.
pub fn declaration(kind: &Kind) -> Value {
  crate::chain::declaration(kind)
}

// The last layers this process read off the chain for each account, which a send stands on while the account
// service does not answer.
static LAST_READ: LazyLock<Mutex<HashMap<i64, Layers>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

// One kind resolved for a person, the kinds declared again where it stood undeclared.
async fn resolved(service: &AccountService, key: &str, person: i64) -> Result<Option<Value>, String> {
  crate::chain::resolve(service, key, crate::chain::Subject::Person(person)).await
}

/// What the chain resolves for `person`, read afresh: the organisation's instructions, the persona's choice and the
/// person's own instructions.
pub struct Read {
  pub organisation: Option<String>,
  pub persona_none: bool,
  pub personal: Personal,
  pub personal_withheld: bool,
  pub maintainer: bool,
}

/// The person's own instructions as their link keeps them, `{ all, agents }`; none where the value does not read.
pub fn personal_of(value: Option<&Value>) -> Personal {
  value.and_then(|value| serde_json::from_value(value.clone()).ok()).unwrap_or_default()
}

/// The organisation's instructions, the persona's choice, the person's own instructions and whether they maintain
/// the system, as the chain resolves them for `person`, read afresh. The person's own stand only where the chain lets them give any.
pub async fn read_chain(service: &AccountService, person: i64) -> Result<Read, String> {
  let words = &PROMPT_LAYERS;
  let (instructions, persona, allowed, personal, maintainer) = futures_util::join!(
    resolved(service, &words.organisation.kind.key, person),
    resolved(service, &words.persona.kind.key, person),
    resolved(service, &words.personal.allowed.key, person),
    resolved(service, &words.personal.text.key, person),
    resolved(service, &words.maintainer.key, person),
  );
  let texts: Vec<String> = instructions?
    .as_ref()
    .and_then(|answer| answer["layers"].as_array())
    .into_iter()
    .flatten()
    .filter_map(|layer| layer["value"].as_str().map(str::to_owned))
    .collect();
  let persona_none = persona?
    .as_ref()
    .and_then(|answer| answer["value"].as_array())
    .is_some_and(|keys| keys.iter().any(|key| key == words.persona.none.as_str()));
  let personal_withheld = !crate::chain::flag(allowed?.as_ref(), true);
  let personal = match !personal_withheld {
    true => personal_of(personal?.as_ref().map(|answer| &answer["value"])),
    false => Personal::default(),
  };

  Ok(Read {
    organisation: organisation(&texts),
    persona_none,
    personal,
    personal_withheld,
    maintainer: crate::chain::flag(maintainer?.as_ref(), false),
  })
}

// The system-prompt pieces installed items left with the account, stood after the person's own instructions while
// their copies stand (docs/person-nodes.md, 「Installed items」). An item that names no text of its own leaves the layer
// as the person wrote it.
async fn installed<C: ConnectionTrait>(mut personal: Personal, db: &C, account: i64) -> Personal {
  let pieces = crate::installed_items::prompt_pieces(db, &account.to_string()).await;

  if pieces.is_empty() {
    return personal;
  }

  let said = match personal.all.take() {
    Some(one) if !one.trim().is_empty() => format!("{}\n\n{}", one.trim(), pieces.join("\n\n")),
    _ => pieces.join("\n\n"),
  };

  personal.all = Some(said);
  personal
}

/// The layers a supervisor owned by `owner` is composed with. The platform's rules are attached to a supervisor of
/// no account, a role's run of no account among them, and to one serving the platform, whichever account it is
/// filed under (docs/supervisors.md, 「Serving the platform」); a supervisor of an account, a platform
/// administrator's as every other, has its organisation's instructions, its persona's choice and the person's own instructions,
/// which each agent takes its part of, read off the chain for that person. Where the account service is named and
/// does not answer, the layers this process last read for the account stand; with none read yet, the sentence of
/// why is the error, so no send goes out without its organisation's instructions.
pub async fn of<C: ConnectionTrait>(
  db: &C,
  service: &AccountService,
  owner: Option<i64>,
  serves_platform: bool,
) -> Result<Layers, String> {
  let Some(account) = owner else {
    return Ok(Layers {
      platform: true,
      ..Layers::default()
    });
  };
  if service.address.is_empty() {
    return Ok(Layers {
      platform: serves_platform,
      ..Layers::default()
    });
  }

  match read_chain(service, account).await {
    Ok(read) => {
      let layers = Layers {
        platform: serves_platform,
        organisation: read.organisation,
        persona_none: read.persona_none,
        personal: installed(read.personal, db, account).await,
        personal_withheld: read.personal_withheld,
        project: None,
        overruns: false,
        maintainer: read.maintainer,
      };

      if let Ok(mut kept) = LAST_READ.lock() {
        kept.insert(account, layers.clone());
      }

      Ok(layers)
    }
    Err(why) => {
      // The account's layers are kept whatever supervisor read them; whether the platform's rules stand is this
      // supervisor's own.
      let kept = LAST_READ.lock().ok().and_then(|kept| kept.get(&account).cloned());

      kept
        .map(|kept| Layers {
          platform: serves_platform,
          ..kept
        })
        .ok_or_else(|| {
          format!("the organisation's instructions for account {account} could not be read: {why}")
        })
    }
  }
}

/// A supervisor's layers: those of `of`, with whether overruns are watched as the settings say now. The switch is
/// read at each composition and is no part of what is kept for an account.
pub async fn of_supervisor<C: ConnectionTrait>(
  db: &C,
  service: &AccountService,
  owner: Option<i64>,
  serves_platform: bool,
) -> Result<Layers, String> {
  let layers = of(db, service, owner, serves_platform).await?;

  Ok(Layers {
    overruns: crate::overrun_settings::watch(db).await,
    ..layers
  })
}
