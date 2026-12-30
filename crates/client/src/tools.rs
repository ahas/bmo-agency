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
pub const FILE_ITEM: &str = "File an item in the job service, with the messages named in `answering` as the item's conversation, or with none where `answersNone` is true: it opens at once as filed. Where a queue's owner answers for the room the item was asked in, or for the project holding the repository, the item goes to that queue and scope, whatever `queueName` names; where it then says `placed`, tell the room that in one line; the item's later news and questions are handled only in the room their notices come to, never repeated in another. A refusal `already-filed` names the item that stands for this work: file again with `separate` only for other work.";

/// What `rewrite_item` does, as its server and the document both say it.
pub const REWRITE_ITEM: &str = "Put a further instruction on an item filed already: rewrite its background and goal, add the messages named in `answering`, earlier ones of the room too, to its conversation, or none where `answersNone` is true, and take the entries named in `removing` out of it.";

/// What `stop_job` does, as its server and the document both say it.
pub const STOP_JOB: &str = "Stop a starting, running or reviewing job, by its id or its item, with a short reason that becomes its report.";

/// What `move_job` does, as its server and the document both say it.
pub const MOVE_JOB: &str = "Change the seat one stage of a starting, running or reviewing job runs on, by the job's id or its item, to one agent or one model of that stage's role; a stage under way goes on at the new seat from its send's handoff, with no new investigation.";

/// What `review_job` does, as its server and the document both say it.
pub const REVIEW_JOB: &str = "Answer the check due on a job\'s report under review: ask the worker, send the work back, pass it, or put it to the owner.";

/// What `close_overrun` does, as its server and the document both say it.
pub const CLOSE_OVERRUN: &str = "Close an overrun a warning told of, once its records are read: what was found, why the time went, what was done and the evidence, none empty; it is told again until closed. A refusal `fix-already-filed` names the open item mending the same kind of overrun on the repository: name that item in `fixItem`, or say `separate` for another cause.";

/// What `agent_road_add` does, as its server and the document both say it.
pub const AGENT_ROAD_ADD: &str = "Add one road to an agent's list: a provider, the account where the provider holds logins, and a model, with its effort, thinking, thinkingBudget, answerTokens, advisor and subagentModel where given, at a position counted from 0, or last. A run goes out on the first road of the list that can answer; a later one is asked only where those above it cannot answer for a clear reason read before anything goes out: the provider off, no credential, a spent balance, the road's account closed, or a block for a refused access or a limit; never for an error a send met. A job that moves onto one goes on there with its handoff. The road is judged as every road is, and one the list holds already is refused.";

/// What `agent_road_set` does, as its server and the document both say it.
pub const AGENT_ROAD_SET: &str = "Change one road of an agent's list, by its position counted from 0: its provider, account, model, effort, thinking, thinkingBudget, answerTokens, advisor or subagentModel, a field given as null cleared; the agent is answered with its roads as they then stand.";

/// What `agent_road_remove` does, as its server and the document both say it.
pub const AGENT_ROAD_REMOVE: &str = "Remove one road of an agent's list, by its position counted from 0; the agent is answered with the roads it then holds.";

/// What `agent_road_move` does, as its server and the document both say it.
pub const AGENT_ROAD_MOVE: &str = "Move one road of an agent's list from its position to `to`, both counted from 0, so it is asked earlier or later; the agent is answered with its roads in their new order.";

/// What `supervisor_account_list` does, as its server and the document both say it.
pub const SUPERVISOR_ACCOUNT_LIST: &str = "List a supervisor's own accounts on chat services, one per service at most: each the service's key, the account's number there and the name of the saved secret its sign-in is kept in.";

/// What `supervisor_account_add` does, as its server and the document both say it.
pub const SUPERVISOR_ACCOUNT_ADD: &str = "Stand a supervisor's own account on a chat service, replacing the one standing there: its number on the service and the name of the saved secret its sign-in is kept in, never the secret's value, both given, each one line of 1 to 200 characters. A room whose members hold the account is answered through it. Answers the account as it then stands.";

/// What `supervisor_account_set` does, as its server and the document both say it.
pub const SUPERVISOR_ACCOUNT_SET: &str = "Change a supervisor's own account on a chat service: its number, or the name of the saved secret its sign-in is kept in (never the secret's value), the fields given, each one line of 1 to 200 characters. Answers the account as it then stands.";

/// What `supervisor_account_remove` does, as its server and the document both say it.
pub const SUPERVISOR_ACCOUNT_REMOVE: &str =
  "Remove a supervisor's own account on a chat service; the saved secret it named stays.";

/// The tools the agency's MCP server lists.
pub const TOOLS: [Tool; 17] = [
  Tool {
    name: "file_item",
    description: FILE_ITEM,
    input: "FileItem",
    output: "ItemFiled",
    route: "POST /item-filings",
  },
  Tool {
    name: "rewrite_item",
    description: REWRITE_ITEM,
    input: "ItemRewrite",
    output: "ItemRewritten",
    route: "POST /item-rewrites",
  },
  Tool {
    name: "stop_job",
    description: STOP_JOB,
    input: "StopJob",
    output: "Job",
    route: "POST /job-stops",
  },
  Tool {
    name: "move_job",
    description: MOVE_JOB,
    input: "MoveJob",
    output: "JobMoved",
    route: "POST /job-moves",
  },
  Tool {
    name: "review_job",
    description: REVIEW_JOB,
    input: "ReviewJob",
    output: "JobReviewed",
    route: "POST /job-reviews",
  },
  Tool {
    name: "close_overrun",
    description: CLOSE_OVERRUN,
    input: "CloseOverrun",
    output: "OverrunClosed",
    route: "POST /overrun-closings",
  },
  Tool {
    name: "agent_road_add",
    description: AGENT_ROAD_ADD,
    input: "AddRoad",
    output: "RoleAgent",
    route: "POST /role-agents/{agentName}/roads",
  },
  Tool {
    name: "agent_road_set",
    description: AGENT_ROAD_SET,
    input: "SetRoad",
    output: "RoleAgent",
    route: "PATCH /role-agents/{agentName}/roads/{position}",
  },
  Tool {
    name: "agent_road_remove",
    description: AGENT_ROAD_REMOVE,
    input: "RemoveRoad",
    output: "RoleAgent",
    route: "DELETE /role-agents/{agentName}/roads/{position}",
  },
  Tool {
    name: "agent_road_move",
    description: AGENT_ROAD_MOVE,
    input: "MoveRoad",
    output: "RoleAgent",
    route: "POST /role-agents/{agentName}/roads/{position}/move",
  },
  Tool {
    name: "supervisor_account_list",
    description: SUPERVISOR_ACCOUNT_LIST,
    input: "ListSupervisorAccounts",
    output: "SupervisorAccounts",
    route: "GET /supervisors/{supervisorName}/accounts",
  },
  Tool {
    name: "supervisor_account_add",
    description: SUPERVISOR_ACCOUNT_ADD,
    input: "AddSupervisorAccount",
    output: "SupervisorAccount",
    route: "PUT /supervisors/{supervisorName}/accounts/{service}",
  },
  Tool {
    name: "supervisor_account_set",
    description: SUPERVISOR_ACCOUNT_SET,
    input: "SetSupervisorAccount",
    output: "SupervisorAccount",
    route: "PATCH /supervisors/{supervisorName}/accounts/{service}",
  },
  Tool {
    name: "supervisor_account_remove",
    description: SUPERVISOR_ACCOUNT_REMOVE,
    input: "RemoveSupervisorAccount",
    output: "SupervisorAccountRemoved",
    route: "DELETE /supervisors/{supervisorName}/accounts/{service}",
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
    description: "Run an item on its assigned worker: the harness hands over the item's content and the lease it holds, and the agency launches the worker's session on it. `resume: true` takes up again the item's job that stopped or failed past its first stage, from that stage, or that is past its verification without its close, from the verification. The agency calls nothing of the job service.",
    input: "RunJob",
    output: "Job",
    route: "POST /jobs",
  },
];
