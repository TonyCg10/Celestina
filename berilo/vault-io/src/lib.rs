//! Berilo's vault without the interface: `rbw` runs and their worker, the menu's item calls, the menu's model, login matching, fill checks and what locks the vault (threat model 7).
#![forbid(unsafe_code)]

pub mod control;
pub mod fill;
pub mod focus;
pub mod items;
pub mod lock;
pub mod matching;
pub mod menu;
pub mod nonces;
mod ops;
pub mod rbw;
pub mod rules;
pub mod save_offer;
pub mod worker;
pub use berilo_core::secret;
pub use ops::*;
