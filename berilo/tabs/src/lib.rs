//! Berilo's tab lifecycle: views per tab, sleep and wake, glance, split; its own package for the crate size cap.

mod glance;
mod lifecycle;
mod panes;
mod split;

pub use glance::Glance;
pub use lifecycle::{Lifecycle, SleepRules};
pub use panes::event_view;
pub use split::Split;

use berilo_core::TabId;
use berilo_engine::EngineError;

#[derive(Debug, thiserror::Error)]
pub enum TabsError {
    #[error("no tab {0:?} in the profile")]
    NoTab(TabId),
    #[error("no glance is open")]
    NoGlance,
    #[error("no space {0} in the profile")]
    NoSpace(usize),
    #[error("a split needs two different tabs")]
    SameTab,
    #[error("the engine: {0}")]
    Engine(#[from] EngineError),
}

#[cfg(test)]
mod tests;
