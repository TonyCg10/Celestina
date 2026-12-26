//! Berilo's vault without the interface: `rbw` runs and their worker, the panel's model, login matching, fill checks and what locks the vault (threat model 7).
#![forbid(unsafe_code)]

pub mod control;
pub mod fill;
pub mod lock;
pub mod matching;
pub mod nonces;
mod ops;
pub mod panel;
pub mod rbw;
pub mod rules;
pub mod shown;
pub mod worker;
pub use berilo_core::secret;
pub use ops::*;
