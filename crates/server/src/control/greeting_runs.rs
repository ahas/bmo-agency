//! The greeting a supervisor about to be registered would open with (docs/api.md, 「greetings」): one sentence on
//! the road named, in the persona named, with nothing of a supervisor written.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{GreetingRun, GreetingRunAsk};
use policy::control_words::CONTROL_WORDS;
use policy::fill_marks;
use policy::supervisors::SUPERVISORS;
use serde_json::json;

use super::supervisor_routes::road_of;
use super::{Call, Refused, Route, answer};
use crate::access::Acting;
use crate::control::claude_accounts::Carrying;
use crate::supervisor_choices;
use crate::text::{grouped, length};
use crate::translate::{self, Greeting, Refused as Greeted};

/// One greeting said on the road named.
pub struct CreateGreetingRun;

impl Route for CreateGreetingRun {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/greeting-runs";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let asked: GreetingRunAsk = serde_json::from_value(call.body().await?).map_err(|why| {
      Refused::new(StatusCode::BAD_REQUEST, format!("a greeting ask: {why}")).with_code("bad-request")
    })?;
    let acting = Acting::of(&call).await?;

    if !acting.with_platform(call.ground()).await? {
      return Err(
        Refused::new(StatusCode::FORBIDDEN, "Only a platform administrator asks for a greeting.")
          .with_code("forbidden"),
      );
    }

    let bad = |field: &str, why: String| {
      Refused::new(StatusCode::BAD_REQUEST, why).with_code("bad-request").with_field(field)
    };

    for (field, text) in [("label", &asked.label), ("language", &asked.language)] {
      if text.trim().is_empty() {
        return Err(bad(field, format!("A greeting names its {field}.")));
      }
    }

    let persona = asked.persona.as_deref().map(str::trim).filter(|text| !text.is_empty());

    if persona.is_some_and(|text| length(text) > SUPERVISORS.persona_most) {
      let most = grouped(SUPERVISORS.persona_most);

      return Err(bad("persona", fill_marks(&CONTROL_WORDS.supervisors.persona, &[("most", &most)])));
    }

    let installed = match asked.persona_item.as_deref() {
      Some(item) => Some(match acting.person() {
        Some(person) => supervisor_choices::installed_persona(call.store(), person, item).await?,
        None => return Err(supervisor_choices::not_found(item)),
      }),
      None => None,
    };
    let persona = installed.as_deref().or(persona);

    let road = json!({ "provider": asked.provider, "model": asked.model, "effort": asked.effort });
    let road = road_of(call.ground(), &road, None)
      .await?
      .ok_or_else(|| bad("provider", "A greeting names its provider and its model.".to_owned()))?;
    let greeting = Greeting {
      label: asked.label.trim(),
      language: asked.language.trim(),
      persona,
    };

    match translate::greet(call.ground(), Carrying::from(acting.person()), greeting, road).await {
      Ok(said) => Ok(answer(
        StatusCode::OK,
        serde_json::to_value(GreetingRun {
          text: said.text,
          provider: said.provider,
          model: said.model,
        })
        .unwrap_or_default(),
      )),
      Err(Greeted::Closed(why)) => {
        Err(Refused::new(StatusCode::SERVICE_UNAVAILABLE, why).with_code("no-login-open"))
      }
      Err(Greeted::Ask(why) | Greeted::TooLarge(why) | Greeted::NoAnswer(why)) => {
        Err(Refused::new(StatusCode::BAD_GATEWAY, why).with_code("no-answer"))
      }
    }
  }
}

crate::moved!(CreateGreetingRun {
  id: "createGreetingRuns",
  tag: "greetings",
  summary: "One sentence a supervisor about to be registered would greet with, on the road and persona named.",
  body: GreetingRunAsk,
  answers: [200: GreetingRun],
  codes: ["bad-request", "forbidden", "not-found", "no-login-open", "no-answer"],
});
