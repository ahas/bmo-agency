//! The migrations that make the store's tables, from the 1.0.0 baseline (docs/store.md, 「Its tables」). The
//! record of what ran is a table of the store's own, so the store may share a database with another service's
//! tables without either's record standing in the other's way.

mod m20270124_000001_baseline;
mod m20270125_000001_person_nodes_many;
mod m20270125_000002_agent_home_node;
mod m20270125_000003_person_nodes_own;
mod m20270126_000001_platform_ownership;
mod m20270126_000002_slot_seat_units;
mod m20270127_000001_unit_reach;
mod m20270127_000002_subject_settings;
mod m20270127_000003_front_tables_gone;
mod m20271127_000001_supervisor_name_tag;
mod m20271128_000001_supervisor_accounts;
mod m20271129_000001_job_start_told;
mod m20271129_000002_job_end_cause;
mod m20271129_000003_agent_fallbacks;
mod m20271129_000004_agent_label;
mod m20271129_000005_queue_notices;
mod m20271129_000006_transliterator_own_road;
mod m20271129_000007_card_window;
mod m20271129_000008_node_owners;
mod m20271130_000001_road_accounts;
mod m20271130_000002_custom_providers;
mod m20271130_000003_role_declarer;
mod m20271201_000001_agent_named_only;
mod m20271201_000002_repository_host;
mod m20271201_000003_agent_kind;
mod m20271201_000004_agent_labels;
mod m20271201_000005_job_close_merged;
mod m20271201_000006_support_per_launch;
mod m20271202_000001_account_names_per_owner;
mod m20271202_000002_agent_declarations;
mod m20271202_000003_declaration_editable;
mod m20271203_000001_catalogue_pieces;
mod m20271203_000002_catalogue_github;
mod m20271204_000001_queue_take;
mod m20271204_000002_seat_place;
mod m20271205_000001_review_waits;
mod m20271206_000001_prompt_follows_release;
mod m20271206_000002_job_ordered_by;
mod m20271207_000001_run_stage;
mod m20271207_000002_job_held_kind;
mod m20271208_000001_job_standing_road;
mod m20271208_000002_own_rooms;
mod m20271209_000001_supervisor_research_road;
mod m20271209_000002_run_tools_recounted;
mod m20271210_000001_support_paths;
mod m20271211_000001_platform_supervisors;
mod m20271212_000001_usage_sources;
mod m20271213_000001_declaration_terms;
mod m20271214_000001_supervisors_no_unit;
mod m20271215_000001_builtin_holds;
mod m20271216_000001_owner_relations;
mod m20271217_000001_custom_provider_owners;
mod m20271218_000001_custom_provider_headers;
mod m20271219_000001_job_stage_seats;
mod m20271220_000001_thinking_budget;
mod m20271221_000001_job_review_parts;
mod m20271222_000001_review_wait_clock;
mod m20271223_000001_job_stage_taken;
mod m20271224_000001_job_resumed_from;
mod m20271225_000001_job_word_told;
mod m20271226_000001_job_review_live_checks;
mod m20271227_000001_supervisor_road_in_use;
mod m20271228_000001_job_line_stage;
mod m20271229_000001_agent_copied_from;
mod m20271230_000001_supervisor_loop_recall;
mod m20271231_000001_registered_model_reranker;
mod m20280101_000001_job_review_nodes;
mod m20280102_000001_declaration_declared_by;
mod m20280103_000001_pipelines;
mod m20280104_000001_agent_project_use;
mod m20280105_000001_turn_gone;
mod m20280106_000001_subagent_model;
mod m20280108_000001_transliterator_gone;
mod m20280109_000001_agent_road_in_use;
mod m20280110_000001_agent_follows_source;
mod m20280111_000001_job_review_part_repositories;
mod m20280112_000001_work_checks;
mod m20280113_000001_supervisor_live_talk;
mod m20280114_000001_peak_hours;
mod m20280115_000001_account_rest_hours;
mod m20280116_000001_personal_roles;
mod m20280117_000001_catalogue_registry;
mod m20280118_000001_supervisor_live_on;
mod m20280119_000001_session_answered_at;
mod m20280120_000001_supervisor_memory_shares;
mod m20280121_000001_supervisor_live_speech;
mod m20280121_000002_supervisor_live_answer;
mod m20280122_000001_mcp_server_plugin;
mod m20280122_000002_catalogue_owners;
mod m20280123_000001_supervisor_output_language;
mod m20280124_000001_rest_windows;
mod m20280125_000001_agent_provider_prompts;
mod m20280125_000002_supervisor_live_session;
mod m20280125_000003_live_talk_session;
mod m20280126_000001_old_rest_hours_gone;
mod m20280127_000001_room_session_settings;
mod m20280128_000001_new_commit_check;
mod m20280128_000002_room_bound_supervisors;
mod m20280129_000001_live_talk_settings_rooms;
mod m20280129_000002_agent_place_use;
mod m20280130_000001_window_figure_at;
mod m20280131_000001_supervisor_choices;
mod m20280201_000001_supervisor_live_review;
mod m20280202_000001_job_results;
mod m20280203_000001_catalogue_index;
mod m20280204_000001_paid_call_permits;
mod m20280205_000001_job_overruns;
mod m20280206_000001_agent_functions;
mod m20280206_000002_supervisor_live_forwardness;
mod m20280207_000001_session_prompts;
mod m20280208_000001_live_review_owners;
mod m20280209_000001_supervisor_live_talk_session;
mod m20280210_000001_marketplace_gone;

use bmo_app_store::adopt;
use sea_orm::DatabaseConnection;
use sea_orm_migration::prelude::*;

/// The table the store's migrations keep the record of what ran in.
pub const MIGRATIONS_TABLE: &str = "agency_migrations";

/// The migration that makes every table; a seed given once is given as it runs (`crate::seed`).
pub const BASELINE: &str = m20270124_000001_baseline::NAME;

/// The migrations that ran after the 1.0.0 baseline and are folded into it, in the order they run; every one
/// holds an install that already laid the baseline to the shape this build states, and a fresh one takes the
/// same shape from the baseline alone.
pub const POST_BASELINE: [&str; 3] = [
  m20270125_000001_person_nodes_many::NAME,
  m20270125_000002_agent_home_node::NAME,
  m20270125_000003_person_nodes_own::NAME,
];

/// The migration that lays the two owner columns over the baseline, renames what named its owner otherwise,
/// and gives the run ledger its `work_unit` (`docs/store.md`, 「Its tables」).
pub const OWNERSHIP: &str = m20270126_000001_platform_ownership::NAME;

/// The migration that lets a slot request keep the units of its account's path, so a unit's seats stand among
/// the agents it may take and its account's cap counts them (docs/role-slots.md, 「Accounts」).
pub const SEAT_UNITS: &str = m20270126_000002_slot_seat_units::NAME;

/// The migration that stands the units each account reaches, as the service in front writes them.
pub const UNIT_REACH: &str = m20270127_000001_unit_reach::NAME;

/// The migration that stands the settings the agency declares, as the service in front resolves them per subject.
pub const SUBJECT_SETTINGS: &str = m20270127_000002_subject_settings::NAME;

/// The migration that takes away the two tables the service in front wrote, the agency asking the authority instead.
pub const FRONT_TABLES_GONE: &str = m20270127_000003_front_tables_gone::NAME;

/// The migration that gives a supervisor its name tag.
pub const SUPERVISOR_NAME_TAG: &str = m20271127_000001_supervisor_name_tag::NAME;

/// The migration that stands a supervisor's accounts on chat services.
pub const SUPERVISOR_ACCOUNTS: &str = m20271128_000001_supervisor_accounts::NAME;

/// The migration that marks when a job's orderer was told it stood starting too long.
pub const JOB_START_TOLD: &str = m20271129_000001_job_start_told::NAME;

/// The migration that keeps why a job's send last ended short.
pub const JOB_END_CAUSE: &str = m20271129_000002_job_end_cause::NAME;
pub const AGENT_FALLBACKS: &str = m20271129_000003_agent_fallbacks::NAME;

/// The migration that keeps an agent's display name apart from its key.
pub const AGENT_LABEL: &str = m20271129_000004_agent_label::NAME;
/// The migration that keeps the queue's reasons and recommendations, a job's long wait, a notice's delivery and a
/// registration's most runs.
pub const QUEUE_NOTICES: &str = m20271129_000005_queue_notices::NAME;

/// The migration that takes the transliterator off its asker's road.
pub const TRANSLITERATOR_OWN_ROAD: &str = m20271129_000006_transliterator_own_road::NAME;

/// The migration that takes a card service's registrations' own window away.
pub const CARD_WINDOW: &str = m20271129_000007_card_window::NAME;

/// The migration that names the co-owned mark, gives an account its default node and stands the units' nodes.
pub const NODE_OWNERS: &str = m20271129_000008_node_owners::NAME;

/// The migration that names each road's account and writes a platform row's Claude Code road out per account.
pub const ROAD_ACCOUNTS: &str = m20271130_000001_road_accounts::NAME;

pub use m20271130_000001_road_accounts::written_out as roads_written_out;

/// The migration that makes the custom providers and gives a model's address its provider, protocol and most.
pub const CUSTOM_PROVIDERS: &str = m20271130_000002_custom_providers::NAME;

/// The migration that names the unit a role was declared by.
pub const ROLE_DECLARER: &str = m20271130_000003_role_declarer::NAME;

/// The migration that lets an agent be held for the runs that name it.
pub const AGENT_NAMED_ONLY: &str = m20271201_000001_agent_named_only::NAME;
/// The migration that marks the repository host work goes to.
pub const REPOSITORY_HOST: &str = m20271201_000002_repository_host::NAME;

/// The migration that names the kind of place a record's agent is: a supervisor, a checkout or a role.
pub const AGENT_KIND: &str = m20271201_000003_agent_kind::NAME;
/// The migration that gives every agent shown by its key alone its role's label.
pub const AGENT_LABELS: &str = m20271201_000004_agent_labels::NAME;
/// The migration that marks each job whose item carries a close that merged its commit.
pub const JOB_CLOSE_MERGED: &str = m20271201_000005_job_close_merged::NAME;
/// The migration that takes the count of support checkouts away and marks each checkout cleared after its jobs.
pub const SUPPORT_PER_LAUNCH: &str = m20271201_000006_support_per_launch::NAME;
/// The migration that holds a Claude account's name apart within its owner's own accounts alone.
pub const ACCOUNT_NAMES_PER_OWNER: &str = m20271202_000001_account_names_per_owner::NAME;
/// The migration that marks an agent row as a declaration rather than a seat.
pub const AGENT_DECLARATIONS: &str = m20271202_000002_agent_declarations::NAME;
/// The migration that gives a declaration its editable switch and an agent the declaration it was given of.
pub const DECLARATION_EDITABLE: &str = m20271202_000003_declaration_editable::NAME;
/// The migration that holds the instruction pieces installed content items leave with an account.
pub const CATALOGUE_PIECES: &str = m20271203_000001_catalogue_pieces::NAME;
/// The migration that records what the store installed of a company from a GitHub repository.
pub const CATALOGUE_GITHUB: &str = m20271203_000002_catalogue_github::NAME;
/// The migration that gives a seat its place and its rest switch and makes the asks' table, and takes away the
/// seat's held-for-named mark and the recommendations' table.
pub const QUEUE_TAKE: &str = m20271204_000001_queue_take::NAME;
/// The migration that gives a slot request the place whose seats it takes where it names no agent.
pub const SEAT_PLACE: &str = m20271204_000002_seat_place::NAME;
/// The migration that stands what a review under way waits on before its next send goes out: the close's send, or
/// the stage that works on the live system.
pub const REVIEW_WAITS: &str = m20271205_000001_review_waits::NAME;

/// The migration that marks which prompt rows the release gives and which a person wrote, and classifies the
/// rows standing when the mark began (`docs/store.md`, 「Its seeds」).
pub const PROMPT_FOLLOWS_RELEASE: &str = m20271206_000001_prompt_follows_release::NAME;

/// The migration that keeps, on a job, the supervisor that ordered its item beside the one that launched it.
pub const JOB_ORDERED_BY: &str = m20271206_000002_job_ordered_by::NAME;

/// The migration that keeps, on a run, the stage of the item's work order its run works.
pub const RUN_STAGE: &str = m20271207_000001_run_stage::NAME;
/// The migration that names, on a job under way, what it waits for as one code beside its hold's sentence.
pub const JOB_HELD_KIND: &str = m20271207_000002_job_held_kind::NAME;
/// The migration that keeps, on a job, the road of its agent it moved onto, its account with it.
pub const JOB_STANDING_ROAD: &str = m20271208_000001_job_standing_road::NAME;
/// The migration that counts a closed run's calls again by its span where its nought counted none of the tool
/// lines that span holds.
pub const RUN_TOOLS_RECOUNTED: &str = m20271209_000002_run_tools_recounted::NAME;
/// The migration that keeps, on a support checkout's record, the folder it is made at.
pub const SUPPORT_PATHS: &str = m20271210_000001_support_paths::NAME;
/// The migration that marks the supervisors serving the platform.
pub const PLATFORM_SUPERVISORS: &str = m20271211_000001_platform_supervisors::NAME;
/// The migration that stands a person's own usage sources.
pub const USAGE_SOURCES: &str = m20271212_000001_usage_sources::NAME;
/// The migration that gives a declaration its fixed groups and its lock of its role.
pub const DECLARATION_TERMS: &str = m20271213_000001_declaration_terms::NAME;
/// The migration that files every supervisor under an account, a unit holding none.
pub const SUPERVISORS_NO_UNIT: &str = m20271214_000001_supervisors_no_unit::NAME;
/// The migration that keeps the built-in skills and MCP tools an agent or a supervisor is held off.
pub const BUILTIN_HOLDS: &str = m20271215_000001_builtin_holds::NAME;
/// The migration that keeps the owner relations agency wrote and drops the administrator's setting.
pub const OWNER_RELATIONS: &str = m20271216_000001_owner_relations::NAME;
/// The migration that gives a custom provider its owner.
pub const CUSTOM_PROVIDER_OWNERS: &str = m20271217_000001_custom_provider_owners::NAME;
/// The migration that gives a custom provider the headers every request to its addresses carries.
pub const CUSTOM_PROVIDER_HEADERS: &str = m20271218_000001_custom_provider_headers::NAME;
/// The migration that keeps what each stage of a job's plan names for its seat.
pub const JOB_STAGE_SEATS: &str = m20271219_000001_job_stage_seats::NAME;
/// The migration that keeps the most tokens a road's thinking may spend.
pub const THINKING_BUDGET: &str = m20271220_000001_thinking_budget::NAME;
/// The migration that keeps the parts an investigation divided its work into and the report it stands on.
pub const JOB_REVIEW_PARTS: &str = m20271221_000001_job_review_parts::NAME;
/// The migration that keeps where each node of a job's pipeline stands.
pub const JOB_REVIEW_NODES: &str = m20280101_000001_job_review_nodes::NAME;
/// The migration that marks a declaration a service brought with the service's name.
pub const DECLARATION_DECLARED_BY: &str = m20280102_000001_declaration_declared_by::NAME;
/// The migration that keeps the pipelines a job may run and every version of each.
pub const PIPELINES: &str = m20280103_000001_pipelines::NAME;
/// The migration that keeps when a job's review wait began with no send running, when its orderer was last told
/// of it, and when it was raised to the owner's room.
pub const REVIEW_WAIT_CLOCK: &str = m20271222_000001_review_wait_clock::NAME;
/// The migration that keeps what each stage of a job's plan actually ran on.
pub const JOB_STAGE_TAKEN: &str = m20271223_000001_job_stage_taken::NAME;
pub const JOB_RESUMED_FROM: &str = m20271224_000001_job_resumed_from::NAME;
/// The migration that keeps what a job's log last said became of each word kept for it.
pub const JOB_WORD_TOLD: &str = m20271225_000001_job_word_told::NAME;
/// The migration that keeps the checks owed once the change is live that the word running a stage on named.
pub const JOB_REVIEW_LIVE_CHECKS: &str = m20271226_000001_job_review_live_checks::NAME;
/// The migration that keeps, on a supervisor, the road of its list it runs on now.
pub const SUPERVISOR_ROAD_IN_USE: &str = m20271227_000001_supervisor_road_in_use::NAME;
/// The migration that keeps, on a job's log line, the stage of the item's work order it was written under.
pub const JOB_LINE_STAGE: &str = m20271228_000001_job_line_stage::NAME;
/// The migration that keeps, on an agent, the seat it was copied of.
pub const AGENT_COPIED_FROM: &str = m20271229_000001_agent_copied_from::NAME;
/// The migration that keeps, on an agent, whether it is used in projects.
pub const AGENT_PROJECT_USE: &str = m20280104_000001_agent_project_use::NAME;
/// The migration that names that switch after the place.
pub const AGENT_PLACE_USE: &str = m20280129_000002_agent_place_use::NAME;
/// The migration that keeps, on a usage window, when its figure was last read again.
pub const WINDOW_FIGURE_AT: &str = m20280130_000001_window_figure_at::NAME;
/// The migration that holds the persona and the voice chosen for a supervisor.
pub const SUPERVISOR_CHOICES: &str = m20280131_000001_supervisor_choices::NAME;
/// The migration that keeps a supervisor's live talk review switch.
pub const SUPERVISOR_LIVE_REVIEW: &str = m20280201_000001_supervisor_live_review::NAME;
/// The migration that keeps how forward a supervisor is in a talk of several.
pub const SUPERVISOR_LIVE_FORWARDNESS: &str = m20280206_000002_supervisor_live_forwardness::NAME;
/// The migration that takes the live talk review off each supervisor, keeping the owners who had it on.
pub const LIVE_REVIEW_OWNERS: &str = m20280208_000001_live_review_owners::NAME;
/// The migration that keeps what a live talk's own session runs with beside its road.
pub const SUPERVISOR_LIVE_TALK_SESSION: &str = m20280209_000001_supervisor_live_talk_session::NAME;
/// The migration that drops the marketplace catalogue's tables and list setting.
pub const MARKETPLACE_GONE: &str = m20280210_000001_marketplace_gone::NAME;
/// The migration that keeps the result files a job named.
pub const JOB_RESULTS: &str = m20280202_000001_job_results::NAME;
/// The migration that keeps the overruns of a job or a deployment and what closed each.
pub const JOB_OVERRUNS: &str = m20280205_000001_job_overruns::NAME;

/// The migration that keeps the public plugin lists as last read.
pub const CATALOGUE_INDEX: &str = m20280203_000001_catalogue_index::NAME;

/// The migration that keeps what a store holding agents runs on as it stood when features came to have agents.
pub const AGENT_FUNCTIONS: &str = m20280206_000001_agent_functions::NAME;

/// The migration that keeps the system prompt each supervisor's session opened on.
pub const SESSION_PROMPTS: &str = m20280207_000001_session_prompts::NAME;

/// The migration that lays the permits of the paid calls.
pub const PAID_CALL_PERMITS: &str = m20280204_000001_paid_call_permits::NAME;

/// The migration that takes the store's removed tables, columns and names away.
pub const TURN_GONE: &str = m20280105_000001_turn_gone::NAME;
/// The migration that keeps the model a role agent's subagents run on.
pub const SUBAGENT_MODEL: &str = m20280106_000001_subagent_model::NAME;
/// The migration that takes the retired transliterator role and its agents out of the store.
pub const TRANSLITERATOR_GONE: &str = m20280108_000001_transliterator_gone::NAME;
/// The migration that keeps the road of its list a role agent runs on now.
pub const AGENT_ROAD_IN_USE: &str = m20280109_000001_agent_road_in_use::NAME;
pub const AGENT_FOLLOWS_SOURCE: &str = m20280110_000001_agent_follows_source::NAME;
/// The migration that keeps the repository each part of a job's work order is meant for.
pub const JOB_REVIEW_PART_REPOSITORIES: &str = m20280111_000001_job_review_part_repositories::NAME;
/// The migration that keeps the checks run when a coder says the work is done.
pub const WORK_CHECKS: &str = m20280112_000001_work_checks::NAME;
/// The migration that keeps a supervisor's live talk settings.
pub const SUPERVISOR_LIVE_TALK: &str = m20280113_000001_supervisor_live_talk::NAME;
/// The migration that keeps the providers' peak hours.
pub const PEAK_HOURS: &str = m20280114_000001_peak_hours::NAME;
/// The migration that keeps the rest hours an account sets of its own.
pub const ACCOUNT_REST_HOURS: &str = m20280115_000001_account_rest_hours::NAME;
/// The migration that keeps a person's own roles and their changes over the others.
pub const PERSONAL_ROLES: &str = m20280116_000001_personal_roles::NAME;
/// The migration that records what the store installed of a company from an outside skill registry.
pub const CATALOGUE_REGISTRY: &str = m20280117_000001_catalogue_registry::NAME;
/// The migration that keeps a supervisor's live talk switch.
pub const SUPERVISOR_LIVE_ON: &str = m20280118_000001_supervisor_live_on::NAME;
/// The migration that keeps when each held session last answered.
pub const SESSION_ANSWERED_AT: &str = m20280119_000001_session_answered_at::NAME;
/// The migration that keeps the pairs of supervisors that share their memories.
pub const SUPERVISOR_MEMORY_SHARES: &str = m20280120_000001_supervisor_memory_shares::NAME;
pub const SUPERVISOR_LIVE_SPEECH: &str = m20280121_000001_supervisor_live_speech::NAME;
/// The migration that drops the separate model that answered a live talk.
pub const SUPERVISOR_LIVE_ANSWER: &str = m20280121_000002_supervisor_live_answer::NAME;
/// The migration that keeps the plugin each MCP server came in.
pub const MCP_SERVER_PLUGIN: &str = m20280122_000001_mcp_server_plugin::NAME;
/// The migration that keeps who owns each shared plugin.
pub const CATALOGUE_OWNERS: &str = m20280122_000002_catalogue_owners::NAME;
/// The migration that keeps a supervisor's output languages.
pub const SUPERVISOR_OUTPUT_LANGUAGE: &str = m20280123_000001_supervisor_output_language::NAME;
pub const REST_WINDOWS: &str = m20280124_000001_rest_windows::NAME;
/// The migration that keeps the provider prompts an agent lays over its role's.
pub const AGENT_PROVIDER_PROMPTS: &str = m20280125_000001_agent_provider_prompts::NAME;
/// The migration that keeps who answers a supervisor's live talk.
pub const SUPERVISOR_LIVE_SESSION: &str = m20280125_000002_supervisor_live_session::NAME;
/// The migration that keeps what a live talk's session is kept by.
pub const LIVE_TALK_SESSION: &str = m20280125_000003_live_talk_session::NAME;
/// The migration that drops the rest hours kept a provider at a time.
pub const OLD_REST_HOURS_GONE: &str = m20280126_000001_old_rest_hours_gone::NAME;
/// The migration that keeps the settings a room lays over its supervisor's.
pub const ROOM_SESSION_SETTINGS: &str = m20280127_000001_room_session_settings::NAME;
/// The migration that brings the seeded check of a new commit to its current command.
pub const NEW_COMMIT_CHECK: &str = m20280128_000001_new_commit_check::NAME;
/// The migration that keeps the one room a supervisor answers.
pub const ROOM_BOUND_SUPERVISORS: &str = m20280128_000002_room_bound_supervisors::NAME;
/// The migration that keeps the room whose settings a live talk reads.
pub const LIVE_TALK_SETTINGS_ROOMS: &str = m20280129_000001_live_talk_settings_rooms::NAME;
/// The migration that keeps a supervisor's step recall switch.
pub const SUPERVISOR_LOOP_RECALL: &str = m20271230_000001_supervisor_loop_recall::NAME;
/// The migration that marks a registration a reranker.
pub const REGISTERED_MODEL_RERANKER: &str = m20271231_000001_registered_model_reranker::NAME;

/// The migration that marks a room's session whose program is the room's own, and keeps the session a supervisor
/// of the agent scope holds in such a room.
pub const OWN_ROOMS: &str = m20271208_000002_own_rooms::NAME;
/// The migration that keeps, on a supervisor, the road the researches it asks go out on.
pub const SUPERVISOR_RESEARCH_ROAD: &str = m20271209_000001_supervisor_research_road::NAME;

/// Every table the store's migrations make, beside the record of what ran: what reads every table of the
/// store reads these and no other service's beside them (docs/store.md, 「Its tables」).
pub const OWN_TABLES: [&str; 93] = [
  "paid_call_permits",
  "paid_calls",
  "supervisors",
  "room_session_settings",
  "live_talk_settings_rooms",
  "roles",
  "role_layers",
  "role_seeded",
  "repositories",
  "repository_node_checkouts",
  "support_checkouts",
  "role_sessions",
  "role_slot_requests",
  "role_agents",
  "role_slot_reservations",
  "role_provider_prompts",
  "role_provider_prompt_seeded",
  "place_writes",
  "gate_kinds",
  "chat_documents",
  "agent_log",
  "agent_executions",
  "execution_attempts",
  "agent_base_prompts",
  "base_prompts",
  "base_prompt_seeded",
  "branch_agents",
  "session_resets",
  "claude_accounts",
  "usage_windows",
  "usage_balances",
  "model_catalogue",
  "fallback_sessions",
  "model_fallbacks",
  "model_uses",
  "registered_models",
  "registered_model_addresses",
  "custom_providers",
  "custom_provider_addresses",
  "custom_provider_models",
  "card_demands",
  "node_workplaces",
  "person_nodes",
  "unit_nodes",
  "agent_attachments",
  "mcp_servers",
  "node_rotation",
  "node_assignments",
  "live_claude_openings",
  "live_claude_runs",
  "prefix_moves",
  "runs",
  "run_clocks",
  "clock_asks",
  "room_sessions",
  "own_room_sessions",
  "session_prompts",
  "supervisor_settings",
  "supervisor_accounts",
  "supervisor_sleep",
  "supervisor_memory_shares",
  "supervisor_choices",
  "settings",
  "assignments",
  "jobs",
  "job_sessions",
  "job_words",
  "session_work",
  "session_loads",
  "run_liveness",
  "stream_events",
  "relays",
  "notices",
  "gateway_call_keys",
  "gateway_requests",
  "personal_supply",
  "supply_reservations",
  "supply_settlements",
  "queue_asks",
  "queue_reasons",
  "catalogue_pieces",
  "usage_sources",
  "relation_writes",
  "pipelines",
  "pipeline_versions",
  "work_checks",
  "work_check_seeded",
  "job_overruns",
  "job_overrun_recipients",
  "provider_peak_seeded",
  "rest_windows",
  "rest_window_providers",
  "account_rest_without_defaults",
];

/// The record an install from before 1.0.0 holds once every migration of its last release ran. Its schema is
/// the baseline's.
pub const BEFORE: [&str; 108] = [
  "m20261016_000001_store",
  "m20261017_000001_clocks",
  "m20261019_000001_runs",
  "m20261020_000001_worker_context",
  "m20261021_000001_worker_words",
  "m20261022_000001_usage_windows",
  "m20261023_000001_work",
  "m20261024_000001_job_model",
  "m20261025_000001_base_prompt_seeds",
  "m20261025_000002_endpoint_accounts",
  "m20261026_000001_pool_session",
  "m20261027_000001_deepseek_provider",
  "m20261028_000001_mapping_thinking",
  "m20261029_000001_session_summaries_retired",
  "m20261029_000002_fold_ratios",
  "m20261030_000001_agent_owner",
  "m20261031_000001_recollectors_retired",
  "m20261101_000001_usage_balances",
  "m20261101_000002_run_rounds",
  "m20261102_000001_route_registration",
  "m20261103_000001_run_usage",
  "m20261104_000001_job_usage",
  "m20261105_000001_prefix_documents",
  "m20261106_000001_job_instruction",
  "m20261107_000001_run_tools",
  "m20261108_000001_gate_kinds",
  "m20261109_000001_job_roads",
  "m20261109_000002_worker_skill_names",
  "m20261109_000003_usage_balance_requests",
  "m20261110_000001_translator_runner",
  "m20261110_000002_pickers_retired",
  "m20261111_000001_moments_in_milliseconds",
  "m20261111_000002_picker_keys_retired",
  "m20261112_000001_role_files",
  "m20261113_000001_agent_log_prune",
  "m20261114_000001_chat_documents",
  "m20261114_000002_registration_last_answered",
  "m20261115_000001_agent_roles",
  "m20261116_000001_agent_log_run_id",
  "m20261117_000001_card_services",
  "m20261118_000001_pool_asks",
  "m20261119_000001_registration_wait_retired",
  "m20261120_000001_clock_asks_unbounded",
  "m20261121_000001_assignments_unbounded",
  "m20261122_000001_role_sessions",
  "m20261122_000002_delegation_titles",
  "m20261122_000003_job_close_lease",
  "m20261123_000001_turn_liveness",
  "m20261124_000001_renewal",
  "m20261124_000001_stream_events",
  "m20261125_000001_delegator_follows_supervisor",
  "m20261126_000001_role_names",
  "m20261127_000001_supervisor_settings",
  "m20261128_000001_supervisors_alike",
  "m20261129_000001_chosen_roads",
  "m20261130_000001_supervisor_card_rank",
  "m20261201_000001_relays",
  "m20261202_000001_supervisor_system_hash",
  "m20261203_000001_role_agents",
  "m20261204_000001_role_agent_settings",
  "m20261205_000001_role_skills",
  "m20261206_000001_agent_wanted",
  "m20261207_000001_arbiter_model",
  "m20261208_000001_arbiter_model_gone",
  "m20261209_000001_account_seats",
  "m20261210_000001_job_review",
  "m20261211_000001_person_nodes",
  "m20261212_000001_coworkers_gone",
  "m20261213_000001_agent_order_gone",
  "m20261214_000001_job_lines_by_agent",
  "m20261215_000001_job_seats_unbound",
  "m20261216_000001_job_machine_turn",
  "m20261217_000001_notices",
  "m20261218_000001_job_turn_words",
  "m20261219_000001_registration_languages",
  "m20261220_000001_job_notices_owed",
  "m20261221_000001_supervisor_road",
  "m20261222_000001_job_words",
  "m20261223_000001_deploy_notices_kept",
  "m20261224_000001_person_node_shared",
  "m20261225_000001_supervisor_limits",
  "m20261226_000001_asking_skill_name",
  "m20261227_000001_queue_notices_kept",
  "m20261228_000001_call_names",
  "m20261229_000001_short_slots",
  "m20261230_000001_run_turns",
  "m20261231_000001_double_gone",
  "m20270101_000001_support_auto",
  "m20270102_000001_lent_checkouts",
  "m20270103_000001_gateway_call_keys",
  "m20270104_000001_personal_supply",
  "m20270105_000001_owned_accounts",
  "m20270106_000001_supply_reservations",
  "m20270107_000001_run_cost",
  "m20270108_000001_gate_keys_retired",
  "m20270109_000001_quota_share_gone",
  "m20270110_000001_queue_notices_one_road",
  "m20270111_000001_local_ai",
  "m20270111_000001_registration_owner",
  "m20270112_000002_deploy_due_retired",
  "m20270113_000001_road_advisor",
  "m20270114_000001_follows_asker",
  "m20270115_000001_organisation_supply",
  "m20270116_000001_session_reset_clean",
  "m20270120_000001_supervisor_sleep",
  "m20270121_000001_note_assistant_plain",
  "m20270122_000001_agent_attachments",
  "m20270123_000001_mcp_servers",
];

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
  fn migrations() -> Vec<Box<dyn MigrationTrait>> {
    vec![
      Box::new(m20270124_000001_baseline::Migration),
      Box::new(m20270125_000001_person_nodes_many::Migration),
      Box::new(m20270125_000002_agent_home_node::Migration),
      Box::new(m20270125_000003_person_nodes_own::Migration),
      Box::new(m20270126_000001_platform_ownership::Migration),
      Box::new(m20270126_000002_slot_seat_units::Migration),
      Box::new(m20270127_000001_unit_reach::Migration),
      Box::new(m20270127_000002_subject_settings::Migration),
      Box::new(m20270127_000003_front_tables_gone::Migration),
      Box::new(m20271127_000001_supervisor_name_tag::Migration),
      Box::new(m20271128_000001_supervisor_accounts::Migration),
      Box::new(m20271129_000001_job_start_told::Migration),
      Box::new(m20271129_000002_job_end_cause::Migration),
      Box::new(m20271129_000003_agent_fallbacks::Migration),
      Box::new(m20271129_000004_agent_label::Migration),
      Box::new(m20271129_000005_queue_notices::Migration),
      Box::new(m20271129_000006_transliterator_own_road::Migration),
      Box::new(m20271129_000007_card_window::Migration),
      Box::new(m20271129_000008_node_owners::Migration),
      Box::new(m20271130_000001_road_accounts::Migration),
      Box::new(m20271130_000002_custom_providers::Migration),
      Box::new(m20271130_000003_role_declarer::Migration),
      Box::new(m20271201_000001_agent_named_only::Migration),
      Box::new(m20271201_000002_repository_host::Migration),
      Box::new(m20271201_000003_agent_kind::Migration),
      Box::new(m20271201_000004_agent_labels::Migration),
      Box::new(m20271201_000005_job_close_merged::Migration),
      Box::new(m20271201_000006_support_per_launch::Migration),
      Box::new(m20271202_000001_account_names_per_owner::Migration),
      Box::new(m20271202_000002_agent_declarations::Migration),
      Box::new(m20271202_000003_declaration_editable::Migration),
      Box::new(m20271203_000001_catalogue_pieces::Migration),
      Box::new(m20271203_000002_catalogue_github::Migration),
      Box::new(m20271204_000001_queue_take::Migration),
      Box::new(m20271204_000002_seat_place::Migration),
      Box::new(m20271205_000001_review_waits::Migration),
      Box::new(m20271206_000001_prompt_follows_release::Migration),
      Box::new(m20271206_000002_job_ordered_by::Migration),
      Box::new(m20271207_000001_run_stage::Migration),
      Box::new(m20271207_000002_job_held_kind::Migration),
      Box::new(m20271208_000001_job_standing_road::Migration),
      Box::new(m20271208_000002_own_rooms::Migration),
      Box::new(m20271209_000001_supervisor_research_road::Migration),
      Box::new(m20271209_000002_run_tools_recounted::Migration),
      Box::new(m20271210_000001_support_paths::Migration),
      Box::new(m20271211_000001_platform_supervisors::Migration),
      Box::new(m20271212_000001_usage_sources::Migration),
      Box::new(m20271213_000001_declaration_terms::Migration),
      Box::new(m20271214_000001_supervisors_no_unit::Migration),
      Box::new(m20271215_000001_builtin_holds::Migration),
      Box::new(m20271216_000001_owner_relations::Migration),
      Box::new(m20271217_000001_custom_provider_owners::Migration),
      Box::new(m20271218_000001_custom_provider_headers::Migration),
      Box::new(m20271219_000001_job_stage_seats::Migration),
      Box::new(m20271220_000001_thinking_budget::Migration),
      Box::new(m20271221_000001_job_review_parts::Migration),
      Box::new(m20271222_000001_review_wait_clock::Migration),
      Box::new(m20271223_000001_job_stage_taken::Migration),
      Box::new(m20271224_000001_job_resumed_from::Migration),
      Box::new(m20271225_000001_job_word_told::Migration),
      Box::new(m20271226_000001_job_review_live_checks::Migration),
      Box::new(m20271227_000001_supervisor_road_in_use::Migration),
      Box::new(m20271228_000001_job_line_stage::Migration),
      Box::new(m20271229_000001_agent_copied_from::Migration),
      Box::new(m20271230_000001_supervisor_loop_recall::Migration),
      Box::new(m20271231_000001_registered_model_reranker::Migration),
      Box::new(m20280101_000001_job_review_nodes::Migration),
      Box::new(m20280102_000001_declaration_declared_by::Migration),
      Box::new(m20280103_000001_pipelines::Migration),
      Box::new(m20280104_000001_agent_project_use::Migration),
      Box::new(m20280105_000001_turn_gone::Migration),
      Box::new(m20280106_000001_subagent_model::Migration),
      Box::new(m20280108_000001_transliterator_gone::Migration),
      Box::new(m20280109_000001_agent_road_in_use::Migration),
      Box::new(m20280110_000001_agent_follows_source::Migration),
      Box::new(m20280111_000001_job_review_part_repositories::Migration),
      Box::new(m20280112_000001_work_checks::Migration),
      Box::new(m20280113_000001_supervisor_live_talk::Migration),
      Box::new(m20280114_000001_peak_hours::Migration),
      Box::new(m20280115_000001_account_rest_hours::Migration),
      Box::new(m20280116_000001_personal_roles::Migration),
      Box::new(m20280117_000001_catalogue_registry::Migration),
      Box::new(m20280118_000001_supervisor_live_on::Migration),
      Box::new(m20280119_000001_session_answered_at::Migration),
      Box::new(m20280120_000001_supervisor_memory_shares::Migration),
      Box::new(m20280121_000001_supervisor_live_speech::Migration),
      Box::new(m20280121_000002_supervisor_live_answer::Migration),
      Box::new(m20280122_000001_mcp_server_plugin::Migration),
      Box::new(m20280122_000002_catalogue_owners::Migration),
      Box::new(m20280123_000001_supervisor_output_language::Migration),
      Box::new(m20280124_000001_rest_windows::Migration),
      Box::new(m20280125_000001_agent_provider_prompts::Migration),
      Box::new(m20280125_000002_supervisor_live_session::Migration),
      Box::new(m20280125_000003_live_talk_session::Migration),
      Box::new(m20280126_000001_old_rest_hours_gone::Migration),
      Box::new(m20280127_000001_room_session_settings::Migration),
      Box::new(m20280128_000001_new_commit_check::Migration),
      Box::new(m20280128_000002_room_bound_supervisors::Migration),
      Box::new(m20280129_000001_live_talk_settings_rooms::Migration),
      Box::new(m20280129_000002_agent_place_use::Migration),
      Box::new(m20280130_000001_window_figure_at::Migration),
      Box::new(m20280131_000001_supervisor_choices::Migration),
      Box::new(m20280201_000001_supervisor_live_review::Migration),
      Box::new(m20280202_000001_job_results::Migration),
      Box::new(m20280203_000001_catalogue_index::Migration),
      Box::new(m20280204_000001_paid_call_permits::Migration),
      Box::new(m20280205_000001_job_overruns::Migration),
      Box::new(m20280206_000001_agent_functions::Migration),
      Box::new(m20280206_000002_supervisor_live_forwardness::Migration),
      Box::new(m20280207_000001_session_prompts::Migration),
      Box::new(m20280208_000001_live_review_owners::Migration),
      Box::new(m20280209_000001_supervisor_live_talk_session::Migration),
      Box::new(m20280210_000001_marketplace_gone::Migration),
    ]
  }

  fn migration_table_name() -> DynIden {
    Alias::new(MIGRATIONS_TABLE).into_iden()
  }
}

/// The store brought to this build's shape: the migrations run, the baseline first; whether the baseline ran
/// now, laying every table down. A database whose record names every migration of the last release before
/// 1.0.0, and nothing else, has that record rewritten to name the baseline alone, touching no table and no
/// row; one whose record names only part of them is refused.
pub async fn up(db: &DatabaseConnection) -> Result<bool, DbErr> {
  adopt(db, MIGRATIONS_TABLE, &BEFORE, BASELINE).await?;

  let laid = Migrator::get_pending_migrations(db)
    .await?
    .iter()
    .any(|pending| pending.name() == BASELINE);

  Migrator::up(db, None).await?;

  Ok(laid)
}
