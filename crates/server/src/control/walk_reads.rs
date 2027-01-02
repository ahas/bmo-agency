//! The providers as a consumer reads them (docs/api.md, 「providers, models and model files」): each with the
//! owner's switch, what it declares of itself and what it has left; the models an order's entry may name on
//! one; the choice a pin's value names; and whether a registered model's engine answers.

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use axum::response::Response;
use harness_providers::ARCHIVE_PROVIDERS;
use serde::Deserialize;
use serde_json::{Value, json};

use super::claude_accounts::Judging;
use super::custom_providers::{self, Custom};
use super::fault::Fault;
use super::harness::{self, named, provider_enabled, set_provider_enabled};
use super::{Call, Refused, Route, answer, bad, registry};
use crate::peak_hours;
use crate::places::Ground;
use crate::queue::pins::pin_choice;

/// One provider as the routes answer it: its switch, its declaration, why it cannot answer now, what it has
/// left as an order reads it and its peak hours.
async fn provider_view(ground: &Ground, name: &str) -> Result<Value, Refused> {
  let provider = named(name)?;
  let declared = provider.declared();
  let missing = harness::missing(&ground.db, &ground.machine(), provider).await?;
  let quota = crate::order::quota(ground, provider, None, None).await;

  Ok(json!({
    "name": name,
    "code": name,
    "label": declared.label,
    "enabled": provider_enabled(&ground.db, name).await?,
    "registered": provider.unregistered().is_some(),
    "gateway": provider.models_on_gateway(),
    "ownersEngine": declared.owners_engine,
    "effortWithoutThinking": provider.effort_without_thinking(),
    "takesAdvisor": provider.takes_advisor(),
    "advisorWords": provider.advisor_words(),
    "takesSubagentModel": provider.takes_subagent_model(),
    "subagentModelWords": provider.subagent_model_words(),
    "lines": policy::run_lines::RUN_LINES.names(),
    "quota": quota,
    "reason": missing.as_ref().map(|missing| missing.text.clone()),
    "reasonCode": missing.as_ref().map(|missing| missing.code.clone()),
    "foldRatioDefault": declared.fold_ratio.unwrap_or_else(crate::order::general_fold_ratio),
    "keyFile": provider.key_file(),
    // The workspace its requests are spent in, where it takes one: none for the key's default
    // (docs/provider-presence.md, 「A provider's workspace」).
    "takesWorkspace": declared.workspace_header.is_some(),
    "workspace": declared.workspace_header.as_deref().and_then(|header| {
      super::gateway_members::road_header(&harness_machine::members::path(&ground.roots.data), name, header)
    }),
    // Its place in the one form (docs/providers.md): built in, reached by its own name, its addresses and models its
    // declaration's.
    "builtIn": true,
    "road": name,
    "protocol": declared.protocol,
    "addresses": Value::Null,
    "models": Value::Null,
    "peakHours": peak_views(&ground.db, name).await?,
  }))
}

/// A custom provider as the routes answer it: its form over the registry's provider's view, whose road its runs go
/// out on (docs/providers.md, 「Built-in and custom providers」).
async fn custom_view(ground: &Ground, custom: &Custom) -> Result<Value, Refused> {
  let mut shown = provider_view(ground, registry::PROVIDER).await?;
  let form = custom_providers::form(&ground.db, custom).await?;

  for (field, value) in form {
    shown[field] = value;
  }

  shown["reason"] = Value::Null;
  shown["reasonCode"] = Value::Null;
  shown["takesWorkspace"] = json!(false);
  shown["workspace"] = Value::Null;
  shown["peakHours"] = json!(peak_views(&ground.db, &custom.name).await?);

  Ok(shown)
}

async fn peak_views(db: &sea_orm::DatabaseConnection, provider: &str) -> Result<Vec<Value>, Refused> {
  let now = peak_hours::now();
  let held = peak_hours::list(db, None).await?;

  Ok(
    held
      .iter()
      .filter(|held| held.covers(Some(provider)))
      .map(|held| held.view(now))
      .collect(),
  )
}

/// Any provider by its name: a built-in one, else a custom one, else 404.
async fn any_view(ground: &Ground, name: &str) -> Result<Value, Refused> {
  if ARCHIVE_PROVIDERS.contains(&name) {
    return provider_view(ground, name).await;
  }

  match custom_providers::named(&ground.db, name).await? {
    Some(custom) => custom_view(ground, &custom).await,
    None => Err(Refused::new(StatusCode::NOT_FOUND, format!("no provider named {name}"))),
  }
}

// A custom provider is a platform administrator's and the deployment's own to add, change and remove: through its models
// it writes any owner's registrations and their addresses, as the address route does (docs/api.md, 「providers,
// models and model files」).
fn platform_only(call: &Call) -> impl std::future::Future<Output = Result<(), Refused>> + Send + 'static {
  let acting = crate::access::Acting::of(call);
  let ground = call.shared_ground();

  async move {
    if !acting.await?.with_platform(&ground).await? {
      return Err(
        Refused::new(
          StatusCode::FORBIDDEN,
          policy::control_words::CONTROL_WORDS.registry.owner_only.as_str(),
        )
        .with_code("forbidden"),
      );
    }

    Ok(())
  }
}

// Whether a run goes out now on a model a custom provider lists: a slot request on the registry's road naming it,
// by its name or pinned to one of its nodes, let in on a seat.
async fn going_on_custom(db: &sea_orm::DatabaseConnection, name: &str) -> Result<bool, Refused> {
  let Some(custom) = custom_providers::named(db, name).await? else {
    return Ok(false);
  };

  for model in custom_providers::listed(&custom) {
    let row = store::one(
      db,
      r#"SELECT 1 AS "one" FROM "role_slot_requests" WHERE "provider" = $1 AND "state" = 'active'
           AND "seat" IS NOT NULL AND ("model" = $2 OR "model" LIKE $2 || '@%') LIMIT 1"#,
      vec![registry::PROVIDER.into(), model.as_str().into()],
    )
    .await?;

    if row.is_some() {
      return Ok(true);
    }
  }

  Ok(false)
}

// A change's refusal as a route answers it: a field's refusal 400 with the field, a failure as it stands.
pub(super) fn field_refused(fault: Fault) -> Refused {
  match fault {
    Fault::Field(field, error) => Refused::new(StatusCode::BAD_REQUEST, error).with_field(field),
    Fault::Failed(failed) => failed,
  }
}

/// `GET /providers`: every provider this build carries.
pub struct ListProviders;

impl Route for ListProviders {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/providers";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let mut listed: Vec<Value> = vec![];

    for name in ARCHIVE_PROVIDERS {
      listed.push(provider_view(call.ground(), name).await?);
    }

    for custom in custom_providers::every(call.store()).await? {
      listed.push(custom_view(call.ground(), &custom).await?);
    }

    Ok(answer(StatusCode::OK, json!({ "items": listed, "more": false })))
  }
}

crate::moved!(ListProviders {
  id: "listProviders",
  summary: "Providers in walk order.",
  answers: [200: ProviderPage],
});

/// `POST /providers`: a custom provider added from its whole form (docs/providers.md).
pub struct AddProvider;

impl Route for AddProvider {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/providers";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    platform_only(&call).await?;

    // The provider is the adding person's where the form names no owner of its own.
    let person = crate::access::Acting::of(&call).await?.person();
    let asked = call.body().await?;
    let name = custom_providers::added(call.store(), &call.data_root(), &asked, person)
      .await
      .map_err(field_refused)?;

    // The models it lists gained addresses, so every program standing on one is stood again.
    super::models::roads_moved(&call);

    Ok(answer(StatusCode::CREATED, any_view(call.ground(), &name).await?))
  }
}

crate::moved!(AddProvider {
  id: "addProvider",
  summary: "Add a custom provider from its form.",
  body: ProviderAdd,
  answers: [201: Provider],
  codes: ["provider-name-taken", "forbidden"],
});

/// `DELETE /providers/{providerName}`: a custom provider removed; a built-in one is refused.
pub struct RemoveProvider;

impl Route for RemoveProvider {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/providers/{providerName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("providerName").unwrap_or_default().to_owned();

    if ARCHIVE_PROVIDERS.contains(&name.as_str()) {
      return Err(custom_providers::built_in(&name));
    }

    platform_only(&call).await?;
    custom_providers::removed(call.store(), &call.data_root(), &name)
      .await
      .map_err(field_refused)?;
    super::models::roads_moved(&call);

    Ok(axum::response::IntoResponse::into_response(StatusCode::NO_CONTENT))
  }
}

crate::moved!(RemoveProvider {
  id: "removeProvider",
  summary: "Remove a custom provider; a built-in one is refused.",
  params: [PROVIDER_NAME_IN_PATH],
  answers: [204],
  codes: ["not-found", "built-in", "forbidden"],
});

/// `GET /providers/{providerName}`: one provider.
pub struct ProviderRoute;

impl Route for ProviderRoute {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/providers/{providerName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("providerName").unwrap_or_default().to_owned();

    Ok(answer(StatusCode::OK, any_view(call.ground(), &name).await?))
  }
}

crate::moved!(ProviderRoute {
  id: "getProvider",
  summary: "One provider.",
  params: [PROVIDER_NAME_IN_PATH],
  answers: [200: Provider],
  codes: ["not-found"],
});

/// `PATCH /providers/{providerName}`: the owner's switch on a provider thrown; the last provider left on is not
/// turned off.
pub struct ChangeProvider;

impl Route for ChangeProvider {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/providers/{providerName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let name = call.param("providerName").unwrap_or_default().to_owned();
    let asked = call.body().await?;

    // A custom provider's form is changed field by field (docs/providers.md).
    if !ARCHIVE_PROVIDERS.contains(&name.as_str()) {
      platform_only(&call).await?;
      custom_providers::changed(call.store(), &call.data_root(), &name, &asked)
        .await
        .map_err(field_refused)?;
      super::models::roads_moved(&call);

      let mut shown = any_view(call.ground(), &name).await?;

      if asked.get("enabled").and_then(Value::as_bool) == Some(false)
        && going_on_custom(call.store(), &name).await?
      {
        shown["runningWork"] = serde_json::json!(super::role_agents::RUN_TO_END);
      }

      return Ok(answer(StatusCode::OK, shown));
    }

    // A built-in provider is switched and its workspace chosen; a field of the form beyond those is its declaration's
    // and refused as such, and a field the form does not hold is refused naming it.
    if let Some(field) = asked.as_object().and_then(|fields| {
      fields
        .keys()
        .find(|field| !matches!(field.as_str(), "name" | "enabled" | "workspace"))
        .cloned()
    }) {
      return Err(match field.as_str() {
        "label" | "protocol" | "keyFile" | "addresses" | "models" | "headers" => {
          custom_providers::built_in(&name)
        }
        _ => Refused::new(
          StatusCode::BAD_REQUEST,
          policy::control_words::CONTROL_WORDS.providers.fields.as_str(),
        )
        .with_field(field),
      });
    }

    if let Some(enabled) = asked.get("enabled").and_then(Value::as_bool) {
      set_provider_enabled(call.store(), &name, enabled)
        .await
        .map_err(|refused| Refused::new(StatusCode::CONFLICT, refused.error))?;
    }

    // The workspace its requests are spent in, where it takes one: a workspace's id, or null for the key's default
    // (docs/provider-presence.md, 「A provider's workspace」).
    if let Some(workspace) = asked.get("workspace") {
      let Some(header) = named(&name)?.declared().workspace_header.clone() else {
        return Err(
          Refused::new(StatusCode::UNPROCESSABLE_ENTITY, format!("{name} takes no workspace"))
            .with_field("workspace"),
        );
      };
      let id = match workspace {
        Value::Null => None,
        Value::String(id)
          if !id.trim().is_empty()
            && id.trim().chars().all(|one| one.is_ascii_alphanumeric() || one == '_' || one == '-') =>
        {
          Some(id.trim().to_owned())
        }
        _ => {
          return Err(
            Refused::new(
              StatusCode::UNPROCESSABLE_ENTITY,
              "workspace: a workspace's id — letters, digits, `_` and `-` — or null for the key's default.",
            )
            .with_field("workspace"),
          );
        }
      };

      super::gateway_members::road_header_written(
        &harness_machine::members::path(&call.data_root()),
        &name,
        &header,
        id.as_deref(),
      )?;
    }

    let mut shown = provider_view(call.ground(), &name).await?;

    // The branch a switch thrown off takes for the runs going out on the provider now (docs/change-branches.md).
    if asked.get("enabled").and_then(Value::as_bool) == Some(false) && going_on(call.store(), &name).await?
    {
      shown["runningWork"] = serde_json::json!(super::role_agents::RUN_TO_END);
    }

    Ok(answer(StatusCode::OK, shown))
  }
}

// Whether a run goes out on the provider now: a slot request of it let in on a seat.
async fn going_on(db: &sea_orm::DatabaseConnection, provider: &str) -> Result<bool, Refused> {
  let row = store::one(
    db,
    r#"SELECT 1 AS "one" FROM "role_slot_requests" WHERE "provider" = $1 AND "state" = 'active'
         AND "seat" IS NOT NULL LIMIT 1"#,
    vec![provider.into()],
  )
  .await?;

  Ok(row.is_some())
}

crate::moved!(ChangeProvider {
  id: "changeProvider",
  summary: "Change a provider.",
  params: [PROVIDER_NAME_IN_PATH],
  body: ProviderChange,
  answers: [200: Provider],
  codes: ["not-found", "built-in", "forbidden"],
});

// The names a platform window may be for: every provider there is.
async fn every_name(db: &sea_orm::DatabaseConnection) -> Result<BTreeSet<String>, Refused> {
  let mut names: BTreeSet<String> = ARCHIVE_PROVIDERS.iter().map(|name| (*name).to_owned()).collect();

  names.extend(custom_providers::every(db).await?.into_iter().map(|custom| custom.name));

  Ok(names)
}

/// `POST /peak-hours`: a window added to the platform's peak hours.
pub struct AddPeakHours;

impl Route for AddPeakHours {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/peak-hours";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    platform_only(&call).await?;

    let asked = call.body().await?;
    let allowed = every_name(call.store()).await?;
    let added = peak_hours::added(call.store(), None, &asked, &allowed).await.map_err(field_refused)?;

    Ok(answer(StatusCode::CREATED, added.view(peak_hours::now())))
  }
}

crate::moved!(AddPeakHours {
  id: "addPeakHours",
  tag: "providers",
  summary: "Add a window to the platform's peak hours, for every provider or those it names. A platform administrator's alone.",
  body: PeakHoursWrite,
  answers: [201: PeakHours],
  codes: ["bad-request", "forbidden"],
});

/// `PUT /peak-hours/{id}`: a window of the platform's written anew.
pub struct ChangePeakHours;

impl Route for ChangePeakHours {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/peak-hours/{id}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    platform_only(&call).await?;

    let id = call.param("id").unwrap_or_default().to_owned();
    let asked = call.body().await?;
    let allowed = every_name(call.store()).await?;
    let changed = peak_hours::changed(call.store(), None, &id, &asked, &allowed)
      .await
      .map_err(field_refused)?;

    Ok(answer(StatusCode::OK, changed.view(peak_hours::now())))
  }
}

crate::moved!(ChangePeakHours {
  id: "changePeakHours",
  tag: "providers",
  summary: "Write a window of the platform's peak hours anew. A platform administrator's alone.",
  params: [PEAK_HOURS_ID_IN_PATH],
  body: PeakHoursWrite,
  answers: [200: PeakHours],
  codes: ["bad-request", "forbidden", "not-found"],
});

/// `DELETE /peak-hours/{id}`: a window of the platform's taken away.
pub struct RemovePeakHours;

impl Route for RemovePeakHours {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/peak-hours/{id}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    platform_only(&call).await?;

    let id = call.param("id").unwrap_or_default().to_owned();

    peak_hours::removed(call.store(), None, &id).await.map_err(field_refused)?;

    Ok(axum::response::IntoResponse::into_response(StatusCode::NO_CONTENT))
  }
}

crate::moved!(RemovePeakHours {
  id: "removePeakHours",
  tag: "providers",
  summary: "Remove a window of the platform's peak hours, a seeded one included: a removed seed is not given again. A platform administrator's alone.",
  params: [PEAK_HOURS_ID_IN_PATH],
  answers: [204],
  codes: ["forbidden", "not-found"],
});

/// `GET /provider-models/{providerName}`: the models an order's entry may name on a provider, as its own
/// catalogue offers them; a catalogue that cannot be read answers the provider's refusal.
pub struct ProviderModels;

impl Route for ProviderModels {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/provider-models/{providerName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("providerName").unwrap_or_default().to_owned();
    let provider = named(&name)?;
    let offered = harness::choosable(Judging::of(call.ground()), call.machine(), provider)
      .await
      .map_err(|why| Refused::new(StatusCode::SERVICE_UNAVAILABLE, why))?;
    let sizes = model_sizes(call.ground(), provider, &name).await?;
    let models: Vec<Value> = offered
      .models
      .iter()
      .map(|model| {
        let size = sizes.get(&model.id);

        json!({
          "id": model.id,
          "efforts": model.efforts,
          "free": model.free,
          "inService": model.in_service,
          "contextTokens": size.and_then(|size| size.0),
          "answerTokens": size.map(|size| size.1),
          "thinking": size.map(|size| size.2),
        })
      })
      .collect();

    Ok(answer(
      StatusCode::OK,
      json!({ "provider": name, "models": models, "staleReadAt": offered.stale_read_at }),
    ))
  }
}

crate::moved!(ProviderModels {
  id: "listProviderModels",
  tag: "providers",
  summary: "The models a provider holds, for an order's chooser.",
  params: [PROVIDER_NAME_IN_PATH],
  answers: [200: ProviderModels],
  codes: ["service-unavailable"],
});

/// Each model's window, answer ceiling and thinking default, where its provider states them: the registry's
/// registrations, and a gateway road's members; none for a provider whose catalogue states none. A registration
/// naming a card service states no window, since a run on it reads the one its card's instance opened.
async fn model_sizes(
  ground: &Ground,
  provider: &dyn harness_providers::Provider,
  name: &str,
) -> Result<std::collections::HashMap<String, (Option<i64>, i64, bool)>, Refused> {
  if provider.unregistered().is_some() {
    return Ok(
      registry::registrations(&ground.db)
        .await?
        .into_iter()
        .map(|held| (held.name, (held.context_tokens, held.answer_tokens, held.thinking)))
        .collect(),
    );
  }

  if !provider.models_on_gateway() {
    return Ok(std::collections::HashMap::new());
  }

  Ok(
    harness_providers::member::road_members(&ground.machine(), name)
      .unwrap_or_default()
      .into_iter()
      .map(|held| (held.member.name, (Some(held.context_tokens), held.answer_tokens, held.thinking)))
      .collect(),
  )
}

/// A pin's value, as a worker's pin is written.
#[derive(Deserialize)]
struct PinValue {
  value: String,
}

/// The choice a pin's value names, or why nothing could run on it.
pub struct CheckPin;

impl Route for CheckPin {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/pin-checks";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let asked: PinValue =
      serde_json::from_value(call.body().await?).map_err(|error| bad(format!("a pin's value: {error}")))?;
    let pin = pin_choice(call.ground(), &asked.value).await?.map_err(bad)?;

    Ok(answer(
      StatusCode::OK,
      match pin.provider {
        None => json!({ "kind": "auto", "provider": Value::Null, "model": Value::Null }),
        Some(provider) => json!({
          "kind": if pin.model.is_some() { "model" } else { "provider" },
          "provider": provider,
          "model": pin.model,
        }),
      },
    ))
  }
}

crate::moved!(CheckPin {
  id: "makePinChecks",
  summary: "Read a worker pin value: auto, a provider, or a provider's model.",
  body: PinCheckAsk,
  answers: [200: PinCheck],
});

/// A model of a provider, by the name the path and the query give it: the provider and the model apart.
pub fn model_key(key: &str, provider: Option<&str>) -> (String, String) {
  if let Some(provider) = provider.filter(|provider| !provider.trim().is_empty()) {
    return (provider.to_owned(), key.to_owned());
  }

  key.split_once("::").or_else(|| key.split_once('/')).map_or_else(
    || (registry::PROVIDER.to_owned(), key.to_owned()),
    |(provider, model)| (provider.to_owned(), model.to_owned()),
  )
}

/// One model and its health: a registration of the registry's provider, or a model of a provider whose
/// catalogue is its own.
pub struct ModelHealth;

impl Route for ModelHealth {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/models/{modelKey}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let key = call.param("modelKey").unwrap_or_default();
    let (provider, model) = model_key(key, call.query("provider").as_deref());
    let asked = named(&provider).map_err(|_| {
      Refused::new(StatusCode::NOT_FOUND, format!("no provider named {provider} in this build"))
    })?;

    if asked.unregistered().is_some() {
      let view = registry::registered_model(call.store(), &call.data_root(), &model).await?;

      let chain = crate::organisation::resources::chain(call.ground());
      // A registration the reader does not reach is answered as none stood there (docs/api.md,
      // 「Who a caller acts for」).
      let mut reach = crate::organisation::resources::Reach::new(
        call.ground(),
        &chain,
        crate::access::Acting::of(&call).await?,
      );
      let reached = match &view {
        Some(view) => reach.reaches_row(view["account"].as_i64(), view["unit"].as_i64()).await?,
        None => true,
      };

      return match (view, reached) {
        (Some(view), true) => Ok(answer(StatusCode::OK, view)),
        _ => Err(Refused::new(StatusCode::NOT_FOUND, format!("no model is registered as {model}"))),
      };
    }

    Ok(answer(
      StatusCode::OK,
      json!({
        "key": key,
        "name": model,
        "provider": asked.name(),
        "model": model,
        "cardService": Value::Null,
        "roleFiles": false,
        "usedBy": [],
        "healthy": false,
        "lastAnsweredAt": Value::Null,
        "contextTokens": Value::Null,
        "answerTokens": Value::Null,
        "thinking": Value::Null,
      }),
    ))
  }
}

crate::moved!(ModelHealth {
  id: "getModel",
  summary: "One model and its health.",
  params: [MODEL_KEY_IN_PATH],
  answers: [200: Model],
  codes: ["not-found"],
});
