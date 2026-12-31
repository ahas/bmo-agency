//! The migrations make every table of the store in an empty database from the 1.0.0 baseline, with every
//! migration made since laid on top, and record what ran in the store's own record; an install holding the
//! record of the last release before 1.0.0 is taken as it stands and gains only what came after the baseline,
//! and one holding part of it is refused (docs/store.md, 「Its tables」).

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use sea_orm_migration::MigratorTrait;
use store::migration::AGENT_FUNCTIONS;
use store::migration::PAID_CALL_PERMITS;
use store::migration::SESSION_PROMPTS;
use store::migration::{MARKETPLACE_GONE, SUPERVISOR_LIVE_TALK_SESSION};
use store::migration::{
  ACCOUNT_NAMES_PER_OWNER, ACCOUNT_REST_HOURS, AGENT_COPIED_FROM, AGENT_DECLARATIONS, AGENT_FALLBACKS,
  AGENT_FOLLOWS_SOURCE, AGENT_KIND, AGENT_LABEL, AGENT_LABELS, AGENT_NAMED_ONLY, AGENT_PLACE_USE,
  AGENT_PROJECT_USE, AGENT_PROVIDER_PROMPTS, AGENT_ROAD_IN_USE, BASELINE, BEFORE, BUILTIN_HOLDS,
  CARD_WINDOW, CATALOGUE_GITHUB, CATALOGUE_INDEX, CATALOGUE_OWNERS, CATALOGUE_PIECES, CATALOGUE_REGISTRY,
  CUSTOM_PROVIDER_HEADERS, CUSTOM_PROVIDER_OWNERS, CUSTOM_PROVIDERS, DECLARATION_DECLARED_BY,
  DECLARATION_EDITABLE, DECLARATION_TERMS, FRONT_TABLES_GONE, JOB_CLOSE_MERGED, JOB_END_CAUSE,
  JOB_HELD_KIND, JOB_LINE_STAGE, JOB_ORDERED_BY, JOB_OVERRUNS, JOB_RESULTS, JOB_RESUMED_FROM,
  JOB_REVIEW_LIVE_CHECKS, JOB_REVIEW_NODES, JOB_REVIEW_PART_REPOSITORIES, JOB_REVIEW_PARTS,
  JOB_STAGE_SEATS, JOB_STAGE_TAKEN, JOB_STANDING_ROAD, JOB_START_TOLD, JOB_WORD_TOLD, LIVE_REVIEW_OWNERS,
  LIVE_TALK_SESSION, LIVE_TALK_SETTINGS_ROOMS, MCP_SERVER_PLUGIN, MIGRATIONS_TABLE, Migrator,
  NEW_COMMIT_CHECK, NODE_OWNERS, OLD_REST_HOURS_GONE, OWN_ROOMS, OWN_TABLES, OWNER_RELATIONS, OWNERSHIP,
  PEAK_HOURS, PERSONAL_ROLES, PIPELINES, PLATFORM_SUPERVISORS, POST_BASELINE, PROMPT_FOLLOWS_RELEASE,
  QUEUE_NOTICES, QUEUE_TAKE, REGISTERED_MODEL_RERANKER, REPOSITORY_HOST, REST_WINDOWS, REVIEW_WAIT_CLOCK,
  REVIEW_WAITS, ROAD_ACCOUNTS, ROLE_DECLARER, ROOM_BOUND_SUPERVISORS, ROOM_SESSION_SETTINGS, RUN_STAGE,
  RUN_TOOLS_RECOUNTED, SEAT_PLACE, SEAT_UNITS, SESSION_ANSWERED_AT, SUBAGENT_MODEL, SUBJECT_SETTINGS,
  SUPERVISOR_ACCOUNTS, SUPERVISOR_CHOICES, SUPERVISOR_LIVE_ANSWER, SUPERVISOR_LIVE_FORWARDNESS,
  SUPERVISOR_LIVE_ON, SUPERVISOR_LIVE_REVIEW, SUPERVISOR_LIVE_SESSION, SUPERVISOR_LIVE_SPEECH,
  SUPERVISOR_LIVE_TALK, SUPERVISOR_LOOP_RECALL, SUPERVISOR_MEMORY_SHARES, SUPERVISOR_NAME_TAG,
  SUPERVISOR_OUTPUT_LANGUAGE, SUPERVISOR_RESEARCH_ROAD, SUPERVISOR_ROAD_IN_USE, SUPERVISORS_NO_UNIT,
  SUPPORT_PATHS, SUPPORT_PER_LAUNCH, THINKING_BUDGET, TRANSLITERATOR_GONE, TRANSLITERATOR_OWN_ROAD,
  TURN_GONE, UNIT_REACH, USAGE_SOURCES, WINDOW_FIGURE_AT, WORK_CHECKS,
};

use crate::support::scratch::Scratch;

// The shapes the migrations after the baseline make, applied by hand beside it.
const OWNERSHIP_SQL: &str = include_str!("../../crates/store/src/migration/platform_ownership.sql");
const SEAT_UNITS_SQL: &str = include_str!("../../crates/store/src/migration/slot_seat_units.sql");
const UNIT_REACH_SQL: &str = include_str!("../../crates/store/src/migration/unit_reach.sql");
const SUBJECT_SETTINGS_SQL: &str = include_str!("../../crates/store/src/migration/subject_settings.sql");
const FRONT_TABLES_GONE_SQL: &str = include_str!("../../crates/store/src/migration/front_tables_gone.sql");
const SUPERVISOR_NAME_TAG_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_name_tag.sql");
const SUPERVISOR_ACCOUNTS_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_accounts.sql");
const JOB_START_TOLD_SQL: &str = include_str!("../../crates/store/src/migration/job_start_told.sql");
const JOB_END_CAUSE_SQL: &str = include_str!("../../crates/store/src/migration/job_end_cause.sql");
const AGENT_FALLBACKS_SQL: &str = include_str!("../../crates/store/src/migration/agent_fallbacks.sql");
const AGENT_LABEL_SQL: &str = include_str!("../../crates/store/src/migration/agent_label.sql");
const QUEUE_NOTICES_SQL: &str = include_str!("../../crates/store/src/migration/queue_notices.sql");
const CARD_WINDOW_SQL: &str = include_str!("../../crates/store/src/migration/card_window.sql");
const NODE_OWNERS_SQL: &str = include_str!("../../crates/store/src/migration/node_owners.sql");
const ROAD_ACCOUNTS_SQL: &str = include_str!("../../crates/store/src/migration/road_accounts.sql");
const CUSTOM_PROVIDERS_SQL: &str = include_str!("../../crates/store/src/migration/custom_providers.sql");
const ROLE_DECLARER_SQL: &str = include_str!("../../crates/store/src/migration/role_declarer.sql");
const REPOSITORY_HOST_SQL: &str = include_str!("../../crates/store/src/migration/repository_host.sql");
const AGENT_KIND_SQL: &str = include_str!("../../crates/store/src/migration/agent_kind.sql");
const AGENT_LABELS_SQL: &str = include_str!("../../crates/store/src/migration/agent_labels.sql");
const JOB_CLOSE_MERGED_SQL: &str = include_str!("../../crates/store/src/migration/job_close_merged.sql");
const SUPPORT_PER_LAUNCH_SQL: &str =
  include_str!("../../crates/store/src/migration/support_per_launch.sql");
const ACCOUNT_NAMES_PER_OWNER_SQL: &str =
  include_str!("../../crates/store/src/migration/account_names_per_owner.sql");
const AGENT_DECLARATIONS_SQL: &str =
  include_str!("../../crates/store/src/migration/agent_declarations.sql");
const DECLARATION_EDITABLE_SQL: &str =
  include_str!("../../crates/store/src/migration/declaration_editable.sql");
const CATALOGUE_PIECES_SQL: &str = include_str!("../../crates/store/src/migration/catalogue_pieces.sql");
const AGENT_NAMED_ONLY_SQL: &str = include_str!("../../crates/store/src/migration/agent_named_only.sql");
const CATALOGUE_GITHUB_SQL: &str = include_str!("../../crates/store/src/migration/catalogue_github.sql");
const QUEUE_TAKE_SQL: &str = include_str!("../../crates/store/src/migration/queue_take.sql");
const SEAT_PLACE_SQL: &str = include_str!("../../crates/store/src/migration/seat_place.sql");
const REVIEW_WAITS_SQL: &str = include_str!("../../crates/store/src/migration/review_waits.sql");
const PROMPT_FOLLOWS_RELEASE_SQL: &str =
  include_str!("../../crates/store/src/migration/prompt_follows_release.sql");
const JOB_ORDERED_BY_SQL: &str = include_str!("../../crates/store/src/migration/job_ordered_by.sql");
const RUN_STAGE_SQL: &str = include_str!("../../crates/store/src/migration/run_stage.sql");
const JOB_HELD_KIND_SQL: &str = include_str!("../../crates/store/src/migration/job_held_kind.sql");
const JOB_STANDING_ROAD_SQL: &str = include_str!("../../crates/store/src/migration/job_standing_road.sql");
const OWN_ROOMS_SQL: &str = include_str!("../../crates/store/src/migration/own_rooms.sql");
const SUPERVISOR_RESEARCH_ROAD_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_research_road.sql");
const SUPERVISOR_ROAD_IN_USE_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_road_in_use.sql");
const RUN_TOOLS_RECOUNTED_SQL: &str =
  include_str!("../../crates/store/src/migration/run_tools_recounted.sql");
const SUPPORT_PATHS_SQL: &str = include_str!("../../crates/store/src/migration/support_paths.sql");
const PLATFORM_SUPERVISORS_SQL: &str =
  include_str!("../../crates/store/src/migration/platform_supervisors.sql");
const USAGE_SOURCES_SQL: &str = include_str!("../../crates/store/src/migration/usage_sources.sql");
const DECLARATION_TERMS_SQL: &str = include_str!("../../crates/store/src/migration/declaration_terms.sql");
const SUPERVISORS_NO_UNIT_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisors_no_unit.sql");
const OWNER_RELATIONS_SQL: &str = include_str!("../../crates/store/src/migration/owner_relations.sql");
const CUSTOM_PROVIDER_OWNERS_SQL: &str =
  include_str!("../../crates/store/src/migration/custom_provider_owners.sql");
const BUILTIN_HOLDS_SQL: &str = include_str!("../../crates/store/src/migration/builtin_holds.sql");
const CUSTOM_PROVIDER_HEADERS_SQL: &str =
  include_str!("../../crates/store/src/migration/custom_provider_headers.sql");
const JOB_STAGE_SEATS_SQL: &str = include_str!("../../crates/store/src/migration/job_stage_seats.sql");
const THINKING_BUDGET_SQL: &str = include_str!("../../crates/store/src/migration/thinking_budget.sql");
const JOB_REVIEW_PARTS_SQL: &str = include_str!("../../crates/store/src/migration/job_review_parts.sql");
const JOB_REVIEW_NODES_SQL: &str = include_str!("../../crates/store/src/migration/job_review_nodes.sql");
const PIPELINES_SQL: &str = include_str!("../../crates/store/src/migration/pipelines.sql");
const AGENT_PROJECT_USE_SQL: &str = include_str!("../../crates/store/src/migration/agent_project_use.sql");
const AGENT_PLACE_USE_SQL: &str = include_str!("../../crates/store/src/migration/agent_place_use.sql");
const WINDOW_FIGURE_AT_SQL: &str = include_str!("../../crates/store/src/migration/window_figure_at.sql");
const SESSION_PROMPTS_SQL: &str = include_str!("../../crates/store/src/migration/session_prompts.sql");
const PAID_CALL_PERMITS_SQL: &str = include_str!("../../crates/store/src/migration/paid_call_permits.sql");
const SUPERVISOR_LIVE_FORWARDNESS_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_live_forwardness.sql");
const SUPERVISOR_LIVE_TALK_SESSION_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_live_talk_session.sql");
const SUPERVISOR_LIVE_REVIEW_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_live_review.sql");
const MARKETPLACE_GONE_SQL: &str = include_str!("../../crates/store/src/migration/marketplace_gone.sql");
const LIVE_REVIEW_OWNERS_SQL: &str =
  include_str!("../../crates/store/src/migration/live_review_owners.sql");
const CATALOGUE_INDEX_SQL: &str = include_str!("../../crates/store/src/migration/catalogue_index.sql");
const SUPERVISOR_CHOICES_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_choices.sql");
const AGENT_FOLLOWS_SOURCE_SQL: &str =
  include_str!("../../crates/store/src/migration/agent_follows_source.sql");
const TURN_GONE_SQL: &str = include_str!("../../crates/store/src/migration/turn_gone.sql");
const JOB_REVIEW_PART_REPOSITORIES_SQL: &str =
  include_str!("../../crates/store/src/migration/job_review_part_repositories.sql");
const JOB_OVERRUNS_SQL: &str = include_str!("../../crates/store/src/migration/job_overruns.sql");
const WORK_CHECKS_SQL: &str = include_str!("../../crates/store/src/migration/work_checks.sql");
const PEAK_HOURS_SQL: &str = include_str!("../../crates/store/src/migration/peak_hours.sql");
const ACCOUNT_REST_HOURS_SQL: &str =
  include_str!("../../crates/store/src/migration/account_rest_hours.sql");
const REST_WINDOWS_SQL: &str = include_str!("../../crates/store/src/migration/rest_windows.sql");
const OLD_REST_HOURS_GONE_SQL: &str =
  include_str!("../../crates/store/src/migration/old_rest_hours_gone.sql");
const ROOM_SESSION_SETTINGS_SQL: &str =
  include_str!("../../crates/store/src/migration/room_session_settings.sql");
const NEW_COMMIT_CHECK_SQL: &str = include_str!("../../crates/store/src/migration/new_commit_check.sql");
const LIVE_TALK_SETTINGS_ROOMS_SQL: &str =
  include_str!("../../crates/store/src/migration/live_talk_settings_rooms.sql");
const ROOM_BOUND_SUPERVISORS_SQL: &str =
  include_str!("../../crates/store/src/migration/room_bound_supervisors.sql");
const CATALOGUE_REGISTRY_SQL: &str =
  include_str!("../../crates/store/src/migration/catalogue_registry.sql");
const PERSONAL_ROLES_SQL: &str = include_str!("../../crates/store/src/migration/personal_roles.sql");
const SUBAGENT_MODEL_SQL: &str = include_str!("../../crates/store/src/migration/subagent_model.sql");
const TRANSLITERATOR_GONE_SQL: &str =
  include_str!("../../crates/store/src/migration/transliterator_gone.sql");
const AGENT_ROAD_IN_USE_SQL: &str = include_str!("../../crates/store/src/migration/agent_road_in_use.sql");
const DECLARATION_DECLARED_BY_SQL: &str =
  include_str!("../../crates/store/src/migration/declaration_declared_by.sql");
const REVIEW_WAIT_CLOCK_SQL: &str = include_str!("../../crates/store/src/migration/review_wait_clock.sql");
const JOB_STAGE_TAKEN_SQL: &str = include_str!("../../crates/store/src/migration/job_stage_taken.sql");
const JOB_RESUMED_FROM_SQL: &str = include_str!("../../crates/store/src/migration/job_resumed_from.sql");
const JOB_WORD_TOLD_SQL: &str = include_str!("../../crates/store/src/migration/job_word_told.sql");
const JOB_REVIEW_LIVE_CHECKS_SQL: &str =
  include_str!("../../crates/store/src/migration/job_review_live_checks.sql");
const JOB_LINE_STAGE_SQL: &str = include_str!("../../crates/store/src/migration/job_line_stage.sql");
const AGENT_COPIED_FROM_SQL: &str = include_str!("../../crates/store/src/migration/agent_copied_from.sql");
const SUPERVISOR_LOOP_RECALL_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_loop_recall.sql");
const SUPERVISOR_LIVE_TALK_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_live_talk.sql");
const SUPERVISOR_LIVE_ON_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_live_on.sql");
const SUPERVISOR_MEMORY_SHARES_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_memory_shares.sql");
const SUPERVISOR_LIVE_SPEECH_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_live_speech.sql");
const SUPERVISOR_LIVE_ANSWER_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_live_answer.sql");
const MCP_SERVER_PLUGIN_SQL: &str = include_str!("../../crates/store/src/migration/mcp_server_plugin.sql");
const CATALOGUE_OWNERS_SQL: &str = include_str!("../../crates/store/src/migration/catalogue_owners.sql");
const SUPERVISOR_OUTPUT_LANGUAGE_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_output_language.sql");
const AGENT_PROVIDER_PROMPTS_SQL: &str =
  include_str!("../../crates/store/src/migration/agent_provider_prompts.sql");
const SESSION_ANSWERED_AT_SQL: &str =
  include_str!("../../crates/store/src/migration/session_answered_at.sql");
const SUPERVISOR_LIVE_SESSION_SQL: &str =
  include_str!("../../crates/store/src/migration/supervisor_live_session.sql");
const LIVE_TALK_SESSION_SQL: &str = include_str!("../../crates/store/src/migration/live_talk_session.sql");
const REGISTERED_MODEL_RERANKER_SQL: &str =
  include_str!("../../crates/store/src/migration/registered_model_reranker.sql");

const JOB_RESULTS_SQL: &str = include_str!("../../crates/store/src/migration/job_results.sql");

async fn tables(scratch: &Scratch) -> Vec<String> {
  let rows = store::all(
    scratch.db(),
    "SELECT table_name::text AS name FROM information_schema.tables \
     WHERE table_schema = current_schema() AND table_type = 'BASE TABLE' ORDER BY table_name",
    vec![],
  )
  .await
  .unwrap();

  rows.iter().map(|row| row.try_get::<String>("", "name").unwrap()).collect()
}

#[tokio::test]
async fn the_migrations_make_every_table_of_the_store_and_nothing_else() {
  let scratch = Scratch::blank().await;

  store::migration::up(scratch.db()).await.unwrap();

  let mut expected: Vec<String> = OWN_TABLES.iter().map(|name| (*name).to_owned()).collect();
  expected.push(MIGRATIONS_TABLE.to_owned());
  expected.sort();
  assert_eq!(tables(&scratch).await, expected);
}

#[tokio::test]
async fn what_ran_is_recorded_in_the_stores_own_record_and_nothing_is_left_pending() {
  let scratch = Scratch::new().await;

  let ran = scratch
    .count(
      &format!(r#"SELECT COUNT(*) FROM "{MIGRATIONS_TABLE}" WHERE "version" = $1"#),
      vec![BASELINE.into()],
    )
    .await;

  assert_eq!(ran, 1);
  assert!(Migrator::get_pending_migrations(scratch.db()).await.unwrap().is_empty());
}

#[tokio::test]
async fn the_columns_carried_beyond_a_tables_first_shape_stand_after_its_row_id() {
  let scratch = Scratch::new().await;
  let columns = |table: &'static str| {
    let db = scratch.db();
    async move {
      store::all(
        db,
        "SELECT column_name::text AS name FROM information_schema.columns \
         WHERE table_schema = current_schema() AND table_name = $1 ORDER BY ordinal_position",
        vec![table.into()],
      )
      .await
      .unwrap()
      .iter()
      .map(|row| row.try_get::<String>("", "name").unwrap())
      .collect::<Vec<_>>()
    }
  };

  let roles = columns("roles").await;
  assert_eq!(
    roles[roles.len() - 12..],
    [
      "sessions",
      "description",
      "line",
      "provider_order",
      "fold_ratio",
      "active_provider",
      "active_model",
      "skills",
      "follows_asker",
      "declared_by",
      "follows_release",
      "owner_account"
    ]
  );
  let accounts = columns("claude_accounts").await;
  assert_eq!(
    accounts[accounts.len() - 10..],
    [
      "rowid",
      "owner_account",
      "endpoint_url",
      "key_file",
      "endpoint_models",
      "base_prompt",
      "node",
      "lendable",
      "owner_unit",
      "workspace"
    ]
  );
  let settings = columns("supervisor_settings").await;
  assert_eq!(
    settings[settings.len() - 19..],
    [
      "saved_settings",
      "brain_on",
      "tools_allowed",
      "loop_recall_on",
      "live_on",
      "live_hearing",
      "live_voice",
      "live_silence_ms",
      "live_patience_ms",
      "message_language",
      "voice_language",
      "briefing_language",
      "live_answer",
      "live_road",
      "live_exchange",
      "live_forwardness",
      "live_effort",
      "live_thinking",
      "live_advisor"
    ]
  );
  let room_sessions = columns("room_sessions").await;
  assert_eq!(
    room_sessions[room_sessions.len() - 5..],
    ["rowid", "spent_calls", "spent_ms", "own_program", "answered_at"]
  );
  // The ledger row of a job send keeps the stage of the item's work order it works, counted from 1;
  // a run working no stage names none (docs/run-records.md, 「The run ledger」).
  let runs = columns("runs").await;
  assert_eq!(runs[runs.len() - 1..], ["stage"]);
}

#[tokio::test]
async fn a_row_written_with_only_its_required_columns_takes_the_defaults_the_store_declares() {
  let scratch = Scratch::new().await;

  scratch
    .run(
      r#"INSERT INTO "repositories" ("name", "path", "created_at", "updated_at") VALUES ($1, $2, 0, 0)"#,
      vec!["worker-one".into(), "/checkout".into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ($1, $2)"#,
      vec!["rest_kind".into(), "day".into()],
    )
    .await;

  let row = store::one(
    scratch.db(),
    r#"SELECT "downgrade_heal", "rowid" FROM "repositories" WHERE "name" = $1"#,
    vec!["worker-one".into()],
  )
  .await
  .unwrap()
  .unwrap();

  assert_eq!(row.try_get::<i64>("", "downgrade_heal").unwrap(), 1);
  assert!(row.try_get::<i64>("", "rowid").unwrap() > 0);
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "settings""#, vec![]).await, 1);
}

#[tokio::test]
async fn a_base_prompt_an_account_names_cannot_be_removed_and_a_missing_one_cannot_be_named() {
  let scratch = Scratch::new().await;
  let account = |id: &'static str, prompt: &'static str| {
    let db = scratch.db();
    async move {
      store::run(
        db,
        r#"INSERT INTO "claude_accounts" ("id", "name", "place", "credential_kind", "credential_path",
             "added_at", "endpoint_url", "key_file", "endpoint_models", "base_prompt")
           VALUES ($1, $1, 0, 'endpoint', '/home', 0, 'https://endpoint.test', '/key', '{"opus":"pro"}', $2)"#,
        vec![id.into(), prompt.into()],
      )
      .await
    }
  };
  let remove_kept =
    || store::run(scratch.db(), r#"DELETE FROM "base_prompts" WHERE "name" = 'kept'"#, vec![]);
  scratch
    .run(
      r#"INSERT INTO "base_prompts" ("name", "label", "text") VALUES ('kept', 'Kept', 'text')"#,
      vec![],
    )
    .await;

  account("endpoint", "kept").await.unwrap();
  assert!(account("stray", "missing").await.is_err());
  assert!(remove_kept().await.is_err());

  scratch.run(r#"UPDATE "claude_accounts" SET "base_prompt" = NULL"#, vec![]).await;
  remove_kept().await.unwrap();
}

const SCHEMA: &str = include_str!("../../crates/store/src/migration/baseline.sql");

// Every column and index of the store but the record's, in one line.
fn shape_sql() -> String {
  format!(
    "SELECT COALESCE((SELECT string_agg(table_name || '.' || column_name || ' ' || data_type || ' ' || \
     is_nullable || ' ' || COALESCE(column_default, ''), ', ' ORDER BY table_name, ordinal_position) \
     FROM information_schema.columns WHERE table_schema = current_schema() AND table_name <> '{MIGRATIONS_TABLE}'), '') \
     || ' / ' || COALESCE((SELECT string_agg(indexdef, ', ' ORDER BY indexname) FROM pg_indexes \
     WHERE schemaname = current_schema() AND tablename <> '{MIGRATIONS_TABLE}'), '') AS shape"
  )
}

async fn texts(db: &DatabaseConnection, sql: &str) -> Vec<String> {
  db.query_all(Statement::from_string(DbBackend::Postgres, sql.to_owned()))
    .await
    .unwrap()
    .iter()
    .map(|row| row.try_get_by_index::<String>(0).unwrap())
    .collect()
}

async fn shape(db: &DatabaseConnection) -> Vec<String> {
  texts(db, &shape_sql()).await
}

async fn recorded(db: &DatabaseConnection) -> Vec<String> {
  texts(db, &format!(r#"SELECT "version" FROM "{MIGRATIONS_TABLE}" ORDER BY "version""#)).await
}

// Every migration this build carries, the baseline first and the ones that ran after it.
fn every_run() -> Vec<String> {
  std::iter::once(BASELINE.to_owned())
    .chain(POST_BASELINE.iter().map(|name| (*name).to_owned()))
    .chain([
      OWNERSHIP.to_owned(),
      SEAT_UNITS.to_owned(),
      UNIT_REACH.to_owned(),
      SUBJECT_SETTINGS.to_owned(),
      FRONT_TABLES_GONE.to_owned(),
      SUPERVISOR_NAME_TAG.to_owned(),
      SUPERVISOR_ACCOUNTS.to_owned(),
      JOB_START_TOLD.to_owned(),
      JOB_END_CAUSE.to_owned(),
      AGENT_FALLBACKS.to_owned(),
      AGENT_LABEL.to_owned(),
      QUEUE_NOTICES.to_owned(),
      TRANSLITERATOR_OWN_ROAD.to_owned(),
      CARD_WINDOW.to_owned(),
      NODE_OWNERS.to_owned(),
      ROAD_ACCOUNTS.to_owned(),
      CUSTOM_PROVIDERS.to_owned(),
      ROLE_DECLARER.to_owned(),
      AGENT_NAMED_ONLY.to_owned(),
      REPOSITORY_HOST.to_owned(),
      AGENT_KIND.to_owned(),
      AGENT_LABELS.to_owned(),
      JOB_CLOSE_MERGED.to_owned(),
      SUPPORT_PER_LAUNCH.to_owned(),
      ACCOUNT_NAMES_PER_OWNER.to_owned(),
      AGENT_DECLARATIONS.to_owned(),
      DECLARATION_EDITABLE.to_owned(),
      CATALOGUE_PIECES.to_owned(),
      CATALOGUE_GITHUB.to_owned(),
      QUEUE_TAKE.to_owned(),
      SEAT_PLACE.to_owned(),
      REVIEW_WAITS.to_owned(),
      PROMPT_FOLLOWS_RELEASE.to_owned(),
      JOB_ORDERED_BY.to_owned(),
      RUN_STAGE.to_owned(),
      JOB_HELD_KIND.to_owned(),
      JOB_STANDING_ROAD.to_owned(),
      OWN_ROOMS.to_owned(),
      SUPERVISOR_RESEARCH_ROAD.to_owned(),
      RUN_TOOLS_RECOUNTED.to_owned(),
      SUPPORT_PATHS.to_owned(),
      PLATFORM_SUPERVISORS.to_owned(),
      USAGE_SOURCES.to_owned(),
      DECLARATION_TERMS.to_owned(),
      SUPERVISORS_NO_UNIT.to_owned(),
      BUILTIN_HOLDS.to_owned(),
      OWNER_RELATIONS.to_owned(),
      CUSTOM_PROVIDER_OWNERS.to_owned(),
      CUSTOM_PROVIDER_HEADERS.to_owned(),
      JOB_STAGE_SEATS.to_owned(),
      THINKING_BUDGET.to_owned(),
      JOB_REVIEW_PARTS.to_owned(),
      REVIEW_WAIT_CLOCK.to_owned(),
      JOB_STAGE_TAKEN.to_owned(),
      JOB_RESUMED_FROM.to_owned(),
      JOB_WORD_TOLD.to_owned(),
      JOB_REVIEW_LIVE_CHECKS.to_owned(),
      SUPERVISOR_ROAD_IN_USE.to_owned(),
      JOB_LINE_STAGE.to_owned(),
      AGENT_COPIED_FROM.to_owned(),
      SUPERVISOR_LOOP_RECALL.to_owned(),
      REGISTERED_MODEL_RERANKER.to_owned(),
      JOB_REVIEW_NODES.to_owned(),
      DECLARATION_DECLARED_BY.to_owned(),
      PIPELINES.to_owned(),
      AGENT_PROJECT_USE.to_owned(),
      TURN_GONE.to_owned(),
      SUBAGENT_MODEL.to_owned(),
      TRANSLITERATOR_GONE.to_owned(),
      AGENT_ROAD_IN_USE.to_owned(),
      AGENT_FOLLOWS_SOURCE.to_owned(),
      JOB_REVIEW_PART_REPOSITORIES.to_owned(),
      WORK_CHECKS.to_owned(),
      SUPERVISOR_LIVE_TALK.to_owned(),
      PEAK_HOURS.to_owned(),
      ACCOUNT_REST_HOURS.to_owned(),
      PERSONAL_ROLES.to_owned(),
      CATALOGUE_REGISTRY.to_owned(),
      SUPERVISOR_LIVE_ON.to_owned(),
      SESSION_ANSWERED_AT.to_owned(),
      SUPERVISOR_MEMORY_SHARES.to_owned(),
      SUPERVISOR_LIVE_SPEECH.to_owned(),
      SUPERVISOR_LIVE_ANSWER.to_owned(),
      MCP_SERVER_PLUGIN.to_owned(),
      CATALOGUE_OWNERS.to_owned(),
      SUPERVISOR_OUTPUT_LANGUAGE.to_owned(),
      REST_WINDOWS.to_owned(),
      AGENT_PROVIDER_PROMPTS.to_owned(),
      SUPERVISOR_LIVE_SESSION.to_owned(),
      LIVE_TALK_SESSION.to_owned(),
      OLD_REST_HOURS_GONE.to_owned(),
      ROOM_SESSION_SETTINGS.to_owned(),
      NEW_COMMIT_CHECK.to_owned(),
      ROOM_BOUND_SUPERVISORS.to_owned(),
      LIVE_TALK_SETTINGS_ROOMS.to_owned(),
      AGENT_PLACE_USE.to_owned(),
      WINDOW_FIGURE_AT.to_owned(),
      SUPERVISOR_CHOICES.to_owned(),
      SUPERVISOR_LIVE_REVIEW.to_owned(),
      JOB_RESULTS.to_owned(),
      CATALOGUE_INDEX.to_owned(),
      PAID_CALL_PERMITS.to_owned(),
      JOB_OVERRUNS.to_owned(),
      AGENT_FUNCTIONS.to_owned(),
      SUPERVISOR_LIVE_FORWARDNESS.to_owned(),
      SESSION_PROMPTS.to_owned(),
      LIVE_REVIEW_OWNERS.to_owned(),
      SUPERVISOR_LIVE_TALK_SESSION.to_owned(),
      MARKETPLACE_GONE.to_owned(),
    ])
    .collect()
}

// A blank database holding the baseline's schema and a row, recorded as an install from before 1.0.0 that ran
// the first `through` migrations of its last release.
async fn installed(through: usize) -> Scratch {
  let scratch = Scratch::blank().await;
  let db = scratch.db();

  db.execute_unprepared(SCHEMA).await.unwrap();
  db.execute_unprepared(&format!(
    r#"CREATE TABLE "{MIGRATIONS_TABLE}" ("version" varchar PRIMARY KEY, "applied_at" bigint NOT NULL)"#
  ))
  .await
  .unwrap();
  for version in &BEFORE[..through] {
    db.execute_unprepared(&format!(
      r#"INSERT INTO "{MIGRATIONS_TABLE}" ("version", "applied_at") VALUES ('{version}', 1)"#
    ))
    .await
    .unwrap();
  }
  scratch
    .run(r#"INSERT INTO "settings" ("key", "value") VALUES ('rest_kind', 'day')"#, vec![])
    .await;

  scratch
}

const AGENT_FUNCTIONS_SQL: &str = include_str!("../../crates/store/src/migration/agent_functions.sql");

#[tokio::test]
async fn only_a_store_that_holds_agents_is_written_what_keeps_its_features_as_they_stood() {
  let scratch = Scratch::new().await;
  let held = r#"SELECT "key" AS "text" FROM "settings" WHERE "key" = 'agent_function:screen-watcher'"#;

  scratch.db().execute_unprepared(AGENT_FUNCTIONS_SQL).await.unwrap();
  assert!(texts(scratch.db(), held).await.is_empty());

  scratch
    .run(r#"INSERT INTO "role_agents" ("name", "role") VALUES ('one', 'worker')"#, vec![])
    .await;
  scratch.db().execute_unprepared(AGENT_FUNCTIONS_SQL).await.unwrap();
  assert_eq!(texts(scratch.db(), held).await, ["agent_function:screen-watcher"]);
}

#[tokio::test]
async fn a_live_talk_set_before_its_switch_stays_on_and_one_with_no_model_stays_off() {
  let scratch = Scratch::blank().await;

  scratch
    .db()
    .execute_unprepared(
      r#"CREATE TABLE "supervisor_settings" ("agent" text, "live_model" text);
         INSERT INTO "supervisor_settings" VALUES ('agent-a', 'talker'), ('agent-b', NULL);"#,
    )
    .await
    .unwrap();
  scratch.db().execute_unprepared(SUPERVISOR_LIVE_ON_SQL).await.unwrap();

  let on = r#"SELECT COUNT(*) FROM "supervisor_settings" WHERE "live_on" = 1 AND "agent" = 'agent-a'"#;
  let off = r#"SELECT COUNT(*) FROM "supervisor_settings" WHERE "live_on" IS NULL AND "agent" = 'agent-b'"#;

  assert_eq!(scratch.count(on, vec![]).await, 1);
  assert_eq!(scratch.count(off, vec![]).await, 1);
}

// The owners the migration keeps of the supervisors laid down as `rows`.
async fn review_owners_kept(rows: &str) -> Vec<String> {
  let scratch = Scratch::blank().await;

  scratch
    .db()
    .execute_unprepared(&format!(
      r#"CREATE TABLE "settings" ("key" text PRIMARY KEY, "value" text);
         CREATE TABLE "supervisors" ("name" text, "owner_account" bigint);
         CREATE TABLE "supervisor_settings" ("agent" text, "live_review" bigint);
         {rows}"#
    ))
    .await
    .unwrap();
  scratch.db().execute_unprepared(LIVE_REVIEW_OWNERS_SQL).await.unwrap();

  texts(scratch.db(), r#"SELECT "key" || '=' || "value" FROM "settings""#).await
}

#[tokio::test]
async fn the_owners_of_the_supervisors_that_reviewed_their_talks_are_kept_once_each() {
  let mixed = r#"
    INSERT INTO "supervisors" VALUES ('a', 40), ('b', 40), ('c', 41), ('d', NULL);
    INSERT INTO "supervisor_settings" VALUES ('a', 1), ('b', 1), ('c', 0), ('d', 1), ('gone', 1);"#;
  let none = r#"
    INSERT INTO "supervisors" VALUES ('a', 40), ('b', NULL);
    INSERT INTO "supervisor_settings" VALUES ('a', 0), ('b', NULL), ('gone', 1);"#;

  assert_eq!(review_owners_kept(mixed).await, ["live_review_owners=[40, null]"]);
  assert!(review_owners_kept(none).await.is_empty());
}

#[tokio::test]
async fn an_agent_switched_off_for_use_in_places_stays_off_under_the_new_name() {
  let scratch = Scratch::blank().await;

  scratch
    .db()
    .execute_unprepared(
      r#"CREATE TABLE "role_agents" ("name" text, "project_use" bigint NOT NULL DEFAULT 1);
         INSERT INTO "role_agents" VALUES ('off', 0), ('on', 1);"#,
    )
    .await
    .unwrap();
  scratch.db().execute_unprepared(AGENT_PLACE_USE_SQL).await.unwrap();

  let kept = r#"SELECT COUNT(*) FROM "role_agents"
    WHERE ("name" = 'off' AND "place_use" = 0) OR ("name" = 'on' AND "place_use" = 1)"#;

  assert_eq!(scratch.count(kept, vec![]).await, 2);
}

#[tokio::test]
async fn dropping_the_live_answer_keeps_the_live_talk_and_closes_the_runs_it_left() {
  let scratch = Scratch::blank().await;
  let db = scratch.db();

  db.execute_unprepared(
    r#"CREATE TABLE "supervisor_settings" ("agent" text, "live_model" text, "live_recent_on" bigint,
         "live_on" bigint, "live_hearing" bigint, "live_voice" bigint, "live_silence_ms" bigint,
         "live_patience_ms" bigint);
       CREATE TABLE "runs" ("work_unit" text, "started_at" bigint, "finished_at" bigint, "outcome" text);
       INSERT INTO "supervisor_settings" VALUES ('agent-a', 'talker', 1, 1, 3, 4, 300, 2000);
       INSERT INTO "runs" VALUES ('live:1:0', 5, NULL, NULL), ('job-1', 5, NULL, NULL);"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(SUPERVISOR_LIVE_ANSWER_SQL).await.unwrap();

  let kept = r#"SELECT COUNT(*) FROM "supervisor_settings" WHERE "live_on" = 1 AND "live_hearing" = 3
    AND "live_voice" = 4 AND "live_silence_ms" = 300 AND "live_patience_ms" = 2000"#;
  let cut = r#"SELECT COUNT(*) FROM "runs" WHERE "outcome" = 'cut' AND "work_unit" = 'live:1:0'"#;
  let open = r#"SELECT COUNT(*) FROM "runs" WHERE "finished_at" IS NULL AND "work_unit" = 'job-1'"#;

  assert_eq!(scratch.count(kept, vec![]).await, 1);
  assert_eq!(scratch.count(cut, vec![]).await, 1);
  assert_eq!(scratch.count(open, vec![]).await, 1);
}

#[tokio::test]
async fn a_held_session_is_seeded_with_its_latest_finished_run_and_one_held_by_none_with_nothing() {
  let scratch = Scratch::blank().await;
  let db = scratch.db();

  db.execute_unprepared(
    r#"CREATE TABLE "supervisors" ("name" text, "session_id" text);
       CREATE TABLE "own_room_sessions" ("agent" text, "chat_id" bigint, "session_id" text);
       CREATE TABLE "room_sessions" ("agent" text, "chat_id" bigint, "harness_session" text);
       CREATE TABLE "runs" ("agent" text, "chat_id" bigint, "finished_at" bigint);
       INSERT INTO "supervisors" VALUES ('held', 's'), ('let-go', NULL);
       INSERT INTO "own_room_sessions" VALUES ('held', 1, 's'), ('held', 2, NULL);
       INSERT INTO "room_sessions" VALUES ('held', 1, 's'), ('held', 2, NULL);
       INSERT INTO "runs" VALUES ('held', 1, 100), ('held', 1, 200), ('held', 2, 300), ('held', 1, NULL),
         ('let-go', 1, 400)"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(SESSION_ANSWERED_AT_SQL).await.unwrap();

  for (table, seeded) in [("supervisors", 300), ("own_room_sessions", 200), ("room_sessions", 200)] {
    assert_eq!(
      texts(
        db,
        &format!(r#"SELECT "answered_at"::text AS "text" FROM "{table}" WHERE "answered_at" IS NOT NULL"#)
      )
      .await,
      [seeded.to_string()],
      "{table}"
    );
  }
}

#[tokio::test]
async fn the_rest_hours_set_a_provider_at_a_time_are_copied_to_windows_at_the_same_times() {
  let scratch = Scratch::blank().await;
  let db = scratch.db();

  db.execute_unprepared(
    r#"CREATE TABLE "provider_peak_hours" ("id" bigint, "provider" text, "days" text, "starts" text,
         "ends" text, "timezone" text, "updated_at" bigint);
       INSERT INTO "provider_peak_hours" VALUES
         (9, 'second', '[1,2]', '01:00', '04:00', 'UTC', 6),
         (3, 'first', '[1,2]', '01:00', '04:00', 'UTC', 5);"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(ACCOUNT_REST_HOURS_SQL).await.unwrap();
  db.execute_unprepared(
    r#"INSERT INTO "account_rest_hours" VALUES
         (7, 'first', '[{"days":[6,7],"starts":"22:00","ends":"02:00","timezone":"Asia/Seoul"},
           {"days":[3],"starts":"09:00","ends":"10:00","timezone":"UTC"}]', 8),
         (7, 'second', '[]', 9)"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(REST_WINDOWS_SQL).await.unwrap();

  let windows = r#"SELECT concat_ws(' ', COALESCE("account"::text, 'platform'), "every_provider", "provider",
      "days", "starts", "ends", "timezone", "updated_at")
    FROM "rest_windows" JOIN "rest_window_providers" ON "window_id" = "id" ORDER BY "id""#;
  let copied = [
    "platform 0 first [1,2] 01:00 04:00 UTC 5",
    "platform 0 second [1,2] 01:00 04:00 UTC 6",
    "7 0 first [6,7] 22:00 02:00 Asia/Seoul 8",
    "7 0 first [3] 09:00 10:00 UTC 8",
  ];
  assert_eq!(texts(db, windows).await, copied);
  let without = r#"SELECT "account" || ' ' || "provider" FROM "account_rest_without_defaults" ORDER BY 1"#;
  assert_eq!(texts(db, without).await, ["7 first", "7 second"]);
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "provider_peak_hours""#, vec![]).await, 2);
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "account_rest_hours""#, vec![]).await, 2);

  db.execute_unprepared(OLD_REST_HOURS_GONE_SQL).await.unwrap();
  db.execute_unprepared(ROOM_SESSION_SETTINGS_SQL).await.unwrap();
  assert_eq!(texts(db, windows).await, copied);
  assert_eq!(texts(db, without).await, ["7 first", "7 second"]);
}

#[tokio::test]
async fn a_blank_database_gets_the_baseline_and_every_migration_made_since() {
  let migrated = Scratch::blank().await;
  assert!(store::migration::up(migrated.db()).await.unwrap());
  let laid = Scratch::blank().await;
  laid.db().execute_unprepared(SCHEMA).await.unwrap();
  laid.db().execute_unprepared(OWNERSHIP_SQL).await.unwrap();
  laid.db().execute_unprepared(SEAT_UNITS_SQL).await.unwrap();
  laid.db().execute_unprepared(UNIT_REACH_SQL).await.unwrap();
  laid.db().execute_unprepared(SUBJECT_SETTINGS_SQL).await.unwrap();
  laid.db().execute_unprepared(FRONT_TABLES_GONE_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_NAME_TAG_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_ACCOUNTS_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_START_TOLD_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_END_CAUSE_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_FALLBACKS_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_LABEL_SQL).await.unwrap();
  laid.db().execute_unprepared(QUEUE_NOTICES_SQL).await.unwrap();
  laid.db().execute_unprepared(CARD_WINDOW_SQL).await.unwrap();
  laid.db().execute_unprepared(NODE_OWNERS_SQL).await.unwrap();
  laid.db().execute_unprepared(ROAD_ACCOUNTS_SQL).await.unwrap();
  laid.db().execute_unprepared(CUSTOM_PROVIDERS_SQL).await.unwrap();
  laid.db().execute_unprepared(ROLE_DECLARER_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_NAMED_ONLY_SQL).await.unwrap();
  laid.db().execute_unprepared(REPOSITORY_HOST_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_KIND_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_LABELS_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_CLOSE_MERGED_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPPORT_PER_LAUNCH_SQL).await.unwrap();
  laid.db().execute_unprepared(ACCOUNT_NAMES_PER_OWNER_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_DECLARATIONS_SQL).await.unwrap();
  laid.db().execute_unprepared(DECLARATION_EDITABLE_SQL).await.unwrap();
  laid.db().execute_unprepared(CATALOGUE_PIECES_SQL).await.unwrap();
  laid.db().execute_unprepared(CATALOGUE_GITHUB_SQL).await.unwrap();
  laid.db().execute_unprepared(QUEUE_TAKE_SQL).await.unwrap();
  laid.db().execute_unprepared(SEAT_PLACE_SQL).await.unwrap();
  laid.db().execute_unprepared(REVIEW_WAITS_SQL).await.unwrap();
  laid.db().execute_unprepared(PROMPT_FOLLOWS_RELEASE_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_ORDERED_BY_SQL).await.unwrap();
  laid.db().execute_unprepared(RUN_STAGE_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_HELD_KIND_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_STANDING_ROAD_SQL).await.unwrap();
  laid.db().execute_unprepared(OWN_ROOMS_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_RESEARCH_ROAD_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPPORT_PATHS_SQL).await.unwrap();
  laid.db().execute_unprepared(PLATFORM_SUPERVISORS_SQL).await.unwrap();
  laid.db().execute_unprepared(USAGE_SOURCES_SQL).await.unwrap();
  laid.db().execute_unprepared(DECLARATION_TERMS_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISORS_NO_UNIT_SQL).await.unwrap();
  laid.db().execute_unprepared(BUILTIN_HOLDS_SQL).await.unwrap();
  laid.db().execute_unprepared(OWNER_RELATIONS_SQL).await.unwrap();
  laid.db().execute_unprepared(CUSTOM_PROVIDER_OWNERS_SQL).await.unwrap();
  laid.db().execute_unprepared(CUSTOM_PROVIDER_HEADERS_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_STAGE_SEATS_SQL).await.unwrap();
  laid.db().execute_unprepared(THINKING_BUDGET_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_REVIEW_PARTS_SQL).await.unwrap();
  laid.db().execute_unprepared(REVIEW_WAIT_CLOCK_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_STAGE_TAKEN_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_RESUMED_FROM_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_WORD_TOLD_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_REVIEW_LIVE_CHECKS_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_ROAD_IN_USE_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_LINE_STAGE_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_COPIED_FROM_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_LOOP_RECALL_SQL).await.unwrap();
  laid.db().execute_unprepared(REGISTERED_MODEL_RERANKER_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_REVIEW_NODES_SQL).await.unwrap();
  laid.db().execute_unprepared(DECLARATION_DECLARED_BY_SQL).await.unwrap();
  laid.db().execute_unprepared(PIPELINES_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_PROJECT_USE_SQL).await.unwrap();
  laid.db().execute_unprepared(TURN_GONE_SQL).await.unwrap();
  laid.db().execute_unprepared(SUBAGENT_MODEL_SQL).await.unwrap();
  laid.db().execute_unprepared(TRANSLITERATOR_GONE_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_ROAD_IN_USE_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_FOLLOWS_SOURCE_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_REVIEW_PART_REPOSITORIES_SQL).await.unwrap();
  laid.db().execute_unprepared(WORK_CHECKS_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_LIVE_TALK_SQL).await.unwrap();
  laid.db().execute_unprepared(PEAK_HOURS_SQL).await.unwrap();
  laid.db().execute_unprepared(ACCOUNT_REST_HOURS_SQL).await.unwrap();
  laid.db().execute_unprepared(PERSONAL_ROLES_SQL).await.unwrap();
  laid.db().execute_unprepared(CATALOGUE_REGISTRY_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_LIVE_ON_SQL).await.unwrap();
  laid.db().execute_unprepared(SESSION_ANSWERED_AT_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_MEMORY_SHARES_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_LIVE_SPEECH_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_LIVE_ANSWER_SQL).await.unwrap();
  laid.db().execute_unprepared(MCP_SERVER_PLUGIN_SQL).await.unwrap();
  laid.db().execute_unprepared(CATALOGUE_OWNERS_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_OUTPUT_LANGUAGE_SQL).await.unwrap();
  laid.db().execute_unprepared(REST_WINDOWS_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_PROVIDER_PROMPTS_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_LIVE_SESSION_SQL).await.unwrap();
  laid.db().execute_unprepared(LIVE_TALK_SESSION_SQL).await.unwrap();
  laid.db().execute_unprepared(OLD_REST_HOURS_GONE_SQL).await.unwrap();
  laid.db().execute_unprepared(ROOM_SESSION_SETTINGS_SQL).await.unwrap();
  laid.db().execute_unprepared(ROOM_BOUND_SUPERVISORS_SQL).await.unwrap();
  laid.db().execute_unprepared(LIVE_TALK_SETTINGS_ROOMS_SQL).await.unwrap();
  laid.db().execute_unprepared(AGENT_PLACE_USE_SQL).await.unwrap();
  laid.db().execute_unprepared(WINDOW_FIGURE_AT_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_CHOICES_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_LIVE_REVIEW_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_RESULTS_SQL).await.unwrap();
  laid.db().execute_unprepared(CATALOGUE_INDEX_SQL).await.unwrap();
  laid.db().execute_unprepared(PAID_CALL_PERMITS_SQL).await.unwrap();
  laid.db().execute_unprepared(JOB_OVERRUNS_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_LIVE_FORWARDNESS_SQL).await.unwrap();
  laid.db().execute_unprepared(SESSION_PROMPTS_SQL).await.unwrap();
  laid.db().execute_unprepared(LIVE_REVIEW_OWNERS_SQL).await.unwrap();
  laid.db().execute_unprepared(SUPERVISOR_LIVE_TALK_SESSION_SQL).await.unwrap();
  laid.db().execute_unprepared(MARKETPLACE_GONE_SQL).await.unwrap();

  assert_eq!(shape(migrated.db()).await, shape(laid.db()).await);
  assert_eq!(recorded(migrated.db()).await, every_run());
  assert!(!store::migration::up(migrated.db()).await.unwrap());
}

#[tokio::test]
async fn an_install_at_the_last_release_before_the_baseline_only_has_its_record_rewritten_and_gains_the_migrations_since()
 {
  let scratch = installed(BEFORE.len()).await;
  let db = scratch.db();
  let current = {
    let fresh = Scratch::blank().await;
    store::migration::up(fresh.db()).await.unwrap();
    shape(fresh.db()).await
  };

  // The record is rewritten to name the baseline alone, touching no table; the migrations made since the
  // baseline then run onto the standing shape, which needs the renames and the new columns.
  assert!(!store::migration::up(db).await.unwrap());
  assert_eq!(recorded(db).await, every_run());
  assert_eq!(
    shape(db).await,
    current,
    "the carried migrations bring the laid baseline to this build's shape"
  );
  assert_eq!(texts(db, r#"SELECT "key" || '=' || "value" FROM "settings""#).await, ["rest_kind=day"]);

  // A second start finds every migration recorded and changes nothing.
  assert!(!store::migration::up(db).await.unwrap());
  assert_eq!(recorded(db).await, every_run());
  assert_eq!(shape(db).await, current);
}

#[tokio::test]
async fn the_node_owners_migration_keeps_every_record_and_marks_the_node_that_placed_each_account_its_default()
 {
  let laid = Scratch::blank().await;
  let db = laid.db();

  for sql in [
    SCHEMA,
    OWNERSHIP_SQL,
    SEAT_UNITS_SQL,
    UNIT_REACH_SQL,
    SUBJECT_SETTINGS_SQL,
    FRONT_TABLES_GONE_SQL,
    SUPERVISOR_NAME_TAG_SQL,
    SUPERVISOR_ACCOUNTS_SQL,
    JOB_START_TOLD_SQL,
    JOB_END_CAUSE_SQL,
    AGENT_FALLBACKS_SQL,
    AGENT_LABEL_SQL,
    QUEUE_NOTICES_SQL,
    CARD_WINDOW_SQL,
  ] {
    db.execute_unprepared(sql).await.unwrap();
  }
  db.execute_unprepared(
    r#"INSERT INTO "person_nodes" ("owner_account", "node", "set_at", "shared", "own") VALUES
         ('1', 'pc-a', 3, true, false), ('7', 'pc-a', 2, true, false),
         ('60', 'u4', 1, true, false), ('8', 'box', 9, false, false), ('8', 'pc-8', 1, false, true)"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(NODE_OWNERS_SQL).await.unwrap();

  let rows = db
    .query_all(Statement::from_string(
      DbBackend::Postgres,
      r#"SELECT "owner_account" || ' ' || "node" || ' ' || "co_owned"::text || ' ' || "is_default"::text AS "row"
         FROM "person_nodes" ORDER BY "owner_account", "node""#,
    ))
    .await
    .unwrap()
    .iter()
    .map(|row| row.try_get::<String>("", "row").unwrap())
    .collect::<Vec<_>>();

  assert_eq!(
    rows,
    [
      "1 pc-a true true",
      "60 u4 true true",
      "7 pc-a true true",
      "8 box false false",
      "8 pc-8 false true",
    ]
  );
}

#[tokio::test]
async fn a_platform_row_on_claude_code_is_written_out_as_the_accounts_it_walked_in_their_order() {
  let scratch = Scratch::blank().await;
  let db = scratch.db();

  store::migration::up(db).await.unwrap();
  db.execute_unprepared(
    r#"
INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at")
  VALUES ('login-1', 'login-1', 1, 1, 'directory', '/tmp/one', 1),
         ('login-2', 'login-2', 2, 1, 'directory', '/tmp/two', 1),
         ('off', 'off', 3, 0, 'directory', '/tmp/three', 1);
INSERT INTO "settings" ("key", "value") VALUES ('claude_account_chosen', 'login-2');
INSERT INTO "role_agents" ("name", "role", "provider", "model", "effort", "enabled", "keeps_cache", "added_at",
    "sessions", "fallbacks")
  VALUES ('coder-01', 'coder', 'claude-code', 'claude-opus-5-5', 'medium', 1, 0, 1, 'keep',
    '[{"provider":"deepseek","model":"deepseek-flash"}]');
INSERT INTO "role_agents" ("name", "role", "provider", "model", "enabled", "keeps_cache", "added_at", "sessions",
    "owner_account")
  VALUES ('mine', 'coder', 'claude-code', 'claude-opus-5-5', 1, 0, 1, 'keep', 7);
"#,
  )
  .await
  .unwrap();

  store::migration::roads_written_out(db).await.unwrap();

  let row = |name: &str| {
    let name = name.to_owned();

    async move {
      store::one(
        db,
        r#"SELECT "account", "fallbacks" FROM "role_agents" WHERE "name" = $1"#,
        vec![name.into()],
      )
      .await
      .unwrap()
      .unwrap()
    }
  };
  let written = row("coder-01").await;
  let later: serde_json::Value =
    serde_json::from_str(&written.try_get::<String>("", "fallbacks").unwrap()).unwrap();

  // The chosen account first, then the owner's order; one switched off is none of them; the later road kept after.
  assert_eq!(written.try_get::<Option<String>>("", "account").unwrap().as_deref(), Some("login-2"));
  assert_eq!(later[0]["account"], "login-1");
  assert_eq!(later[0]["effort"], "medium");
  assert_eq!(later[1]["provider"], "deepseek");
  assert_eq!(later.as_array().unwrap().len(), 2);

  // A person's row is left to their supply.
  assert_eq!(row("mine").await.try_get::<Option<String>>("", "account").unwrap(), None);
}

// "a supervisor and a checkout of one name keep their records apart by the kind each record names"
#[tokio::test]
async fn the_agent_kind_migration_marks_each_standing_record_by_what_it_already_says_of_its_writer() {
  let laid = Scratch::blank().await;
  let db = laid.db();

  for sql in [
    SCHEMA,
    OWNERSHIP_SQL,
    SEAT_UNITS_SQL,
    UNIT_REACH_SQL,
    SUBJECT_SETTINGS_SQL,
    FRONT_TABLES_GONE_SQL,
    SUPERVISOR_NAME_TAG_SQL,
    SUPERVISOR_ACCOUNTS_SQL,
    JOB_START_TOLD_SQL,
    JOB_END_CAUSE_SQL,
    AGENT_FALLBACKS_SQL,
    AGENT_LABEL_SQL,
    QUEUE_NOTICES_SQL,
    CARD_WINDOW_SQL,
    NODE_OWNERS_SQL,
    ROAD_ACCOUNTS_SQL,
    CUSTOM_PROVIDERS_SQL,
    ROLE_DECLARER_SQL,
    AGENT_NAMED_ONLY_SQL,
    REPOSITORY_HOST_SQL,
  ] {
    db.execute_unprepared(sql).await.unwrap();
  }
  db.execute_unprepared(
    r#"INSERT INTO "supervisors" ("name", "session_scope", "turn_shape", "created_at", "updated_at")
         VALUES ('sup', 'agent', 'window', 0, 0);
       INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name", "state",
           "started_at", "prompt", "item_agent")
         VALUES (1, 1, 1, 'sup', 1, 'repo', 'done', 0, '', NULL), (2, 2, 2, 'sup', 2, 'repo-w2', 'done', 0, '', 'seat-1');
       INSERT INTO "agent_log" ("id", "agent", "run", "at", "kind", "text", "job_id") VALUES
         (1, 'repo', 'r', 1, 'note', 'a job under its checkout', 1),
         (2, 'seat-1', 'r', 1, 'note', 'a job under its item''s agent', 2),
         (3, 'sup', 'r', 1, 'note', 'a supervisor''s own', NULL),
         (4, 'repo', 'r', 1, 'note', 'a checkout''s own', NULL),
         (5, 'gate', 'r', 1, 'note', 'a name of no row', NULL);
       INSERT INTO "runs" ("id", "agent", "work_unit", "depth", "started_at") VALUES
         (1, 'sup', 'u', 0, 0), (2, 'repo', 'u', 0, 0), (3, 'seat-1', 'u', 0, 0)"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(AGENT_KIND_SQL).await.unwrap();

  let kinds = |table: &str| {
    format!(
      r#"SELECT "agent" || ' ' || COALESCE("agent_kind", 'none') AS "text" FROM "{table}" ORDER BY "id""#
    )
  };

  assert_eq!(
    texts(db, &kinds("agent_log")).await,
    ["repo none", "seat-1 none", "sup supervisor", "repo checkout", "gate none"]
  );
  assert_eq!(texts(db, &kinds("runs")).await, ["sup supervisor", "repo checkout", "seat-1 none"]);
}

// "a closed run whose nought counted none of the tool lines its span holds is counted again by its span, and a real
// nought stays"
#[tokio::test]
async fn the_run_tools_migration_counts_again_a_nought_that_counted_none_of_its_lines() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  db.execute_unprepared(
    r#"INSERT INTO "runs" ("id", "agent", "work_unit", "depth", "started_at", "finished_at", "tool_count") VALUES
         (1, 'repo', 'job-1', 0, 100, 200, 0),
         (2, 'repo', 'job-1', 0, 300, 400, 0),
         (3, 'repo', 'job-2', 0, 100, 200, 2),
         (4, 'repo', 'job-3', 0, 100, NULL, NULL),
         (5, 'repo', 'job-4', 0, 100, 200, 0);
       INSERT INTO "agent_log" ("agent", "run", "at", "kind", "text") VALUES
         ('seat-1', 'job-1', 150, 'tool', 'a call within the first span'),
         ('seat-1', 'job-1', 180, 'tool', 'another call within the first span'),
         ('seat-1', 'job-1', 250, 'tool', 'a call between the spans'),
         ('seat-1', 'job-1', 350, 'note', 'no call within the second span'),
         ('seat-1', 'job-2', 150, 'tool', 'a call that was counted'),
         ('seat-1', 'job-3', 150, 'tool', 'a call of a run still open'),
         ('seat-1', 'job-5', 150, 'tool', 'another unit''s call stays its own')"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(RUN_TOOLS_RECOUNTED_SQL).await.unwrap();

  assert_eq!(
    texts(
      db,
      r#"SELECT "id" || ' ' || COALESCE("tool_count"::text, 'none') AS "text" FROM "runs" ORDER BY "id""#
    )
    .await,
    ["1 2", "2 0", "3 2", "4 none", "5 0"]
  );
}

// "a job's line filed before the stage stood takes the stage of the ledger's run whose unit and span hold it"
#[tokio::test]
async fn the_job_line_stage_migration_stamps_each_job_line_with_the_stage_of_the_run_that_wrote_it() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  db.execute_unprepared(
    r#"ALTER TABLE "agent_log" DROP COLUMN "stage";
       INSERT INTO "runs" ("id", "agent", "work_unit", "depth", "started_at", "finished_at", "stage") VALUES
         (1, 'repo', 'job-1', 0, 100, 200, 1),
         (2, 'repo', 'job-1', 0, 300, 400, 2),
         (3, 'repo', 'job-1', 0, 500, 600, 1),
         (4, 'repo', 'job-2', 0, 100, 200, NULL);
       INSERT INTO "agent_log" ("agent", "run", "at", "kind", "text", "job_id") VALUES
         ('seat-1', 'job-1', 150, 'text', 'first stage', 1),
         ('seat-1', 'job-1', 250, 'text', 'between sends', 1),
         ('seat-1', 'job-1', 350, 'text', 'second stage', 1),
         ('seat-1', 'job-1', 550, 'text', 'first stage again', 1),
         ('seat-1', 'job-1', 160, 'text', 'no job''s line', NULL),
         ('seat-1', 'job-2', 150, 'text', 'a run of no stage', 2)"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(JOB_LINE_STAGE_SQL).await.unwrap();

  assert_eq!(
    texts(
      db,
      r#"SELECT "text" || ': ' || COALESCE("stage"::text, 'none') AS "text" FROM "agent_log" ORDER BY "id""#
    )
    .await,
    [
      "first stage: 1",
      "between sends: none",
      "second stage: 2",
      "first stage again: 1",
      "no job's line: none",
      "a run of no stage: none"
    ]
  );
}

// How many rows of one table stand marked as following the release.
async fn marked(scratch: &Scratch, table: &str, of: &str) -> i64 {
  scratch
    .count(&format!("SELECT count(*) FROM {table} WHERE follows_release = 1 AND {of}"), vec![])
    .await
}

// The rows standing when the mark began, told apart by the record of texts the repository released
// (docs/store.md, 「The mark's beginning」). A text is told by what it says, trailing whitespace aside, and
// only for the slot whose file gave it; a base prompt a caller saved is theirs whatever the text.
#[tokio::test]
async fn the_rows_standing_when_the_prompt_mark_began_are_told_by_the_released_texts() {
  let scratch = Scratch::new().await;
  // A text the record holds: the file where it has not moved since the record began, and the copy kept under
  // tests/store/released of one that has, since a text released later needs no entry in the record.
  let released = |file: &str| {
    let at = |folder: &str| format!("{}/{folder}/{file}", env!("CARGO_MANIFEST_DIR"));

    std::fs::read_to_string(at("tests/store/released"))
      .or_else(|_| std::fs::read_to_string(at("prompts/roles")))
      .or_else(|_| std::fs::read_to_string(at("prompts/base")))
      .unwrap()
  };
  let (coder, producer, provider_prompt, dsh) = (
    released("coder.md"),
    released("producer.md"),
    released("coder-claude-code.md"),
    released("dsh.md"),
  );

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "max_concurrent", "prompt", "position", "created_at", "updated_at")
         VALUES ('coder', 'Coder', 1, $1, 0, 0, 0),
                ('worker', 'Worker', 1, $1, 1, 0, 0),
                ('producer', 'Producer', 1, $2, 2, 0, 0),
                ('mine', 'Mine', 1, 'A word of my own, whatever any release said.', 3, 0, 0),
                ('blank', 'Blank', 1, NULL, 4, 0, 0)"#,
      vec![coder.into(), format!("{producer}   \n\n").into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "role_provider_prompts" ("role", "provider", "prompt", "updated_at")
         VALUES ('coder', 'claude-code', $1, 0), ('coder', 'codex', $1, 0)"#,
      vec![provider_prompt.into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "base_prompts" ("name", "label", "text") VALUES ('dsh', 'DeepSeek Harness based', $1),
         ('mine', 'Mine', 'A word of my own, whatever any release said.')"#,
      vec![dsh.into()],
    )
    .await;

  store::prompt_source::mark_whose_text_each_prompt_holds(scratch.db()).await.unwrap();

  assert_eq!(
    (
      marked(&scratch, "roles", "name = 'coder'").await,
      marked(&scratch, "roles", "name = 'producer'").await
    ),
    (1, 1)
  );
  assert_eq!(
    (
      marked(&scratch, "roles", "name = 'worker'").await,
      marked(&scratch, "roles", "name = 'mine'").await
    ),
    (0, 0),
    "a released text counts only for the slot its file gave it, and a text of no release is the person's"
  );
  assert_eq!(
    marked(&scratch, "roles", "name = 'blank'").await,
    0,
    "a row holding no prompt holds no text of a release"
  );
  assert_eq!(
    (
      marked(&scratch, "role_provider_prompts", "provider = 'claude-code'").await,
      marked(&scratch, "role_provider_prompts", "provider = 'codex'").await
    ),
    (1, 0),
    "a provider prompt counts for its own role and provider"
  );
  assert_eq!(
    (
      marked(&scratch, "base_prompts", "name = 'dsh'").await,
      marked(&scratch, "base_prompts", "name = 'mine'").await
    ),
    (1, 0)
  );

  // A save names its writer where a seed names nobody, and that outranks the text it left behind.
  scratch
    .run(r#"UPDATE "base_prompts" SET "updated_by" = 'console' WHERE "name" = 'dsh'"#, vec![])
    .await;
  store::prompt_source::mark_whose_text_each_prompt_holds(scratch.db()).await.unwrap();

  assert_eq!(
    marked(&scratch, "base_prompts", "name = 'dsh'").await,
    0,
    "a prompt a caller saved is their own"
  );
}

// "the supervisors the settings' administrator owns, and those no one owns yet, are marked as serving the platform;
// another account's and a unit's are not"
#[tokio::test]
async fn the_platform_supervisors_migration_marks_the_administrators_supervisors_and_the_unowned() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  db.execute_unprepared(
    r#"ALTER TABLE "supervisors" DROP COLUMN "serves_platform";
       ALTER TABLE "supervisors" ADD COLUMN "owner_unit" bigint;
       INSERT INTO "settings" ("key", "value") VALUES ('users_administrator', ' 7 (the owner)');
       INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "created_at", "updated_at",
           "owner_account", "owner_unit") VALUES
         ('admins', 'agent', 'window', 0, 0, 7, NULL),
         ('unowned', 'agent', 'window', 0, 0, NULL, NULL),
         ('persons', 'agent', 'window', 0, 0, 8, NULL),
         ('units', 'agent', 'window', 0, 0, NULL, 3)"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(PLATFORM_SUPERVISORS_SQL).await.unwrap();

  assert_eq!(
    texts(
      db,
      r#"SELECT "name" || ' ' || "serves_platform" AS "text" FROM "supervisors" ORDER BY "name""#
    )
    .await,
    ["admins 1", "persons 0", "units 0", "unowned 1"]
  );
}

// "a supervisor standing under a unit is filed under the settings' administrator, and the unit column goes"
#[tokio::test]
async fn the_supervisors_no_unit_migration_files_a_units_supervisor_under_the_administrator() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  db.execute_unprepared(
    r#"ALTER TABLE "supervisors" ADD COLUMN "owner_unit" bigint;
       INSERT INTO "settings" ("key", "value") VALUES ('users_administrator', ' 7 (the owner)');
       INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "created_at", "updated_at",
           "owner_account", "owner_unit") VALUES
         ('persons', 'agent', 'window', 0, 0, 8, NULL),
         ('units', 'agent', 'window', 0, 0, NULL, 3)"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(SUPERVISORS_NO_UNIT_SQL).await.unwrap();

  assert_eq!(
    texts(
      db,
      r#"SELECT "name" || ' ' || "owner_account" AS "text" FROM "supervisors" ORDER BY "name""#
    )
    .await,
    ["persons 8", "units 7"]
  );
  assert!(
    texts(
      db,
      r#"SELECT "column_name"::text AS "text" FROM "information_schema"."columns"
         WHERE "table_name" = 'supervisors' AND "column_name" = 'owner_unit'"#
    )
    .await
    .is_empty()
  );
}

// "the setting that named the platform's administrator goes, and the table of the owner relations written stands"
#[tokio::test]
async fn the_owner_relations_migration_drops_the_administrator_setting_and_keeps_the_others() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  db.execute_unprepared(
    r#"DELETE FROM "settings" WHERE "key" IN ('users_administrator', 'users_moved_at');
       INSERT INTO "settings" ("key", "value") VALUES ('users_administrator', '7'), ('users_moved_at', '1')"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(OWNER_RELATIONS_SQL).await.unwrap();

  assert_eq!(
    texts(
      db,
      r#"SELECT "key" AS "text" FROM "settings" WHERE "key" IN ('users_administrator', 'users_moved_at')"#
    )
    .await,
    ["users_moved_at"]
  );
  assert_eq!(texts(db, r#"SELECT COUNT(*)::text AS "text" FROM "relation_writes""#).await, ["0"]);
}

// "a declaration that held its instructions fixed holds its extensions fixed too, and the held-off columns stand"
#[tokio::test]
async fn the_builtin_holds_migration_keeps_a_declaration_s_fixed_skills_fixed() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  db.execute_unprepared(
    r#"ALTER TABLE "role_agents" DROP COLUMN "mcp_off";
       ALTER TABLE "supervisors" DROP COLUMN "skills_off";
       ALTER TABLE "supervisors" DROP COLUMN "mcp_off";
       INSERT INTO "role_agents" ("name", "role", "provider", "model", "enabled", "keeps_cache", "added_at", "sessions",
           "fixed") VALUES
         ('held', 'coder', 'claude-code', 'claude-opus-5-5', 1, 0, 1, 'keep', '["instructions"]'),
         ('roads', 'coder', 'claude-code', 'claude-opus-5-5', 1, 0, 1, 'keep', '["roads"]'),
         ('free', 'coder', 'claude-code', 'claude-opus-5-5', 1, 0, 1, 'keep', NULL)"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(BUILTIN_HOLDS_SQL).await.unwrap();

  assert_eq!(
    texts(
      db,
      r#"SELECT "name" || ' ' || COALESCE("fixed", '-') AS "text" FROM "role_agents"
         WHERE "name" IN ('held', 'roads', 'free') ORDER BY "name""#
    )
    .await,
    ["free -", r#"held ["instructions", "extensions"]"#, r#"roads ["roads"]"#]
  );
  assert_eq!(
    texts(
      db,
      r#"SELECT "table_name" || '.' || "column_name" AS "text" FROM "information_schema"."columns"
         WHERE "column_name" IN ('mcp_off', 'skills_off') ORDER BY 1"#
    )
    .await,
    ["role_agents.mcp_off", "supervisors.mcp_off", "supervisors.skills_off"]
  );
}

// The retired transliterator role goes with its agents and everything kept for its slots and sessions, and a role
// beside it stays whole.
#[tokio::test]
async fn the_retired_transliterator_role_is_taken_out_whole_and_a_role_beside_it_stays() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  for (place, role) in ["transliterator", "reader"].into_iter().enumerate() {
    db.execute_unprepared(&format!(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
           "line", "provider_order", "fold_ratio")
         VALUES ('{role}', '{role}', '[]', 1, 90, 1, 1, 'search', '[]', 0.5)
         ON CONFLICT ("name") DO NOTHING;
         INSERT INTO "role_seeded" ("name") VALUES ('{role}') ON CONFLICT DO NOTHING;
         INSERT INTO "role_agents" ("name", "role") VALUES ('{role}-01', '{role}');
         INSERT INTO "role_provider_prompts" ("role", "provider", "prompt", "updated_at")
           VALUES ('{role}', 'claude-code', 'p', 0);
         INSERT INTO "role_provider_prompt_seeded" ("role", "provider") VALUES ('{role}', 'claude-code');
         INSERT INTO "role_slot_requests" ("token", "request_key", "owner", "source", "role", "provider", "model",
           "effort", "capacity", "state", "enqueued_at", "class")
           VALUES ('{role}-t', '{role}-k', 'o', 'voice', '{role}', 'deepseek', 'deepseek-flash', '', 1, 'done', 0,
             'foreground');
         INSERT INTO "role_slot_reservations" ("token", "reservation_key", "owner", "source", "role", "provider",
           "model", "effort", "wanted", "state", "created_at", "rowid")
           VALUES ('{role}-r', '{role}-rk', 'o', 'voice', '{role}', '', '', '', 1, 'held', 0, {place});
         INSERT INTO "role_sessions" ("role", "path", "provider", "model", "command_key", "session", "opened_at")
           VALUES ('{role}', '/p', 'claude-code', 'opus', 'key', 's', 0)"#
    ))
    .await
    .unwrap();
  }
  db.execute_unprepared(TRANSLITERATOR_GONE_SQL).await.unwrap();

  for (table, column) in [
    ("roles", "name"),
    ("role_seeded", "name"),
    ("role_agents", "role"),
    ("role_provider_prompts", "role"),
    ("role_provider_prompt_seeded", "role"),
    ("role_slot_requests", "role"),
    ("role_slot_reservations", "role"),
    ("role_sessions", "role"),
  ] {
    assert_eq!(
      texts(
        db,
        &format!(r#"SELECT "{column}" FROM "{table}" WHERE "{column}" IN ('transliterator', 'reader')"#)
      )
      .await,
      ["reader"],
      "{table}"
    );
  }
}

#[tokio::test]
async fn a_persons_layer_over_a_role_goes_with_its_role() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  db.execute_unprepared(
    r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
         "line", "provider_order", "fold_ratio", "owner_account")
       VALUES ('reader-u7', 'Reader', '[]', 1, 90, 1, 1, 'search', '[]', 0.5, 7);
       INSERT INTO "role_layers" ("role", "account", "updated_at") VALUES ('reader-u7', 7, 1)"#,
  )
  .await
  .unwrap();
  assert_eq!(texts(db, r#"SELECT "off"::text FROM "role_layers""#).await, ["0"]);

  db.execute_unprepared(r#"DELETE FROM "roles" WHERE "name" = 'reader-u7'"#)
    .await
    .unwrap();

  assert_eq!(texts(db, r#"SELECT "role" FROM "role_layers""#).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_copy_keeps_as_its_own_only_the_settings_that_differ_from_its_source() {
  let scratch = Scratch::blank().await;
  let db = scratch.db();

  store::migration::up(db).await.unwrap();
  db.execute_unprepared(r#"ALTER TABLE "role_agents" DROP COLUMN "overrides", DROP COLUMN "ending""#)
    .await
    .unwrap();
  db.execute_unprepared(r#"ALTER TABLE "role_agents" RENAME COLUMN "place_use" TO "project_use""#)
    .await
    .unwrap();
  db.execute_unprepared(
    r#"
INSERT INTO "role_agents" ("name", "role", "provider", "model", "enabled", "keeps_cache", "added_at", "sessions",
    "fallbacks", "bundles", "project_use", "owner_account")
  VALUES ('source', 'coder', 'claude-code', 'claude-opus-5-5', 1, 0, 1, 'keep',
    '[{"provider":"deepseek","model":"deepseek-flash","effort":null}]', '[]', 1, 7),
    ('same', 'coder', 'claude-code', 'claude-opus-5-5', 1, 0, 2, 'keep',
    '[{"model":"deepseek-flash","provider":"deepseek"}]', NULL, 1, 7),
    ('other-model', 'coder', 'claude-code', 'claude-sonnet-5-5', 1, 0, 3, 'keep',
    '[{"provider":"deepseek","model":"deepseek-flash"}]', NULL, 1, 7),
    ('off-source', 'coder', 'claude-code', 'claude-opus-5-5', 0, 1, 4, 'keep', '[]', NULL, 1, 7),
    ('lone', 'coder', 'claude-code', 'claude-opus-5-5', 0, 1, 5, 'keep', '[]', NULL, 1, 7);
UPDATE "role_agents" SET "copied_from" = 'source' WHERE "name" IN ('same', 'other-model', 'off-source');
UPDATE "role_agents" SET "copied_from" = 'gone' WHERE "name" = 'lone';
"#,
  )
  .await
  .unwrap();
  db.execute_unprepared(AGENT_FOLLOWS_SOURCE_SQL).await.unwrap();

  let rows = texts(
    db,
    r#"SELECT "name" || '=' || coalesce("overrides", '-') FROM "role_agents" ORDER BY "added_at""#,
  )
  .await;

  assert_eq!(
    rows,
    [
      "source=-",
      "same=-",
      r#"other-model=["roads"]"#,
      r#"off-source=["roads", "enabled", "keepsCache"]"#,
      "lone=-",
    ]
  );
}

#[tokio::test]
async fn the_new_commit_check_takes_the_current_command_only_where_it_still_holds_the_old_seeds() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let old = r#"printf '%s' "$BMO_CHECK_REPOSITORIES" | jq -e 'all(.[]; .judged == null) or any(.[]; .changed and .judged != .commit)' >/dev/null"#;
  let current = policy::work_checks::WORK_CHECKS
    .seed
    .iter()
    .find(|seed| seed.name == "new-commit")
    .unwrap()
    .command
    .trim();
  let held = r#"SELECT "label" || '|' || "enabled"::text || '|' || "command" AS "text" FROM "work_checks""#;

  for (command, after) in [(old, current), ("exit 0", "exit 0")] {
    db.execute_unprepared(r#"DELETE FROM "work_checks""#).await.unwrap();
    scratch
      .run(
        r#"INSERT INTO "work_checks" ("name", "label", "command", "words", "once", "enabled", "timeout_seconds",
             "updated_at") VALUES ('new-commit', 'Mine', $1, 'w', true, false, 30, 1)"#,
        vec![command.into()],
      )
      .await;
    db.execute_unprepared(NEW_COMMIT_CHECK_SQL).await.unwrap();

    assert_eq!(texts(db, held).await, [format!("Mine|false|{after}")]);
  }

  db.execute_unprepared(r#"DELETE FROM "work_checks""#).await.unwrap();
  db.execute_unprepared(NEW_COMMIT_CHECK_SQL).await.unwrap();

  assert_eq!(texts(db, held).await, Vec::<String>::new());
}
