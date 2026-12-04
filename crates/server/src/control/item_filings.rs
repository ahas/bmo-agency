//! An item a supervisor files (docs/api.md, 「assignments and jobs」): raised in the job service under the room of
//! the turn the agent carries now, marked as the owner's ask where that turn is privileged, labelled with the
//! supervisor that filed it, and carrying the words of that turn as the item's own conversation — so what the item
//! says of where it was asked, who asked and in what words is agency's reading of the turn and none of it the
//! model's to write. Of the three texts an item holds the model writes two, its goal and where it says one its
//! background, and never a `brief`; the repository it names goes where a launch reads it, the item's
//! `assigneeName`.

use std::collections::BTreeMap;

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{ConversationPiece, ItemFiled, ItemFilingAsk, PlanStep};
use policy::fill_marks;
use policy::job_review::JOB_REVIEW;
use policy::roles::ROLES;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Call, Refused, Route, answer};
use crate::job_end::{address, token};
use crate::lines::Trees;
use crate::places::Ground;
use crate::role_agents::ItemSeats;
use crate::turn_marks;

/// The label an item the owner asked for himself carries, which the job service's unattended labels open.
pub const ASKED_BY: &str = "asked-by";
/// Its value.
pub const OWNER: &str = "owner";
/// The label naming the account whose supervisor filed the item, agency's alone.
pub const ACCOUNT: &str = "account";
/// The label naming the supervisor that filed the item, agency's alone: whoever tells of the item has its voice.
pub const ORDERED_BY: &str = "ordered-by";

/// A name the ask gives, trimmed; none where it is left out or blank.
fn given(name: Option<&String>) -> Option<&str> {
  name.map(|name| name.trim()).filter(|name| !name.is_empty())
}

/// Where the item goes: the repository the ask names, which a launch reads as the item's `assigneeName`, else
/// the assignee it names; none for host work. An ask naming an assignee other than its repository is refused.
pub fn assignee_of(ask: &ItemFilingAsk) -> Result<Option<&str>, String> {
  match (given(ask.repository.as_ref()), given(ask.assignee_name.as_ref())) {
    (Some(repository), Some(assignee)) if assignee != repository => {
      Err(format!("assigneeName {assignee} is not the repository {repository} the item names"))
    }
    (Some(repository), _) => Ok(Some(repository)),
    (None, assignee) => Ok(assignee),
  }
}

/// The item the job service is asked to raise: the ask as it came with its own words — the goal, the background
/// where it names one, and `conversation` as the caller or the turn's messages gave them — its room the turn's,
/// its `asked-by`, `account` and `ordered-by` labels agency's alone, and its `assigneeName` the repository it
/// names. A `brief` is written nowhere: an item raised from now holds three texts of its own, and the words that
/// asked for it are the conversation, not a summary of them (`docs/api.md`, 「assignments and jobs」).
pub fn item_of(
  ask: &ItemFilingAsk,
  mark: turn_marks::Mark,
  conversation: &[ConversationPiece],
) -> Result<Value, String> {
  let assignee = assignee_of(ask)?;
  let mut labels: BTreeMap<String, String> = ask
    .labels
    .iter()
    .filter(|(key, _)| !matches!(key.as_str(), ASKED_BY | ACCOUNT | ORDERED_BY))
    .map(|(k, v)| (k.clone(), v.clone()))
    .collect();

  if mark.privileged {
    labels.insert(ASKED_BY.to_owned(), OWNER.to_owned());
  }

  let agent = ask.agent_name.trim();

  if !agent.is_empty() {
    labels.insert(ORDERED_BY.to_owned(), agent.to_owned());
  }

  let mut item = json!({
    "title": ask.title,
    "goal": ask.goal,
    "queueName": ask.queue_name,
    "scope": mark.chat_id.to_string(),
    "labels": labels,
  });

  for (field, value) in [
    ("priority", ask.priority.map(Value::from)),
    ("assigneeName", assignee.map(Value::from)),
    ("requesterName", ask.requester_name.clone().map(Value::from)),
  ] {
    if let Some(value) = value {
      item[field] = value;
    }
  }

  if let Some(background) = ask.background.as_deref().map(str::trim).filter(|said| !said.is_empty()) {
    item["background"] = json!(background);
  }

  if !conversation.is_empty() {
    item["conversation"] = json!(conversation);
  }

  Ok(item)
}

/// Why a filing naming an item's one older text is refused, and what the filer writes instead: nothing writes a
/// `brief` any more, so the words go where the item keeps them — its goal, its background, its conversation.
pub fn refuse_brief(named: bool) -> Option<Refused> {
  named.then(|| {
    Refused::new(
      StatusCode::BAD_REQUEST,
      "an item's filing names a `brief`, which nothing writes any more: an item says what its work is to reach in \
       `goal`, what stands around it in `background`, and the words it was asked in stand in `conversation`, which \
       agency writes from this turn".to_owned(),
    )
    .with_code("bad-request")
    .with_recourse(None, Some("File `goal` (and `background` where the goal cannot hold it all).".to_owned()))
  })
}

/// The words an item was asked in, as this turn said them.
///
/// Pieces the caller names stand as it gave them. Left to agency, the messages the turn answers are read from the
/// receiver in the order they were numbered, each piece its message's number, its speaker, the moment it was said
/// and its words as said; an agent's own answer is copied under the name it is archived under, and a message whose
/// words the record cleared carries no piece. Where there was nothing to read, or the receiver gave nothing to
/// read them at, the pieces come back empty with the sentence saying which it was: the item is filed either way,
/// and its filer is told (`docs/api.md`, 「assignments and jobs」).
pub async fn turn_words(
  vars: &BTreeMap<String, String>,
  named: &[ConversationPiece],
  mark: &turn_marks::Mark,
) -> (Vec<ConversationPiece>, Option<String>) {
  if !named.is_empty() {
    return (named.to_vec(), None);
  }

  if mark.answers.is_empty() {
    return (vec![], None);
  }

  let Some(receiver) = crate::outbox::Receiver::of(vars) else {
    return (
      vec![],
      Some("no receiver is named to read the turn's messages from — set BMO_RECEIVER_URL and BMO_RECEIVER_TOKEN".to_owned()),
    );
  };

  let mut numbers = mark.answers.clone();

  numbers.sort_unstable();

  let mut pieces = Vec::new();
  let mut missed = Vec::new();

  for number in numbers {
    match receiver.message(mark.chat_id, number).await {
      Ok(Some(message)) => {
        if let Some(said) = piece(&message) {
          pieces.push(ConversationPiece {
            message_id: Some(number),
            ..said
          });
        }
      }
      Ok(None) => continue,
      Err(why) => missed.push(format!("{number}: {why}")),
    }
  }

  if missed.is_empty() {
    return (pieces, None);
  }

  let said = format!("the turn's messages were not all read: {}", missed.join("; "));

  (if pieces.is_empty() { vec![] } else { pieces }, Some(said))
}

// One message of a room as a conversation piece: its speaker (the agent whose own answer the receiver archived,
// else the sender as the room knows them), the moment it was said and its words. None where it carries no words.
fn piece(message: &Value) -> Option<ConversationPiece> {
  let text = message["text"].as_str().map(str::trim).filter(|said| !said.is_empty())?;

  Some(ConversationPiece {
    message_id: None,
    speaker_name: message["agentName"]
      .as_str()
      .or_else(|| message["senderName"].as_str())
      .unwrap_or("someone")
      .to_owned(),
    at: message["sentAt"].as_i64(),
    text: text.to_owned(),
  })
}

/// The item labelled with the account the filing supervisor is filed under, where it is filed under one
/// (docs/api.md, 「agent filings」); an item of a supervisor of the platform's carries none.
pub fn with_account(mut item: Value, account: Option<i64>) -> Value {
  if let Some(account) = account {
    item["labels"][ACCOUNT] = Value::from(account.to_string());
  }

  item
}

// The front matter of a skill's own file, of which its description is read.
#[derive(serde::Deserialize)]
struct SkillFront {
  description: Option<String>,
}

// A skill named with the first sentence its own file describes it by, where it says one.
fn skill_line(skills: &std::path::Path, name: &str) -> String {
  let described = std::fs::read_to_string(skills.join(name).join("SKILL.md")).ok().and_then(|text| {
    let text = text.replace("\r\n", "\n");
    let (front, _) = text.strip_prefix("---\n")?.split_once("\n---")?;

    serde_norway::from_str::<SkillFront>(front).ok()?.description
  });

  match described.map(|said| said.split_whitespace().collect::<Vec<_>>().join(" ")) {
    Some(said) if !said.is_empty() => format!("- {name}: {said}"),
    _ => format!("- {name}"),
  }
}

/// The agent an item is filed for, and what the steps check calls it by (docs/repositories.md, 「An agent an item
/// names」): the agent its `agent` label names, which stands over a `model` label; else, for the model its `model`
/// label names, the first by name of the agents of the role it would run as — its `role` label's, else the role a
/// job runs as — switched on, on a seat the filing supervisor's launch may take and running that model, called by the role, the
/// model and every such agent. A filing naming neither, or `auto`, is refused 409 `agent-unnamed` with the agents
/// of that role so the supervisor names one from what it has learned; an agent the agency does not register is
/// refused 422 `unknown-agent`, one on a seat the filing supervisor's launch may not take 422 `seat-refused`, and
/// a model with no candidate 422 `no-candidate` (「no_candidate」).
pub async fn filed_agent(
  ground: &Ground,
  ask: &ItemFilingAsk,
) -> Result<(crate::role_agents::RoleAgent, String), Refused> {
  let label = given(ask.labels.get("agent")).filter(|name| *name != crate::repositories::AUTO);
  let model = given(ask.labels.get("model")).filter(|model| *model != crate::repositories::AUTO);
  let role = given(ask.labels.get("role"))
    .filter(|role| *role != crate::repositories::AUTO)
    .unwrap_or_else(|| crate::agent_roles::job_role())
    .to_owned();

  let account = crate::supervisors::named(&ground.db, &ask.agent_name)
    .await?
    .and_then(|supervisor| supervisor.owner_account);

  match crate::role_agents::item_seats(ground, label, model, &role, account, &ask.queue_name).await? {
    Ok(ItemSeats::Named(agent)) => {
      let called = agent.name.clone();

      Ok((agent.into_agent(), called))
    }
    Ok(ItemSeats::Model { model, candidates }) => {
      let names: Vec<&str> = candidates.iter().map(|agent| agent.name.as_str()).collect();
      let called = format!("a free agent of the {role} role on model={model} ({})", names.join(", "));

      match candidates.into_iter().next() {
        Some(first) => Ok((first.into_agent(), called)),
        None => {
          let (sentence, _) = no_candidate(ground, "The item", &role, &model, account).await?;

          Err(Refused::new(StatusCode::UNPROCESSABLE_ENTITY, sentence).with_code("no-candidate"))
        }
      }
    }
    Err(unseated) => match unseated.refusal("The item") {
      Some((code, sentence)) => {
        Err(Refused::new(StatusCode::UNPROCESSABLE_ENTITY, sentence).with_code(code))
      }
      None => {
        let agents = crate::role_agents::listing(&ground.db, &role).await?;
        let sentence = fill_marks(
          &JOB_REVIEW.agent_unnamed,
          &[("item", "The item"), ("role", &role), ("agents", &agents)],
        );

        Err(Refused::new(StatusCode::CONFLICT, sentence).with_code("agent-unnamed"))
      }
    },
  }
}

/// What a filing or a launch whose model has no candidate is answered with (docs/repositories.md, 「An agent an
/// item names」): where agents of the role run the model and none is one the launch of `account` may take, each of
/// them with why; else that no agent of the role runs it. Answers the sentence and those agents' lines, empty for
/// the second.
pub async fn no_candidate(
  ground: &Ground,
  item: &str,
  role: &str,
  model: &str,
  account: Option<i64>,
) -> Result<(String, String), Refused> {
  let agents = crate::role_agents::listing(&ground.db, role).await?;
  let untaken = crate::role_agents::untaken(ground, role, model, account).await?;
  let wording = if untaken.is_empty() {
    &JOB_REVIEW.no_candidate
  } else {
    &JOB_REVIEW.no_candidate_untaken
  };
  let sentence = fill_marks(
    wording,
    &[
      ("item", item),
      ("model", model),
      ("role", role),
      ("agents", &agents),
      ("untaken", &untaken),
    ],
  );

  Ok((sentence, untaken))
}

/// What an item's steps are checked against before it is filed (docs/job-review.md, 「Stages」): the agent its
/// labels name, or the first candidate for the model they name, refused where they name neither (「filed_agent」);
/// the skills and the tools that agent holds; and the mark a filing that checked them names, read off the item
/// and what the agent is called by alone, so the steps may change between the two filings. Answers the mark and
/// the words the supervisor is told.
pub async fn steps_check(ground: &Ground, ask: &ItemFilingAsk) -> Result<(String, String), Refused> {
  let (agent, called) = filed_agent(ground, ask).await?;
  let role_name = agent.role.clone();
  let role = crate::agent_roles::named(&ground.db, &role_name).await?;
  let trees = Trees::of(ground);
  let plugin = Some(trees.agent_dir(&role_name).join("plugin"))
    .filter(|dir| dir.exists())
    .unwrap_or_else(|| trees.agent_dir("worker").join("plugin"));
  let skills_dir = plugin.join("skills");
  let named_skills = agent.skills.clone().or_else(|| role.as_ref().and_then(|role| role.skills.clone()));
  let skills: Vec<String> = match named_skills {
    Some(named) => named,
    None => {
      let mut held: Vec<String> = std::fs::read_dir(&skills_dir)
        .map(|read| {
          read
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
        })
        .unwrap_or_default();

      held.sort();
      held
    }
  };
  let bundles = agent
    .bundles
    .clone()
    .or_else(|| role.as_ref().map(|role| role.bundles.clone()))
    .unwrap_or_default();
  let listed = |lines: Vec<String>| {
    if lines.is_empty() { JOB_REVIEW.steps_check_none.clone() } else { lines.join("\n") }
  };
  let skill_lines = listed(skills.iter().map(|name| skill_line(&skills_dir, name)).collect());
  let tool_lines =
    listed(bundles.iter().map(|bundle| format!("- {}", ROLES.bundle_label(bundle))).collect());
  let digest = Sha256::digest(format!("{}\n{}\n{called}\n{role_name}", ask.title.trim(), ask.goal.trim()));
  let mark = format!("{digest:x}")[..12].to_owned();
  let words = fill_marks(
    &JOB_REVIEW.steps_check,
    &[
      ("role", &role_name),
      ("agent", &called),
      ("skills", &skill_lines),
      ("tools", &tool_lines),
      ("mark", &mark),
    ],
  );

  Ok((mark, words))
}

/// The work order the filing writes for an item: the item's title as its purpose and what its work is to reach as
/// its directive, the steps as its plan, whether steps are still to be written behind its last one and the mark of
/// the first step that works on the live system, `saved` (`docs/job-review.md`, 「Stages」). Those two are the
/// order's own words, written once: a later rewrite of the item's goal leaves the order's directive standing
/// (bmo-job's `docs/api.md`, 「Work orders and tasks」). A step is given as it was named, its words alone or whole
/// with the repository it changes and whether its work is examined as it ends, and the job service reads both.
pub fn work_order_of(
  purpose: &str,
  directive: &str,
  steps: &[PlanStep],
  open: Option<bool>,
  live_stage: Option<i64>,
) -> Value {
  let mut order = json!({
    "purpose": purpose,
    "directive": directive,
    "steps": steps,
    "state": "saved",
  });

  if let Some(open) = open {
    order["open"] = json!(open);
  }

  if let Some(stage) = live_stage {
    order["liveStage"] = json!(stage);
  }

  order
}

/// The two stages every item's job runs in: the investigation, not examined, then the work, examined.
pub fn fixed_plan() -> Vec<PlanStep> {
  let review = &JOB_REVIEW;
  let step = |title: &str, examined: bool| {
    PlanStep::Written(bmo_agency_client::WrittenStep {
      title: title.to_owned(),
      repository: None,
      examined,
    })
  };

  vec![step(&review.plan_investigate, false), step(&review.plan_work, true)]
}

/// The plan's mark as the filing said it, read as data against the steps it goes with: a stage the plan holds a
/// step for, or none where the filing said none. Nothing here reads the words of a step — a plan is judged by the
/// model that writes it and the model that examines its stages, and the order is kept at the close, which is
/// refused without the examination's permission (docs/job-review.md, 「A stage that works on the live system」).
pub fn live_stage_of(steps: &[PlanStep], said: Option<Option<i64>>) -> Result<Option<i64>, Refused> {
  if steps.is_empty() {
    return Ok(said.flatten());
  }

  let Some(said) = said else {
    return Err(
      Refused::new(
        StatusCode::BAD_REQUEST,
        format!(
          "The plan names {} step{}, so its filing must say which of them first works on the live system.",
          steps.len(),
          if steps.len() == 1 { "" } else { "s" }
        ),
      )
      .with_code("live-stage-unsaid")
      .with_recourse(
        None,
        Some(
          "Send `liveStage` with the number of that step, or null where no step works on the live system."
            .to_owned(),
        ),
      ),
    );
  };
  let Some(stage) = said else {
    return Ok(None);
  };

  if stage < 1 || stage as usize > steps.len() {
    return Err(
      Refused::new(
        StatusCode::BAD_REQUEST,
        format!(
          "The plan holds {} step{}, so no stage {stage} of it works on the live system.",
          steps.len(),
          if steps.len() == 1 { "" } else { "s" }
        ),
      )
      .with_code("live-stage-beyond-plan")
      .with_recourse(
        None,
        Some("Mark a step the plan holds, or send null where no step works on the live system.".to_owned()),
      ),
    );
  }

  Ok(Some(stage))
}

/// One item filed for the turn an agent carries now.
pub struct FileItem;

impl Route for FileItem {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/item-filings";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let ask: ItemFilingAsk = serde_json::from_value(call.body().await?).map_err(|why| {
      Refused::new(StatusCode::BAD_REQUEST, format!("an item's filing: {why}")).with_code("bad-request")
    })?;
    let Some(mark) = turn_marks::of_caller(&ask.agent_name, ask.place.as_deref()) else {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!("{} is carrying no turn to file an item for", ask.agent_name),
        )
        .with_code("no-turn"),
      );
    };

    if let Some(refused) = refuse_brief(ask.brief.is_some()) {
      return Err(refused);
    }

    // The words the item was asked in are read before it is raised, so the item stands with them or is filed
    // without them saying why they did not come.
    let (conversation, words_refused) = turn_words(call.ground().vars(), &ask.conversation, &mark).await;
    let raised_from = conversation.is_empty().then(|| ConversationPiece {
      message_id: None,
      speaker_name: ask.agent_name.clone(),
      at: Some(crate::now_ms()),
      text: ask.goal.clone(),
    });
    let item = item_of(&ask, mark, &conversation).map_err(|why| {
      Refused::new(StatusCode::BAD_REQUEST, format!("an item's filing: {why}")).with_code("bad-request")
    })?;

    if let Some(repository) = given(ask.repository.as_ref())
      && crate::repositories::named(&call.ground().db, repository).await?.is_none()
    {
      return Err(
        Refused::new(StatusCode::UNPROCESSABLE_ENTITY, format!("no repository is named {repository}"))
          .with_code("unknown-repository"),
      );
    }

    // The repositories a change reaching several is lent at its launch, each one the store holds and no more than
    // one job's bound of checkouts (docs/api.md, 「assignments and jobs」).
    let lent =
      crate::repositories::named_repositories(&serde_json::to_value(&ask.labels).unwrap_or_default());
    let own = given(ask.repository.as_ref());

    for name in &lent {
      if crate::repositories::named(&call.ground().db, name).await?.is_none() {
        return Err(
          Refused::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("no repository is named {name}, in repositories"),
          )
          .with_code("unknown-repository"),
        );
      }
    }

    let checkouts = lent.iter().filter(|name| Some(name.as_str()) != own).count() + 1;

    // A supervisor files work on the repositories of its own account alone, and a supervisor of the platform's side
    // on the platform's (docs/api.md, 「assignments and jobs」).
    let account = crate::supervisors::named(&call.ground().db, &ask.agent_name)
      .await?
      .and_then(|supervisor| supervisor.owner_account);
    let goes_to = assignee_of(&ask).ok().flatten();
    let item = with_account(item, account);

    for name in goes_to.into_iter().chain(lent.iter().map(String::as_str)) {
      crate::access::works_on(call.ground(), account, name).await?;
    }

    if !lent.is_empty() && checkouts > policy::workers::WORKERS.job_checkouts_most {
      return Err(super::loans::too_many(policy::workers::WORKERS.job_checkouts_most));
    }

    let vars = call.ground().vars();
    let (Some(url), Some(bearer)) = (
      address(vars, "BMO_JOB_URL"),
      token(vars, "BMO_JOB_CHAT_TOKEN", "BMO_JOB_CHAT_TOKEN_FILE")
        .or_else(|| token(vars, "BMO_JOB_TOKEN", "BMO_JOB_TOKEN_FILE")),
    ) else {
      return Err(Refused::failed("no job service is named").with_code("upstream-failed"));
    };
    let upstream = |why: String| Refused::new(StatusCode::BAD_GATEWAY, why).with_code("upstream-failed");

    // The plan and its mark are read before anything is filed, so an item is never raised onto a plan it would
    // have to be mended off (docs/job-review.md, 「A stage that works on the live system」).
    // Every item runs in the same two stages, whatever steps a filing names: the investigation, which runs on, then
    // the work, which is examined (docs/job-review.md, 「Stages」).
    let steps = fixed_plan();
    let live_stage = live_stage_of(&steps, ask.live_stage)?;

    let answered = crate::transport_road::client(&url)
      .post(format!("{url}/items"))
      .bearer_auth(&bearer)
      .json(&item)
      .send()
      .await
      .map_err(|why| upstream(format!("the job service: {why}")))?;
    let status = answered.status();
    let body: Value = answered.json().await.unwrap_or(Value::Null);

    if !status.is_success() {
      let said = body["error"].as_str().map_or_else(|| status.to_string(), str::to_owned);

      // A refusal of the item itself, a label naming what agency does not hold among them (docs/agent-control.md,
      // 「A label agency does not hold is refused as it is set」), is the caller's to mend, and keeps its status
      // and its code.
      if status.is_client_error() {
        let refused = Refused::new(status, format!("the job service refused the item: {said}"));

        return Err(match body["code"].as_str() {
          Some(code) => refused.with_code(code),
          None => refused,
        });
      }

      return Err(upstream(format!("the job service refused the item: {said}")));
    }

    let id = body["id"].as_i64().unwrap_or_default();
    // The steps the item's job runs in, with the mark of the first one that works on the live system, saved as
    // its work order (docs/job-review.md, 「Stages」).
    let work_order_refused = if steps.is_empty() {
      None
    } else {
      let order = work_order_of(&ask.title, &ask.goal, &steps, ask.open, live_stage);
      let saved = crate::transport_road::client(&url)
        .put(format!("{url}/items/{id}/work-order"))
        .bearer_auth(&bearer)
        .json(&order)
        .send()
        .await;

      match saved {
        Ok(saved) if saved.status().is_success() => None,
        Ok(saved) => {
          let status = saved.status();
          let said: Value = saved.json().await.unwrap_or(Value::Null);

          Some(said["error"].as_str().map_or_else(|| status.to_string(), str::to_owned))
        }
        Err(why) => Some(why.to_string()),
      }
    };
    let filed = ItemFiled {
      id,
      state: body["state"].as_str().unwrap_or_default().to_owned(),
      scope: body["scope"].as_str().map(str::to_owned),
      labels: body["labels"].clone(),
      conversation,
      raised_from,
      words_refused,
      work_order_refused,
    };

    Ok(answer(StatusCode::CREATED, serde_json::to_value(filed).unwrap_or_default()))
  }
}

crate::moved!(FileItem);
