//! Aplicaciones: the same processes under the application each belongs to,
//! folded on first open (plan `2026-12-13-hematita-rust-plan.md`, unit H3).
//! The table is Procesos's, grouped; see [`crate::processes::table`].

#[cfg(test)]
mod tests;

use crate::{actions::Actions, processes::Table, worker::Workers};

/// The page of Aplicaciones.
pub fn page(actions: Actions, workers: Workers) -> Table {
    Table::applications(actions, workers)
}
