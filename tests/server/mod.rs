//! The server's tests: its ground, each piece asked as a handler or a later part of the server asks it.

mod account_isolation;
mod account_mark;
mod agent_answers;
mod app_guidance;
mod deployed;
mod live_review;
mod live_talk;
mod one_road_send;
mod outbox;
mod pin_model;
mod prompt_layers;
mod relays;
mod reopening;
mod transport_road;

mod agent_fold;
mod agent_functions;
mod agent_roles;
mod apart_pipeline;
mod apart_places;
mod apart_session;
mod apps;
mod attachments;
mod background_tasks;
mod chat_runs;
mod chat_stand_in;
mod clock;
mod command_scope;
mod composition;
mod conversation_session;
mod node_seats;
mod node_tools;
mod own_agents;
mod peak_hours;
mod role_runs;
mod role_sessions;
mod command_reading {
  mod alongside;
  mod habits;
  mod job_guard;
  mod paid_keys;
  mod reading;
  mod records;
  mod removal;
  mod reviewed;
  mod saved_values;
  mod shell;
  mod unread;
  mod waits;
  mod wide_search;
  mod writes;
}

mod personal_voices;
mod setting_handovers;
mod skills;
mod sleep;
mod stop_guard;
mod supervisor_choices;
mod supervisor_homes;
mod supervisor_limits;
mod supervisor_prompt_change;
mod supervisor_windows;
mod supervisor_run {
  mod going;
  mod guard;
  mod reset;
  mod run;
  mod sessions;
}
mod config;
mod control {
  mod access;
  mod account_routes;
  mod agent_roles;
  mod asides;
  mod base_prompts;
  mod brain_reads;
  mod chat_documents;
  mod claude_account_changes;
  mod claude_accounts;
  mod claude_logins;
  mod console_reads;
  mod consumer_calls;
  mod conversation_routes;
  mod credentials;
  mod custom_providers;
  mod declarations;
  mod drain;
  mod endpoint_accounts;
  mod events_publish;
  mod executions;
  mod fallback;
  mod first_supervisor;
  mod front;
  mod gate_kinds;
  mod gateway_members;
  mod github_deliveries;
  mod harness;
  mod job_log;
  mod kept_runs;
  mod mcp;
  mod models;
  mod organisation_supply;
  mod own_agent_add;
  mod own_agents_view;
  mod own_llm;
  mod own_node_login;
  mod own_rest_hours;
  mod own_roles;
  mod own_room_settings;
  mod owned_accounts;
  mod owner_removal;
  mod path_params;
  mod peak_hours;
  mod person_ground_routes;
  mod person_node_routes;
  mod personal_models;
  mod personal_supply;
  mod registry;
  mod repository_addition;
  mod repository_removal;
  mod resources;
  mod room_session_reads;
  mod room_supervisors;
  mod route_away;
  mod run_launch;
  mod run_reads;
  mod run_waits;
  mod send_restart;
  mod service_keys;
  mod session_ops;
  mod session_reset_clean;
  mod sessions;
  mod slot_asks;
  mod supervisor_memory_shares;
  mod supervisor_reset;
  mod supervisor_road;
  mod supervisor_settings;
  mod supervisor_typed_line;
  mod supply_choices;
  mod supply_test;
  mod tool_calls;
  mod unit_ground_routes;
  mod unit_resources;
  mod usage_sources;
  mod worker_runtime;
  mod workspaces;
}
mod conversational;
mod designed;

mod door {
  mod apart;
  mod aside;
  mod background_keep;
  mod cache_rewrite;
  mod chat_words;
  mod confirm;
  mod endpoint;
  mod execution;
  mod guard;
  mod inbox;
  mod liveness;
  mod local_take;
  mod looks;
  mod node_take;
  mod place_run;
  mod processor_wait;
  mod program_login;
  mod record;
  mod record_secrets;
  mod resident;
  mod rest_story;
  mod resting_runs;
  mod rollout;
  mod servers;
  mod session_digests;
  mod session_secrets;
  mod stall;
  mod stand;
  mod stop_rest;
  mod tool_clock_notes;
  mod written_call;
}
mod events;
mod ground;
mod handoff;
mod handoff_files;
mod herdr_backend;
mod hooks;

// The job run members built so far; the reset stands beside this and is declared with its module.
mod own_rooms;
mod job_run {
  mod claude {
    mod failure;
    mod send;
  }
  mod openrouter;
  mod openrouter_tap;
}
mod agent_labels;
mod agent_road_in_use;
mod label_values;
mod keepalive {
  mod logins;
}
mod order_run {
  mod places;
}
mod catalogue;
mod catalogue_index;
mod catalogue_registry;
mod installed_items;
mod person_nodes;
mod personal_apps;
mod platform_items;
mod platform_reads;
mod pocket_catalogue;

mod lines {
  mod advisor;
  mod agent_plugin;
  mod carries;
  mod chat;
  mod claude;
  mod codex;
  mod dsh;
  mod ordered;
  mod persona;
  mod place;
  mod plugged;
  mod prefix;
  mod runner;
  mod standing;
  mod subagent_model;
  pub(crate) mod token;
  mod trees;
  mod worker;
}

// The places built so far; the others stand beside these and are declared with their modules.
mod places {
  mod base_mains;
  mod branch;
  mod branch_clashes;
  mod checkouts;
  mod claims;
  mod dev_shares;
  mod gate_places;
  mod ground;
  mod handed_tokens;
  mod home;
  mod idle_supports;
  mod job_branch;
  mod job_trees;
  mod locks;
  mod name_spaces;
  mod nodes;
  mod renames;
  mod room_title;
  mod workbench;
}
mod queue {
  mod cancels;
  mod job_browser;
  mod leftovers;
  mod merge_order;
  mod orderer;
  mod paths;
  mod reconcile;
  mod routes;
  mod settings;
}
mod keepalive_agents;
mod readiness;
mod relations;
mod rest;
mod road;
mod role_roads;
mod role_slots;
mod room_bound_supervisors;
mod room_supervisor_limits;
mod rooms;
mod run_clock;
mod run_groups;
mod run_list;
mod secret_spaces;
mod seeds;
mod send_close;
mod send_keys;
mod send_pickup;
mod send_resume;
mod session_output;
mod session_questions;
mod session_temps;
mod session_tools;
mod slot_events;
mod streaming;
mod supply;
mod translate;
mod usage_balances;
mod usage_windows;
mod word_files;
mod worker_english;

mod run_log {
  mod codex;
  mod lines;
  mod pane_calls;
  mod secrets;
  mod spans;
  mod writer;
}

mod verbs {
  mod behind;
  mod brief_pieces;
  mod claude_batch;
  mod crud;
  mod handed;
  mod hook_text;
  mod named_people;
  mod node_pane;
  mod node_service;
  mod paid_calls;
  mod quiet;
  mod reload;
  mod saved_keys;
  mod session_key;
  mod shared_login;
  mod step_recall;
  mod supervisor_add;
  mod talk_guard;
  mod tool_brief;
  mod work_node_setup;
}

mod watches {
  mod availability;
  mod background_work;
  mod disk;
  mod links;
  mod machine;
  mod memory;
  mod pressure;
  mod processors;
  mod pull_requests;
  mod recall;
}

mod worker_session {
  mod fold;
  mod held;
  mod records;
  mod told;
  mod warmth;
}
