//! The job pipeline: a job carried through its stages, from the take of its item to the report its end leaves
//! (docs/job-review.md). It stands above agency, which carries each of its turns through the session contract and
//! tells it their moments at hook points (`job_turn`); agency names nothing here.

pub mod clocks;
pub mod item_states;
pub mod job_checks;
pub mod job_end;
pub mod job_handoff;
pub mod job_leases;
pub mod job_notices;
pub mod job_review;
pub mod job_review_moves;
pub mod job_rows;
pub mod job_run_failing;
pub mod job_stall;
pub mod job_turn;
pub mod job_waits;
pub mod job_wake;
pub mod job_words;
pub mod run_sweep;
pub mod words;

pub mod control {
  pub mod borrowings;
  pub mod item_filings;
  pub mod item_rewrites;
  pub mod item_states;
  pub mod job_moves;
  pub mod job_stops;
  pub mod loans;
  pub mod preamble;
  pub mod run_ground_routes;
  pub mod support_growth;
  pub mod words;
  pub mod work;
  pub mod work_done;
}

pub mod places {
  pub mod item_sweep;
}

pub mod queue {
  pub mod take;
}

pub mod verbs {
  pub mod run_stop;
}

pub mod watches {
  pub mod closes;
  pub mod deploy_failures;
  pub mod deploy_flush;
  pub mod deploy_stalls;
  pub mod job_events;
  pub mod machine_turn;
  pub mod notices_owed;
  pub mod queue_idle;
}
