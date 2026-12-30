//! The queue's mechanics agency keeps (docs/worker-slots.md, docs/agent-control.md, 「Stopping」, 「Asking
//! whether it is alive」): the workers and what they may be, a worker's pin and a job's roads, what runs and
//! what a stop and a cancellation reach, the open executions closed on evidence, what a job's end leaves in
//! herdr, the settings rows these keep their marks in, and the paths a worker takes. What a job is, when it
//! runs and what it is told are the job unit's.

pub mod cancels;
pub mod holds;
pub mod job_browser;
pub mod leftovers;
pub mod merge_order;
pub mod orderer;
pub mod paths;
pub mod pins;
pub mod reasons;
pub mod reconcile;
pub mod room_queue;
pub mod routes;
pub mod running;
pub use server_base::settings;
pub mod stalls;
pub mod stops;
pub mod workers;

/// The place the supervisor's own chat works out of.
pub const GLOBAL_PLACE: &str = "todo";
