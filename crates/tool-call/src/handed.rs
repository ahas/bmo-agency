//! The one request a placed executable is handed on standard input and the one object it answers on standard
//! output (docs/tools.md, 「A tool's folder」).

use std::future::Future;
use std::process::ExitCode;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::answer::Answer;
use crate::session::Session;

/// The protocol version agency's tools speak.
pub const PROTOCOL: u32 = 1;

/// What a placed executable is asked.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Asked {
  /// One entry, by its full name, called with its arguments; answered with a tool result.
  Call {
    entry: String,
    #[serde(default)]
    arguments: Value,
  },
  /// The resources it serves, answered `{"resources": [...]}`.
  ResourcesList,
  /// One resource, answered `{"contents": [...]}`, or `{"error": "<why>"}` where it cannot be read.
  ResourcesRead { uri: String },
  /// A kind no tool of agency's answers: a claim, a helper's start, a server's start.
  #[serde(other)]
  Other,
}

/// Everything the executable is handed: the protocol version, what it is asked and the record it is asked
/// under. The sockets the host hands beside them are passed over, since no tool of agency's calls back.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Handed {
  pub protocol: u32,
  #[serde(flatten)]
  pub asked: Asked,
  pub session: Session,
}

/// The request read off `input`, or why it does not read: an object that is no request, or one in a protocol
/// version agency's tools do not speak.
pub fn read_handed(input: impl std::io::Read) -> Result<Handed, String> {
  let handed: Handed =
    serde_json::from_reader(input).map_err(|why| format!("the request does not read: {why}"))?;

  if handed.protocol != PROTOCOL {
    return Err(format!(
      "the request speaks protocol {}, and this tool speaks {PROTOCOL}",
      handed.protocol
    ));
  }

  Ok(handed)
}

/// What an executable that serves calls alone answers: each call by `call`, no resource, and no other kind.
pub async fn answer_calls(
  handed: Handed,
  call: impl AsyncFnOnce(&Session, &str, Value) -> Answer,
) -> Result<Value, String> {
  let answered = match handed.asked {
    Asked::Call { entry, arguments } => call(&handed.session, &entry, arguments).await,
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

/// A placed executable's whole `main`: its request read off standard input, answered by `answer`, and the
/// answer written on standard output. A request that does not read, or one `answer` refuses, is said on standard
/// error and ends the executable unclean, which the host takes as a failed call.
pub async fn answer_standard_io<F, Answered>(answer: F) -> ExitCode
where
  F: FnOnce(Handed) -> Answered,
  Answered: Future<Output = Result<Value, String>>,
{
  let said = match read_handed(std::io::stdin().lock()) {
    Ok(handed) => answer(handed).await,
    Err(why) => Err(why),
  };
  let written = said.and_then(|said| {
    serde_json::to_writer(std::io::stdout().lock(), &said)
      .map_err(|why| format!("the answer could not be written: {why}"))
  });

  match written {
    Ok(()) => ExitCode::SUCCESS,
    Err(why) => {
      eprintln!("{why}");
      ExitCode::FAILURE
    }
  }
}
