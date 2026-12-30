//! Agency's side of the tool host's call protocol (docs/tools.md, 「A tool's folder」), which every tool agency
//! provides shares: the one request a placed executable is handed on standard input, the parts of its session
//! record agency's tools read, the send the request is made in, how agency's server is reached, what a call is
//! answered with, whose secret space a caller's secrets stand in, and the tree the tools read agency's `prompts/` from.

pub mod account_service;
mod agency;
mod control;
mod entry;
mod handed;
pub mod relations;
pub mod secret_space;
mod session;
mod tree;

pub use agency::{Agency, Refusal};
pub use bmo_app_call::{Answer, Asked, PROTOCOL, answer_standard_io, read_handed};
pub use control::Control;
pub use entry::{Entry, NAMESPACE, full_name};
pub use handed::{Handed, answer_calls, answer_entry};
pub use session::{
  AGENT_VARIABLE, BEGAN_VARIABLE, CHAT_VARIABLE, DATA_ROOT_VARIABLE, Labels, Run, Session, VIA_VARIABLE,
  agent_workspace,
};
pub use tree::{prompts_tree, prompts_tree_in};
