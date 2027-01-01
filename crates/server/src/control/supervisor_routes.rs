//! The supervisors' routes (docs/api.md, 「supervisors」; docs/supervisors.md): every supervisor read, one
//! registered on its one road and given its brain, changed — its label, call names, road, warming, threshold,
//! repository, gates, sampling and voice — its road judged for a send now, and its registration ended with
//! everything of its own but its brain where the caller keeps it.

use std::collections::BTreeMap;

use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bmo_agency_client::BrainBirth;
use policy::control_words::CONTROL_WORDS;
use policy::deployment::DEPLOYMENT;
use policy::fill_marks;
use policy::roles::ROLES;
use policy::supervisors::SUPERVISORS;
use regex::Regex;
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock};
use store::run;

use super::agent_sampling;
use super::claude_accounts::Judging;
use super::harness;
use super::role_agents::{queue_told, queue_told_on};
use super::sessions::asked_by;
use super::supervisor_removal::{Left, remove};
use super::supervisor_reset::{reset_whole, rooms_named, to_its_end};
use super::supervisor_settings::{Settings, written_in};
use super::{Call, Refused, Route, answer, set_setting, setting};
use crate::access::Acting;
use crate::conversational::Settings as Conversation;
use crate::lines::plugged;
use crate::live_review;
use crate::now_ms;
use crate::order::{self, Entry};
use crate::peers::brain::{Brain, Made};
use crate::places::Ground;
use crate::places::locks::{agent_lock_path, held};
use crate::queue::settings;
use crate::road::{self, Ask, Closing, Road, Row};
use crate::supervisor_choices;
use crate::supervisor_run::live_road;
use crate::supervisors::{self, ResearchRoad, Supervisor};

/// The most characters a supervisor's name tag holds.
const NAME_TAG_MOST: usize = 40;
// The most characters a supervisor's icon name holds.
const ICON_MOST: usize = 80;

static NAME: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(&SUPERVISORS.name_pattern).expect("the supervisor name pattern reads"));

// The line every supervisor's sends go out on.
const CHAT_LINE: &str = "chat";

fn bad(field: &str, error: impl Into<String>) -> Refused {
  Refused::new(StatusCode::BAD_REQUEST, error).with_field(field)
}

// A registration naming no owner on a call that names no person: a supervisor is always someone's.
fn owner_required(name: &str) -> Refused {
  bad(
    "ownerAccount",
    format!("The supervisor {name} names no owner: file it under an account (ownerAccount)."),
  )
  .with_code("owner-required")
}

fn not_found(name: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, format!("There is no supervisor {name}."))
}

/// Refused 409 `room-bound` for a supervisor of one room: what would lead from it to anywhere else.
pub(super) fn refuse_bound(supervisor: &Supervisor) -> Result<(), Refused> {
  match supervisor.bound_room {
    None => Ok(()),
    Some(_) => Err(
      Refused::new(
        StatusCode::CONFLICT,
        format!("The supervisor {} answers its own room alone.", supervisor.name),
      )
      .with_code("room-bound"),
    ),
  }
}

/// The gates a supervisor's send passes, once each with the first part it stands in, with its own switch, on
/// unless it holds off.
async fn gates_view(db: &DatabaseConnection, name: &str) -> Result<Value, Refused> {
  let send = crate::gate_kinds::send(&crate::gate_kinds::declared(db).await?);
  let mut views = vec![];

  for (part, key) in send.gates() {
    let on = setting(db, &format!("agent_gate:{name}:{key}")).await?.as_deref() != Some("off");

    views.push(json!({ "part": part, "key": key, "on": on }));
  }

  Ok(json!(views))
}

/// One supervisor as the routes answer it: every field of its row, its one road, its gates, sampling and voice.
pub async fn view(ground: &Ground, supervisor: &Supervisor) -> Result<Value, Refused> {
  let db = &ground.db;
  let sampling = agent_sampling::view(db, &supervisor.name).await.map(|view| view["values"].clone()).ok();
  let accounts = super::supervisor_accounts::accounts_of(db, &supervisor.name).await?;
  let road = supervisor.road.as_ref();
  let settings = Settings::of(db, &supervisor.name).await?;
  let chosen_voice = supervisor_choices::voice(db, &supervisor.name, supervisor.owner_account).await?;

  let mut view = json!({
    "name": supervisor.name,
    "label": supervisor.label,
    "ownerAccount": supervisor.owner_account,
    "aliases": supervisor.aliases,
    "nameTag": supervisor.name_tag,
    "accounts": accounts,
    "icon": supervisor.icon.as_deref().or(ROLES.icon("supervisor")),
    "sessionScope": supervisor.session_scope,
    "promptShape": supervisor.prompt_shape,
    "brainFolder": supervisor.brain_folder,
    "repository": supervisor.repository,
    "provider": road.map(|road| &road.provider),
    "account": road.and_then(|road| road.account.as_ref()),
    "model": road.map(|road| &road.model),
    "effort": road.and_then(|road| road.effort.as_ref()),
    "thinking": road.and_then(|road| road.thinking.as_ref()),
    "thinkingBudget": road.and_then(|road| road.thinking_budget),
    "answerTokens": road.and_then(|road| road.answer_tokens),
    "advisor": road.and_then(|road| road.advisor.as_ref()),
    "roads": supervisor.ranked(),
    "roadInUse": supervisor.in_use(),
    "warming": supervisor.warming,
    "foldRatio": supervisor.fold_ratio,
    "cardRank": supervisor.card_rank,
    "researchRoad": supervisor.research_road,
    "gates": gates_view(db, &supervisor.name).await?,
    "voice": chosen_voice.as_ref().or(supervisor.voice.as_ref()),
    "ownVoice": supervisor.voice,
    "liveOn": settings.live_on,
    "messageLanguage": settings.message_language,
    "voiceLanguage": settings.voice_language,
    "briefingLanguage": settings.briefing_language,
    "liveHearing": settings.live_hearing,
    "liveVoice": settings.live_voice,
    "liveSilenceMs": settings.silence_ms(),
    "livePatienceMs": settings.patience_ms(),
    "sampling": sampling,
    "seeded": supervisor.builtin,
    "servesPlatform": supervisor.serves_platform,
    "resetPoint": crate::supervisor_run::overtaken::point(db, &supervisor.name).await,
    "boundRoom": supervisor.bound_room,
  });

  view["liveAnswer"] = json!(settings.answers_live());
  view["liveRoad"] = json!(settings.live_road);
  view["liveExchange"] = json!(settings.live_exchange());
  view["liveForwardness"] = json!(settings.live_forwardness());
  view["liveEffort"] = json!(settings.live_effort);
  view["liveThinking"] = json!(settings.live_thinking);
  view["liveAdvisor"] = json!(settings.live_advisor);

  Ok(view)
}

/// `GET /supervisors`: every supervisor the caller reaches. The platform's call, every one; a member's, the
/// rows filed under their own account and those filed under the units they head, a head above heading the units
/// below as the chain answers the unit's link (docs/api.md, 「Who a caller acts for」). A supervisor of one room is
/// listed only where `bound=all` asks for it.
pub struct SupervisorList;

impl Route for SupervisorList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let chain = crate::organisation::resources::chain(call.ground());
    let mut reach = crate::organisation::resources::Reach::listed(
      call.ground(),
      &chain,
      acting,
      call.query("ownerAccount").as_deref(),
      None,
      None,
      None,
    )
    .await?;
    let held = match call.query("bound").as_deref() {
      Some("all") => supervisors::every(call.store()).await?,
      _ => supervisors::unbound(call.store()).await?,
    };
    let mut items = vec![];

    for supervisor in held {
      if !reach.reaches_row(supervisor.owner_account, None).await? {
        continue;
      }

      items.push(view(call.ground(), &supervisor).await?);
    }

    Ok(answer(StatusCode::OK, json!({ "items": items, "more": false })))
  }
}

crate::moved!(SupervisorList {
  id: "listSupervisors",
  summary: "Every supervisor the caller reaches, each with the account that owns it. A run's session token takes it.",
  params: [
    OWNER_ACCOUNT_IN_QUERY,
    Param {
      name: "bound",
      place: "query",
      required: false,
      description: "`all` lists the supervisors of one room beside the others; they are left out otherwise.",
      kind: "string",
    },
  ],
  answers: [200: SupervisorList],
});

/// `GET /supervisors/{supervisorName}`: one supervisor.
pub struct SupervisorRead;

impl Route for SupervisorRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let supervisor = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;

    let chain = crate::organisation::resources::chain(call.ground());
    // A row the reader does not reach is answered as none stood there, as an unseen account's supply is.
    if !crate::organisation::resources::Reach::new(call.ground(), &chain, Acting::of(&call).await?)
      .reaches_row(supervisor.owner_account, None)
      .await?
    {
      return Err(not_found(&name));
    }

    Ok(answer(StatusCode::OK, view(call.ground(), &supervisor).await?))
  }
}

crate::moved!(SupervisorRead {
  id: "getSupervisor",
  summary: "One supervisor: its road, warming, threshold, gates, voice. A run's session token takes it.",
  params: [SUPERVISOR_NAME_IN_PATH],
  answers: [200: Supervisor],
  codes: ["not-found"],
});

// The supervisor of a route's path where the caller reaches its row; one they do not is answered as none stood.
async fn reached(ground: &Ground, name: &str, acting: Acting) -> Result<Supervisor, Refused> {
  let supervisor = supervisors::named(&ground.db, name).await?.ok_or_else(|| not_found(name))?;
  let chain = crate::organisation::resources::chain(ground);

  if !crate::organisation::resources::Reach::new(ground, &chain, acting)
    .reaches_row(supervisor.owner_account, None)
    .await?
  {
    return Err(not_found(name));
  }

  Ok(supervisor)
}

/// `GET /supervisors/{supervisorName}/choices`: the personas and voices to choose from for it, and what is chosen.
/// Its owner's installed voices are settled at the speech service behind the answer.
pub struct SupervisorChoicesRead;

impl Route for SupervisorChoicesRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}/choices";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let acting = Acting::of(&call).await?;
    let supervisor = reached(call.ground(), &name, acting).await?;
    let choices = supervisor_choices::choices(call.ground(), &supervisor).await?;

    if let Some(owner) = supervisor.owner_account {
      let ground = call.shared_ground();

      tokio::spawn(async move { crate::installed_items::settle_voices(&ground, &owner.to_string()).await });
    }

    Ok(answer(StatusCode::OK, json!(choices)))
  }
}

crate::moved!(SupervisorChoicesRead {
  id: "getSupervisorChoices",
  summary: "The personas and voices to choose from for a supervisor, and what is chosen.",
  params: [SUPERVISOR_NAME_IN_PATH],
  answers: [200: SupervisorChoices],
  codes: ["not-found"],
});

/// `GET /supervisors/{supervisorName}/choices/persona-picture`: the picture of a persona its owner holds.
pub struct SupervisorPersonaPicture;

impl Route for SupervisorPersonaPicture {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}/choices/persona-picture";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let item = call.query("item").unwrap_or_default();
    let acting = Acting::of(&call).await?;
    let supervisor = reached(call.ground(), &name, acting).await?;
    let found = match supervisor.owner_account {
      Some(owner) => supervisor_choices::persona_picture(call.ground(), &owner.to_string(), &item).await?,
      None => None,
    };
    let (kind, bytes) = found.ok_or_else(|| {
      Refused::new(StatusCode::NOT_FOUND, "The supervisor's owner holds no picture of this persona.")
        .with_code("not-found")
    })?;

    picture_answer(&kind, bytes)
  }
}

crate::moved!(SupervisorPersonaPicture {
  id: "getSupervisorPersonaPicture",
  summary: "The picture of a persona the supervisor's owner holds, as its bytes under its type.",
  params: [SUPERVISOR_NAME_IN_PATH, PERSONA_ITEM_IN_QUERY],
  answers: [200],
  codes: ["bad-request", "not-found", "app-refused", "access-unchecked"],
});

// A persona picture's bytes under its type, one of those a picture is served as. An SVG opened by its own address
// runs nothing under these headers.
fn picture_answer(kind: &str, bytes: Vec<u8>) -> Result<Response, Refused> {
  let kind = ["image/png", "image/jpeg", "image/svg+xml"]
    .into_iter()
    .find(|one| *one == kind)
    .ok_or_else(|| Refused::failed(format!("{kind:?} is no picture's type")))?;
  let headers = [
    (header::CONTENT_TYPE, kind),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (
      header::CONTENT_SECURITY_POLICY,
      "default-src 'none'; style-src 'unsafe-inline'; sandbox",
    ),
    (header::CACHE_CONTROL, "private, max-age=31536000, immutable"),
  ];

  Ok((headers, bytes).into_response())
}

/// `PUT /supervisors/{supervisorName}/choices`: a persona or a voice chosen for it, or its own again.
pub struct SupervisorChoicesChoose;

impl Route for SupervisorChoicesChoose {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/supervisors/{supervisorName}/choices";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let acting = Acting::of(&call).await?;
    let supervisor = reached(call.ground(), &name, acting).await?;
    let asked = |field: &'static str| match body.get(field) {
      None => Ok(None),
      Some(Value::Null) => Ok(Some(None)),
      Some(Value::String(item)) => Ok(Some(Some(item.as_str()))),
      Some(_) => Err(bad(field, "A choice is an item's name, or null for its own.")),
    };

    supervisor_choices::change(call.ground(), &supervisor, asked("persona")?, asked("voice")?).await?;
    queue_told(&call);

    let choices = supervisor_choices::choices(call.ground(), &supervisor).await?;

    Ok(answer(StatusCode::OK, json!(choices)))
  }
}

crate::moved!(SupervisorChoicesChoose {
  id: "setSupervisorChoices",
  summary: "Choose a supervisor's persona or voice, or return it to its own.",
  params: [SUPERVISOR_NAME_IN_PATH],
  body: SupervisorChoicesChange,
  answers: [200: SupervisorChoices],
  codes: ["bad-request", "not-found", "voice-not-ready", "no-speech", "upstream-failed"],
});

/// `GET /supervisors/{supervisorName}/reset-point`: a supervisor's reset point alone, read from the store the
/// reset writes it to.
pub struct SupervisorResetPoint;

impl Route for SupervisorResetPoint {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}/reset-point";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();

    if supervisors::named(call.store(), &name).await?.is_none() {
      return Err(not_found(&name));
    }

    let point = crate::supervisor_run::overtaken::point(call.store(), &name).await;

    Ok(answer(StatusCode::OK, json!({ "supervisor": name, "resetPoint": point })))
  }
}

crate::moved!(SupervisorResetPoint {
  id: "getSupervisorResetPoint",
  summary: "A supervisor's reset point alone.",
  params: [SUPERVISOR_NAME_IN_PATH],
  answers: [200: SupervisorResetPoint],
  codes: ["not-found"],
});

/// `GET /supervisors/{supervisorName}/live-review`: whether a supervisor's ended live talks are reviewed.
pub struct SupervisorLiveReview;

impl Route for SupervisorLiveReview {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}/live-review";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let supervisor = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;
    let review = live_review::applies(call.ground(), supervisor.owner_account).await?;

    Ok(answer(StatusCode::OK, json!({ "supervisor": name, "liveReview": review })))
  }
}

crate::moved!(SupervisorLiveReview {
  id: "getSupervisorLiveReview",
  summary: "Whether a supervisor's ended live talks are reviewed.",
  params: [SUPERVISOR_NAME_IN_PATH],
  answers: [200: SupervisorLiveReview],
  codes: ["not-found", "access-unchecked"],
});

/// `GET /supervisors/{supervisorName}/road`: the supervisor's one road and whether a send would go out on it now,
/// judged as a send's start judges it, with the sentence a send would fail with and why where it cannot
/// (docs/provider-order.md, 「Whether a road can answer」).
pub struct SupervisorRoad;

impl Route for SupervisorRoad {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}/road";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let supervisor = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;
    let order = supervisor.order();
    let mut ask = Ask::of(Row::Supervisor(&name), CHAT_LINE, &order)
      .carrying(crate::control::claude_accounts::Carrying::of_owner(supervisor.owner_account, None));
    // A person's supervisor is judged on the logins its supply would carry, and where none is left, by the one
    // sentence its send would end with (docs/api.md, 「supervisors」).
    let running = supervisor.road();
    // What closed its supply, which is why a send would end closed whatever the road is then judged on.
    let mut shut = None;
    let refused = match &running {
      None => None,
      Some(first) => {
        let asked = crate::supply::Asked {
          kind: crate::supply::Kind::Send,
          id: now_ms(),
          agent: &name,
          account: crate::supply::payer_of_supervisor(&supervisor),
          provider: &first.provider,
          model: &first.model,
          credential: first.account.as_deref(),
          job: None,
          supervisor: Some(&name),
          room: None,
        };

        let judged = crate::supply::judged_supply(call.ground(), &asked)
          .await
          .map_err(|why| Refused::failed(why.detail))?;

        shut = judged.shut;

        match judged.carrying {
          // A run no person pays for, as a supervisor serving the platform runs, still walks its owner's logins.
          Ok(crate::control::claude_accounts::Carrying::Nobody) => {
            ask.user = crate::control::claude_accounts::Carrying::of_owner(supervisor.owner_account, None);
            None
          }
          Ok(carrying) => {
            ask.user = carrying;
            None
          }
          Err(closed) => Some(closed),
        }
      }
    };
    let resolution = road::resolve(call.ground(), &ask).await.map_err(Refused::failed)?;
    // A send ends closed where its supply is shut, whatever road the walk would then find.
    let answers = shut.is_none() && resolution.road().is_some();
    let closing =
      (!answers).then(|| shut.as_ref().map_or_else(|| resolution.closing(), Closing::of_supply));
    let reason = (!answers).then(|| match (refused, shut) {
      (None, Some(shut)) if resolution.road().is_some() => shut.sentence,
      (refused, _) => refused.map_or_else(|| resolution.sentence(), |closed| closed.sentence),
    });
    // The road its next send goes out on: the first of its walk that can answer, else the one it runs on now.
    let going = resolution.going().map(|(_, entry)| entry.clone()).or_else(|| running.clone());
    let road = going.as_ref();

    Ok(answer(
      StatusCode::OK,
      json!({
        "supervisor": name,
        "provider": road.map(|road| &road.provider),
        "account": road.and_then(|road| road.account.as_ref()),
        "model": road.map(|road| &road.model),
        "effort": road.and_then(|road| road.effort.as_ref()),
        "thinking": road.and_then(|road| road.thinking.as_ref()),
        "thinkingBudget": road.and_then(|road| road.thinking_budget),
        "roads": supervisor.ranked(),
        "answers": answers,
        "reason": reason,
        "closed": closing,
      }),
    ))
  }
}

crate::moved!(SupervisorRoad {
  id: "getSupervisorRoad",
  summary: "A supervisor's roads, the one its next send goes out on, and whether it can take a send now.",
  params: [SUPERVISOR_NAME_IN_PATH],
  answers: [200: SupervisorRoad],
  codes: ["not-found"],
});

/// `GET /supervisors/{supervisorName}/rooms`: every room the supervisor's sends went into, as the run ledger
/// records them, each with its latest run there, the latest first.
pub struct SupervisorRooms;

impl Route for SupervisorRooms {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}/rooms";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();

    if supervisors::named(call.store(), &name).await?.is_none() {
      return Err(not_found(&name));
    }

    let rows = store::all(
      call.store(),
      &format!(
        r#"SELECT "r"."chat_id", "counted"."runs", "r"."id", "r"."work_unit", "r"."started_at", "r"."finished_at"
           FROM (SELECT "chat_id", COUNT(*) AS "runs", MAX("id") AS "last" FROM "runs"
                 WHERE "agent" = $1 AND {} AND "chat_id" IS NOT NULL GROUP BY "chat_id") AS "counted"
           JOIN "runs" AS "r" ON "r"."id" = "counted"."last"
           ORDER BY "r"."started_at" DESC, "r"."id" DESC"#,
        crate::run_log::NOT_A_CHECKOUT
      ),
      vec![name.into()],
    )
    .await?;
    let mut items = vec![];

    for row in &rows {
      items.push(json!({
        "roomId": row.try_get::<i64>("", "chat_id")?,
        "runs": row.try_get::<i64>("", "runs")?,
        "lastRunId": row.try_get::<i64>("", "id")?,
        "lastRunUnit": row.try_get::<String>("", "work_unit")?,
        "lastStartedAt": row.try_get::<i64>("", "started_at")?,
        "lastFinishedAt": row.try_get::<Option<i64>>("", "finished_at")?,
      }));
    }

    Ok(answer(StatusCode::OK, json!({ "items": items, "more": false })))
  }
}

crate::moved!(SupervisorRooms {
  id: "listSupervisorRooms",
  summary: "The rooms a supervisor's sends went into, each with its last run there, the latest first.",
  params: [SUPERVISOR_NAME_IN_PATH],
  answers: [200: SupervisorRoomList],
  codes: ["not-found"],
});

// The fields a supervisor's body may no longer name: a supervisor holds no order and nothing is forced over its
// road (docs/api.md, 「supervisors」).
const RETIRED: [&str; 3] = ["order", "quotaShare", "active"];

fn retired(body: &Value) -> Result<(), Refused> {
  match RETIRED.iter().find(|field| body.get(**field).is_some()) {
    Some(field) => Err(bad(field, "A supervisor stands on one road: name its provider and model.")),
    None => Ok(()),
  }
}

// The road a body names over the one `held`, judged against the chat line: its provider and model, each kept
// where the body names it not, and its effort, thinking, answer ceiling and advisor, kept only while the provider
// and model stay; none where the body names no field of a road. An advisor refused is refused under its own field.
pub(super) async fn road_of(
  ground: &Ground,
  body: &Value,
  held: Option<&Entry>,
) -> Result<Option<Entry>, Refused> {
  const FIELDS: [&str; 8] = [
    "provider",
    "account",
    "model",
    "effort",
    "thinking",
    "thinkingBudget",
    "answerTokens",
    "advisor",
  ];

  if !FIELDS.iter().any(|field| body.get(*field).is_some()) {
    return Ok(None);
  }

  let text = |field: &str| body.get(field).and_then(Value::as_str).map(str::trim).map(str::to_owned);
  let provider = text("provider").or_else(|| held.map(|road| road.provider.clone())).unwrap_or_default();
  let model = text("model").or_else(|| held.map(|road| road.model.clone())).unwrap_or_default();

  if provider.is_empty() || model.is_empty() {
    return Err(bad("provider", "A supervisor's road names its provider and its model."));
  }

  let kept = held.filter(|road| road.provider == provider && road.model == model);
  let named = |field: &str| body.get(field).cloned();
  let same_provider = held.filter(|road| road.provider == provider);
  let entry = json!([{
    "provider": provider,
    "account": named("account").unwrap_or_else(|| json!(same_provider.and_then(|road| road.account.clone()))),
    "model": model,
    "effort": named("effort").unwrap_or_else(|| json!(kept.and_then(|road| road.effort.clone()))),
    "thinking": named("thinking").unwrap_or_else(|| json!(kept.and_then(|road| road.thinking.clone()))),
    "thinkingBudget": named("thinkingBudget").unwrap_or_else(|| json!(kept.and_then(|road| road.thinking_budget))),
    "answerTokens": named("answerTokens").unwrap_or_else(|| json!(kept.and_then(|road| road.answer_tokens))),
    "advisor": advisor_of(body, kept),
  }]);
  let judged = order::judge(Judging::of(ground), &ground.machine(), &entry, order::Empty::Refused)
    .await
    .map_err(|refusal| {
      let field = match refusal.field.as_str() {
        order::ADVISOR => order::ADVISOR,
        order::THINKING_BUDGET => order::THINKING_BUDGET,
        _ => "provider",
      };

      bad(field, refusal.error)
    })?;

  Ok(judged.entries.into_iter().next())
}

/// The road a save names for a supervisor's separate live talk session, judged as a supervisor's road is, its
/// account against the supervisor's owner.
pub(super) async fn live_road_judged(
  ground: &Ground,
  named: &Value,
  owner: Option<i64>,
) -> Result<(), Refused> {
  let judged = async {
    if let Some(road) = road_of(ground, named, None).await? {
      super::role_agents::account_judged(ground, &road, owner, None).await?;
    }

    Ok(())
  };

  judged.await.map_err(|refused: Refused| refused.with_field("liveRoad"))
}

/// The effort and advisor a supervisor's settings name for its live talk's session, judged as they stand after
/// a save against the model that session takes.
pub(super) async fn live_talk_judged(
  ground: &Ground,
  supervisor: &Supervisor,
  settings: &Settings,
) -> Result<(), Refused> {
  let Some(road) = live_road::configured(supervisor, settings) else { return Ok(()) };
  let Some(provider) = harness_providers::provider(&road.provider) else { return Ok(()) };
  let machine = ground.machine();

  if let Some(effort) = &settings.live_effort
    && !harness::levels(Judging::of(ground), &machine, provider, &road.model)
      .await
      .contains(effort)
  {
    let words = &CONTROL_WORDS.supervisors.live_effort_not_taken;
    let named = [("model", road.model.as_str()), ("provider", road.provider.as_str()), ("effort", effort)];

    return Err(bad("liveEffort", fill_marks(words, &named)));
  }

  if let Some(advisor) = &settings.live_advisor
    && let Some(why) =
      harness::advisor_refusal(Judging::of(ground), &machine, provider, &road.model, advisor).await
  {
    return Err(bad("liveAdvisor", why));
  }

  Ok(())
}

// The road the researches a supervisor asks go out on as a body names it (docs/supervisors.md, 「The road its
// researches take」): the research agents' own for null, the supervisor's own roads, or one road chosen for them,
// judged as a supervisor's road is, its account against the supervisor's owner; the held one where it names none.
async fn research_road_of(
  ground: &Ground,
  body: &Value,
  held: &Supervisor,
) -> Result<ResearchRoad, Refused> {
  const SHAPE: &str = "A research road is null, {\"kind\": \"agent\"}, {\"kind\": \"supervisor\"}, or \
                       {\"kind\": \"chosen\"} with its provider and model.";
  let Some(named) = body.get("researchRoad") else {
    return Ok(held.research_road.clone());
  };
  match named.get("kind").and_then(Value::as_str) {
    _ if named.is_null() => Ok(ResearchRoad::Agent),
    Some("agent") => Ok(ResearchRoad::Agent),
    Some("supervisor") => Ok(ResearchRoad::Supervisor),
    Some("chosen") => {
      let road = road_of(ground, named, None)
        .await
        .map_err(|refused| refused.with_field("researchRoad"))?
        .ok_or_else(|| bad("researchRoad", SHAPE))?;
      super::role_agents::account_judged(ground, &road, held.owner_account, None)
        .await
        .map_err(|refused| refused.with_field("researchRoad"))?;
      Ok(ResearchRoad::Chosen(road))
    }
    _ => Err(bad("researchRoad", SHAPE)),
  }
}

// The advisor a body names over the one a kept road holds: a word trimmed, none for null or nothing.
fn advisor_of(body: &Value, kept: Option<&Entry>) -> Value {
  match body.get("advisor") {
    None => json!(kept.and_then(|road| road.advisor.clone())),
    Some(named) => json!(named.as_str().map(str::trim).filter(|advisor| !advisor.is_empty())),
  }
}

// A compaction threshold a body names: a fraction above 0 and at most 1.
fn fold_ratio_of(body: &Value) -> Result<Option<f64>, Refused> {
  match body.get("foldRatio") {
    None => Ok(None),
    Some(ratio) => ratio
      .as_f64()
      .filter(|ratio| *ratio > 0.0 && *ratio <= 1.0)
      .map(Some)
      .ok_or_else(|| bad("foldRatio", "A compaction threshold is a fraction above 0 and at most 1.")),
  }
}

// A repository a body names, which the store must hold; null clears it.
async fn repository_of(db: &DatabaseConnection, body: &Value) -> Result<Option<Option<String>>, Refused> {
  match body.get("repository") {
    None => Ok(None),
    Some(Value::Null) => Ok(Some(None)),
    Some(Value::String(name)) => match crate::repositories::named(db, name).await? {
      Some(held) => Ok(Some(Some(held.name))),
      None => Err(bad("repository", "A supervisor's repository is one the store holds.")),
    },
    Some(_) => Err(bad("repository", "A supervisor's repository is one the store holds.")),
  }
}

// The call names a body names, as the row keeps them: none where it names none, and the line or none for an
// empty list or null where it names them; refused whole where a name is out of the policy's bounds
// (docs/supervisors.md, 「Its call names」).
fn call_names_of(body: &Value) -> Result<Option<Option<String>>, Refused> {
  let refused = || {
    let words = &CONTROL_WORDS.supervisor_roster.call_names;
    let most = SUPERVISORS.call_names_most.to_string();
    let longest = SUPERVISORS.call_name_longest.to_string();

    bad("aliases", fill_marks(words, &[("most", &most), ("longest", &longest)]))
  };
  let names = match body.get("aliases") {
    None => return Ok(None),
    Some(Value::Null) => vec![],
    Some(Value::Array(names)) if names.len() <= SUPERVISORS.call_names_most => names
      .iter()
      .map(|name| {
        let name = name.as_str().map(str::trim).ok_or_else(refused)?;
        let length = name.chars().count();

        if (1..=SUPERVISORS.call_name_longest).contains(&length) && !name.contains(',') {
          Ok(name.to_owned())
        } else {
          Err(refused())
        }
      })
      .collect::<Result<Vec<_>, _>>()?,
    Some(_) => return Err(refused()),
  };

  Ok(Some(supervisors::call_names_line(&names)))
}

/// The icon a body names: one icon name of the console's set, none for null or blank.
pub(super) fn icon_of(named: &Value) -> Result<Option<String>, Refused> {
  match named {
    Value::Null => Ok(None),
    Value::String(icon) if icon.trim().is_empty() => Ok(None),
    Value::String(icon)
      if icon.trim().chars().count() <= ICON_MOST && !icon.contains(char::is_whitespace) =>
    {
      Ok(Some(icon.trim().to_owned()))
    }
    _ => Err(bad("icon", format!("An icon is one icon name of at most {ICON_MOST} characters."))),
  }
}

/// A supervisor added on its one road, as one added on the console is.
pub(super) struct Added<'a> {
  pub(super) name: &'a str,
  pub(super) label: &'a str,
  pub(super) owner: Option<i64>,
  pub(super) icon: &'a str,
  pub(super) repository: Option<String>,
  pub(super) road: &'a Entry,
  /// Its compaction threshold, none for its road's provider's default.
  pub(super) fold_ratio: Option<f64>,
  /// The one room it is of, none for a supervisor of any.
  pub(super) bound_room: Option<i64>,
  pub(super) serves_platform: bool,
}

pub(super) async fn insert<C: ConnectionTrait>(db: &C, added: Added<'_>) -> Result<(), Refused> {
  let Added { name, road, .. } = added;
  let conversation = Conversation::console_added();
  let warming: BTreeMap<&str, bool> = BTreeMap::from([(road.provider.as_str(), true)]);
  let fold_ratio = added.fold_ratio.unwrap_or_else(|| default_fold_ratio(road));

  run(
    db,
    r#"INSERT INTO "supervisors" ("name", "label", "owner_account", "icon", "brain_folder", "session_scope",
         "prompt_shape", "repository", "provider", "model", "effort", "thinking", "answer_tokens", "warming",
         "fold_ratio", "created_at", "updated_at", "advisor", "thinking_budget", "bound_room_id", "serves_platform")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $16, $17, $18, $19, $20)"#,
    vec![
      name.into(),
      added.label.into(),
      added.owner.into(),
      added.icon.into(),
      format!("agents/{name}").into(),
      conversation.scope.word().into(),
      conversation.shape.word().into(),
      added.repository.into(),
      road.provider.clone().into(),
      road.model.clone().into(),
      road.effort.clone().into(),
      road.thinking.clone().into(),
      road.answer_tokens.into(),
      serde_json::to_string(&warming).map_err(Refused::failed)?.into(),
      fold_ratio.into(),
      now_ms().into(),
      road.advisor.clone().into(),
      road.thinking_budget.into(),
      added.bound_room.into(),
      i64::from(added.serves_platform).into(),
    ],
  )
  .await?;

  Ok(())
}

// The compaction threshold a supervisor added on a road is given where it names none: its provider's declared
// default, the policy's general share where it declares none (docs/supervisors.md, 「What a provider declares for a conversation」).
fn default_fold_ratio(road: &Entry) -> f64 {
  harness_providers::provider(&road.provider)
    .and_then(|provider| provider.declared().fold_ratio)
    .unwrap_or_else(order::general_fold_ratio)
}

/// `POST /supervisors`: a supervisor registered as one added on the console is, on its one road, and given its
/// brain.
pub struct SupervisorCreate;

impl Route for SupervisorCreate {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/supervisors";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let roster = &CONTROL_WORDS.supervisor_roster;
    let text =
      |field: &str| body.get(field).and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned();
    let name = text("name");
    let label = text("label");

    if !NAME.is_match(&name) {
      return Err(bad("name", roster.name.as_str()));
    }

    if supervisors::named(call.store(), &name).await?.is_some() {
      let taken = fill_marks(&roster.name_taken, &[("name", &name)]);

      return Err(Refused::new(StatusCode::CONFLICT, taken).with_code("name-taken"));
    }

    if label.is_empty() {
      return Err(bad("label", roster.label.as_str()));
    }

    let named = match body.get("ownerAccount") {
      None | Some(Value::Null) => None,
      Some(owner) => {
        Some(owner.as_i64().ok_or_else(|| bad("ownerAccount", CONTROL_WORDS.agents.owner.as_str()))?)
      }
    };
    // A supervisor is a person's: an organisation unit holds none and declares agents for its people instead
    // (docs/agent-ownership.md, 「What the supervisor's row carries」).
    if body.get("ownerUnit").is_some_and(|unit| !unit.is_null()) {
      return Err(
        Refused::new(
          StatusCode::UNPROCESSABLE_ENTITY,
          format!(
            "The supervisor {name} names a unit, which holds no supervisor: a unit declares agents instead"
          ),
        )
        .with_code("unit-holds-no-seat")
        .with_field("ownerUnit"),
      );
    }

    // A supervisor is filed under an account the caller reaches, else under the caller's own; the deployment's own
    // call, which is no person's, names it (docs/api.md, 「supervisors」).
    let acting = Acting::of(&call).await?;
    // The deployment's own name makes the supervisor that serves the platform (docs/supervisors.md, 「Serving the platform」).
    let platform = name == DEPLOYMENT.agent_key;

    if platform && !acting.with_platform(call.ground()).await? {
      return Err(
        Refused::new(
          StatusCode::FORBIDDEN,
          format!("Only a platform administrator registers the supervisor {name}."),
        )
        .with_code("forbidden"),
      );
    }

    let owner = acting
      .files_under(call.ground(), named, &format!("the supervisor {name}"))
      .await?
      .or(acting.person())
      .ok_or_else(|| owner_required(&name))
      .map(Some)?;

    retired(&body)?;

    let road = road_of(call.ground(), &body, None)
      .await?
      .ok_or_else(|| bad("provider", "A supervisor's road names its provider and its model."))?;
    let repository = repository_of(call.store(), &body).await?.flatten();
    let fold_ratio = fold_ratio_of(&body)?;
    let persona_item = persona_item_of(&body)?;

    let written = call.store().begin().await?;

    insert(
      &written,
      Added {
        name: &name,
        label: &label,
        owner,
        icon: &SUPERVISORS.added_icon,
        repository,
        road: &road,
        fold_ratio,
        bound_room: None,
        serves_platform: platform,
      },
    )
    .await?;

    if let Some(persona) = body.get("persona").filter(|persona| !persona.is_null()) {
      let settings = json!({ "agent": name, "persona": persona });
      let lines = plugged::current(call.ground()).await;

      if let Err(fault) = written_in(&written, &lines, &settings, &asked_by(&body)).await {
        return fault.answer();
      }
    }

    // Chosen on the registration's own write, so an item the owner holds none of leaves nothing registered.
    if let (Some(item), Some(owner)) = (persona_item, owner) {
      supervisor_choices::choose_persona(&written, &name, owner, item)
        .await
        .map_err(|refused| match refused.status {
          StatusCode::NOT_FOUND => bad("personaItem", &refused.error),
          _ => refused,
        })?;
    }

    written.commit().await?;
    queue_told(&call);

    let supervisor = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;
    let brain = born(call.ground().peers.brain.as_ref(), &supervisor, &label).await;

    // An account's first agent brain holds none of its copies' memory packs, the brain refusing a holder whose
    // reach takes in no brain yet, so its copies are kept again to stand them there (docs/person-nodes.md,
    // 「Installed items」); a brain made beside others of the account is given them by the brain itself.
    if let Some(account) = crate::pocket_catalogue::kept_on_birth(brain, owner) {
      crate::pocket_catalogue::spawn_keep(&call.shared_ground(), vec![account]);
    }

    if platform && brain == BrainBirth::Made {
      teach(call.shared_ground(), name.clone());
    }

    eprintln!("agency: the supervisor {name} was registered");

    Ok(answer(
      StatusCode::CREATED,
      json!({ "supervisor": view(call.ground(), &supervisor).await?, "brain": brain }),
    ))
  }
}

crate::moved!(SupervisorCreate {
  id: "createSupervisor",
  summary: "Register a supervisor; it is given its brain.",
  body: SupervisorAsk,
  answers: [201: SupervisorRegistered],
  codes: ["bad-request", "forbidden", "name-taken", "unit-holds-no-seat"],
});

/// The registered supervisor's own brain asked of the brain, under its name, with its label, filed under its
/// owner. The supervisor stands whatever the brain answers, so what it could not do is logged.
async fn born(brain: &dyn Brain, supervisor: &Supervisor, label: &str) -> BrainBirth {
  let (name, owner) = (supervisor.name.as_str(), supervisor.owner_account);
  match brain.make(name, label, owner).await {
    Ok(Made::Made) => BrainBirth::Made,
    Ok(Made::Kept) => BrainBirth::Kept,
    Ok(Made::Undeployed) => BrainBirth::None,
    Err(fault) => {
      eprintln!("agency: the supervisor {name} was registered without its brain: {fault}");

      BrainBirth::Failed
    }
  }
}

// The installed persona a registration names, none for a body without one.
fn persona_item_of(body: &Value) -> Result<Option<&str>, Refused> {
  match body.get("personaItem") {
    None | Some(Value::Null) => Ok(None),
    Some(named) => match named.as_str().map(str::trim).filter(|item| !item.is_empty()) {
      Some(item) => Ok(Some(item)),
      None => Err(bad("personaItem", "A persona item is the name an installed persona is chosen by.")),
    },
  }
}

// The shipped starting lessons written behind the answer, so a registration does not wait on each of them
// (docs/supervisors.md, 「A fresh brain's starting lessons」).
fn teach(ground: Arc<Ground>, name: String) {
  tokio::spawn(async move {
    if let Err(fault) = ground.peers.brain.first_lessons(&name).await {
      eprintln!("agency: the supervisor {name} was registered without its starting lessons: {fault}");
    }
  });
}

/// `PATCH /supervisors/{supervisorName}`: the fields the body names changed, each judged as the registration
/// judges it.
pub struct SupervisorChange;

// What a change of a supervisor asks on the platform's own word alone.
struct PlatformWords {
  unseed: bool,
  serves_platform: Option<bool>,
}

impl PlatformWords {
  async fn write(&self, db: &sea_orm::DatabaseConnection, name: &str) -> Result<(), Refused> {
    if self.unseed {
      run(db, r#"UPDATE "supervisors" SET "builtin" = 0 WHERE "name" = $1"#, vec![name.into()]).await?;
    }

    if let Some(serves) = self.serves_platform {
      run(
        db,
        r#"UPDATE "supervisors" SET "serves_platform" = $2 WHERE "name" = $1"#,
        vec![name.into(), i64::from(serves).into()],
      )
      .await?;
    }

    Ok(())
  }
}

async fn platform_words(call: &mut Call, body: &Value) -> Result<PlatformWords, Refused> {
    // The seeded mark comes off on the platform's own word alone, the administrator's or the deployment's, so a
    // supervisor it no longer seeds can be ended (docs/api.md, 「supervisors」); nothing puts it back on.
    let unseed = match body.get("seeded") {
      None => false,
      Some(Value::Bool(false)) => true,
      Some(_) => return Err(bad("seeded", "Only false takes the seeded mark off; nothing puts it on.")),
    };

    if unseed && !crate::access::Acting::of(&call).await?.with_platform(call.ground()).await? {
      return Err(
        Refused::new(
          StatusCode::FORBIDDEN,
          "Only a platform administrator takes a supervisor's seeded mark off.",
        )
        .with_code("forbidden"),
      );
    }

    // Whether a supervisor serves the platform is the platform's own word alone, a platform administrator's or the
    // deployment's (docs/supervisors.md, 「Serving the platform」).
    let serves_platform = match body.get("servesPlatform") {
      None => None,
      Some(Value::Bool(serves)) => Some(*serves),
      Some(_) => return Err(bad("servesPlatform", "servesPlatform is true or false.")),
    };

    if serves_platform.is_some()
      && !crate::access::Acting::of(&call).await?.with_platform(call.ground()).await?
    {
      return Err(
        Refused::new(
          StatusCode::FORBIDDEN,
          "Only a platform administrator marks whether a supervisor serves the platform.",
        )
        .with_code("forbidden"),
      );
    }


  Ok(PlatformWords {
    unseed,
    serves_platform,
  })
}

// The road the change leaves the supervisor on, judged, and whether it moved.
async fn moved_road(
  ground: &Ground,
  body: &Value,
  held: &Supervisor,
) -> Result<(Option<Entry>, bool), Refused> {
    let road = road_of(ground, &body, held.road.as_ref()).await?.or(held.road.clone());

    if let Some(road) = &road {
      super::role_agents::account_judged(ground, road, held.owner_account, None).await?;
    }
    // Where the body moves the road it runs on — another provider, model, effort, thinking or answer ceiling — the
    // supervisor's sessions go, as the settings route's moved thinking does (docs/supervisors.md, 「Where a
    // supervisor's send runs」). An advisor alone moves no session: the program takes it as it is started again on
    // its own session (docs/provider-order.md, 「The advisor」).
    let written = Supervisor {
      road: road.clone(),
      ..held.clone()
    };
    let moved = match (held.road(), written.road()) {
      (Some(held), Some(road)) => road.moved_from(&held),
      (held, road) => held != road,
    };

  Ok((road, moved))
}

// A supervisor's own words as the change leaves them.
struct Written {
  fold_ratio: f64,
  repository: Option<String>,
  label: Option<String>,
  aliases: Option<String>,
  name_tag: Option<String>,
  icon: Option<String>,
  warming: BTreeMap<String, bool>,
  voice: Option<String>,
  card_rank: Option<u32>,
}

async fn written_of(
  db: &sea_orm::DatabaseConnection,
  body: &Value,
  held: &Supervisor,
) -> Result<Written, Refused> {
    let fold_ratio = fold_ratio_of(body)?.unwrap_or(held.fold_ratio);
    let repository = repository_of(db, body).await?.unwrap_or(held.repository.clone());
    let label = match body.get("label") {
      None => held.label.clone(),
      Some(Value::String(label)) if !label.trim().is_empty() => Some(label.trim().to_owned()),
      Some(_) => return Err(bad("label", CONTROL_WORDS.supervisor_roster.label.as_str())),
    };
    let aliases = call_names_of(body)?.unwrap_or(held.aliases.clone());
    // The name tag: a short line of its own, an emoji in it as written; null or blank takes it back to the default.
    let name_tag = match body.get("nameTag") {
      None => held.name_tag.clone(),
      Some(Value::Null) => None,
      Some(Value::String(tag)) if tag.trim().is_empty() => None,
      Some(Value::String(tag))
        if tag.trim().chars().count() <= NAME_TAG_MOST && !tag.contains(['\n', '\r']) =>
      {
        Some(tag.trim().to_owned())
      }
      Some(_) => {
        return Err(bad(
          "nameTag",
          format!("A name tag is one line of at most {NAME_TAG_MOST} characters."),
        ));
      }
    };
    // Its own icon, an icon name of the console's set; null or blank takes it back to the role's.
    let icon = match body.get("icon") {
      None => held.icon.clone(),
      Some(named) => icon_of(named)?,
    };
    let warming = match body.get("warming") {
      None => held.warming.clone(),
      Some(Value::Object(switches)) => {
        let mut warming = held.warming.clone();

        for (provider, on) in switches {
          let on = on.as_bool().ok_or_else(|| bad("warming", "A provider's warming is on or off."))?;

          warming.insert(provider.clone(), on);
        }

        warming
      }
      Some(_) => return Err(bad("warming", "Warming is an object from a provider to on or off.")),
    };
    let voice = match body.get("voice") {
      None => held.voice.clone(),
      Some(Value::Null) => None,
      Some(Value::String(voice)) => Some(voice.clone()),
      Some(_) => return Err(bad("voice", "A voice is a name, or null for none.")),
    };

    let card_rank = match body.get("cardRank") {
      None => held.card_rank,
      Some(Value::Null) => None,
      Some(rank) => Some(rank.as_u64().and_then(|rank| u32::try_from(rank).ok()).ok_or_else(|| {
        bad("cardRank", "A card rank is a whole number of zero or more, or null for none.")
      })?),
    };


  Ok(Written {
    fold_ratio,
    repository,
    label,
    aliases,
    name_tag,
    icon,
    warming,
    voice,
    card_rank,
  })
}

async fn write_switches(db: &sea_orm::DatabaseConnection, name: &str, body: &Value) -> Result<(), Refused> {
    if let Some(Value::Object(gates)) = body.get("gates") {
      for (gate, on) in gates {
        let on = on.as_bool().ok_or_else(|| bad("gates", CONTROL_WORDS.agents.gate_switch.as_str()))?;

        set_setting(db, &format!("agent_gate:{name}:{gate}"), if on { "on" } else { "off" })
          .await?;
      }
    }

    if let Some(sampling) = body.get("sampling") {
      let (key, next) = agent_sampling::asked(db, name, sampling).await?;

      settings::set(db, &key, &Value::Object(next).to_string()).await?;
    }

  Ok(())
}

async fn write_supervisor(
  db: &sea_orm::DatabaseConnection,
  name: &str,
  written: Written,
  road: Option<&Entry>,
  research_road: ResearchRoad,
) -> Result<(), Refused> {
  let Written {
    fold_ratio,
    repository,
    label,
    aliases,
    name_tag,
    icon,
    warming,
    voice,
    card_rank,
  } = written;

    run(
      db,
      r#"UPDATE "supervisors" SET "label" = $2, "provider" = $3, "model" = $4, "effort" = $5, "thinking" = $6,
           "answer_tokens" = $7, "warming" = $8, "fold_ratio" = $9, "repository" = $10, "voice" = $11,
           "updated_at" = $12, "card_rank" = $13, "aliases" = $14, "advisor" = $15, "name_tag" = $16, "icon" = $17,
           "account" = $18, "research_road" = $19, "thinking_budget" = $20
         WHERE "name" = $1"#,
      vec![
        name.into(),
        label.into(),
        road.as_ref().map(|road| road.provider.clone()).into(),
        road.as_ref().map(|road| road.model.clone()).into(),
        road.as_ref().and_then(|road| road.effort.clone()).into(),
        road.as_ref().and_then(|road| road.thinking.clone()).into(),
        road.as_ref().and_then(|road| road.answer_tokens).into(),
        serde_json::to_string(&warming).map_err(Refused::failed)?.into(),
        fold_ratio.into(),
        repository.into(),
        voice.into(),
        now_ms().into(),
        card_rank.and_then(|rank| i32::try_from(rank).ok()).into(),
        aliases.into(),
        road.as_ref().and_then(|road| road.advisor.clone()).into(),
        name_tag.into(),
        icon.into(),
        road.as_ref().and_then(|road| road.account.clone()).into(),
        match research_road {
          ResearchRoad::Agent => None,
          kept => Some(serde_json::to_string(&kept).map_err(Refused::failed)?),
        }
        .into(),
        road.as_ref().and_then(|road| road.thinking_budget).into(),
      ],
    )
    .await?;

  Ok(())
}

impl Route for SupervisorChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/supervisors/{supervisorName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let held = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;

    retired(&body)?;

    let words = platform_words(&mut call, &body).await?;

    if words.serves_platform == Some(true) {
      refuse_bound(&held)?;
    }

    let (road, moved) = moved_road(call.ground(), &body, &held).await?;
    let research_road = research_road_of(call.ground(), &body, &held).await?;
    let written = written_of(call.store(), &body, &held).await?;

    write_switches(call.store(), &name, &body).await?;
    write_supervisor(call.store(), &name, written, road.as_ref(), research_road).await?;
    words.write(call.store(), &name).await?;

    // A road moved under a standing program reaches the supervisor's next send: what its sessions held is
    // handed over and let go, and the program ends with them, so the next send stands the model the row
    // names now; a supervisor carrying a send keeps its session and its end makes the replacement
    // (docs/api.md, 「supervisors」; docs/supervisors.md, 「Where a supervisor's send runs」).
    if moved && let Some(sessions) = call.sessions() {
      // Made behind the answer: a handoff takes as long as a session's note does, and the save waits on none.
      let name = name.clone();

      tokio::spawn(async move { sessions.road_moved(&name).await });
    }

    let supervisor = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;

    Ok(answer(StatusCode::OK, view(call.ground(), &supervisor).await?))
  }
}

crate::moved!(SupervisorChange {
  id: "changeSupervisor",
  summary: "Change a supervisor's road, warming, threshold, gates, sampling or voice.",
  params: [SUPERVISOR_NAME_IN_PATH],
  body: SupervisorChange,
  answers: [200: Supervisor],
  codes: ["bad-request", "not-found", "room-bound"],
});

// A road a body names for a supervisor's list, judged as its first road is, its account against its owner.
async fn supervisor_road(ground: &Ground, held: &Supervisor, body: &Value) -> Result<Entry, Refused> {
  let Some(road) = road_of(ground, body, None).await? else {
    return Err(bad("provider", "A supervisor's road names its provider and its model."));
  };

  super::role_agents::account_judged(ground, &road, held.owner_account, None).await?;

  Ok(road)
}

// The supervisor's roads written as this list: the first road's fields on the row, the rest after it, and the mark
// of the road in use, none where that is the first; its sessions handed over where the road it runs on moved, and
// the row answered as the routes answer it.
async fn supervisor_roads_written(
  ground: &Ground,
  sessions: Option<crate::herdr_backend::Shared>,
  held: &Supervisor,
  roads: Vec<Entry>,
  mark: Option<Road>,
) -> Result<Response, Refused> {
  let Some(first) = roads.first() else {
    return Err(bad("position", "A supervisor holds one road at least."));
  };
  let at = mark
    .as_ref()
    .and_then(|mark| roads.iter().position(|road| mark.names(road)))
    .unwrap_or(0);
  let kept = mark.filter(|_| at > 0).map(|mark| serde_json::to_string(&mark)).transpose();

  run(
    &ground.db,
    r#"UPDATE "supervisors" SET "provider" = $2, "account" = $3, "model" = $4, "effort" = $5, "thinking" = $6,
         "thinking_budget" = $11, "answer_tokens" = $7, "advisor" = $8, "fallbacks" = $9, "updated_at" = $10,
         "road_in_use" = $12
       WHERE "name" = $1"#,
    vec![
      held.name.clone().into(),
      first.provider.clone().into(),
      first.account.clone().into(),
      first.model.clone().into(),
      first.effort.clone().into(),
      first.thinking.clone().into(),
      first.answer_tokens.into(),
      first.advisor.clone().into(),
      serde_json::to_string(&roads[1..]).map_err(Refused::failed)?.into(),
      now_ms().into(),
      first.thinking_budget.into(),
      kept.map_err(Refused::failed)?.into(),
    ],
  )
  .await?;

  let moved = held.road().is_none_or(|was| roads[at].moved_from(&was));

  if moved && let Some(sessions) = sessions {
    let name = held.name.clone();

    tokio::spawn(async move { sessions.road_moved(&name).await });
  }

  let supervisor =
    supervisors::named(&ground.db, &held.name).await?.ok_or_else(|| not_found(&held.name))?;

  Ok(answer(StatusCode::OK, view(ground, &supervisor).await?))
}

// A position a path names, counted from 0, within a list of this length, or past its end where `end` allows it.
fn road_position(call: &Call, name: &str, length: usize) -> Result<usize, Refused> {
  call
    .param("position")
    .and_then(|position| position.parse::<usize>().ok())
    .filter(|position| *position < length)
    .ok_or_else(|| Refused::new(StatusCode::NOT_FOUND, format!("{name} holds no road at that position.")))
}

/// `POST /supervisors/{supervisorName}/roads`: one road added to a supervisor's list at a position, last where none
/// is named (docs/supervisors.md, 「What a supervisor row holds」).
pub struct SupervisorRoadAdd;

impl Route for SupervisorRoadAdd {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/supervisors/{supervisorName}/roads";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let held = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;
    let road = supervisor_road(call.ground(), &held, &body).await?;
    let mut roads = held.ranked();

    if order::held_twice(&roads, &road, None) {
      return Err(bad("provider", format!("{name} already holds that road.")));
    }

    let at = match body.get("position") {
      None | Some(Value::Null) => roads.len(),
      Some(position) => position
        .as_u64()
        .and_then(|position| usize::try_from(position).ok())
        .filter(|position| *position <= roads.len())
        .ok_or_else(|| {
          bad("position", "position: a whole number from 0 to the number of roads it holds.")
        })?,
    };

    roads.insert(at, road);
    supervisor_roads_written(call.ground(), call.sessions(), &held, roads, held.road_in_use.clone()).await
  }
}

crate::moved!(SupervisorRoadAdd {
  id: "addSupervisorRoad",
  summary: "Add one road to a supervisor's list, at a position.",
  params: [SUPERVISOR_NAME_IN_PATH],
  body: RoadAdd,
  answers: [200: Supervisor],
  codes: ["not-found", "bad-request"],
});

/// `PATCH /supervisors/{supervisorName}/roads/{position}`: one road of a supervisor's list changed.
pub struct SupervisorRoadChange;

impl Route for SupervisorRoadChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/supervisors/{supervisorName}/roads/{position}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let held = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;
    let mut roads = held.ranked();
    let at = road_position(&call, &name, roads.len())?;
    let merged = order::merged_with(&roads[at], &body);
    let road = supervisor_road(call.ground(), &held, &merged).await?;

    if order::held_twice(&roads, &road, Some(at)) {
      return Err(bad("provider", format!("{name} already holds that road.")));
    }

    let mark = if at == held.in_use() { Some(Road::of(&road)) } else { held.road_in_use.clone() };

    roads[at] = road;
    supervisor_roads_written(call.ground(), call.sessions(), &held, roads, mark).await
  }
}

crate::moved!(SupervisorRoadChange {
  id: "changeSupervisorRoad",
  summary: "Change one road of a supervisor's list.",
  params: [SUPERVISOR_NAME_IN_PATH, POSITION_IN_PATH],
  body: RoadChange,
  answers: [200: Supervisor],
  codes: ["not-found", "bad-request"],
});

/// `DELETE /supervisors/{supervisorName}/roads/{position}`: one road of a supervisor's list removed, never its last.
pub struct SupervisorRoadRemove;

impl Route for SupervisorRoadRemove {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/supervisors/{supervisorName}/roads/{position}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let held = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;
    let mut roads = held.ranked();
    let at = road_position(&call, &name, roads.len())?;

    if roads.len() == 1 {
      return Err(bad("position", "A supervisor holds one road at least, so its last is not removed."));
    }

    let mark = held.road_in_use.clone().filter(|_| at != held.in_use());

    roads.remove(at);
    supervisor_roads_written(call.ground(), call.sessions(), &held, roads, mark).await
  }
}

crate::moved!(SupervisorRoadRemove {
  id: "removeSupervisorRoad",
  summary: "Remove one road of a supervisor's list, never its last.",
  params: [SUPERVISOR_NAME_IN_PATH, POSITION_IN_PATH],
  answers: [200: Supervisor],
  codes: ["not-found", "bad-request"],
});

/// `POST /supervisors/{supervisorName}/roads/{position}/move`: one road of a supervisor's list moved to `to`.
pub struct SupervisorRoadMove;

impl Route for SupervisorRoadMove {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/supervisors/{supervisorName}/roads/{position}/move";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let held = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;
    let mut roads = held.ranked();
    let at = road_position(&call, &name, roads.len())?;
    let to = body
      .get("to")
      .and_then(Value::as_u64)
      .and_then(|to| usize::try_from(to).ok())
      .filter(|to| *to < roads.len())
      .ok_or_else(|| {
        bad("to", "to: the position it moves to, a whole number counted from 0 within the list.")
      })?;
    let moved = roads.remove(at);

    roads.insert(to, moved);
    supervisor_roads_written(call.ground(), call.sessions(), &held, roads, held.road_in_use.clone()).await
  }
}

crate::moved!(SupervisorRoadMove {
  id: "moveSupervisorRoad",
  summary: "Move one road of a supervisor's list to another position.",
  params: [SUPERVISOR_NAME_IN_PATH, POSITION_IN_PATH],
  body: FallbackMove,
  answers: [200: Supervisor],
  codes: ["not-found", "bad-request"],
});

/// `POST /supervisors/{supervisorName}/roads/{position}/use`: the road at that position made the one in use, its
/// list's order unchanged.
pub struct SupervisorRoadUse;

impl Route for SupervisorRoadUse {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/supervisors/{supervisorName}/roads/{position}/use";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let held = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;
    let roads = held.ranked();
    let mark = Road::of(&roads[road_position(&call, &name, roads.len())?]);

    supervisor_roads_written(call.ground(), call.sessions(), &held, roads, Some(mark)).await
  }
}

crate::moved!(SupervisorRoadUse {
  id: "useSupervisorRoad",
  summary: "Run a supervisor on one road of its list now, the list's order unchanged.",
  params: [SUPERVISOR_NAME_IN_PATH, POSITION_IN_PATH],
  answers: [200: Supervisor],
  codes: ["not-found", "bad-request"],
});

// Whether the query switches a flag on.
fn switched(call: &Call, name: &str) -> bool {
  call.query(name).is_some_and(|value| value == "true")
}

/// `DELETE /supervisors/{supervisorName}`: a registration ended, with everything of the supervisor's own but
/// its brain where the caller keeps it.
pub struct SupervisorDelete;

impl Route for SupervisorDelete {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/supervisors/{supervisorName}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let words = &CONTROL_WORDS.agents;
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let force = switched(&call, "force");
    let forget_brain = switched(&call, "forgetBrain");
    let rooms = rooms_named(call.query("rooms").map(Value::String).as_ref());
    let supervisor = supervisors::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;
    let label = supervisor.label.clone().unwrap_or_else(|| name.clone());

    if supervisor.builtin {
      let seeded = fill_marks(&words.seeded, &[("label", &label)]);

      return Err(Refused::new(StatusCode::CONFLICT, seeded).with_code("seeded"));
    }

    let data_root = call.data_root();
    let running = crate::supervisor_run::own_rooms::places_of(&data_root, &name)
      .iter()
      .any(|key| held(&agent_lock_path(&data_root, key)));

    if !force && running {
      let running = fill_marks(&words.running, &[("label", &label)]);

      return Err(Refused::new(StatusCode::CONFLICT, running).with_code("running"));
    }

    // A supervisor's conversation is reset first, so the rooms it answered keep their record and only its own
    // rows go; the reset cuts off a send still holding it.
    let reset = reset_whole(&call, &name, rooms, &asked_by(&Value::Null), forget_brain);
    let left = Left::of(&call, &name).await;
    let ground = call.shared_ground();

    to_its_end(async move {
      reset.await?;

      let written = sea_orm::TransactionTrait::begin(&left.db).await?;

      if let Err(fault) = remove(&written, &name).await {
        return fault.answer();
      }

      written.commit().await?;
      queue_told_on(ground);
      left.taken(&name, forget_brain).await;
      eprintln!("agency: the registration of the supervisor {name} was ended");

      Ok(StatusCode::NO_CONTENT.into_response())
    })
    .await
  }
}

crate::moved!(SupervisorDelete {
  id: "deleteSupervisor",
  summary: "End a supervisor's registration; forgetBrain lets its brain go with it.",
  params: [
    SUPERVISOR_NAME_IN_PATH,
    Param {
      name: "force",
      place: "query",
      required: false,
      kind: "boolean",
      description: "",
    },
    Param {
      name: "forgetBrain",
      place: "query",
      required: false,
      kind: "boolean",
      description: "",
    },
    Param {
      name: "rooms",
      place: "query",
      required: false,
      kind: "string",
      description: "",
    },
  ],
  answers: [204],
  codes: ["not-found", "seeded", "running"],
});
