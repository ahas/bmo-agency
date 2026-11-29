//! The harness plugin's tools: each one route, called through this client.

/// One tool of the agency's MCP server.
pub struct Tool {
  /// Its name, `<unit>_<what>` in snake_case.
  pub name: &'static str,
  /// What it does, for the harness's own reading.
  pub description: &'static str,
  /// The schema of its input.
  pub input: &'static str,
  /// The schema of its output.
  pub output: &'static str,
  /// The route it calls.
  pub route: &'static str,
}

/// What `file_item` does, as the supervisor's own server and the tool host's entry both say it.
pub const FILE_ITEM: &str = "File an item in the job service from this turn: an item the owner asked for opens at once, any other is a draft until it is approved.";

/// What `stop_job` does, as its server and the document both say it.
pub const STOP_JOB: &str = "Stop a starting, running or reviewing job, by its id or its item, with a short reason that becomes its report.";

/// What `review_job` does, as its server and the document both say it.
pub const REVIEW_JOB: &str = "Answer the check due on a job's report under review: ask the worker, send the work back, pass it, or put it to the owner.";

/// What `agent_fallback_add` does, as its server and the document both say it.
pub const AGENT_FALLBACK_ADD: &str = "Add one fallback road to an agent: a provider and model, with its effort, thinking, answerTokens and advisor where given, at a position counted from 0, or last. A fallback is asked only where the road before it cannot answer for a clear reason read before anything goes out: the provider off, no credential, a spent balance, no login open, or a block for a refused access or a limit; never for an error a turn met. A job that moves onto one goes on there with its handoff. The road is judged as the agent's own is, and one it holds already is refused.";

/// What `agent_fallback_remove` does, as its server and the document both say it.
pub const AGENT_FALLBACK_REMOVE: &str = "Remove one fallback road of an agent, by its position counted from 0; the agent is answered with the fallbacks it then holds.";

/// What `agent_fallback_move` does, as its server and the document both say it.
pub const AGENT_FALLBACK_MOVE: &str = "Move one fallback road of an agent from its position to `to`, both counted from 0, so it is asked earlier or later; the agent is answered with its fallbacks in their new order.";

/// What `queue_decide` does, as its server and the document both say it.
pub const QUEUE_DECIDE: &str = "Answer the recommendation an idle agent's notice made for an item: defer with the reason it waits, other with the agent it goes to instead, or start where you launch it yourself; a launch with run_job answers it too.";

/// The tools the agency's MCP server lists.
pub const TOOLS: [Tool; 10] = [
  Tool {
    name: "file_item",
    description: FILE_ITEM,
    input: "FileItem",
    output: "ItemFiled",
    route: "POST /item-filings",
  },
  Tool {
    name: "stop_job",
    description: STOP_JOB,
    input: "StopJob",
    output: "Job",
    route: "POST /job-stops",
  },
  Tool {
    name: "review_job",
    description: REVIEW_JOB,
    input: "ReviewJob",
    output: "JobReviewed",
    route: "POST /job-reviews",
  },
  Tool {
    name: "agent_fallback_add",
    description: AGENT_FALLBACK_ADD,
    input: "AddFallback",
    output: "RoleAgent",
    route: "POST /role-agents/{agentName}/fallbacks",
  },
  Tool {
    name: "agent_fallback_remove",
    description: AGENT_FALLBACK_REMOVE,
    input: "RemoveFallback",
    output: "RoleAgent",
    route: "DELETE /role-agents/{agentName}/fallbacks/{position}",
  },
  Tool {
    name: "agent_fallback_move",
    description: AGENT_FALLBACK_MOVE,
    input: "MoveFallback",
    output: "RoleAgent",
    route: "POST /role-agents/{agentName}/fallbacks/{position}/move",
  },
  Tool {
    name: "assign_worker",
    description: "Assign a worker to an item for the harness holding it: the agency picks the worker from the item's content and the assignee it names, and holds it until its job starts and ends, or the harness releases it.",
    input: "AssignWorker",
    output: "Assignment",
    route: "POST /assignments",
  },
  Tool {
    name: "release_worker",
    description: "Release an assignment the harness will not run, by its id: the worker it held is free for the next item. A hold also ends when its job ends or when the session that took it ends.",
    input: "ReleaseWorker",
    output: "Assignment",
    route: "PATCH /assignments/{assignmentId}",
  },
  Tool {
    name: "run_job",
    description: "Run an item on its assigned worker: the harness hands over the item's content and the lease it holds, and the agency launches the worker's session on it. The agency calls nothing of the job service.",
    input: "RunJob",
    output: "Job",
    route: "POST /jobs",
  },
  Tool {
    name: "queue_decide",
    description: QUEUE_DECIDE,
    input: "QueueDecide",
    output: "QueueRecommendation",
    route: "POST /queue/decisions",
  },
];
