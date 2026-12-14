//! Procesos: every process the kernel lists, flat (plan `2026-12-13-hematita-rust-plan.md`,
//! unit H3). The table is shared with Aplicaciones; see [`table`].

pub mod table;

#[cfg(test)]
pub(crate) mod tests;

use crate::{actions::Actions, worker::Workers};

pub use table::{Msg, Table};

/// The page of Procesos.
pub fn page(actions: Actions, workers: Workers) -> Table {
    Table::processes(actions, workers)
}
