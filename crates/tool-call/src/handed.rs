//! The request a placed executable is handed, its session agency's reading of the record, and the answering of the
//! calls it holds (docs/tools.md, 「A tool's folder」).

use bmo_app_call::{Answer, Asked};
use serde_json::{Value, json};

use crate::session::Session;

/// Everything the executable is handed.
pub type Handed = bmo_app_call::Handed<Session>;

/// What an executable that serves calls alone answers: each call by `call`, no resource, and no other kind.
pub async fn answer_calls(
  handed: Handed,
  call: impl AsyncFnOnce(&Session, &str, Value) -> Answer,
) -> Result<Value, String> {
  let answered = match handed.asked {
    Asked::Call {
      entry, arguments, ..
    } => call(&handed.session, &entry, arguments).await,
    Asked::ResourcesList => return Ok(json!({ "resources": [] })),
    Asked::ResourcesRead { .. } => return Ok(json!({ "error": "this executable serves no resources" })),
    Asked::Other => return Err("this executable answers calls alone".to_owned()),
  };

  serde_json::to_value(answered).map_err(|why| format!("the answer could not be written: {why}"))
}

/// The same for an executable that holds the one entry `held`: a call of another is refused, and one `call`
/// refuses is answered with its reason.
pub async fn answer_entry(
  handed: Handed,
  held: &str,
  call: impl AsyncFnOnce(&Session, Value) -> Result<Answer, String>,
) -> Result<Value, String> {
  answer_calls(handed, async |session, entry, arguments| {
    if entry != held {
      return Answer::failure(format!("this executable holds no entry {entry}"));
    }

    call(session, arguments).await.unwrap_or_else(Answer::failure)
  })
  .await
}
