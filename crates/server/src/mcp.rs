//! The harness plugin's MCP server (`docs/openapi.json`, `x-tools`): the agency's two tools, each a thin call
//! of one route through the agency's own client.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use bmo_agency_client::{
  AGENT_ROAD_ADD, AGENT_ROAD_MOVE, AGENT_ROAD_REMOVE, AGENT_ROAD_SET, AddRoad, AddSupervisorAccount,
  AgencyClient, Answer, AssignWorker, Assignment, AssignmentChange, AssignmentState, ClientFailure,
  FILE_ITEM, FallbackMove, FileItem, ItemFiled, ItemFilingAsk, ItemRewrite, ItemRewriteAsk, ItemRewritten,
  Job, JobMoveAsk, JobMoved, JobReviewAsk, JobReviewed, JobStopAsk, ListSupervisorAccounts, MOVE_JOB,
  Method, MoveJob, MoveRoad, REVIEW_JOB, REWRITE_ITEM, ReleaseWorker, RemoveRoad, RemoveSupervisorAccount,
  ReviewJob, RoadAdd, RoleAgent, RunJob, STOP_JOB, SUPERVISOR_ACCOUNT_ADD, SUPERVISOR_ACCOUNT_LIST,
  SUPERVISOR_ACCOUNT_REMOVE, SUPERVISOR_ACCOUNT_SET, SetRoad, SetSupervisorAccount, StopJob,
  SupervisorAccount, SupervisorAccountChange, SupervisorAccountRemoved, SupervisorAccounts,
};
use rmcp::model::{
  CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, InitializeResult,
  JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use schemars::generate::{SchemaGenerator, SchemaSettings};
use schemars::{JsonSchema, Schema};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

/// What the server tells a harness of itself when it starts.
const INSTRUCTIONS: &str = "Files items and runs them on the agency's workers. An item is filed with file_item, \
  which opens it at once as filed, and a running job is stopped with stop_job. \
  A harness holding an item asks for a worker \
  with assign_worker, hands the item and its lease over with run_job, and reads the job's progress, questions \
  and outcome from the job's events and fields; the harness renews its lease and reports and closes the item \
  in the job service. A failure comes back as a tool error carrying the route's status, code and sentence.";

/// What a tool's call came to short of the route's answer.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolFailure {
  /// The arguments are not the shape the tool takes.
  Arguments(String),
  /// The call reached no answer of the route's shape.
  Client(ClientFailure),
}

impl ToolFailure {
  /// The failure as the tool error's content.
  pub fn content(&self) -> Value {
    match self {
      Self::Arguments(why) => json!({ "code": "bad-request", "error": why }),
      Self::Client(ClientFailure::Answered {
        status,
        answer: Some(answer),
      }) => {
        json!({ "status": status, "code": answer.code, "error": answer.error })
      }
      Self::Client(failure @ ClientFailure::Answered { status, .. }) => {
        json!({ "status": status, "error": failure.to_string() })
      }
      Self::Client(failure) => json!({ "error": failure.to_string() }),
    }
  }
}

type Answered = Pin<Box<dyn Future<Output = Result<Value, ToolFailure>> + Send>>;
type Call = Box<dyn Fn(AgencyClient, Value) -> Answered + Send + Sync>;

/// One tool: its name, what it does, the route it calls, its input and output, and the call itself.
pub struct AgencyTool {
  pub name: &'static str,
  pub description: &'static str,
  pub route: &'static str,
  input: fn(&mut SchemaGenerator) -> Schema,
  output: fn(&mut SchemaGenerator) -> Schema,
  call: Call,
}

impl AgencyTool {
  /// The tool's input, its nested types referred to where `generator` keeps its definitions.
  pub fn input(&self, generator: &mut SchemaGenerator) -> Schema {
    (self.input)(generator)
  }

  /// The tool's output, referred to where `generator` keeps its definitions.
  pub fn output(&self, generator: &mut SchemaGenerator) -> Schema {
    (self.output)(generator)
  }

  /// Calls the tool's route on the agency `client` reaches, with the tool's arguments.
  pub fn call(&self, client: AgencyClient, arguments: Value) -> Answered {
    (self.call)(client, arguments)
  }
}

/// The body a route asked with none is given.
const NO_BODY: Option<&()> = None;

/// One tool reading `I` and answering `O`. `O` names the answer's schema alone: the route's answer is handed on
/// as the server gave it, never read into this build's type of it, since this server lives as long as the
/// harness session that started it and so outlives deployments of the server it asks. A save the server made
/// is never answered as a failure for a field the server has stopped or started giving.
fn tool<I, O, F, Fut>(
  name: &'static str,
  description: &'static str,
  route: &'static str,
  call: F,
) -> AgencyTool
where
  I: DeserializeOwned + JsonSchema,
  O: JsonSchema,
  F: Fn(AgencyClient, I) -> Fut + Send + Sync + 'static,
  Fut: Future<Output = Answer<Value>> + Send + 'static,
{
  checked_tool::<I, O, _, _>(name, description, route, move |client, input| {
    let answer = call(client, input);

    async move { answer.await.map_err(ToolFailure::Client) }
  })
}

/// A tool whose call may refuse its own arguments before it reaches the route.
fn checked_tool<I, O, F, Fut>(
  name: &'static str,
  description: &'static str,
  route: &'static str,
  call: F,
) -> AgencyTool
where
  I: DeserializeOwned + JsonSchema,
  O: JsonSchema,
  F: Fn(AgencyClient, I) -> Fut + Send + Sync + 'static,
  Fut: Future<Output = Result<Value, ToolFailure>> + Send + 'static,
{
  AgencyTool {
    name,
    description,
    route,
    input: I::json_schema,
    output: SchemaGenerator::subschema_for::<O>,
    call: Box::new(move |client, arguments| {
      let input = match serde_json::from_value::<I>(arguments) {
        Ok(input) => input,
        Err(error) => {
          let why = format!("The arguments are not the shape this tool takes: {error}.");
          return Box::pin(std::future::ready(Err(ToolFailure::Arguments(why))));
        }
      };
      Box::pin(call(client, input))
    }),
  }
}

/// The room the calling program's run answers and the numbers of the messages it holds, read off the run
/// standing in its place now (`door::place_run::run_environment`): the messages it started on, then those pushed
/// into it since (`door::place_run::pushed_messages`). None where the program stands in no place, or its run is a
/// person's.
fn answered_messages() -> (Option<i64>, Vec<i64>) {
  let own = std::env::vars().collect::<std::collections::BTreeMap<String, String>>();
  let env = crate::door::place_run::run_environment(&own);
  let room = env.get("BMO_RUN_CHAT").and_then(|room| room.trim().parse().ok());
  let mut messages: Vec<i64> = env
    .get("BMO_RUN_MESSAGES")
    .map(|messages| messages.split(',').filter_map(|number| number.trim().parse().ok()).collect())
    .unwrap_or_default();
  let place = own.get("BMO_AGENT_PLACE").filter(|place| !place.is_empty());

  if let (Some(place), Some(run)) = (place, env.get("BMO_RUN_NAME")) {
    for message in crate::door::place_run::pushed_messages(std::path::Path::new(place), run) {
      if !messages.contains(&message) {
        messages.push(message);
      }
    }
  }

  (room, messages)
}

/// The messages a filing or a rewrite answers: those the model names, each one of the run's own, or the run's
/// one message where it names none. A run holding several, with none named, is refused rather than guessed at.
fn chosen_messages(held: Vec<i64>, answering: &[i64]) -> Result<Vec<i64>, ToolFailure> {
  let numbers = || held.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");

  if answering.is_empty() {
    return match held.len() {
      0 | 1 => Ok(held),
      _ => Err(ToolFailure::Arguments(format!(
        "Your run holds the messages {}. Name the ones this call answers in `answering`.",
        numbers()
      ))),
    };
  }

  if let Some(unknown) = answering.iter().find(|number| !held.contains(number)) {
    return Err(ToolFailure::Arguments(format!(
      "The message {unknown} is not one your run holds. Its messages are {}.",
      if held.is_empty() { "none".to_owned() } else { numbers() }
    )));
  }

  let mut chosen = Vec::new();

  for number in answering {
    if !chosen.contains(number) {
      chosen.push(*number);
    }
  }

  Ok(chosen)
}

/// The tools the server lists, and the document states under `x-tools`: `file_item`, `rewrite_item`, `stop_job`,
/// `move_job` and `review_job` where the server was started for an agent, whose items they file and whose jobs
/// they stop, move and review.
pub fn tools(agent: Option<&str>) -> Vec<AgencyTool> {
  let mut tools = vec![];

  if let Some(agent) = agent.map(str::to_owned) {
    let stopper = agent.clone();
    let mover = agent.clone();
    let reviewer = agent.clone();
    let rewriter = agent.clone();

    tools.push(checked_tool::<FileItem, ItemFiled, _, _>(
      "file_item",
      FILE_ITEM,
      "POST /item-filings",
      move |client, item: FileItem| {
        let (room, held) = answered_messages();
        let messages = chosen_messages(held, &item.answering);
        let agent_name = agent.clone();

        async move {
          let ask = ItemFilingAsk {
            agent_name,
            room,
            messages: messages?,
            title: item.title,
            goal: item.goal,
            background: item.background,
            found: item.found,
            conversation: item.conversation,
            brief: item.brief,
            queue_name: item.queue_name,
            repository: item.repository,
            priority: item.priority,
            assignee_name: item.assignee_name,
            requester_name: item.requester_name,
            labels: item.labels,
          };

          client
            .relayed(Method::POST, &["item-filings"], Some(&ask))
            .await
            .map_err(ToolFailure::Client)
        }
      },
    ));

    tools.push(checked_tool::<ItemRewrite, ItemRewritten, _, _>(
      "rewrite_item",
      REWRITE_ITEM,
      "POST /item-rewrites",
      move |client, rewrite: ItemRewrite| {
        let (room, held) = answered_messages();
        let messages = chosen_messages(held, &rewrite.answering);
        let agent_name = rewriter.clone();

        async move {
          let ask = ItemRewriteAsk {
            agent_name,
            room,
            messages: messages?,
            item_id: rewrite.item_id,
            goal: rewrite.goal,
            background: rewrite.background,
            found: rewrite.found,
            conversation: rewrite.conversation,
          };

          client
            .relayed(Method::POST, &["item-rewrites"], Some(&ask))
            .await
            .map_err(ToolFailure::Client)
        }
      },
    ));

    tools.push(tool::<StopJob, Job, _, _>(
      "stop_job",
      STOP_JOB,
      "POST /job-stops",
      move |client, stop: StopJob| {
        let ask = JobStopAsk {
          agent_name: stopper.clone(),
          job_id: stop.job_id,
          item_id: stop.item_id,
          reason: stop.reason,
        };

        async move { client.relayed(Method::POST, &["job-stops"], Some(&ask)).await }
      },
    ));

    tools.push(tool::<MoveJob, JobMoved, _, _>(
      "move_job",
      MOVE_JOB,
      "POST /job-moves",
      move |client, change: MoveJob| {
        let ask = JobMoveAsk {
          agent_name: mover.clone(),
          job_id: change.job_id,
          item_id: change.item_id,
          stage: change.stage,
          agent: change.agent,
          model: change.model,
        };

        async move { client.relayed(Method::POST, &["job-moves"], Some(&ask)).await }
      },
    ));

    tools.push(tool::<ReviewJob, JobReviewed, _, _>(
      "review_job",
      REVIEW_JOB,
      "POST /job-reviews",
      move |client, review: ReviewJob| {
        let ask = JobReviewAsk {
          agent_name: reviewer.clone(),
          job_id: review.job_id,
          action: review.action,
          text: review.text,
          report: review.report,
        };

        async move { client.relayed(Method::POST, &["job-reviews"], Some(&ask)).await }
      },
    ));
  }

  tools.extend([
    tool::<AddRoad, RoleAgent, _, _>(
      "agent_road_add",
      AGENT_ROAD_ADD,
      "POST /role-agents/{agentName}/roads",
      |client, add: AddRoad| async move {
        let body = RoadAdd {
          road: add.road,
          position: add.position,
        };

        client.relayed(Method::POST, &["role-agents", &add.agent, "roads"], Some(&body)).await
      },
    ),
    tool::<SetRoad, RoleAgent, _, _>(
      "agent_road_set",
      AGENT_ROAD_SET,
      "PATCH /role-agents/{agentName}/roads/{position}",
      |client, set: SetRoad| async move {
        let position = set.position.to_string();

        client
          .relayed(Method::PATCH, &["role-agents", &set.agent, "roads", &position], Some(&set.change))
          .await
      },
    ),
    tool::<RemoveRoad, RoleAgent, _, _>(
      "agent_road_remove",
      AGENT_ROAD_REMOVE,
      "DELETE /role-agents/{agentName}/roads/{position}",
      |client, remove: RemoveRoad| async move {
        let position = remove.position.to_string();

        client
          .relayed(Method::DELETE, &["role-agents", &remove.agent, "roads", &position], NO_BODY)
          .await
      },
    ),
    tool::<MoveRoad, RoleAgent, _, _>(
      "agent_road_move",
      AGENT_ROAD_MOVE,
      "POST /role-agents/{agentName}/roads/{position}/move",
      |client, moved: MoveRoad| async move {
        let position = moved.position.to_string();
        let segments = ["role-agents", &moved.agent, "roads", &position, "move"];

        client.relayed(Method::POST, &segments, Some(&FallbackMove { to: moved.to })).await
      },
    ),
    tool::<ListSupervisorAccounts, SupervisorAccounts, _, _>(
      "supervisor_account_list",
      SUPERVISOR_ACCOUNT_LIST,
      "GET /supervisors/{supervisorName}/accounts",
      |client, list: ListSupervisorAccounts| async move {
        client
          .relayed(Method::GET, &["supervisors", &list.supervisor, "accounts"], NO_BODY)
          .await
      },
    ),
    tool::<AddSupervisorAccount, SupervisorAccount, _, _>(
      "supervisor_account_add",
      SUPERVISOR_ACCOUNT_ADD,
      "PUT /supervisors/{supervisorName}/accounts/{service}",
      |client, add: AddSupervisorAccount| async move {
        let body = SupervisorAccountChange {
          number: Some(add.number),
          secret: Some(add.secret),
        };

        client
          .relayed(Method::PUT, &["supervisors", &add.supervisor, "accounts", &add.service], Some(&body))
          .await
      },
    ),
    tool::<SetSupervisorAccount, SupervisorAccount, _, _>(
      "supervisor_account_set",
      SUPERVISOR_ACCOUNT_SET,
      "PATCH /supervisors/{supervisorName}/accounts/{service}",
      |client, set: SetSupervisorAccount| async move {
        let segments = ["supervisors", &set.supervisor, "accounts", &set.service];

        client.relayed(Method::PATCH, &segments, Some(&set.change)).await
      },
    ),
    tool::<RemoveSupervisorAccount, SupervisorAccountRemoved, _, _>(
      "supervisor_account_remove",
      SUPERVISOR_ACCOUNT_REMOVE,
      "DELETE /supervisors/{supervisorName}/accounts/{service}",
      |client, remove: RemoveSupervisorAccount| async move {
        let segments = ["supervisors", &remove.supervisor, "accounts", &remove.service];

        client.relayed(Method::DELETE, &segments, NO_BODY).await
      },
    ),
  ]);

  // A server started for an agent holds and launches as that agent alone, whatever holder a call names, so a
  // supervisor's launch takes its own seats and never another's (docs/api.md, 「The harness plugin」).
  let assigner = agent.map(str::to_owned);
  let launcher = agent.map(str::to_owned);

  tools.push(tool::<AssignWorker, Assignment, _, _>(
    "assign_worker",
    "Assign a worker to an item for the harness holding it: the agency picks the worker from the item's content and the assignee it names, and holds it until the job starts or the hold runs out.",
    "POST /assignments",
    move |client, mut body: AssignWorker| {
      if let Some(agent) = &assigner {
        body.holder_name = agent.clone();
      }

      async move { client.relayed(Method::POST, &["assignments"], Some(&body)).await }
    },
  ));
  tools.push(tool::<ReleaseWorker, Assignment, _, _>(
    "release_worker",
    "Release an assignment the harness will not run, by its id: the worker it held is free for the next item. A hold also ends when its job ends or when the session that took it ends.",
    "PATCH /assignments/{assignmentId}",
    |client, ask: ReleaseWorker| async move {
      let change = AssignmentChange {
        state: Some(AssignmentState::Released),
      };

      client.relayed(Method::PATCH, &["assignments", &ask.assignment_id.to_string()], Some(&change)).await
    },
  ));
  tools.push(tool::<RunJob, Job, _, _>(
    "run_job",
    "Run an item on its assigned worker: the harness hands over the item's content and the lease it holds, and the agency launches the worker's session on it; as the job ends the agency gives the lease back and queues the report in the room. `resume: true` takes up again the item's job that stopped or failed past its first stage, from that stage, or that is past its verification without its close, from the verification.",
    "POST /jobs",
    move |client, mut body: RunJob| {
      if let Some(agent) = &launcher {
        body.holder_name = agent.clone();
      }

      async move { client.relayed(Method::POST, &["jobs"], Some(&body)).await }
    },
  ));

  tools
}

/// The server over the agency the client reaches.
pub struct AgencyServer {
  client: AgencyClient,
  tools: Vec<AgencyTool>,
}

impl AgencyServer {
  /// The server over the agency `client` reaches, filing items as `agent` where it names one.
  pub fn new(client: AgencyClient, agent: Option<&str>) -> Self {
    Self {
      client,
      tools: tools(agent),
    }
  }

  /// The tools as MCP lists them, each input and output a schema of its own with its definitions inside.
  pub fn listed(&self) -> Vec<Tool> {
    self.tools.iter().map(listed).collect()
  }
}

fn listed(tool: &AgencyTool) -> Tool {
  let mut listed = Tool::new(tool.name, tool.description, generated(|generator| tool.input(generator)));
  listed.output_schema = Some(Arc::new(generated(|generator| tool.output(generator))));
  listed
}

/// The schema `make` writes in a generator of its own, so the definitions beside it are the ones it refers to.
fn generated(make: impl FnOnce(&mut SchemaGenerator) -> Schema) -> JsonObject {
  let mut generator = SchemaSettings::draft2020_12()
    .for_serialize()
    .with(|settings| settings.meta_schema = None)
    .into_generator();
  let schema = make(&mut generator);
  let definitions = generator.take_definitions(true);
  standing_alone(schema, &definitions)
}

/// A schema made to stand on its own: an object at its root, with every definition it refers to beside it.
fn standing_alone(schema: Schema, definitions: &Map<String, Value>) -> JsonObject {
  let mut object = match schema.to_value() {
    Value::Object(object) if object.contains_key("$ref") => {
      let mut wrapped = Map::new();
      wrapped.insert("allOf".into(), Value::Array(vec![Value::Object(object)]));
      wrapped.insert("type".into(), "object".into());
      wrapped
    }
    Value::Object(object) => object,
    _ => unreachable!("every tool's input and output is an object"),
  };
  if !definitions.is_empty() {
    object.insert("$defs".into(), Value::Object(definitions.clone()));
  }
  object
}

impl ServerHandler for AgencyServer {
  fn get_info(&self) -> InitializeResult {
    let mut info = InitializeResult::new(ServerCapabilities::builder().enable_tools().build());
    let mut server = Implementation::default();
    server.name = "bmo-agency".to_owned();
    server.version = crate::VERSION.to_owned();
    info.server_info = server;
    info.instructions = Some(INSTRUCTIONS.to_owned());
    info
  }

  async fn list_tools(
    &self,
    _: Option<PaginatedRequestParams>,
    _: RequestContext<RoleServer>,
  ) -> Result<ListToolsResult, ErrorData> {
    Ok(ListToolsResult::with_all_items(self.listed()))
  }

  async fn call_tool(
    &self,
    request: CallToolRequestParams,
    _: RequestContext<RoleServer>,
  ) -> Result<CallToolResponse, ErrorData> {
    let Some(tool) = self.tools.iter().find(|tool| tool.name == request.name) else {
      return Err(ErrorData::invalid_params(format!("There is no tool {}.", request.name), None));
    };
    let arguments = Value::Object(request.arguments.unwrap_or_default());
    let result = match tool.call(self.client.clone(), arguments).await {
      Ok(answer) => CallToolResult::structured(answer),
      Err(failure) => CallToolResult::error(vec![ContentBlock::text(failure.content().to_string())]),
    };
    Ok(CallToolResponse::Complete(result))
  }
}
