//! The scroll area, from `celestina-app-kit` (moved there for the crate
//! size cap): the paths under `celestina_app::scroll` stay; the tick's
//! context feeds `ScrollState::follow` through `Follow` (impl in
//! `celestina-app-contract`).

pub use celestina_app_kit::scroll::*;

#[cfg(test)]
#[path = "scroll_tests.rs"]
mod tests;
