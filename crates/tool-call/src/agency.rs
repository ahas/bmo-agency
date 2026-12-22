//! Agency's server as a tool asks its routes that answer JSON, and what such a call comes to short of the
//! route's answer, worded as the job tools word a refusal.

use reqwest::{Method, RequestBuilder, Url};
use serde_json::{Value, json};

use crate::control::Control;

/// The server at the control port, asked with its token.
pub struct Agency {
  http: reqwest::Client,
  base: Url,
  control: Control,
}

impl Agency {
  pub fn new(control: &Control) -> Result<Self, String> {
    let base =
      Url::parse(&control.base()).map_err(|why| format!("{} is no address: {why}", control.base()))?;

    Ok(Self {
      http: reqwest::Client::new(),
      base,
      control: control.clone(),
    })
  }

  /// A request of the route the path's `segments` name.
  pub fn request(&self, method: Method, segments: &[&str]) -> RequestBuilder {
    let mut url = self.base.clone();

    if let Ok(mut path) = url.path_segments_mut() {
      path.clear().extend(segments);
    }

    self.http.request(method, url)
  }

  /// The route's answer, its JSON, or `null` where it answered no body; a refusal with agency's status, code,
  /// sentence and the field it names otherwise.
  pub async fn answered(&self, request: RequestBuilder) -> Result<Value, Refusal> {
    let answer = self.control.send(request).await.map_err(|why| Refusal::Unreachable(why.to_string()))?;
    let status = answer.status();
    let bytes = answer.bytes().await.map_err(|why| Refusal::Unreachable(why.to_string()))?;
    let body: Option<Value> = serde_json::from_slice(&bytes).ok();

    if status.is_success() {
      return Ok(body.unwrap_or(Value::Null));
    }

    let said = |field: &str| body.as_ref().and_then(|body| body[field].as_str()).map(str::to_owned);

    Err(Refusal::Answered {
      status: status.as_u16(),
      code: said("code"),
      field: said("field"),
      error: said("error").unwrap_or_else(|| format!("agency answered {status}")),
    })
  }
}

/// What a call came to short of the route's answer.
pub enum Refusal {
  Answered {
    status: u16,
    code: Option<String>,
    field: Option<String>,
    error: String,
  },
  Unreachable(String),
}

impl Refusal {
  /// The same refusal naming no field, for a tool whose answers carry none.
  pub fn without_field(mut self) -> Self {
    if let Self::Answered { field, .. } = &mut self {
      *field = None;
    }

    self
  }

  /// The refusal as the job tools word one, the route's status, code, sentence and the field it names where it
  /// names one, with the step past it `next` answers for the status and code.
  pub fn rendered(&self, next: impl FnOnce(u16, Option<&str>) -> &'static str) -> String {
    match self {
      Self::Answered {
        status,
        code,
        field,
        error,
      } => {
        let mut rendered = json!({
          "status": status,
          "code": code,
          "error": error,
          "next": next(*status, code.as_deref()),
        });

        if let Some(field) = field {
          rendered["field"] = json!(field);
        }

        rendered.to_string()
      }
      Self::Unreachable(why) => json!({
        "error": format!("agency's server did not answer: {why}"),
        "next": "Call again once agency's server answers, or tell the owner.",
      })
      .to_string(),
    }
  }
}
