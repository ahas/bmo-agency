//! What the job pipeline reaches of the rest of agency: the modules its files may name, each with what the
//! pipeline asks of it. The pipeline is the code that runs a job through its stages, its investigation, the parts
//! of its implementation, its verification and its close; it is to stand on its own, first as a crate and then as a
//! service, and this list is the surface it will reach the rest of agency through. A test holds the pipeline's files
//! to it: a module they name that the list does not hold fails it, and so does one the list holds that they no longer
//! name, so the surface only moves where somebody moves it here.

/// The pipeline's own files under `crates/server/src`, each a file or a folder.
pub const PIPELINE: &[&str] = &[
  "job_review.rs",
  "job_notices.rs",
  "job_handoff.rs",
  "job_words.rs",
  "job_checks.rs",
  "job_leases.rs",
  "job_waits.rs",
  "job_end.rs",
  "job_stall.rs",
  "job_run_failing.rs",
  "job_wake.rs",
  "job_review_moves.rs",
  "job_rows.rs",
  "job_ports.rs",
  "job_run",
  "control/work.rs",
  "control/job_moves.rs",
  "control/job_stops.rs",
  "control/work_done.rs",
  "control/borrowings.rs",
  "control/loans.rs",
];

/// Every module of agency the pipeline's files name, by group, with what the pipeline asks of it.
pub const REACHES: &[(&str, &str)] = &[
  // Seats and agents: which agent runs which stage, and the seat it holds.
  (
    "queue",
    "the job service's client, an item's holds and stops, the settings rows, the checkouts and their workers",
  ),
  ("role_agents", "the role agents a stage may seat, their seats and what each carries"),
  ("agent_roles", "the roles agents hold and the role a job runs as"),
  ("agent_capacity", "how many jobs an agent carries now"),
  ("repositories", "the repositories, their hosts and the seat and labels a stage names"),
  ("order", "the model order's entries and its quota watch"),
  ("order_run", "the slot requests a job's seat stands on"),
  ("supervisors", "the supervisor that ordered a job"),
  // Supply and accounts: whose account pays and which login a run goes out on.
  (
    "supply",
    "the supply a job's run goes out on, its payer and what is told when it closes",
  ),
  ("run_ledger", "what a job's turns spent"),
  ("keepalive", "the logins kept warm"),
  ("rest", "an agent at rest"),
  ("access", "the repositories an account's work may stand on"),
  ("road", "a road and whether it answers"),
  ("transport_road", "the client of the road a turn goes over"),
  // Checkouts and places.
  ("places", "the ground, the checkouts, their branches and the work after a turn"),
  ("worker_session", "a worker's session records and the checkout it carries"),
  ("apart_sessions", "the sessions a job keeps apart and their handovers"),
  // Running a turn in a session.
  (
    "door",
    "the pane a turn runs in, its record, its stall and tool clocks and the words put to it",
  ),
  ("lines", "the line, the runner and the variables a turn goes out with"),
  ("herdr_backend", "the herdr backend's shared handle and the sessions it carries"),
  ("run_clock", "a run's clock and the asks it opens"),
  ("turn_pickup", "the turns kept in flight for a pickup"),
  ("turn_marks", "the mark of a turn's caller"),
  ("session_questions", "the questions a session asks"),
  ("command_reading", "how a shell command reads"),
  ("run_sweep", "what a sweep of ended runs takes"),
  ("run_log", "a job's log lines and what is read back out of them"),
  // Notices, events and words.
  ("outbox", "the notices owed to supervisors and owners"),
  ("events", "the event bus a job's moves are published on"),
  ("notice_settings", "when a notice is told and told again"),
  ("watches", "the closes, the deployments waiting, the machine's turn and the idle queue"),
  ("item_words", "an item's goal, background, what was found and its conversation"),
  ("worker_english", "the English a worker's words are put into"),
  ("words", "the words a job's turn carries"),
  ("peers", "the gate a run is attached to"),
  // The service it stands in.
  (
    "control",
    "the routes' plumbing and the account, harness, registry and preamble reads beside them",
  ),
  ("moved", "the macro that marks a route's place"),
  ("now_ms", "the clock"),
  ("Refusal", "the refusal a store read answers with"),
];
