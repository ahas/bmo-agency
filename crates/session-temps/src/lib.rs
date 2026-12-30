//! The temporary folders of agents' sessions under the system's temporary folder: `claude-<uid>/s/<name>` and
//! `claude-<uid>/<project>/<session>`. A folder goes once nothing in it changed for the kept period and nothing
//! says its session stands; whatever cannot be told keeps it.

mod names;
mod processes;
mod sweep;
mod walk;

pub use names::{folder_name, programs_temp_root, temp_base};
pub use processes::Running;
pub use sweep::{Failure, Held, Large, Report, Rules, Tally, Why, sweep};
