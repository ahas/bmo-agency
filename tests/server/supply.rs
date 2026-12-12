//! A person's supply (docs/supply.md): the source a run takes as it starts, its reservations and their
//! settlement, the meter that extends and hands them on, the supply hook's kept registration, the gateway's call
//! keys, and the usage the ledger answers by person and by source. What the modules share stands here: a supply
//! consumer on the loopback that answers each ask as its test scripts it, the agency front on a port of its own,
//! and a person's run as it asks.

mod call_keys;
mod choice;
mod contract;
mod kept_hook;
mod meter;
mod named;
pub(crate) mod organisation;
mod settlements;
mod told;

pub(crate) use crate::support::supply::*;
