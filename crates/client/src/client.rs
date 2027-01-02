//! The client: one method for each route of `docs/openapi.json`.

use reqwest::{Client, Method, RequestBuilder, StatusCode, Url};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use credential::Credential;

use crate::types::*;

/// What a call came to short of the route's answer.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientFailure {
  /// The service answered with a failure: its status, and its error shape where it gave one.
  Answered {
    status: u16,
    answer: Option<ApiError>,
  },
  /// Nothing answered.
  Unreachable(String),
  /// The service answered in a shape the route does not give.
  Unreadable(String),
}

impl std::fmt::Display for ClientFailure {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::Answered {
        status,
        answer: Some(answer),
      } => write!(out, "the agency answered {status} {}: {}", answer.code, answer.error),
      Self::Answered {
        status,
        answer: None,
      } => write!(out, "the agency answered {status}"),
      Self::Unreachable(why) => write!(out, "the agency did not answer: {why}"),
      Self::Unreadable(why) => write!(out, "the agency's answer did not read: {why}"),
    }
  }
}

impl std::error::Error for ClientFailure {}

/// What a call answers.
pub type Answer<T> = Result<T, ClientFailure>;

/// The agency at one base address.
#[derive(Debug, Clone)]
pub struct AgencyClient {
  http: Client,
  base: Url,
  credential: Credential,
}

impl AgencyClient {
  /// The agency whose routes stand at `base`, called with `token`; `None` where the address does not read.
  pub fn new(base: &str, token: impl Into<String>) -> Result<Self, String> {
    let base = Url::parse(base).map_err(|why| format!("{base} is no address: {why}"))?;
    if base.cannot_be_a_base() {
      return Err(format!("{base} is no base address"));
    }
    // The road is the base's: the agency's socket where one answers beside the port of its address
    // on this machine, the address itself everywhere else.
    let http = bmo_app_transport::apply(Client::builder(), base.as_str())
      .build()
      .map_err(|why| format!("no HTTP client: {why}"))?;
    Ok(Self {
      http,
      base,
      credential: Credential::new("agency server", token),
    })
  }

  /// The same agency called with `old` as the token a call the agency refuses 401 or 403 under the token given is made
  /// once more under: the key an agency process calls under, with the control token the deployment still accepts
  /// behind it.
  pub fn with_old_token(mut self, old: Option<String>) -> Self {
    self.credential = self.credential.or_old(old);
    self
  }

  /// The same agency called through another HTTP client, such as one with a timeout of its own.
  pub fn with_http(mut self, http: Client) -> Self {
    self.http = http;
    self
  }

  fn request(&self, method: Method, segments: &[&str]) -> RequestBuilder {
    let mut url = self.base.clone();
    {
      let mut path = url.path_segments_mut().expect("the base takes a path");
      for segment in segments {
        path.push(segment);
      }
    }
    self.http.request(method, url)
  }

  async fn answered<T: DeserializeOwned>(&self, request: RequestBuilder) -> Answer<T> {
    let answer = self.sent(request).await?;
    let status = answer.status();
    let bytes = answer.bytes().await.map_err(|why| ClientFailure::Unreadable(why.to_string()))?;
    match status.as_u16() {
      // A route whose work goes on answers the member 202.
      200..=202 => serde_json::from_slice(&bytes).map_err(|why| ClientFailure::Unreadable(why.to_string())),
      other => Err(ClientFailure::Unreadable(format!("{other} where the member was due"))),
    }
  }

  /// One route's answer handed on as the service gave it, read into no type of this build. A caller that only
  /// passes the answer along, as a tool does, asks through this, so a build older or newer than the service's
  /// still answers what the service did: a field the service stopped or started giving fails nothing it saved.
  pub async fn relayed<B: Serialize + ?Sized>(
    &self,
    method: Method,
    segments: &[&str],
    body: Option<&B>,
  ) -> Answer<Value> {
    let request = self.request(method, segments);

    self
      .answered(match body {
        Some(body) => request.json(body),
        None => request,
      })
      .await
  }

  async fn sent(&self, request: RequestBuilder) -> Answer<reqwest::Response> {
    let answer = self
      .credential
      .send(request)
      .await
      .map_err(|why| ClientFailure::Unreachable(why.to_string()))?;
    if answer.status().is_success() {
      return Ok(answer);
    }
    let status = answer.status();
    let body = answer.bytes().await.unwrap_or_default();
    Err(ClientFailure::Answered {
      status: status.as_u16(),
      answer: serde_json::from_slice(&body).ok(),
    })
  }

  // A member, or none where the route answers 204 with no body.
  async fn maybe<T: DeserializeOwned>(&self, request: RequestBuilder) -> Answer<Option<T>> {
    let answer = self.sent(request).await?;
    let status = answer.status();
    let bytes = answer.bytes().await.map_err(|why| ClientFailure::Unreadable(why.to_string()))?;
    match status.as_u16() {
      204 => Ok(None),
      200 => serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|why| ClientFailure::Unreadable(why.to_string())),
      other => Err(ClientFailure::Unreadable(format!("{other} where the member or 204 was due"))),
    }
  }

  async fn nothing(&self, request: RequestBuilder) -> Answer<()> {
    let answer = self.sent(request).await?;
    match answer.status() {
      StatusCode::NO_CONTENT => Ok(()),
      status => Err(ClientFailure::Unreadable(format!("{status} where 204 was due"))),
    }
  }
}

// One query body for each route that takes one.

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteRepositoryQuery {
  /// The token the first call answered; without it the call removes nothing.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub confirmation: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamEventsQuery {
  /// a cursor: an id or a time in epoch milliseconds, as the route states
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// a comma-separated list
  #[serde(skip_serializing_if = "Option::is_none")]
  pub kinds: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListPromptDocumentsQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
  /// a comma-separated list
  #[serde(skip_serializing_if = "Option::is_none")]
  pub names: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListSessionsQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub scope: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub room_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListKeptRunsQuery {
  /// The run's name whose kept shells are read, every run's without it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub run: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListRunsQuery {
  /// true the runs still open, false the closed ones
  #[serde(skip_serializing_if = "Option::is_none")]
  pub live: Option<bool>,
  /// the search a run carried; answers every run that carried it, the other filters aside
  #[serde(skip_serializing_if = "Option::is_none")]
  pub search: Option<String>,
  /// a comma-separated list
  #[serde(skip_serializing_if = "Option::is_none")]
  pub names: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub room_id: Option<i64>,
  /// the round a chat send's context named
  #[serde(skip_serializing_if = "Option::is_none")]
  pub round: Option<String>,
  /// a run's id: the runs after it, nearest to it
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// a run's id: the runs before it
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  /// how many runs a page holds: 50 where none is named, at most 500
  #[serde(skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListLogLinesQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub run_id: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  /// a stage of the job's plan, counted from 1
  #[serde(skip_serializing_if = "Option::is_none")]
  pub stage: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
  /// a comma-separated list
  #[serde(skip_serializing_if = "Option::is_none")]
  pub kinds: Option<String>,
  /// a cursor: an id or a time in epoch milliseconds, as the route states
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// a cursor: an id or a time in epoch milliseconds, as the route states
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListExecutionsQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub open: Option<bool>,
  /// a cursor: an id or a time in epoch milliseconds, as the route states
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListOvertimeRequestsQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub open: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListBackgroundWorkQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub room_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadBackgroundWorkOutputQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub lines: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub all: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadBackgroundWorkLinesQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListReservationsQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub owner: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListPlacesQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub node_name: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub checkout: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListModelsQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub tier: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListRoadBlocksQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub worker_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GetFallbackQuery {
  /// true for only the accounts the caller holds owner on in the account service's relations
  #[serde(skip_serializing_if = "Option::is_none")]
  pub owned: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListAccountsQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub user_name: Option<String>,
  /// true for only the accounts the caller holds owner on in the account service's relations
  #[serde(skip_serializing_if = "Option::is_none")]
  pub owned: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadItemStatesQuery {
  /// the item numbers, a comma between each two, at most 500
  pub item_ids: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadPipelinesByNameQuery {
  /// the version to read; the latest where none is given
  #[serde(skip_serializing_if = "Option::is_none")]
  pub version: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadOwnedPipelinesByOwnerByNameQuery {
  /// the version to read; the latest where none is given
  #[serde(skip_serializing_if = "Option::is_none")]
  pub version: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GetUsageQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub group_by: Option<String>,
  /// a cursor: an id or a time in epoch milliseconds, as the route states
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// a cursor: an id or a time in epoch milliseconds, as the route states
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrgUnitRemovalQuery {
  /// the unit's company
  #[serde(skip_serializing_if = "Option::is_none")]
  pub company: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteRoomHoldingQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub dry_run: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListDeclarationsQuery {
  /// the unit whose declarations are read; none for the platform's
  #[serde(skip_serializing_if = "Option::is_none")]
  pub unit: Option<i64>,
  /// the service whose declarations are read, by the platform's own call alone
  #[serde(skip_serializing_if = "Option::is_none")]
  pub declared_by: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListAssignmentsQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub holder_name: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub worker_name: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub state: Option<String>,
  /// a cursor: an id or a time in epoch milliseconds, as the route states
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListJobsQuery {
  /// true the jobs starting or running, false every other
  #[serde(skip_serializing_if = "Option::is_none")]
  pub running: Option<bool>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub room_id: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub worker_name: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub holder_name: Option<String>,
  /// one state, or several comma-separated
  #[serde(skip_serializing_if = "Option::is_none")]
  pub state: Option<String>,
  /// a job's id: the jobs after it, nearest to it
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// a job's id: the jobs before it
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  /// how many jobs a page holds: 50 where none is named, at most 500
  #[serde(skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

impl AgencyClient {
  /// `GET /health`: Readiness and version.
  pub async fn get_health(&self) -> Answer<Health> {
    self.answered(self.request(Method::GET, &["health"])).await
  }

  /// `GET /quiet`: The work the server holds that the next server could not pick up.
  pub async fn get_quiet(&self) -> Answer<Quiet> {
    self.answered(self.request(Method::GET, &["quiet"])).await
  }

  /// `GET /events`: The agency's one stream.
  pub async fn stream_events(&self, query: &StreamEventsQuery) -> Answer<EventPage> {
    self
      .answered(
        self
          .request(Method::GET, &["events"])
          .query(query)
          .header(reqwest::header::ACCEPT, "application/json"),
      )
      .await
  }

  /// `GET /events` as the stream itself, its answer's body carrying the server-sent events as they are published.
  pub async fn open_events(&self, query: &StreamEventsQuery) -> Answer<reqwest::Response> {
    self
      .sent(
        self
          .request(Method::GET, &["events"])
          .query(query)
          .header(reqwest::header::ACCEPT, "text/event-stream"),
      )
      .await
  }

  /// `POST /events`: A process of the agency's own publishes an event.
  pub async fn create_events(&self, body: &PublishedEvent) -> Answer<PublishedEvent> {
    self.answered(self.request(Method::POST, &["events"]).json(body)).await
  }

  /// `GET /hooks`: The hook points and what is registered at each.
  pub async fn list_hooks(&self) -> Answer<HookPage> {
    self.answered(self.request(Method::GET, &["hooks"])).await
  }

  /// `PUT /hooks/{point}`: Register a downstream's URL at a hook point.
  pub async fn put_hook(&self, point: &str, body: &HookRegistration) -> Answer<Hook> {
    self.answered(self.request(Method::PUT, &["hooks", point]).json(body)).await
  }

  /// `DELETE /hooks/{point}`: Take a registration away.
  pub async fn delete_hook(&self, point: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["hooks", point])).await
  }

  /// `GET /prompt-documents`: Deployed prompt documents: base prompts, rulebooks, personas, agent definitions, system prompts.
  pub async fn list_prompt_documents(
    &self,
    query: &ListPromptDocumentsQuery,
  ) -> Answer<PromptDocumentPage> {
    self.answered(self.request(Method::GET, &["prompt-documents"]).query(query)).await
  }

  /// `GET /prompt-documents/{documentName}`: One prompt document with its version.
  pub async fn get_prompt_document(&self, document_name: &str) -> Answer<PromptDocument> {
    self.answered(self.request(Method::GET, &["prompt-documents", document_name])).await
  }

  /// `PATCH /prompt-documents/{documentName}`: Change a base prompt or its chooser.
  pub async fn change_prompt_document(
    &self,
    document_name: &str,
    body: &PromptDocumentChange,
  ) -> Answer<PromptDocument> {
    self
      .answered(self.request(Method::PATCH, &["prompt-documents", document_name]).json(body))
      .await
  }

  /// `POST /document-moves`: Word that session documents moved, so sessions read them again.
  pub async fn create_document_moves(&self, body: &DocumentMoveAsk) -> Answer<DocumentMove> {
    self.answered(self.request(Method::POST, &["document-moves"]).json(body)).await
  }

  /// `GET /sessions`: Every session, by agent or scope.
  pub async fn list_sessions(&self, query: &ListSessionsQuery) -> Answer<SessionPage> {
    self.answered(self.request(Method::GET, &["sessions"]).query(query)).await
  }

  /// `POST /sessions`: Start a session for an agent at a scope; a throwaway one is scope apart with boundMs and its own options. A run on a runner line (search, browse) is such a session naming the line and handing its instructions in whole as systemPrompt; it calls the upstreams it needs through their own MCP servers.
  pub async fn create_sessions(&self, body: &SessionStart) -> Answer<Session> {
    self.answered(self.request(Method::POST, &["sessions"]).json(body)).await
  }

  /// `GET /sessions/{sessionId}`: A session's state: provider, model, place, holder, why the prefix changed.
  pub async fn get_session(&self, session_id: &str) -> Answer<Session> {
    self.answered(self.request(Method::GET, &["sessions", session_id])).await
  }

  /// `GET /sessions/{sessionId}/streaming`: The block the session's answer is writing right now, as the model
  /// gateway counts it; none where no block is to be read.
  pub async fn get_session_streaming(&self, session_id: &str) -> Answer<Option<StreamingBlock>> {
    self.maybe(self.request(Method::GET, &["sessions", session_id, "streaming"])).await
  }

  /// `PATCH /sessions/{sessionId}`: Hand a session over to another holder.
  pub async fn change_session(&self, session_id: &str, body: &SessionChange) -> Answer<Session> {
    self.answered(self.request(Method::PATCH, &["sessions", session_id]).json(body)).await
  }

  /// `DELETE /sessions/{sessionId}`: End a session, or clear a room's session.
  pub async fn delete_session(&self, session_id: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["sessions", session_id])).await
  }

  /// `POST /sessions/{sessionId}/messages`: Send into a session and be answered with its end.
  pub async fn create_sessions_messages(&self, session_id: &str, body: &SendAsk) -> Answer<SendEnd> {
    self
      .answered(self.request(Method::POST, &["sessions", session_id, "messages"]).json(body))
      .await
  }

  /// `GET /sessions/{sessionId}/output`: What the session's current or last run has written so far.
  pub async fn get_sessions_output(&self, session_id: &str) -> Answer<RunOutput> {
    self.answered(self.request(Method::GET, &["sessions", session_id, "output"])).await
  }

  /// `POST /sessions/{sessionId}/interrupt`: Interrupt the run a session is carrying, or the send standing under a
  /// key.
  pub async fn create_sessions_interrupt(
    &self,
    session_id: &str,
    body: Option<&InterruptAsk>,
  ) -> Answer<RunInterrupted> {
    let request = self.request(Method::POST, &["sessions", session_id, "interrupt"]);

    self
      .answered(match body {
        Some(body) => request.json(body),
        None => request,
      })
      .await
  }

  /// `POST /sessions/{sessionId}/words`: Push words into a working run.
  pub async fn create_sessions_words(&self, session_id: &str, body: &SendWords) -> Answer<WordsTaken> {
    self
      .answered(self.request(Method::POST, &["sessions", session_id, "words"]).json(body))
      .await
  }

  /// `GET /sessions/{sessionId}/words`: The pushed words the run's program has not read.
  pub async fn get_sessions_words(&self, session_id: &str) -> Answer<WordsUnread> {
    self.answered(self.request(Method::GET, &["sessions", session_id, "words"])).await
  }

  /// `POST /sessions/{sessionId}/files`: Where the session's program opens a file of this machine.
  pub async fn create_sessions_files(
    &self,
    session_id: &str,
    body: &SessionFileAsk,
  ) -> Answer<SessionFilePlace> {
    self
      .answered(self.request(Method::POST, &["sessions", session_id, "files"]).json(body))
      .await
  }

  /// `GET /sessions/{sessionId}/files`: What the session's program wrote there.
  pub async fn get_sessions_files(
    &self,
    session_id: &str,
    query: &GetSessionsFilesQuery,
  ) -> Answer<SessionFileText> {
    self
      .answered(self.request(Method::GET, &["sessions", session_id, "files"]).query(query))
      .await
  }

  /// `POST /sessions/{sessionId}/answers`: Answer a question a run asked.
  pub async fn create_sessions_answers(
    &self,
    session_id: &str,
    body: &AnswerAsk,
  ) -> Answer<QuestionAnswer> {
    self
      .answered(self.request(Method::POST, &["sessions", session_id, "answers"]).json(body))
      .await
  }

  /// `POST /sessions/{sessionId}/folds`: Fold a session, compacting its context.
  pub async fn create_sessions_folds(&self, session_id: &str, body: &FoldAsk) -> Answer<Fold> {
    self
      .answered(self.request(Method::POST, &["sessions", session_id, "folds"]).json(body))
      .await
  }

  /// `POST /sessions/{sessionId}/first-words`: Ask a live talk's first words of the program beside its session.
  pub async fn create_sessions_first_words(
    &self,
    session_id: &str,
    body: &FirstWordsAsk,
  ) -> Answer<FirstWords> {
    self
      .answered(self.request(Method::POST, &["sessions", session_id, "first-words"]).json(body))
      .await
  }

  /// `POST /sessions/{sessionId}/rests`: Put a live talk's session to rest: its program and workspace are taken down once the rest span has passed with no talk standing in the room again, the session kept.
  pub async fn create_sessions_rests(&self, session_id: &str) -> Answer<SessionRest> {
    self.answered(self.request(Method::POST, &["sessions", session_id, "rests"])).await
  }

  /// `POST /typed-line-contexts`: The context the submit hook would add to a typed line.
  pub async fn make_typed_line_contexts(&self, body: &TypedLineContextAsk) -> Answer<TypedLineContext> {
    self.answered(self.request(Method::POST, &["typed-line-contexts"]).json(body)).await
  }

  /// `GET /runs`: Runs by search: live, recent, by agent, room, model, job, worker, names; with the tokens spent so far.
  pub async fn list_runs(&self, query: &ListRunsQuery) -> Answer<RunPage> {
    self.answered(self.request(Method::GET, &["runs"]).query(query)).await
  }

  /// `POST /runs`: Open a run in the ledger.
  pub async fn create_runs(&self, body: &RunOpen) -> Answer<Run> {
    self.answered(self.request(Method::POST, &["runs"]).json(body)).await
  }

  /// `GET /runs/{runId}`: One run, its clock bound among its fields.
  pub async fn get_run(&self, run_id: i64) -> Answer<Run> {
    self.answered(self.request(Method::GET, &["runs", &run_id.to_string()])).await
  }

  /// `PATCH /runs/{runId}`: Close a run, or stop it.
  pub async fn change_run(&self, run_id: i64, body: &RunClose) -> Answer<Run> {
    self
      .answered(self.request(Method::PATCH, &["runs", &run_id.to_string()]).json(body))
      .await
  }

  /// `GET /log-lines`: Log lines across runs: by run, job or agent, kinds, before or after.
  pub async fn list_log_lines(&self, query: &ListLogLinesQuery) -> Answer<LogLinePage> {
    self.answered(self.request(Method::GET, &["log-lines"]).query(query)).await
  }

  /// `POST /log-lines`: Add a line to a run's log: a note, a send record, a program's output.
  pub async fn create_log_lines(&self, body: &LogLineAsk) -> Answer<LogLine> {
    self.answered(self.request(Method::POST, &["log-lines"]).json(body)).await
  }

  /// `GET /executions`: Executions, latest first.
  pub async fn list_executions(&self, query: &ListExecutionsQuery) -> Answer<ExecutionPage> {
    self.answered(self.request(Method::GET, &["executions"]).query(query)).await
  }

  /// `POST /executions`: Launch a run's program in the agent host.
  pub async fn create_executions(&self, body: &ExecutionLaunch) -> Answer<Execution> {
    self.answered(self.request(Method::POST, &["executions"]).json(body)).await
  }

  /// `GET /executions/{executionId}`: One execution.
  pub async fn get_execution(&self, execution_id: i64) -> Answer<Execution> {
    self
      .answered(self.request(Method::GET, &["executions", &execution_id.to_string()]))
      .await
  }

  /// `PATCH /executions/{executionId}`: Cancel an execution or take the cancel back.
  pub async fn change_execution(
    &self,
    execution_id: &str,
    body: &ExecutionChange,
  ) -> Answer<ExecutionChanged> {
    self
      .answered(self.request(Method::PATCH, &["executions", execution_id]).json(body))
      .await
  }

  /// `GET /jobs/{jobId}/carried`: Whether the job pipeline carries a send of the job now.
  pub async fn get_job_carried(&self, job_id: i64) -> Answer<JobCarried> {
    self
      .answered(self.request(Method::GET, &["jobs", &job_id.to_string(), "carried"]))
      .await
  }

  /// `POST /job-hooks`: Ask the job pipeline at one of its hook points.
  pub async fn create_job_hooks(&self, body: &JobHookAsk) -> Answer<JobHookAnswered> {
    self.answered(self.request(Method::POST, &["job-hooks"]).json(body)).await
  }

  /// `GET /run-waits`: What each run waits on.
  pub async fn list_run_waits(&self) -> Answer<RunWaitList> {
    self.answered(self.request(Method::GET, &["run-waits"])).await
  }

  /// `GET /kept-runs`: The shells jobs left running past their ends.
  pub async fn list_kept_runs(&self, query: &ListKeptRunsQuery) -> Answer<KeptRunList> {
    self.answered(self.request(Method::GET, &["kept-runs"]).query(query)).await
  }

  /// `POST /asides`: Offer words to a run's working send.
  pub async fn create_asides(&self, body: &AsideAsk) -> Answer<AsideTaken> {
    self.answered(self.request(Method::POST, &["asides"]).json(body)).await
  }

  /// `POST /tool-calls`: Call one tool under a worker session of a job's run.
  pub async fn create_tool_calls(&self, body: &ToolCallAsk) -> Answer<ToolCalled> {
    self.answered(self.request(Method::POST, &["tool-calls"]).json(body)).await
  }

  /// `PUT /supply-choices/{agentName}`: Keep the supply a run was chosen.
  pub async fn put_supply_choice(&self, agent_name: &str, body: &SupplyChoice) -> Answer<()> {
    self
      .nothing(self.request(Method::PUT, &["supply-choices", agent_name]).json(body))
      .await
  }

  /// `GET /background-work`: The background work supervisors' programs still run.
  pub async fn list_background_work(&self, query: &ListBackgroundWorkQuery) -> Answer<BackgroundWorkPage> {
    self.answered(self.request(Method::GET, &["background-work"]).query(query)).await
  }

  /// `POST /background-work/{task}/stop`: Stop one task of a supervisor's background work.
  pub async fn stop_background_work(
    &self,
    task: &str,
    body: &BackgroundWorkStopAsk,
  ) -> Answer<BackgroundWorkStopped> {
    self
      .answered(self.request(Method::POST, &["background-work", task, "stop"]).json(body))
      .await
  }

  /// `GET /background-work/{task}/output`: What one task of a supervisor's background work has written.
  pub async fn read_background_work_output(
    &self,
    task: &str,
    query: &ReadBackgroundWorkOutputQuery,
  ) -> Answer<BackgroundWorkOutput> {
    self
      .answered(self.request(Method::GET, &["background-work", task, "output"]).query(query))
      .await
  }

  /// `GET /background-work/{task}/lines`: A background subagent's record as log lines.
  pub async fn read_background_work_lines(
    &self,
    task: &str,
    query: &ReadBackgroundWorkLinesQuery,
  ) -> Answer<AgentLogPage> {
    self
      .answered(self.request(Method::GET, &["background-work", task, "lines"]).query(query))
      .await
  }

  /// `GET /overtime-requests`: Runs asking for more time.
  pub async fn list_overtime_requests(
    &self,
    query: &ListOvertimeRequestsQuery,
  ) -> Answer<OvertimeRequestPage> {
    self.answered(self.request(Method::GET, &["overtime-requests"]).query(query)).await
  }

  /// `PATCH /overtime-requests/{requestId}`: Answer an overtime request.
  pub async fn change_overtime_request(
    &self,
    request_id: i64,
    body: &OvertimeAnswer,
  ) -> Answer<OvertimeRequest> {
    self
      .answered(self.request(Method::PATCH, &["overtime-requests", &request_id.to_string()]).json(body))
      .await
  }

  /// `GET /stop-marks/{jobId}`: Why a job is to stop, if it is.
  pub async fn get_stop_mark(&self, job_id: i64) -> Answer<StopMark> {
    self.answered(self.request(Method::GET, &["stop-marks", &job_id.to_string()])).await
  }

  /// `PUT /stop-marks/{jobId}`: Mark a job to stop.
  pub async fn put_stop_mark(&self, job_id: i64, body: &StopMarkAsk) -> Answer<StopMark> {
    self
      .answered(self.request(Method::PUT, &["stop-marks", &job_id.to_string()]).json(body))
      .await
  }

  /// `DELETE /stop-marks/{jobId}`: Clear a job's stop mark.
  pub async fn delete_stop_mark(&self, job_id: i64) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["stop-marks", &job_id.to_string()])).await
  }

  /// `GET /reservations`: Held seat reservations.
  pub async fn list_reservations(&self, query: &ListReservationsQuery) -> Answer<ReservationPage> {
    self.answered(self.request(Method::GET, &["reservations"]).query(query)).await
  }

  /// `POST /reservations`: Reserve seats for an owner.
  pub async fn create_reservations(&self, body: &ReservationAsk) -> Answer<Reservation> {
    self.answered(self.request(Method::POST, &["reservations"]).json(body)).await
  }

  /// `PATCH /reservations/{token}`: Release a reservation with its outcome.
  pub async fn change_reservation(&self, token: &str, body: &ReservationChange) -> Answer<Reservation> {
    self.answered(self.request(Method::PATCH, &["reservations", token]).json(body)).await
  }

  /// `GET /places`: Branch places, by node and checkout.
  pub async fn list_places(&self, query: &ListPlacesQuery) -> Answer<PlacePage> {
    self.answered(self.request(Method::GET, &["places"]).query(query)).await
  }

  /// `POST /places`: Take a branch place and its folder.
  pub async fn create_places(&self, body: &PlaceAsk) -> Answer<Place> {
    self.answered(self.request(Method::POST, &["places"]).json(body)).await
  }

  /// `GET /places/{placeId}`: One place.
  pub async fn get_place(&self, place_id: &str) -> Answer<Place> {
    self.answered(self.request(Method::GET, &["places", place_id])).await
  }

  /// `PATCH /places/{placeId}`: Prepare, remember or retire a place, or record its last write.
  pub async fn change_place(&self, place_id: &str, body: &PlaceChange) -> Answer<Place> {
    self.answered(self.request(Method::PATCH, &["places", place_id]).json(body)).await
  }

  /// `GET /providers`: Providers in walk order.
  pub async fn list_providers(&self) -> Answer<ProviderPage> {
    self.answered(self.request(Method::GET, &["providers"])).await
  }

  /// `GET /providers/{providerName}`: One provider.
  pub async fn get_provider(&self, provider_name: &str) -> Answer<Provider> {
    self.answered(self.request(Method::GET, &["providers", provider_name])).await
  }

  /// `PATCH /providers/{providerName}`: Change a provider.
  pub async fn change_provider(&self, provider_name: &str, body: &ProviderChange) -> Answer<Provider> {
    self
      .answered(self.request(Method::PATCH, &["providers", provider_name]).json(body))
      .await
  }

  /// `POST /peak-hours`: Add a window of peak hours; a platform administrator's alone.
  pub async fn add_peak_hours(&self, body: &PeakHoursWrite) -> Answer<PeakHours> {
    self.answered(self.request(Method::POST, &["peak-hours"]).json(body)).await
  }

  /// `PUT /peak-hours/{id}`: Write a window anew; a platform administrator's alone.
  pub async fn change_peak_hours(&self, id: i64, body: &PeakHoursWrite) -> Answer<PeakHours> {
    let id = id.to_string();

    self.answered(self.request(Method::PUT, &["peak-hours", &id]).json(body)).await
  }

  /// `DELETE /peak-hours/{id}`: Remove a window; a platform administrator's alone.
  pub async fn remove_peak_hours(&self, id: i64) -> Answer<()> {
    let id = id.to_string();

    self.nothing(self.request(Method::DELETE, &["peak-hours", &id])).await
  }

  /// `GET /gateway-members`: The gateway's members, each with its road, label and owner.
  pub async fn list_gateway_members(&self) -> Answer<GatewayMemberPage> {
    self.answered(self.request(Method::GET, &["gateway-members"])).await
  }

  /// `PATCH /gateway-members/{memberName}`: Set or take away a member's owner.
  pub async fn change_gateway_member(
    &self,
    member_name: &str,
    body: &GatewayMemberChange,
  ) -> Answer<GatewayMember> {
    self
      .answered(self.request(Method::PATCH, &["gateway-members", member_name]).json(body))
      .await
  }

  /// `GET /models`: Registered models, by provider or tier.
  pub async fn list_models(&self, query: &ListModelsQuery) -> Answer<ModelPage> {
    self.answered(self.request(Method::GET, &["models"]).query(query)).await
  }

  /// `POST /models`: Register a model.
  pub async fn create_models(&self, body: &ModelChange) -> Answer<Model> {
    self.answered(self.request(Method::POST, &["models"]).json(body)).await
  }

  /// `GET /models/{modelKey}`: One model and its health.
  pub async fn get_model(&self, model_key: &str) -> Answer<Model> {
    self.answered(self.request(Method::GET, &["models", model_key])).await
  }

  /// `PATCH /models/{modelKey}`: Change a model's registration.
  pub async fn change_model(&self, model_key: &str, body: &ModelChange) -> Answer<Model> {
    self.answered(self.request(Method::PATCH, &["models", model_key]).json(body)).await
  }

  /// `DELETE /models/{modelKey}`: Take a model's registration away.
  pub async fn delete_model(&self, model_key: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["models", model_key])).await
  }

  /// `PUT /models/{modelKey}/addresses/{node}`: Set one address of a model's registration.
  pub async fn set_model_address(
    &self,
    model_key: &str,
    node: &str,
    body: &ModelAddressAsk,
  ) -> Answer<Model> {
    self
      .answered(self.request(Method::PUT, &["models", model_key, "addresses", node]).json(body))
      .await
  }

  /// `GET /model-catalogue`: The model files the deployment's engines serve, and each engine's latest
  /// choice.
  pub async fn list_model_catalogue(&self) -> Answer<ModelCatalogueView> {
    self.answered(self.request(Method::GET, &["model-catalogue"])).await
  }

  /// `POST /model-catalogue`: Save or remove an entry, or choose one for its engine.
  pub async fn change_model_catalogue(&self, body: &ModelCatalogueChange) -> Answer<ModelCatalogueView> {
    self.answered(self.request(Method::POST, &["model-catalogue"]).json(body)).await
  }

  /// `POST /pin-checks`: Read a worker pin value: auto, a provider, or a provider's model.
  pub async fn make_pin_checks(&self, body: &PinCheckAsk) -> Answer<PinCheck> {
    self.answered(self.request(Method::POST, &["pin-checks"]).json(body)).await
  }

  /// `GET /fallback`: The fallback roads and whether the fallback is answering.
  pub async fn get_fallback(&self, query: &GetFallbackQuery) -> Answer<Fallback> {
    self.answered(self.request(Method::GET, &["fallback"]).query(query)).await
  }

  /// `PATCH /fallback`: Change the fallback roads.
  pub async fn change_fallback(&self, body: &FallbackChange) -> Answer<Fallback> {
    self.answered(self.request(Method::PATCH, &["fallback"]).json(body)).await
  }

  /// `POST /item-filings`: File an item in the job service for the send an agent is carrying now.
  pub async fn create_item_filings(&self, body: &ItemFilingAsk) -> Answer<ItemFiled> {
    self.answered(self.request(Method::POST, &["item-filings"]).json(body)).await
  }

  /// `POST /item-rewrites`: Put a further instruction on an item filed already, for the send an agent is carrying
  /// now: its own words rewritten and this send's messages added to its conversation, in one save.
  pub async fn create_item_rewrites(&self, body: &ItemRewriteAsk) -> Answer<ItemRewritten> {
    self.answered(self.request(Method::POST, &["item-rewrites"]).json(body)).await
  }

  /// `GET /item-states`: Where each item named stands on its whole road: one kebab-case code, and the facts of that
  /// state.
  pub async fn read_item_states(&self, query: &ReadItemStatesQuery) -> Answer<ItemStates> {
    self.answered(self.request(Method::GET, &["item-states"]).query(query)).await
  }

  /// `POST /job-stops`: Stop a job, by its id or by its item, for the send an agent is carrying now.
  pub async fn create_job_stops(&self, body: &JobStopAsk) -> Answer<Job> {
    self.answered(self.request(Method::POST, &["job-stops"]).json(body)).await
  }

  /// `POST /job-moves`: Change the seat one stage of a running job runs on, for the send an agent is carrying now.
  pub async fn create_job_moves(&self, body: &JobMoveAsk) -> Answer<JobMoved> {
    self.answered(self.request(Method::POST, &["job-moves"]).json(body)).await
  }

  /// `GET /pipelines`: The job pipelines that stand, and the one a job runs where its item names none.
  pub async fn list_pipelines(&self) -> Answer<PipelineList> {
    self.answered(self.request(Method::GET, &["pipelines"])).await
  }

  /// `POST /pipelines`: Define a job pipeline as a graph of nodes and edges, checked before it is written.
  pub async fn create_pipelines(&self, body: &PipelineCreate) -> Answer<PipelineRecord> {
    self.answered(self.request(Method::POST, &["pipelines"]).json(body)).await
  }

  /// `GET /pipelines/{name}`: One pipeline's definition, its latest version or the one asked for.
  pub async fn read_pipelines_by_name(
    &self,
    name: &str,
    query: &ReadPipelinesByNameQuery,
  ) -> Answer<PipelineRecord> {
    self.answered(self.request(Method::GET, &["pipelines", name]).query(query)).await
  }

  /// `PUT /pipelines/{name}`: Write a pipeline's next version.
  pub async fn change_pipelines_by_name(
    &self,
    name: &str,
    body: &PipelineChange,
  ) -> Answer<PipelineRecord> {
    self.answered(self.request(Method::PUT, &["pipelines", name]).json(body)).await
  }

  /// `DELETE /pipelines/{name}`: Remove a pipeline, keeping its versions.
  pub async fn delete_pipelines_by_name(&self, name: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["pipelines", name])).await
  }

  /// `GET /owned-pipelines/{owner}`: The pipelines an owner's jobs can run, and the owner's default.
  pub async fn read_owned_pipelines_by_owner(&self, owner: &str) -> Answer<OwnedPipelineList> {
    self.answered(self.request(Method::GET, &["owned-pipelines", owner])).await
  }

  /// `PATCH /owned-pipelines/{owner}`: Name or take back the owner's default pipeline.
  pub async fn change_owned_pipelines_by_owner(
    &self,
    owner: &str,
    body: &OwnedPipelineDefaultChange,
  ) -> Answer<OwnedPipelineList> {
    self.answered(self.request(Method::PATCH, &["owned-pipelines", owner]).json(body)).await
  }

  /// `POST /owned-pipelines/{owner}`: Define a pipeline of the owner's own.
  pub async fn create_owned_pipelines_by_owner(
    &self,
    owner: &str,
    body: &PipelineCreate,
  ) -> Answer<PipelineRecord> {
    self.answered(self.request(Method::POST, &["owned-pipelines", owner]).json(body)).await
  }

  /// `DELETE /owned-pipelines/{owner}`: Remove every pipeline of the owner's and the owner's default.
  pub async fn delete_owned_pipelines_by_owner(&self, owner: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["owned-pipelines", owner])).await
  }

  /// `GET /owned-pipelines/{owner}/{name}`: The owner's pipeline of a name, else the shared one.
  pub async fn read_owned_pipelines_by_owner_by_name(
    &self,
    owner: &str,
    name: &str,
    query: &ReadOwnedPipelinesByOwnerByNameQuery,
  ) -> Answer<OwnedPipelineRecord> {
    self
      .answered(self.request(Method::GET, &["owned-pipelines", owner, name]).query(query))
      .await
  }

  /// `PUT /owned-pipelines/{owner}/{name}`: Write the next version of a pipeline of the owner's own.
  pub async fn change_owned_pipelines_by_owner_by_name(
    &self,
    owner: &str,
    name: &str,
    body: &PipelineChange,
  ) -> Answer<PipelineRecord> {
    self
      .answered(self.request(Method::PUT, &["owned-pipelines", owner, name]).json(body))
      .await
  }

  /// `DELETE /owned-pipelines/{owner}/{name}`: Remove a pipeline of the owner's own.
  pub async fn delete_owned_pipelines_by_owner_by_name(&self, owner: &str, name: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["owned-pipelines", owner, name])).await
  }

  /// `GET /work-checks`: The checks run when a coder says the work is done.
  pub async fn list_work_checks(&self) -> Answer<WorkCheckList> {
    self.answered(self.request(Method::GET, &["work-checks"])).await
  }

  /// `POST /work-checks`: Add a check; a platform administrator's alone.
  pub async fn create_work_checks(&self, body: &WorkCheckCreate) -> Answer<WorkCheck> {
    self.answered(self.request(Method::POST, &["work-checks"]).json(body)).await
  }

  /// `PUT /work-checks/{name}`: Write a check's content over; a platform administrator's alone.
  pub async fn change_work_checks_by_name(&self, name: &str, body: &WorkCheckChange) -> Answer<WorkCheck> {
    self.answered(self.request(Method::PUT, &["work-checks", name]).json(body)).await
  }

  /// `DELETE /work-checks/{name}`: Remove a check, a seeded one included; a platform administrator's alone.
  pub async fn delete_work_checks_by_name(&self, name: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["work-checks", name])).await
  }

  /// `PUT /pipeline-default`: Name the pipeline a job runs where its item names none.
  pub async fn put_pipeline_default(&self, body: &PipelineDefaultChange) -> Answer<PipelineDefaultChange> {
    self.answered(self.request(Method::PUT, &["pipeline-default"]).json(body)).await
  }

  /// `POST /job-reviews`: Examine a job's report under review, for the send an agent is carrying now.
  pub async fn create_job_reviews(&self, body: &JobReviewAsk) -> Answer<JobReviewed> {
    self.answered(self.request(Method::POST, &["job-reviews"]).json(body)).await
  }

  /// `POST /overrun-closings`: Close an overrun a supervisor was warned of, for the send it is carrying now.
  pub async fn create_overrun_closings(&self, body: &OverrunCloseAsk) -> Answer<OverrunClosed> {
    self.answered(self.request(Method::POST, &["overrun-closings"]).json(body)).await
  }

  /// `GET /road-blocks`: Roads blocked now, by model or worker; none means open.
  pub async fn list_road_blocks(&self, query: &ListRoadBlocksQuery) -> Answer<RoadBlockPage> {
    self.answered(self.request(Method::GET, &["road-blocks"]).query(query)).await
  }

  /// `POST /road-blocks`: Block a road until a time.
  pub async fn create_road_blocks(&self, body: &RoadBlockAsk) -> Answer<RoadBlock> {
    self.answered(self.request(Method::POST, &["road-blocks"]).json(body)).await
  }

  /// `DELETE /road-blocks/{blockId}`: Open a road again.
  pub async fn delete_road_block(&self, block_id: i64) -> Answer<()> {
    self
      .nothing(self.request(Method::DELETE, &["road-blocks", &block_id.to_string()]))
      .await
  }

  /// `GET /launch-room`: Whether a launch may start, why not, and the jobs and browsers running.
  pub async fn get_launch_room(&self) -> Answer<LaunchRoom> {
    self.answered(self.request(Method::GET, &["launch-room"])).await
  }

  /// `PATCH /launch-room`: Record that launches are held, and why.
  pub async fn change_launch_room(&self, body: &LaunchHeldAsk) -> Answer<LaunchRoom> {
    self.answered(self.request(Method::PATCH, &["launch-room"]).json(body)).await
  }

  /// `GET /queue/standing`: The queue as the last minute pass read it, each subject with why it does not start.
  pub async fn get_queue_standing(&self) -> Answer<QueueStanding> {
    self.answered(self.request(Method::GET, &["queue", "standing"])).await
  }

  /// `GET /accounts`: Accounts: held, home, usage window, rest.
  pub async fn list_accounts(&self, query: &ListAccountsQuery) -> Answer<AccountPage> {
    self.answered(self.request(Method::GET, &["accounts"]).query(query)).await
  }

  /// `GET /personal-supply`: A person's own gateway keys, or each person's roads for the administrator.
  pub async fn list_personal_supply(&self) -> Answer<PersonalSupplyPage> {
    self.answered(self.request(Method::GET, &["personal-supply"])).await
  }

  /// `POST /personal-supply`: Add a key of the signed-in person's for a gateway road.
  pub async fn create_personal_supply(&self, body: &PersonalSupplyAsk) -> Answer<PersonalSupplyKey> {
    self.answered(self.request(Method::POST, &["personal-supply"]).json(body)).await
  }

  /// `PATCH /personal-supply/{supplyId}`: Change one of the person's keys: its place or its switch.
  pub async fn change_personal_supply(
    &self,
    supply_id: i64,
    body: &PersonalSupplyChange,
  ) -> Answer<PersonalSupplyKey> {
    self
      .answered(self.request(Method::PATCH, &["personal-supply", &supply_id.to_string()]).json(body))
      .await
  }

  /// `DELETE /personal-supply/{supplyId}`: Remove one of the person's keys.
  pub async fn delete_personal_supply(&self, supply_id: i64) -> Answer<()> {
    self
      .nothing(self.request(Method::DELETE, &["personal-supply", &supply_id.to_string()]))
      .await
  }

  /// `GET /usage-sources`: The signed-in person's own usage sources with their last readings.
  pub async fn list_usage_sources(&self) -> Answer<UsageSourcePage> {
    self.answered(self.request(Method::GET, &["usage-sources"])).await
  }

  /// `POST /usage-sources`: Add a usage source of the signed-in person's.
  pub async fn create_usage_source(&self, body: &UsageSourceAsk) -> Answer<UsageSource> {
    self.answered(self.request(Method::POST, &["usage-sources"]).json(body)).await
  }

  /// `PATCH /usage-sources/{sourceId}`: Change one of the person's usage sources.
  pub async fn change_usage_source(&self, source_id: i64, body: &UsageSourceChange) -> Answer<UsageSource> {
    self
      .answered(self.request(Method::PATCH, &["usage-sources", &source_id.to_string()]).json(body))
      .await
  }

  /// `DELETE /usage-sources/{sourceId}`: Remove one of the person's usage sources.
  pub async fn delete_usage_source(&self, source_id: i64) -> Answer<()> {
    self
      .nothing(self.request(Method::DELETE, &["usage-sources", &source_id.to_string()]))
      .await
  }

  /// `GET /personal-models`: The signed-in person's own local AIs.
  pub async fn list_personal_models(&self) -> Answer<PersonalModels> {
    self.answered(self.request(Method::GET, &["personal-models"])).await
  }

  /// `PUT /personal-models/{name}`: Add or change a local AI of the signed-in person's own.
  pub async fn put_personal_model(&self, name: &str, body: &PersonalModelAsk) -> Answer<PersonalModel> {
    self.answered(self.request(Method::PUT, &["personal-models", name]).json(body)).await
  }

  /// `PATCH /personal-models/{name}`: Turn one of the person's local AIs on or off.
  pub async fn change_personal_model(
    &self,
    name: &str,
    body: &PersonalModelChange,
  ) -> Answer<PersonalModel> {
    self.answered(self.request(Method::PATCH, &["personal-models", name]).json(body)).await
  }

  /// `DELETE /personal-models/{name}`: Remove one of the person's local AIs.
  pub async fn delete_personal_model(&self, name: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["personal-models", name])).await
  }

  /// `POST /supply-test`: Test whether a supply source of a road answers now.
  pub async fn test_supply(&self, body: &SupplyTestAsk) -> Answer<SupplyTested> {
    self.answered(self.request(Method::POST, &["supply-test"]).json(body)).await
  }

  /// `POST /people/{user}/off-boarding`: Switch a person's supply off and revoke their call key.
  pub async fn off_board_person(&self, user: i64) -> Answer<OffBoarded> {
    self
      .answered(self.request(Method::POST, &["people", &user.to_string(), "off-boarding"]))
      .await
  }

  /// `GET /owners/{account}/removal`: Count what removing a login account for good would take, changing nothing.
  pub async fn count_owner_removal(&self, account: i64) -> Answer<RemovalCounts> {
    self
      .answered(self.request(Method::GET, &["owners", &account.to_string(), "removal"]))
      .await
  }

  /// `DELETE /owners/{account}`: Remove everything agency keeps of a login account, for good.
  pub async fn remove_owner(&self, account: i64) -> Answer<RemovalDone> {
    self.answered(self.request(Method::DELETE, &["owners", &account.to_string()])).await
  }

  /// `GET /org-units/{unit}/removal`: Count what removing an organisation unit for good would take, changing
  /// nothing.
  pub async fn count_org_unit_removal(
    &self,
    unit: i64,
    query: &OrgUnitRemovalQuery,
  ) -> Answer<RemovalCounts> {
    self
      .answered(self.request(Method::GET, &["org-units", &unit.to_string(), "removal"]).query(query))
      .await
  }

  /// `DELETE /org-units/{unit}`: Remove everything agency keeps of an organisation unit, for good.
  pub async fn remove_org_unit(&self, unit: i64, query: &OrgUnitRemovalQuery) -> Answer<RemovalDone> {
    self
      .answered(self.request(Method::DELETE, &["org-units", &unit.to_string()]).query(query))
      .await
  }

  /// `PATCH /accounts/{accountId}`: Record an account's usage and its rest.
  pub async fn change_account(&self, account_id: &str, body: &AccountUsage) -> Answer<Account> {
    self.answered(self.request(Method::PATCH, &["accounts", account_id]).json(body)).await
  }

  /// `GET /rest`: Whether the deployment rests, until when, of what kind.
  pub async fn get_rest(&self) -> Answer<Rest> {
    self.answered(self.request(Method::GET, &["rest"])).await
  }

  /// `PATCH /rest`: Set the rest, or clear a rest that has passed.
  pub async fn change_rest(&self, body: &RestAsk) -> Answer<Rest> {
    self.answered(self.request(Method::PATCH, &["rest"]).json(body)).await
  }

  /// `DELETE /rest`: End the rest by hand.
  pub async fn end_rest(&self) -> Answer<Rest> {
    self.answered(self.request(Method::DELETE, &["rest"])).await
  }

  /// `GET /usage`: Usage by model, agent, user or room over a span, with session contexts.
  pub async fn get_usage(&self, query: &GetUsageQuery) -> Answer<Usage> {
    self.answered(self.request(Method::GET, &["usage"]).query(query)).await
  }

  /// `GET /settings`: The agency's own switches: keepalive, downgrade return.
  pub async fn get_settings(&self) -> Answer<Settings> {
    self.answered(self.request(Method::GET, &["settings"])).await
  }

  /// `PATCH /settings`: Change the agency's switches.
  pub async fn change_settings(&self, body: &SettingsAsk) -> Answer<Settings> {
    self.answered(self.request(Method::PATCH, &["settings"]).json(body)).await
  }

  /// `GET /repositories/{repositoryName}/definition`: The worker's agent definition: trailer, handoff.
  pub async fn get_workers_definition(&self, worker_name: &str) -> Answer<WorkerDefinition> {
    self
      .answered(self.request(Method::GET, &["repositories", worker_name, "definition"]))
      .await
  }

  /// `GET /repositories/{repositoryName}/workbench`: The worker's workbench and scratch folders.
  pub async fn get_workers_workbench(&self, worker_name: &str) -> Answer<Workbench> {
    self
      .answered(self.request(Method::GET, &["repositories", worker_name, "workbench"]))
      .await
  }

  /// `DELETE /repositories/{repositoryName}/servers`: Take down what the ended runs in the checkout left running.
  pub async fn delete_workers_servers(&self, worker_name: &str) -> Answer<()> {
    self
      .nothing(self.request(Method::DELETE, &["repositories", worker_name, "servers"]))
      .await
  }

  /// `POST /prefix-checks`: Which of these files are in a worker's session prefix.
  pub async fn make_prefix_checks(&self, body: &PrefixCheckAsk) -> Answer<PrefixCheck> {
    self.answered(self.request(Method::POST, &["prefix-checks"]).json(body)).await
  }

  /// `GET /room-holdings/{roomId}`: What the agency holds of a room.
  pub async fn get_room_holding(&self, room_id: i64) -> Answer<RoomHolding> {
    self.answered(self.request(Method::GET, &["room-holdings", &room_id.to_string()])).await
  }

  /// `DELETE /room-holdings/{roomId}`: Let a room's data go; dryRun says what would go.
  pub async fn delete_room_holding(&self, room_id: i64, query: &DeleteRoomHoldingQuery) -> Answer<()> {
    self
      .nothing(self.request(Method::DELETE, &["room-holdings", &room_id.to_string()]).query(query))
      .await
  }

  /// `POST /room-moves`: Move what names a room to another room's number, its messages' numbers with it.
  pub async fn make_room_move(&self, body: &RoomMoveAsk) -> Answer<RoomMoved> {
    self.answered(self.request(Method::POST, &["room-moves"]).json(body)).await
  }

  /// `GET /assignments`: Worker assignments, by holder, worker or state.
  pub async fn list_assignments(&self, query: &ListAssignmentsQuery) -> Answer<AssignmentPage> {
    self.answered(self.request(Method::GET, &["assignments"]).query(query)).await
  }

  /// `POST /assignments`: Assign a worker to an item for the harness holding it: the agency picks the worker from the item's content and the assignee it names, and holds it until the job starts or the hold runs out.
  pub async fn create_assignments(&self, body: &AssignWorker) -> Answer<Assignment> {
    self.answered(self.request(Method::POST, &["assignments"]).json(body)).await
  }

  /// `POST /role-agents/{agentName}/copies`: Copy a seat into a place under its owner, answering the copy already there where one stands.
  pub async fn create_role_agent_copies(
    &self,
    agent_name: &str,
    body: &RoleAgentCopyAsk,
  ) -> Answer<RoleAgent> {
    self
      .answered(self.request(Method::POST, &["role-agents", agent_name, "copies"]).json(body))
      .await
  }

  /// `POST /role-agents/{agentName}/roads`: Add one road to an agent's list, at a position.
  pub async fn create_role_agent_roads(&self, agent_name: &str, body: &RoadAdd) -> Answer<RoleAgent> {
    self
      .answered(self.request(Method::POST, &["role-agents", agent_name, "roads"]).json(body))
      .await
  }

  /// `PATCH /role-agents/{agentName}/roads/{position}`: Change one road of an agent's list.
  pub async fn update_role_agent_road(
    &self,
    agent_name: &str,
    position: i64,
    body: &RoadChange,
  ) -> Answer<RoleAgent> {
    let position = position.to_string();

    self
      .answered(self.request(Method::PATCH, &["role-agents", agent_name, "roads", &position]).json(body))
      .await
  }

  /// `DELETE /role-agents/{agentName}/roads/{position}`: Remove one road of an agent's list.
  pub async fn delete_role_agent_road(&self, agent_name: &str, position: i64) -> Answer<RoleAgent> {
    let position = position.to_string();

    self
      .answered(self.request(Method::DELETE, &["role-agents", agent_name, "roads", &position]))
      .await
  }

  /// `POST /role-agents/{agentName}/roads/{position}/move`: Move one road of an agent's list to another position.
  pub async fn create_role_agent_road_move(
    &self,
    agent_name: &str,
    position: i64,
    body: &FallbackMove,
  ) -> Answer<RoleAgent> {
    let position = position.to_string();

    self
      .answered(
        self
          .request(Method::POST, &["role-agents", agent_name, "roads", &position, "move"])
          .json(body),
      )
      .await
  }

  /// `GET /declarations`: The declarations of a unit, of the platform where none is named, or of a service.
  pub async fn list_declarations(&self, query: &ListDeclarationsQuery) -> Answer<Declarations> {
    self.answered(self.request(Method::GET, &["declarations"]).query(query)).await
  }

  /// `POST /declarations`: Declare an agent for a unit's people or the platform's, or for a service that brings it.
  pub async fn create_declaration(&self, body: &DeclarationAsk) -> Answer<RoleAgent> {
    self.answered(self.request(Method::POST, &["declarations"]).json(body)).await
  }

  /// `PATCH /declarations/{declarationName}`: Change any field of a declaration, laid on the agents given of it where it is fixed.
  pub async fn change_declaration(
    &self,
    declaration_name: &str,
    body: &RoleAgentChange,
  ) -> Answer<RoleAgent> {
    self
      .answered(self.request(Method::PATCH, &["declarations", declaration_name]).json(body))
      .await
  }

  /// `DELETE /declarations/{declarationName}`: Remove a declaration; the agents given of it stand on as their people's own, or go with it where a service brought it.
  pub async fn remove_declaration(&self, declaration_name: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["declarations", declaration_name])).await
  }

  /// `POST /declarations/{declarationName}/seats`: Give a service's declaration a seat for an account, answering the seat already there where one stands.
  pub async fn declaration_seat(
    &self,
    declaration_name: &str,
    body: &DeclarationSeatAsk,
  ) -> Answer<RoleAgent> {
    self
      .answered(self.request(Method::POST, &["declarations", declaration_name, "seats"]).json(body))
      .await
  }

  /// `POST /borrowings`: Lend a running job a free checkout of another repository on its own machine.
  pub async fn create_borrowings(&self, body: &BorrowAsk) -> Answer<Borrowing> {
    self.answered(self.request(Method::POST, &["borrowings"]).json(body)).await
  }

  /// `POST /work-done`: Say, from a running job, that the step its send works is done.
  pub async fn create_work_done(&self, body: &WorkDoneAsk) -> Answer<WorkDone> {
    self.answered(self.request(Method::POST, &["work-done"]).json(body)).await
  }

  /// `GET /assignments/{assignmentId}`: One assignment.
  pub async fn read_assignments_by_assignment_id(&self, assignment_id: i64) -> Answer<Assignment> {
    self
      .answered(self.request(Method::GET, &["assignments", &assignment_id.to_string()]))
      .await
  }

  /// `PATCH /assignments/{assignmentId}`: Release an assignment, or hold it longer.
  pub async fn change_assignments_by_assignment_id(
    &self,
    assignment_id: i64,
    body: &AssignmentChange,
  ) -> Answer<Assignment> {
    self
      .answered(self.request(Method::PATCH, &["assignments", &assignment_id.to_string()]).json(body))
      .await
  }

  /// `GET /jobs`: Jobs: recent, by room, by worker, by holder, running.
  pub async fn list_jobs(&self, query: &ListJobsQuery) -> Answer<JobPage> {
    self.answered(self.request(Method::GET, &["jobs"]).query(query)).await
  }

  /// `POST /jobs`: Run an item on its assigned worker: the harness hands over the item's content and the lease it holds, and the agency launches the worker's session on it. The agency calls nothing of the job service.
  pub async fn create_jobs(&self, body: &RunJob) -> Answer<Job> {
    self.answered(self.request(Method::POST, &["jobs"]).json(body)).await
  }

  /// `POST /github/deliveries`: One GitHub delivery of a pull request event, its body as GitHub sent it; the
  /// gateway hands its `X-GitHub-Event` and `X-Hub-Signature-256` headers on with it.
  pub async fn create_github_deliveries(&self, body: &serde_json::Value) -> Answer<GithubDeliveryTaken> {
    self.answered(self.request(Method::POST, &["github", "deliveries"]).json(body)).await
  }

  /// `POST /agent-answers`: One OpenAI chat completion answered by the agent its model `agent:<name>` names,
  /// on its roads.
  pub async fn create_agent_answers(&self, body: &serde_json::Value) -> Answer<serde_json::Value> {
    self.answered(self.request(Method::POST, &["agent-answers"]).json(body)).await
  }

  /// `GET /agent-answers/{name}`: The provider and model the agent of a name would answer on now, or why none
  /// would.
  pub async fn get_agent_answers(&self, name: &str) -> Answer<serde_json::Value> {
    self.answered(self.request(Method::GET, &["agent-answers", name])).await
  }

  /// `GET /agent-functions`: Every feature an agent is picked for, and how each stands.
  pub async fn get_agent_functions(&self) -> Answer<AgentFunctionList> {
    self.answered(self.request(Method::GET, &["agent-functions"])).await
  }

  /// `PUT /agent-functions/{name}`: The agent of one feature picked, switched off or left to the default.
  pub async fn put_agent_functions(&self, name: &str, body: &AgentFunctionChange) -> Answer<AgentFunction> {
    self.answered(self.request(Method::PUT, &["agent-functions", name]).json(body)).await
  }

  /// `POST /translation-runs`: Translate one text on the translator runner's road, answered whole.
  pub async fn create_translation_runs(&self, body: &TranslationRunAsk) -> Answer<TranslationRun> {
    self.answered(self.request(Method::POST, &["translation-runs"]).json(body)).await
  }

  /// `POST /greeting-runs`: One sentence a supervisor about to be registered would greet with, on the road and
  /// persona named.
  pub async fn create_greeting_runs(&self, body: &GreetingRunAsk) -> Answer<GreetingRun> {
    self.answered(self.request(Method::POST, &["greeting-runs"]).json(body)).await
  }

  /// `GET /jobs/{jobId}`: One job and the tokens its model has spent.
  pub async fn read_jobs_by_job_id(&self, job_id: i64) -> Answer<Job> {
    self.answered(self.request(Method::GET, &["jobs", &job_id.to_string()])).await
  }

  /// `PATCH /jobs/{jobId}`: End a job with its outcome, or stop it; its assignment is released, and the harness gives the lease back or closes the item in the job service.
  pub async fn change_jobs_by_job_id(&self, job_id: i64, body: &JobChange) -> Answer<Job> {
    self
      .answered(self.request(Method::PATCH, &["jobs", &job_id.to_string()]).json(body))
      .await
  }

  /// `GET /jobs/{jobId}/prompt`: The prompt the job was launched with, with its English where it was translated.
  pub async fn list_jobs_prompt_by_job_id(&self, job_id: i64) -> Answer<JobPrompt> {
    self.answered(self.request(Method::GET, &["jobs", &job_id.to_string(), "prompt"])).await
  }

  /// `GET /session-work/{sessionId}`: The item and results a worker session holds.
  pub async fn read_session_work_by_session_id(&self, session_id: &str) -> Answer<SessionWork> {
    self.answered(self.request(Method::GET, &["session-work", session_id])).await
  }

  /// `PATCH /session-work/{sessionId}`: Record the item a session serves.
  pub async fn change_session_work_by_session_id(
    &self,
    session_id: &str,
    body: &SessionWorkChange,
  ) -> Answer<SessionWork> {
    self
      .answered(self.request(Method::PATCH, &["session-work", session_id]).json(body))
      .await
  }

  /// `PUT /session-work/{sessionId}/results/{resultKey}`: Record a result sent into a session.
  pub async fn put_session_work_results_by_session_id_result_key(
    &self,
    session_id: &str,
    result_key: &str,
    body: &Value,
  ) -> Answer<SessionWork> {
    self
      .answered(
        self
          .request(Method::PUT, &["session-work", session_id, "results", result_key])
          .json(body),
      )
      .await
  }

  /// `DELETE /session-work/{sessionId}/results`: Forget a session's results as it folds.
  pub async fn delete_session_work_results_by_session_id(&self, session_id: &str) -> Answer<()> {
    self
      .nothing(self.request(Method::DELETE, &["session-work", session_id, "results"]))
      .await
  }

  /// `GET /session-loads/{sessionId}`: The documents loaded into a session.
  pub async fn read_session_loads_by_session_id(&self, session_id: &str) -> Answer<SessionLoads> {
    self.answered(self.request(Method::GET, &["session-loads", session_id])).await
  }

  /// `PUT /session-loads/{sessionId}`: Keep a session's loads.
  pub async fn put_session_loads_by_session_id(
    &self,
    session_id: &str,
    body: &SessionLoadsAsk,
  ) -> Answer<SessionLoads> {
    self
      .answered(self.request(Method::PUT, &["session-loads", session_id]).json(body))
      .await
  }

  /// `DELETE /session-loads/{sessionId}`: Forget a session's loads.
  pub async fn delete_session_loads_by_session_id(&self, session_id: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["session-loads", session_id])).await
  }

  /// `GET /platform-items`: Every tool and skill, with which holders use each.
  pub async fn list_platform_items(&self) -> Answer<PlatformItems> {
    self.answered(self.request(Method::GET, &["platform-items"])).await
  }

  /// `GET /supervisors`: Every supervisor, each with the login account that owns it.
  pub async fn list_supervisors(&self) -> Answer<SupervisorList> {
    self.answered(self.request(Method::GET, &["supervisors"])).await
  }

  /// `POST /supervisors`: Register a supervisor; it is given its brain.
  pub async fn create_supervisor(&self, body: &SupervisorAsk) -> Answer<SupervisorRegistered> {
    self.answered(self.request(Method::POST, &["supervisors"]).json(body)).await
  }

  /// `GET /supervisors/{supervisorName}`: One supervisor: its road, warming, threshold, gates, voice.
  pub async fn get_supervisor(&self, supervisor_name: &str) -> Answer<Supervisor> {
    self.answered(self.request(Method::GET, &["supervisors", supervisor_name])).await
  }

  /// `PATCH /supervisors/{supervisorName}`: Change a supervisor's road, warming, threshold, gates, sampling or voice.
  pub async fn change_supervisor(
    &self,
    supervisor_name: &str,
    body: &SupervisorChange,
  ) -> Answer<Supervisor> {
    self
      .answered(self.request(Method::PATCH, &["supervisors", supervisor_name]).json(body))
      .await
  }

  /// `DELETE /supervisors/{supervisorName}`: End a supervisor's registration; forgetBrain lets its brain go with it.
  pub async fn delete_supervisor(
    &self,
    supervisor_name: &str,
    query: &DeleteSupervisorQuery,
  ) -> Answer<()> {
    self
      .nothing(self.request(Method::DELETE, &["supervisors", supervisor_name]).query(query))
      .await
  }

  /// `GET /roles`: Every role, every bundle a role may give and every line a role may name.
  pub async fn list_roles(&self) -> Answer<RoleList> {
    self.answered(self.request(Method::GET, &["roles"])).await
  }

  /// `POST /roles`: Add a role.
  pub async fn create_role(&self, body: &RoleAsk) -> Answer<Role> {
    self.answered(self.request(Method::POST, &["roles"]).json(body)).await
  }

  /// `GET /roles/{roleName}`: One role, with how many of its runs go and wait.
  pub async fn get_role(&self, role_name: &str) -> Answer<Role> {
    self.answered(self.request(Method::GET, &["roles", role_name])).await
  }

  /// `PATCH /roles/{roleName}`: Change any field of a role.
  pub async fn change_role(&self, role_name: &str, body: &RoleChange) -> Answer<Role> {
    self.answered(self.request(Method::PATCH, &["roles", role_name]).json(body)).await
  }

  /// `DELETE /roles/{roleName}`: Remove a role no run holds or waits for and no default names.
  pub async fn delete_role(&self, role_name: &str) -> Answer<()> {
    self.nothing(self.request(Method::DELETE, &["roles", role_name])).await
  }

  /// `GET /roles/{roleName}/sessions`: The sessions the role's runs opened, newest first.
  pub async fn list_role_sessions(
    &self,
    role_name: &str,
    query: &RoleSessionsQuery,
  ) -> Answer<RoleSessionPage> {
    self
      .answered(self.request(Method::GET, &["roles", role_name, "sessions"]).query(query))
      .await
  }

  /// `GET /repositories`: Every repository.
  pub async fn list_repositories(&self) -> Answer<RepositoryList> {
    self.answered(self.request(Method::GET, &["repositories"])).await
  }

  /// `POST /repositories`: Add a repository.
  pub async fn create_repository(&self, body: &RepositoryAsk) -> Answer<Repository> {
    self.answered(self.request(Method::POST, &["repositories"]).json(body)).await
  }

  /// `GET /repositories/{repositoryName}`: One repository: checkouts, node, prefix documents, preamble, rules, pin.
  pub async fn get_repository(&self, repository_name: &str) -> Answer<Repository> {
    self.answered(self.request(Method::GET, &["repositories", repository_name])).await
  }

  /// `PATCH /repositories/{repositoryName}`: Change a repository: fields, checkouts, node placement, pin, sampling.
  pub async fn change_repository(&self, repository_name: &str, body: &RepositoryAsk) -> Answer<Repository> {
    self
      .answered(self.request(Method::PATCH, &["repositories", repository_name]).json(body))
      .await
  }

  /// `DELETE /repositories/{repositoryName}`: Remove a repository no job holds a checkout of, in two calls: one naming
  /// no confirmation fails as `Answered` 428 with the `RepositoryRemoval` body, what goes and the token, and one
  /// naming the token removes it.
  pub async fn delete_repository(
    &self,
    repository_name: &str,
    query: &DeleteRepositoryQuery,
  ) -> Answer<()> {
    self
      .nothing(self.request(Method::DELETE, &["repositories", repository_name]).query(query))
      .await
  }

  /// `GET /slots`: Every role's slots: the runs let in, reserved and waiting.
  pub async fn list_slots(&self) -> Answer<Slots> {
    self.answered(self.request(Method::GET, &["slots"])).await
  }

  /// `GET /slot-requests`: Open slot requests, by role, by owner or waiting.
  pub async fn list_slot_requests(&self, query: &SlotRequestsQuery) -> Answer<SlotRequestPage> {
    self.answered(self.request(Method::GET, &["slot-requests"]).query(query)).await
  }

  /// `POST /slot-requests`: Ask for a slot of a role; its provider and model are the role's order's.
  pub async fn create_slot_request(&self, body: &SlotRequestAsk) -> Answer<SlotRequest> {
    self.answered(self.request(Method::POST, &["slot-requests"]).json(body)).await
  }

  /// `POST /slot-judgements`: Whether a slot asked so would wait at its first ask; nothing is written.
  pub async fn judge_slot_request(&self, body: &SlotRequestAsk) -> Answer<SlotJudgement> {
    self.answered(self.request(Method::POST, &["slot-judgements"]).json(body)).await
  }

  /// `GET /slot-requests/{token}`: One slot request.
  pub async fn get_slot_request(&self, token: &str) -> Answer<SlotRequest> {
    self.answered(self.request(Method::GET, &["slot-requests", token])).await
  }

  /// `PATCH /slot-requests/{token}`: Move a slot request: admitted, bound to its launched run, finished.
  pub async fn move_slot_request(&self, token: &str, body: &SlotRequestMove) -> Answer<SlotRequestMoved> {
    self.answered(self.request(Method::PATCH, &["slot-requests", token]).json(body)).await
  }

  /// `GET /provider-models/{providerName}`: The models a provider holds, for an order's chooser.
  pub async fn list_provider_models(&self, provider_name: &str) -> Answer<ProviderModels> {
    self.answered(self.request(Method::GET, &["provider-models", provider_name])).await
  }

  /// `DELETE /slot-requests`: An owner's release: every request, reservation and bound role session the owner
  /// holds given back.
  pub async fn release_owner_slots(&self, query: &OwnerReleaseQuery) -> Answer<OwnerRelease> {
    self.answered(self.request(Method::DELETE, &["slot-requests"]).query(query)).await
  }

  /// `GET /supervisors/{supervisorName}/rooms`: The rooms a supervisor's sends went into, each with its last run
  /// there.
  pub async fn list_supervisor_rooms(&self, supervisor_name: &str) -> Answer<SupervisorRoomList> {
    self
      .answered(self.request(Method::GET, &["supervisors", supervisor_name, "rooms"]))
      .await
  }

  /// `GET /supervisors/{supervisorName}/reset-point`: A supervisor's reset point alone.
  pub async fn get_supervisor_reset_point(&self, supervisor_name: &str) -> Answer<SupervisorResetPoint> {
    self
      .answered(self.request(Method::GET, &["supervisors", supervisor_name, "reset-point"]))
      .await
  }

  /// `GET /supervisors/{supervisorName}/live-review`: Whether a supervisor's ended live talks are reviewed.
  pub async fn get_supervisor_live_review(&self, supervisor_name: &str) -> Answer<SupervisorLiveReview> {
    self
      .answered(self.request(Method::GET, &["supervisors", supervisor_name, "live-review"]))
      .await
  }

  /// `GET /supervisors/{supervisorName}/road`: A supervisor's one road, and whether it can take a send now.
  pub async fn get_supervisor_road(&self, supervisor_name: &str) -> Answer<SupervisorRoad> {
    self
      .answered(self.request(Method::GET, &["supervisors", supervisor_name, "road"]))
      .await
  }

  /// `POST /supervisors/{supervisorName}/roads`: Add one road to a supervisor's list, at a position.
  pub async fn create_supervisor_roads(&self, supervisor_name: &str, body: &RoadAdd) -> Answer<Supervisor> {
    self
      .answered(self.request(Method::POST, &["supervisors", supervisor_name, "roads"]).json(body))
      .await
  }

  /// `PATCH /supervisors/{supervisorName}/roads/{position}`: Change one road of a supervisor's list.
  pub async fn update_supervisor_road(
    &self,
    supervisor_name: &str,
    position: i64,
    body: &RoadChange,
  ) -> Answer<Supervisor> {
    let position = position.to_string();

    self
      .answered(
        self
          .request(Method::PATCH, &["supervisors", supervisor_name, "roads", &position])
          .json(body),
      )
      .await
  }

  /// `DELETE /supervisors/{supervisorName}/roads/{position}`: Remove one road of a supervisor's list, never its
  /// last.
  pub async fn delete_supervisor_road(&self, supervisor_name: &str, position: i64) -> Answer<Supervisor> {
    let position = position.to_string();

    self
      .answered(self.request(Method::DELETE, &["supervisors", supervisor_name, "roads", &position]))
      .await
  }

  /// `POST /supervisors/{supervisorName}/roads/{position}/move`: Move one road of a supervisor's list to another
  /// position.
  pub async fn create_supervisor_road_move(
    &self,
    supervisor_name: &str,
    position: i64,
    body: &FallbackMove,
  ) -> Answer<Supervisor> {
    let position = position.to_string();

    self
      .answered(
        self
          .request(Method::POST, &["supervisors", supervisor_name, "roads", &position, "move"])
          .json(body),
      )
      .await
  }

  /// `POST /supervisors/{supervisorName}/roads/{position}/use`: Run a supervisor on one road of its list now, the
  /// list's order unchanged.
  pub async fn create_supervisor_road_use(
    &self,
    supervisor_name: &str,
    position: i64,
  ) -> Answer<Supervisor> {
    let position = position.to_string();

    self
      .answered(self.request(Method::POST, &["supervisors", supervisor_name, "roads", &position, "use"]))
      .await
  }

  /// `GET /supervisors/{supervisorName}/accounts`: A supervisor's accounts on chat services, by service.
  pub async fn list_supervisor_accounts(&self, supervisor_name: &str) -> Answer<SupervisorAccounts> {
    self
      .answered(self.request(Method::GET, &["supervisors", supervisor_name, "accounts"]))
      .await
  }

  /// `PUT /supervisors/{supervisorName}/accounts/{service}`: Stand a supervisor's account on a chat service: its
  /// number and its secret's name.
  pub async fn stand_supervisor_account(
    &self,
    supervisor_name: &str,
    service: &str,
    body: &SupervisorAccountChange,
  ) -> Answer<SupervisorAccount> {
    self
      .answered(
        self
          .request(Method::PUT, &["supervisors", supervisor_name, "accounts", service])
          .json(body),
      )
      .await
  }

  /// `PATCH /supervisors/{supervisorName}/accounts/{service}`: Change the fields named of a supervisor's account
  /// on a chat service.
  pub async fn change_supervisor_account(
    &self,
    supervisor_name: &str,
    service: &str,
    body: &SupervisorAccountChange,
  ) -> Answer<SupervisorAccount> {
    self
      .answered(
        self
          .request(Method::PATCH, &["supervisors", supervisor_name, "accounts", service])
          .json(body),
      )
      .await
  }

  /// `DELETE /supervisors/{supervisorName}/accounts/{service}`: Remove a supervisor's account on a chat service.
  pub async fn remove_supervisor_account(
    &self,
    supervisor_name: &str,
    service: &str,
  ) -> Answer<SupervisorAccountRemoved> {
    self
      .answered(self.request(Method::DELETE, &["supervisors", supervisor_name, "accounts", service]))
      .await
  }

  /// `GET /supervisors/{supervisorName}/settings`: A supervisor's settings, its system prompt and its room
  /// sessions.
  pub async fn get_supervisor_settings(&self, supervisor_name: &str) -> Answer<SupervisorSettings> {
    self
      .answered(self.request(Method::GET, &["supervisors", supervisor_name, "settings"]))
      .await
  }

  /// `PATCH /supervisors/{supervisorName}/settings`: Change a supervisor's reference switch, persona,
  /// generation settings, registration or thinking.
  pub async fn change_supervisor_settings(
    &self,
    supervisor_name: &str,
    body: &SupervisorSettingsChange,
  ) -> Answer<SupervisorSettings> {
    self
      .answered(self.request(Method::PATCH, &["supervisors", supervisor_name, "settings"]).json(body))
      .await
  }

  /// `GET /supervisors/{supervisorName}/sleep`: Whether a supervisor sleeps, at what hour, and its record.
  pub async fn get_supervisor_sleep(&self, supervisor_name: &str) -> Answer<SupervisorSleep> {
    self
      .answered(self.request(Method::GET, &["supervisors", supervisor_name, "sleep"]))
      .await
  }

  /// `GET /supervisors/{supervisorName}/memory-shares`: The supervisors a supervisor shares its memories with.
  pub async fn get_supervisor_memory_shares(
    &self,
    supervisor_name: &str,
  ) -> Answer<SupervisorMemoryShares> {
    self
      .answered(self.request(Method::GET, &["supervisors", supervisor_name, "memory-shares"]))
      .await
  }

  /// `PUT /supervisors/{supervisorName}/memory-shares`: Set whom a supervisor shares its memories with.
  pub async fn set_supervisor_memory_shares(
    &self,
    supervisor_name: &str,
    body: &SupervisorMemorySharesChange,
  ) -> Answer<SupervisorMemoryShares> {
    self
      .answered(self.request(Method::PUT, &["supervisors", supervisor_name, "memory-shares"]).json(body))
      .await
  }

  /// `GET /supervisors/{supervisorName}/typed-line`: The line a person typed into a supervisor's program that
  /// it is on now.
  pub async fn get_supervisor_typed_line(&self, supervisor_name: &str) -> Answer<SupervisorTypedLine> {
    self
      .answered(self.request(Method::GET, &["supervisors", supervisor_name, "typed-line"]))
      .await
  }

  /// `PUT /supervisors/{supervisorName}/sleep`: Set whether a supervisor sleeps and its own hour.
  pub async fn set_supervisor_sleep(
    &self,
    supervisor_name: &str,
    body: &SupervisorSleepChange,
  ) -> Answer<SupervisorSleep> {
    self
      .answered(self.request(Method::PUT, &["supervisors", supervisor_name, "sleep"]).json(body))
      .await
  }

  /// `POST /supervisors/{supervisorName}/resets`: Start a supervisor afresh in the ranges named; dryRun counts it
  /// first.
  pub async fn create_supervisor_reset(
    &self,
    supervisor_name: &str,
    body: &SupervisorResetAsk,
  ) -> Answer<SupervisorReset> {
    self
      .answered(self.request(Method::POST, &["supervisors", supervisor_name, "resets"]).json(body))
      .await
  }

  /// `GET /nodes`: The nodes the node service keeps, each with whether it takes jobs.
  pub async fn list_nodes(&self) -> Answer<WorkNodeList> {
    self.answered(self.request(Method::GET, &["nodes"])).await
  }
}
