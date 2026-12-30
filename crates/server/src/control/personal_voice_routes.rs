//! A person's own voices and personas across the boundary (docs/api.md, 「personal-voices」). A caller naming a
//! person acts on that person's account alone.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{PersonalPersona, PersonalPersonas, PersonalVoiceRemoved, PersonalVoiceSave};
use harness_machine::supervisor_prompt::Roots;

use super::personal_skill_routes::{OWN_ACCOUNT, account_of, json};
use super::supervisor_settings::Settings;
use super::{Call, Refused, Route, answer};
use crate::conversational::Shape;
use crate::peers::brain::Rendered;
use crate::personal_voices;
use crate::places::Ground;
use crate::supervisors::{self, Supervisor};
use policy::chat_line::CHAT_LINE;

fn name_of(call: &Call) -> String {
  call.param("name").unwrap_or_default().trim().to_owned()
}

/// `GET /personal-voices/{ownerAccount}`: the voices the account added.
pub struct ListPersonalVoices;

impl Route for ListPersonalVoices {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/personal-voices/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let account = account_of(&call, OWN_ACCOUNT).await?;
    let ground = call.shared_ground();

    Ok(answer(StatusCode::OK, json(&personal_voices::list(&ground, &account).await)))
  }
}

crate::moved!(ListPersonalVoices {
  id: "listPersonalVoices",
  summary: "The voices the account added.",
  params: [OWNER_ACCOUNT_IN_PATH],
  answers: [200: PersonalVoices],
  codes: ["bad-request", "forbidden"],
});

/// `PUT /personal-voices/{ownerAccount}/{name}`: a voice added from a public GitHub repository, or changed.
pub struct PutPersonalVoice;

impl Route for PutPersonalVoice {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/personal-voices/{ownerAccount}/{name}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let account = account_of(&call, OWN_ACCOUNT).await?;
    let name = name_of(&call);
    let ground = call.shared_ground();
    let asked: PersonalVoiceSave = serde_json::from_value(call.body().await?)
      .map_err(|why| Refused::new(StatusCode::BAD_REQUEST, format!("the body does not read: {why}")))?;
    let saved = personal_voices::save(&ground, &account, &name, &asked).await?;

    Ok(answer(StatusCode::OK, json(&saved)))
  }
}

crate::moved!(PutPersonalVoice {
  id: "putPersonalVoice",
  summary: "Add or change a voice from the files of a public GitHub repository.",
  params: [OWNER_ACCOUNT_IN_PATH, VOICE_NAME_IN_PATH],
  body: PersonalVoiceSave,
  answers: [200: PersonalVoice],
  codes: [
    "bad-request",
    "forbidden",
    "no-speech",
    "upstream-failed",
    "personal-apps-withheld",
    "access-unchecked",
  ],
});

/// `DELETE /personal-voices/{ownerAccount}/{name}`: a voice the account added removed, with every choice of it.
pub struct RemovePersonalVoice;

impl Route for RemovePersonalVoice {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/personal-voices/{ownerAccount}/{name}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let account = account_of(&call, OWN_ACCOUNT).await?;
    let name = name_of(&call);
    let ground = call.shared_ground();

    personal_voices::remove(&ground, &account, &name).await?;

    Ok(answer(StatusCode::OK, json(&PersonalVoiceRemoved { removed: true })))
  }
}

crate::moved!(RemovePersonalVoice {
  id: "removePersonalVoice",
  summary: "Remove a voice the account added and every choice of it.",
  params: [OWNER_ACCOUNT_IN_PATH, VOICE_NAME_IN_PATH],
  answers: [200: PersonalVoiceRemoved],
  codes: ["bad-request", "forbidden", "not-found", "no-speech", "upstream-failed"],
});

// The persona a supervisor wears of its own, whatever is chosen over it: a window-shaped one's is its brain's base
// layer, a pieces-shaped one's its settings' text, else its prompt folder's.
async fn own_persona(ground: &Ground, supervisor: &Supervisor) -> Result<Option<String>, Refused> {
  let failed = |status: StatusCode, why: String| {
    Refused::new(status, format!("The persona of {} was not read: {why}", supervisor.name))
  };
  let text = if supervisor.prompt_shape == Shape::Pieces.word() {
    let held = Settings::of(&ground.db, &supervisor.name).await?.persona;
    let roots = Roots {
      assets: ground.code_root(),
      data: ground.roots.data.clone(),
    };

    roots
      .persona(supervisor.prompts.as_deref(), held.as_deref())
      .map_err(|why| failed(StatusCode::INTERNAL_SERVER_ERROR, why.to_string()))?
  } else {
    match ground.peers.brain.persona(&supervisor.name, &CHAT_LINE.persona.base_layer).await {
      Ok(Rendered::Text(text)) => text,
      Ok(Rendered::NoBrain | Rendered::Undeployed) => String::new(),
      Err(why) => {
        return Err(failed(StatusCode::BAD_GATEWAY, why.to_string()).with_code("upstream-failed"));
      }
    }
  };

  Ok((!text.trim().is_empty()).then_some(text))
}

/// `GET /personal-personas/{ownerAccount}`: the personas the account's supervisors wear of their own.
pub struct ListPersonalPersonas;

impl Route for ListPersonalPersonas {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/personal-personas/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let account = account_of(&call, OWN_ACCOUNT).await?;
    let owner: i64 = account
      .parse()
      .map_err(|_| Refused::new(StatusCode::BAD_REQUEST, format!("{account} is no person's account")))?;
    let ground = call.shared_ground();
    let mut personas = Vec::new();

    for supervisor in supervisors::every(&ground.db).await? {
      if supervisor.owner_account != Some(owner) {
        continue;
      }

      if let Some(text) = own_persona(&ground, &supervisor).await? {
        personas.push(PersonalPersona {
          supervisor: supervisor.name,
          label: supervisor.label,
          text,
        });
      }
    }

    Ok(answer(StatusCode::OK, json(&PersonalPersonas { personas })))
  }
}

crate::moved!(ListPersonalPersonas {
  id: "listPersonalPersonas",
  tag: "personal-voices",
  summary: "The personas the account's supervisors wear of their own.",
  params: [OWNER_ACCOUNT_IN_PATH],
  answers: [200: PersonalPersonas],
  codes: ["bad-request", "forbidden", "upstream-failed"],
});
