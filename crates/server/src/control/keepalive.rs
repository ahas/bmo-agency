//! Agency's own switches (docs/api.md, 「settings」): the research supervisor, the downgrade return, the
//! console secrets the DeepSeek top-up reads its card from and signs in with, and the minutes between two flushes
//! of the deploy queue, read and changed, the overrun switch and limits of `crate::overrun_settings`, the live talk review switch of `crate::live_review`, and the
//! unit pattern lists and numbers of `crate::notice_settings`, each in its own settings row. The first four each stand
//! on the delegation chain's platform link, which the administrator's account writes; where no account service
//! is named, the settings row it stood under before the value moved is its ground. No switch warms
//! or stops everything at once: a supervisor's warming is its own row's (docs/keepalive-schedule.md).

use std::path::{Component, Path};

use axum::http::{Method, StatusCode};
use axum::response::Response;
use policy::organisation::ORGANISATION;
use serde::Deserialize;
use serde_json::{Value, json};

use super::supervisor_routes::refuse_bound;
use super::{Call, Refused, Route, answer};
use crate::catalogue_index;
use crate::chain_settings::{self, Standing};
use crate::lines::token::research_supervisor;
use crate::live_review;
use crate::notice_settings::{self, NoticeSetting, UnitsSetting};
use crate::overrun_settings::{self, Limits};
use crate::places::Ground;

/// A switch naming a console secret by its file name: the field a caller reads and writes it by, the chain kind
/// it stands under and the refusal of a value that names no secret.
struct SecretSetting {
  field: &'static str,
  kind: fn() -> String,
  refusal: &'static str,
}

// The switch of the research supervisor, as the chain kind names it.
fn research_standing() -> Standing {
  chain_settings::of(&ORGANISATION.settings.research_supervisor.key)
    .expect("the research supervisor stands on the chain")
}

/// The console secret the DeepSeek top-up reads its card from.
const DEEPSEEK_CARD_SECRET: SecretSetting = SecretSetting {
  field: "deepseekCardSecret",
  kind: || ORGANISATION.settings.deepseek_card_secret.key.clone(),
  refusal: "The DeepSeek card secret is a console secret's name, one plain file name, or null.",
};

/// The console secret the DeepSeek top-up signs in to DeepSeek's platform with.
const DEEPSEEK_LOGIN_SECRET: SecretSetting = SecretSetting {
  field: "deepseekLoginSecret",
  kind: || ORGANISATION.settings.deepseek_login_secret.key.clone(),
  refusal: "The DeepSeek login secret is a console secret's name, one plain file name, or null.",
};

const SECRET_SETTINGS: [SecretSetting; 2] = [DEEPSEEK_CARD_SECRET, DEEPSEEK_LOGIN_SECRET];

// The switches as a caller reads them: each the platform's word on the chain, its row where no chain speaks.
async fn view(ground: &Ground) -> Result<Value, Refused> {
  let research = research_supervisor(ground, None).await.map_err(Refused::failed)?;
  let mut switches = json!({ "researchSupervisor": research, "downgradeReturn": Value::Null });

  for setting in &SECRET_SETTINGS {
    let standing = chain_settings::of(&(setting.kind)()).ok_or_else(|| {
      Refused::failed(format!("the switch {} does not stand on the chain", setting.field))
    })?;
    let named = chain_settings::text(ground, &standing).await.map_err(Refused::failed)?;

    switches[setting.field] = json!(named);
  }

  switches["deployFlushMinutes"] = json!(notice_settings::deploy_flush_minutes(ground).await);
  switches["ordererExamines"] = json!(crate::notice_settings::orderer_examines(&ground.db).await);

  switches["overrunWatch"] = json!(overrun_settings::watch(&ground.db).await);
  switches["overrunLimits"] = Limits::in_force(&ground.db).await.view();
  switches["liveReview"] = json!(live_review::on(&ground.db).await?);

  for setting in &notice_settings::UNIT_LISTS {
    switches[setting.field] = json!(setting.in_force(&ground.db).await);
  }

  for setting in &notice_settings::ALL {
    switches[setting.field] = json!(setting.in_force(&ground.db).await);
  }

  switches["catalogueIndexes"] =
    json!(catalogue_index::setting(&ground.db).await.map_err(Refused::failed)?);

  Ok(switches)
}

/// Agency's own switches.
pub struct SettingsRead;

impl Route for SettingsRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/settings";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    Ok(answer(StatusCode::OK, view(&call.shared_ground()).await?))
  }
}

crate::moved!(SettingsRead {
  id: "getSettings",
  summary: "Agency's own switches: the research supervisor, the downgrade return, the DeepSeek top-up's card and login, the deploy queue's flush minutes, the queue notices' spans and sizes, the subagent cap, the background work's processor and memory shares and spared units, and the unswapped units.",
  answers: [200: Settings],
});

// The platform's word written, the refusal of a chain that cannot be reached kept in the route's words.
async fn write(ground: &Ground, standing: &Standing, value: Value, field: &str) -> Result<(), Refused> {
  chain_settings::write(ground, standing, value)
    .await
    .map_err(|error| Refused::failed(error).with_field(field))
}

/// A secret's name as the console's store keeps it: one plain file name of the administrator's space,
/// never a path reaching past it.
fn is_secret_name(name: &str) -> bool {
  let parts: Vec<Component> = Path::new(name).components().collect();

  matches!(parts.as_slice(), [Component::Normal(part)] if *part == name)
}

async fn change_research_supervisor(ground: &Ground, asked: &Value) -> Result<(), Refused> {
  let standing = research_standing();

  match asked {
    Value::Null => write(ground, &standing, Value::Null, "researchSupervisor").await,
    Value::String(name) => {
      let supervisor =
        crate::supervisors::named(&ground.db, name).await?.ok_or_else(no_research_supervisor)?;

      refuse_bound(&supervisor)?;
      write(ground, &standing, Value::String(name.clone()), "researchSupervisor").await
    }
    _ => Err(no_research_supervisor()),
  }
}

fn no_research_supervisor() -> Refused {
  Refused::new(
    StatusCode::BAD_REQUEST,
    "The research supervisor is a supervisor the store holds, or null.",
  )
  .with_field("researchSupervisor")
}

async fn change_secret_name(
  ground: &Ground,
  setting: &SecretSetting,
  asked: &Value,
) -> Result<(), Refused> {
  let standing = chain_settings::of(&(setting.kind)())
    .ok_or_else(|| Refused::failed(format!("the switch {} does not stand on the chain", setting.field)))?;

  match asked {
    Value::Null => write(ground, &standing, Value::Null, setting.field).await,
    Value::String(name) if is_secret_name(name) => {
      write(ground, &standing, Value::String(name.clone()), setting.field).await
    }
    _ => Err(Refused::new(StatusCode::BAD_REQUEST, setting.refusal).with_field(setting.field)),
  }
}

async fn change_flush_minutes(ground: &Ground, asked: &Value) -> Result<(), Refused> {
  let standing = chain_settings::of(&ORGANISATION.settings.deploy_flush_minutes.key)
    .expect("the deploy flush minutes stand on the chain");

  match asked {
    Value::Null => write(ground, &standing, Value::Null, "deployFlushMinutes").await,
    Value::Number(number) if number.as_i64().is_some_and(|minutes| minutes > 0) => {
      write(ground, &standing, number.clone().into(), "deployFlushMinutes").await
    }
    _ => Err(
      Refused::new(
        StatusCode::BAD_REQUEST,
        "The deploy flush minutes are a positive whole number, or null for the policy's.",
      )
      .with_field("deployFlushMinutes"),
    ),
  }
}

// A queue notice's setting written as asked: a whole number no smaller than its least, or null for its default.
async fn change_notice_setting(
  ground: &Ground,
  setting: &NoticeSetting,
  asked: &Value,
) -> Result<(), Refused> {
  let value = match asked {
    Value::Null => None,
    Value::Number(number) if number.as_u64().is_some_and(|value| setting.takes(value)) => number.as_u64(),
    _ => {
      let refusal = format!(
        "The setting {} is a whole number no smaller than {}, or null for its default.",
        setting.field,
        setting.least()
      );

      return Err(Refused::new(StatusCode::BAD_REQUEST, refusal).with_field(setting.field));
    }
  };

  setting
    .write(&ground.db, value)
    .await
    .map_err(|why| Refused::failed(why).with_field(setting.field))
}

// A list of unit name patterns written as asked: a list, or null for none.
async fn change_units_setting(
  ground: &Ground,
  setting: &UnitsSetting,
  asked: &Value,
) -> Result<(), Refused> {
  let written = match asked {
    Value::Null => crate::queue::settings::forget(&ground.db, setting.row).await,
    _ => match Vec::<String>::deserialize(asked) {
      Ok(patterns) if patterns.iter().all(|pattern| is_unit_pattern(pattern)) => {
        crate::queue::settings::set(&ground.db, setting.row, &asked.to_string()).await
      }
      _ => return Err(Refused::new(StatusCode::BAD_REQUEST, setting.refusal).with_field(setting.field)),
    },
  };

  written.map_err(|why| Refused::failed(why.to_string()).with_field(setting.field))
}

// The overrun switch written as asked.
async fn change_overrun_watch(ground: &Ground, asked: &Value) -> Result<(), Refused> {
  let Some(watch) = asked.as_bool() else {
    return Err(
      Refused::new(StatusCode::BAD_REQUEST, "overrunWatch is true or false").with_field("overrunWatch"),
    );
  };

  crate::queue::settings::set(&ground.db, overrun_settings::WATCH_ROW, &watch.to_string())
    .await
    .map_err(|why| Refused::failed(why.to_string()).with_field("overrunWatch"))
}

// The live talk review switch written as asked.
async fn change_live_review(ground: &Ground, asked: &Value) -> Result<(), Refused> {
  let Some(review) = asked.as_bool() else {
    return Err(
      Refused::new(StatusCode::BAD_REQUEST, "liveReview is true or false").with_field("liveReview"),
    );
  };

  crate::queue::settings::set(&ground.db, live_review::ROW, &review.to_string())
    .await
    .map_err(|why| Refused::failed(why.to_string()).with_field("liveReview"))
}

// The overrun limits replaced by the list asked, or given back to the policy's by null.
async fn change_overrun_limits(ground: &Ground, asked: &Value) -> Result<(), Refused> {
  let written = match asked {
    Value::Null => crate::queue::settings::forget(&ground.db, overrun_settings::LIMITS_ROW)
      .await
      .map_err(|why| why.to_string()),
    _ => match Limits::read_from(asked) {
      Some(limits) => limits.write(&ground.db).await,
      None => {
        return Err(
          Refused::new(StatusCode::BAD_REQUEST, overrun_settings::LIMITS_REFUSAL)
            .with_field("overrunLimits"),
        );
      }
    },
  };

  written.map_err(|why| Refused::failed(why).with_field("overrunLimits"))
}

// The public plugin lists written as asked: lists and blocks that hold, or null for the policy's.
async fn change_catalogue_indexes(ground: &Ground, asked: &Value) -> Result<(), Refused> {
  let field = "catalogueIndexes";
  let written = match asked {
    Value::Null => None,
    _ => Some(catalogue_index::asked_setting(asked).ok_or_else(|| {
      let refusal = "catalogueIndexes is at most ten lists, each a GitHub repository or an https .json address \
                     named once and on or off, and blocked owners or <owner>/<name> repositories; or null.";

      Refused::new(StatusCode::BAD_REQUEST, refusal).with_field(field)
    })?),
  };

  catalogue_index::write_setting(&ground.db, written.as_ref())
    .await
    .map_err(|why| Refused::failed(why).with_field(field))
}

fn is_unit_pattern(text: &str) -> bool {
  !text.is_empty() && glob::Pattern::new(text).is_ok()
}

/// Agency's own switches changed as the body names them: the research supervisor, a supervisor the store
/// holds, or null for none; the DeepSeek top-up's card and login secrets, each a console secret's name, or null
/// for none; the minutes between two flushes of the deploy queue, a positive whole number, or null for the
/// policy's; whether overruns are watched, true or false, and the overrun limits, a list that replaces what was
/// set, or null for the policy's; whether ended live talks are reviewed, true or false; the spared and the unswapped unit patterns, each a list, or null for none; and the subagent cap, the
/// background work's processor and memory shares and each of the queue notices' spans and sizes, a whole number
/// no smaller than its least, or null for its default; and the public plugin lists, or null for the policy's. Each of the first four is written on the chain's platform link in the administrator's name, or into the
/// settings row where no account service is named; each of the rest into its own settings row, the queue's standing
/// then cut by them from the next notice. A switch the body leaves out stands as it is.
pub struct SettingsWrite;

impl Route for SettingsWrite {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/settings";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let ground = call.shared_ground();

    if let Some(asked) = body.get("researchSupervisor") {
      change_research_supervisor(&ground, asked).await?;
    }

    for setting in &SECRET_SETTINGS {
      if let Some(asked) = body.get(setting.field) {
        change_secret_name(&ground, setting, asked).await?;
      }
    }

    if let Some(asked) = body.get("deployFlushMinutes") {
      change_flush_minutes(&ground, asked).await?;
    }

    if let Some(asked) = body.get("ordererExamines") {
      let Some(examines) = asked.as_bool() else {
        return Err(
          Refused::new(StatusCode::BAD_REQUEST, "ordererExamines is true or false")
            .with_field("ordererExamines"),
        );
      };

      crate::queue::settings::set(
        &ground.db,
        crate::notice_settings::ORDERER_EXAMINES_ROW,
        &examines.to_string(),
      )
      .await
      .map_err(|why| Refused::failed(why.to_string()))?;
    }

    if let Some(asked) = body.get("overrunWatch") {
      change_overrun_watch(&ground, asked).await?;
    }

    if let Some(asked) = body.get("overrunLimits") {
      change_overrun_limits(&ground, asked).await?;
    }

    if let Some(asked) = body.get("liveReview") {
      change_live_review(&ground, asked).await?;
    }

    for setting in &notice_settings::UNIT_LISTS {
      if let Some(asked) = body.get(setting.field) {
        change_units_setting(&ground, setting, asked).await?;
      }
    }

    if let Some(asked) = body.get("catalogueIndexes") {
      change_catalogue_indexes(&ground, asked).await?;
    }

    for setting in &notice_settings::ALL {
      if let Some(asked) = body.get(setting.field) {
        change_notice_setting(&ground, setting, asked).await?;
      }
    }

    Ok(answer(StatusCode::OK, view(&call.shared_ground()).await?))
  }
}

crate::moved!(SettingsWrite {
  id: "changeSettings",
  summary: "Change the agency's switches.",
  body: SettingsAsk,
  answers: [200: Settings],
  codes: ["room-bound"],
});
